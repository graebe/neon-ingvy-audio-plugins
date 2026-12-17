// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * Every call the plugin makes on its audio thread, under the allocation
 * guard: a block's whole order, with a reset, a rate change and layouts
 * posted from outside it -- and the frame published, which formats nothing
 * but copies a great deal.
 */

use lm_capi::*;

use assert_no_alloc::{assert_no_alloc, violation_count, AllocDisabler};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

#[test]
fn the_audio_thread_allocates_nothing() {
    let shell = lm_shell_create(48000.0);
    let left: Vec<f32> = (0..2048).map(|i| ((i as f32) * 0.03).sin() * 0.7).collect();
    let right: Vec<f32> = (0..2048).map(|i| ((i as f32) * 0.05).sin() * 0.3).collect();
    let stereo = [left.as_ptr(), right.as_ptr()];
    let five = [
        left.as_ptr(),
        right.as_ptr(),
        left.as_ptr(),
        right.as_ptr(),
        left.as_ptr(),
        right.as_ptr(),
    ];
    let stereo_speakers = [0i32, 1];
    let surround_speakers = [0i32, 1, 2, 3, 4, 5];

    for block in 0..600usize {
        /* Posting is the message thread's, and may allocate there. */
        match block {
            100 => unsafe { lm_shell_post_reset(shell) },
            200 => unsafe { lm_shell_post_sample_rate(shell, 44100.0) },
            _ => {}
        }
        let n = 1 + (block * 131) % 2048;
        let surround = (300..400).contains(&block);
        assert_no_alloc(|| unsafe {
            let core = lm_shell_begin(shell);
            lm_core_set_rules(core, block > 450, block > 500);
            if surround {
                lm_core_set_layout(core, surround_speakers.as_ptr(), 6, false);
            } else {
                lm_core_set_layout(core, stereo_speakers.as_ptr(), 2, false);
            }
            lm_core_begin_block(core, if block % 40 < 30 { 1 } else { 2 });
            if surround {
                lm_core_process(core, five.as_ptr(), 6, n);
            } else {
                lm_core_process(core, stereo.as_ptr(), 2, n);
            }
            if block == 550 {
                lm_core_reset(core);
            }
            lm_shell_end(shell, n as u32);
        });
    }

    let violations = violation_count();
    unsafe { lm_shell_destroy(shell) };
    assert_eq!(
        violations, 0,
        "the audio thread allocated or freed {violations} times"
    );
}

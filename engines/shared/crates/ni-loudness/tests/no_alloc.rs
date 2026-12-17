// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The audio thread allocates nothing, asserted rather than claimed: blocks of
 * every size, every reading, a reset, a layout change, a rate change (which
 * designs both filters again) and the transport rules.
 */

use ni_loudness::{Meter, Transport};

use assert_no_alloc::{assert_no_alloc, violation_count, AllocDisabler};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

#[test]
fn the_audio_path_allocates_nothing() {
    let mut m = Meter::new(48000.0);
    let left: Vec<f32> = (0..4096).map(|i| ((i as f32) * 0.01).sin() * 0.5).collect();
    let right: Vec<f32> = (0..4096)
        .map(|i| ((i as f32) * 0.013).cos() * 0.25)
        .collect();
    let mut ticks = 0usize;
    let mut sink = 0.0f64;

    assert_no_alloc(|| {
        for block in 0..400usize {
            let n = 1 + (block * 37) % 4096;
            m.begin_block(if block % 50 < 40 {
                Transport::Playing
            } else {
                Transport::Stopped
            });
            m.process(&[&left[..n], &right[..n]], |t| {
                ticks += 1;
                sink += t.momentary.max(-200.0);
            });
            sink += m.integrated().max(-200.0)
                + m.short_term().max(-200.0)
                + m.plr().max(-200.0)
                + m.psr().max(-200.0)
                + m.true_peak_max().max(-200.0)
                + m.range().map_or(0.0, |r| r.0);
            match block {
                100 => m.reset(),
                150 => m.set_weights(&[1.0, 1.0, 1.0, 0.0, 1.41, 1.41]),
                200 => m.set_weights(&[1.0, 1.0]),
                250 => m.set_sample_rate(44100.0),
                300 => m.set_transport_rules(true, true),
                _ => {}
            }
        }
    });

    let n = violation_count();
    assert_eq!(n, 0, "the audio path allocated or freed {n} times");
    assert!(ticks > 0 && sink.is_finite());
}

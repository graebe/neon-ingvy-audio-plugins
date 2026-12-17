// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

//! The C ABI through its own functions: a block's order, the frame, the
//! history's ring and its epochs, the layout, the tables.

use super::*;
use std::f64::consts::PI;

fn sine(rate: f64, dbfs: f64, n: usize, offset: usize) -> Vec<f32> {
    let a = 10f64.powf(dbfs / 20.0);
    (0..n)
        .map(|i| (a * (2.0 * PI * 1000.0 * (i + offset) as f64 / rate).sin()) as f32)
        .collect()
}

/// Runs `seconds` of a stereo sine at `dbfs` through the shell in 512-frame
/// blocks, as a host would.
unsafe fn feed(
    shell: *mut LmShell,
    rate: f64,
    dbfs: f64,
    seconds: f64,
    transport: i32,
    speakers: &[i32],
) {
    let total = (rate * seconds) as usize;
    let mut done = 0;
    while done < total {
        let n = 512.min(total - done);
        let s = sine(rate, dbfs, n, done);
        let ptrs: Vec<*const f32> = speakers.iter().map(|_| s.as_ptr()).collect();
        let core = lm_shell_begin(shell);
        lm_core_set_rules(core, false, false);
        lm_core_set_layout(core, speakers.as_ptr(), speakers.len(), false);
        lm_core_begin_block(core, transport);
        lm_core_process(core, ptrs.as_ptr(), ptrs.len(), n);
        lm_shell_end(shell, n as u32);
        done += n;
    }
}

unsafe fn read(shell: *mut LmShell) -> LmReading {
    let mut r = LmReading::empty();
    assert!(lm_shell_read(shell, &mut r));
    r
}

unsafe fn drain(shell: *mut LmShell) -> Vec<LmTick> {
    let mut out = vec![
        LmTick {
            epoch: 0,
            time: 0.0,
            momentary: 0.0,
            short_term: 0.0,
            integrated: 0.0,
            true_peak: 0.0,
            sample_peak: 0.0
        };
        4096
    ];
    let n = lm_shell_drain(shell, out.as_mut_ptr(), out.len());
    out.truncate(n);
    out
}

#[test]
fn a_stereo_sine_reads_its_level() {
    unsafe {
        let shell = lm_shell_create(48000.0);
        feed(shell, 48000.0, -23.0, 5.0, 0, &[0, 1]);
        let r = read(shell);
        assert!((r.integrated + 23.0).abs() < 0.1, "{}", r.integrated);
        assert!((r.short_term + 23.0).abs() < 0.1);
        assert!((r.momentary + 23.0).abs() < 0.1);
        assert!((r.true_peak_max + 23.0).abs() < 0.05);
        assert_eq!(r.channels, 2);
        assert_eq!(r.measuring, 1);
        assert!((r.duration - 5.0).abs() <= 0.011, "{}", r.duration); /* published at 100 Hz */
        assert!(r.channel_true_peak[0].is_finite() && r.channel_true_peak[2] == f64::NEG_INFINITY);
        let ticks = drain(shell);
        assert_eq!(ticks.len(), 50);
        assert!(ticks.windows(2).all(|w| w[1].time > w[0].time));
        lm_shell_destroy(shell);
    }
}

#[test]
fn a_reset_is_a_new_epoch() {
    unsafe {
        let shell = lm_shell_create(48000.0);
        feed(shell, 48000.0, -20.0, 1.0, 0, &[0, 1]);
        let before = read(shell).epoch;
        lm_shell_post_reset(shell);
        feed(shell, 48000.0, -20.0, 0.5, 0, &[0, 1]);
        let r = read(shell);
        assert_ne!(r.epoch, before);
        assert!((r.duration - 0.5).abs() <= 0.011, "{}", r.duration);
        let ticks = drain(shell);
        assert_eq!(ticks.first().unwrap().epoch, before);
        assert_eq!(ticks.last().unwrap().epoch, r.epoch);
        lm_shell_destroy(shell);
    }
}

#[test]
fn surround_weights_and_the_lfe() {
    unsafe {
        let shell = lm_shell_create(48000.0);
        /* The LFE alone: nothing measured. */
        feed(shell, 48000.0, -20.0, 1.0, 0, &[LmSpeaker::Lfe as i32]);
        assert_eq!(read(shell).integrated, f64::NEG_INFINITY);
        lm_shell_destroy(shell);

        /* One surround reads 1.5 dB above the same signal in the front. */
        let front = lm_shell_create(48000.0);
        let side = lm_shell_create(48000.0);
        feed(front, 48000.0, -20.0, 2.0, 0, &[LmSpeaker::Left as i32]);
        feed(
            side,
            48000.0,
            -20.0,
            2.0,
            0,
            &[LmSpeaker::LeftSurround as i32],
        );
        let d = read(side).integrated - read(front).integrated;
        assert!((d - 10.0 * 1.41f64.log10()).abs() < 1e-6, "{d}");
        lm_shell_destroy(front);
        lm_shell_destroy(side);
    }
}

#[test]
fn dual_mono_counts_twice() {
    unsafe {
        let shell = lm_shell_create(48000.0);
        let s = sine(48000.0, -23.0, 48000 * 2, 0);
        let p = [s.as_ptr()];
        let core = lm_shell_begin(shell);
        lm_core_set_layout(core, [0].as_ptr(), 1, true);
        lm_core_begin_block(core, 0);
        lm_core_process(core, p.as_ptr(), 1, s.len());
        lm_shell_end(shell, s.len() as u32);
        /* Read twice: the publish is due by now. */
        let core = lm_shell_begin(shell);
        lm_shell_end(shell, 48000);
        let _ = core;
        let r = read(shell);
        assert!((r.integrated + 23.0).abs() < 0.1, "{}", r.integrated);
        lm_shell_destroy(shell);
    }
}

#[test]
fn stopped_is_not_measured_when_asked() {
    unsafe {
        let shell = lm_shell_create(48000.0);
        let s = sine(48000.0, -20.0, 512, 0);
        let p = [s.as_ptr(), s.as_ptr()];
        for _ in 0..200 {
            let core = lm_shell_begin(shell);
            lm_core_set_rules(core, true, false);
            assert!(!lm_core_begin_block(core, 2));
            lm_core_process(core, p.as_ptr(), 2, 512);
            lm_shell_end(shell, 512);
        }
        let r = read(shell);
        assert_eq!(r.duration, 0.0);
        assert_eq!(r.measuring, 0);
        lm_shell_destroy(shell);
    }
}

#[test]
fn null_channels_are_silence_and_nulls_are_refused() {
    unsafe {
        let shell = lm_shell_create(44100.0);
        let p: [*const f32; 2] = [std::ptr::null(), std::ptr::null()];
        let core = lm_shell_begin(shell);
        lm_core_begin_block(core, 0);
        lm_core_process(core, p.as_ptr(), 2, 3000);
        lm_core_process(core, std::ptr::null(), 2, 3000);
        lm_shell_end(shell, 3000);
        assert_eq!(read(shell).momentary, f64::NEG_INFINITY);
        lm_shell_destroy(shell);

        lm_core_process(std::ptr::null_mut(), p.as_ptr(), 2, 10);
        lm_core_set_layout(std::ptr::null_mut(), [0].as_ptr(), 1, false);
        assert!(!lm_core_begin_block(std::ptr::null_mut(), 1));
        assert!(!lm_shell_read(std::ptr::null(), std::ptr::null_mut()));
        assert_eq!(lm_shell_drain(std::ptr::null(), std::ptr::null_mut(), 4), 0);
        lm_shell_destroy(std::ptr::null_mut());
    }
}

#[test]
fn the_tables() {
    assert_eq!(lm_param_count(), PARAM_COUNT as i32);
    assert_eq!(lm_target_count(), TARGETS.len() as i32);
    let mut t = std::mem::MaybeUninit::<LmTarget>::uninit();
    unsafe {
        assert!(lm_target_info(0, t.as_mut_ptr()));
        let t = t.assume_init();
        let name = std::ffi::CStr::from_ptr(t.name.as_ptr()).to_str().unwrap();
        assert_eq!(name, "EBU R128");
        assert_eq!(t.loudness, -23.0);
        assert_eq!(t.max_short_term, f64::NEG_INFINITY);
        assert!(!lm_target_info(-1, std::ptr::null_mut()));
    }
    let n = lm_normalise(11, -8.0, 0.0);
    assert_eq!(n.valid, 1);
    assert_eq!(n.gain, -6.0);
    assert_eq!(lm_normalise(11, f64::NEG_INFINITY, 0.0).valid, 0);
    assert_eq!(lm_normalise(99, -8.0, 0.0).valid, 0);
    assert_eq!(lm_db(1.0), 0.0);

    let mut buf = [0 as c_char; 32];
    unsafe {
        assert!(lm_param_key(0, buf.as_mut_ptr(), 32) > 0);
        let mut v = 0.0;
        let text = std::ffi::CString::new("lu").unwrap();
        assert!(lm_param_parse(Param::Unit as i32, text.as_ptr(), &mut v));
        assert_eq!(v, 1.0);
    }
    assert_eq!(lm_param_snap(Param::Unit as i32, 0.7), 1.0);
    assert_eq!(lm_param_denormalise(Param::Unit as i32, 1.0), 1.0);
    assert_eq!(lm_param_normalise(Param::Unit as i32, 1.0), 1.0);
}

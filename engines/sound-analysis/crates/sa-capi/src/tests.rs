// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The C ABI from Rust: null safety, the tables, and the engine end to end
 * with its real worker thread over real buses (slots 12 ..= 14 in this
 * binary's private namespace), the way the app drives it.
 */

use super::*;

use std::f64::consts::PI;
use std::ffi::CStr;
use std::ptr;
use std::thread::sleep;
use std::time::{Duration, Instant};

use bus_core::{Pusher, Writer};

fn tone(hz: f64, amp: f64, seconds: f64, clip: bool) -> Vec<f32> {
    let n = (seconds * 48_000.0) as usize;
    (0..n)
        .flat_map(|i| {
            let mut x = amp * (2.0 * PI * hz * i as f64 / 48_000.0).sin();
            if clip {
                x = x.clamp(-1.0, 1.0);
            }
            [x as f32, x as f32]
        })
        .collect()
}

fn band(seconds: f64, amp: f64) -> Vec<f32> {
    let n = (seconds * 48_000.0) as usize;
    (0..n)
        .flat_map(|i| {
            let t = i as f64 / 48_000.0;
            let x: f64 = (0..40)
                .map(|k| amp * (2.0 * PI * (800.0 + 12.0 * k as f64) * t + k as f64).sin())
                .sum();
            [x as f32, x as f32]
        })
        .collect()
}

/// Publish 10 ms at a time, at most real time, for `seconds` and then until
/// `done` says so -- at most `DEADLINE_S`.
///
/// PACED BY THE ENGINE, not only by the clock. An unoptimised build's worker
/// under load runs behind real time; publishing on the clock regardless
/// would lap it on the bus (2.7 s of ring), and the frames it then loses are
/// rightly reported as dropouts -- a test of the test machine, not of the
/// engine. So `step` reports how many seconds the engine has analysed (its
/// history points, ten a second) and whether the test is done, and no more
/// than `AHEAD_S` is ever published beyond that.
fn publish(
    pushers: &mut [(&mut Pusher, &[f32])],
    seconds: f64,
    mut step: impl FnMut() -> (f64, bool),
) {
    const DEADLINE_S: f64 = 30.0;
    const AHEAD_S: f64 = 0.5;
    let start = Instant::now();
    let piece = 480 * 2;
    let mut k = 0usize;
    loop {
        let (analysed, done) = step();
        let t = start.elapsed().as_secs_f64();
        if t >= DEADLINE_S || (k as f64 / 100.0 >= seconds && done) {
            break;
        }
        let clock = (t * 100.0) as usize;
        let paced = ((analysed + AHEAD_S) * 100.0) as usize;
        while k <= clock.min(paced) {
            for (p, audio) in pushers.iter_mut() {
                let at = (k * piece) % audio.len();
                p.push(&audio[at..(at + piece).min(audio.len())]);
            }
            k += 1;
        }
        sleep(Duration::from_millis(5));
    }
}

fn problems(e: *mut sa_engine_t) -> Vec<SaProblem> {
    let mut out = Vec::with_capacity(512);
    let n = unsafe { sa_take_problems(e, out.as_mut_ptr(), 512) };
    unsafe { out.set_len(n as usize) };
    out
}

fn no_slot() -> SaSlotInfo {
    SaSlotInfo {
        slot: 0,
        exists: false,
        live: false,
        sample_rate: 0,
        label: [0; 33],
    }
}

#[test]
fn every_entry_point_takes_null() {
    unsafe {
        let null: *mut sa_engine_t = ptr::null_mut();
        assert!(!sa_start(null));
        sa_free(null);
        let mut slots = [no_slot(); 2];
        assert_eq!(sa_scan(null, slots.as_mut_ptr(), 2), 0);
        sa_set_watched(null, [1u32].as_ptr(), 1);
        assert_eq!(sa_channels(null), 0);
        let mut r = std::mem::zeroed::<SaReading>();
        assert!(!sa_reading(null, 0, &mut r));
        assert_eq!(sa_bands(null), 0);
        let mut hz = [0.0f32; 4];
        assert_eq!(sa_band_hz(null, hz.as_mut_ptr(), 4), 0);
        let mut bytes = [0u8; BANDS];
        assert_eq!(sa_take_columns(null, 0, bytes.as_mut_ptr(), 1), 0);
        let mut h = std::mem::zeroed::<SaHistoryPoint>();
        assert_eq!(sa_take_history(null, 0, &mut h, 1), 0);
        sa_set_compare(null, 0, 1);
        assert_eq!(sa_take_clash(null, bytes.as_mut_ptr(), 1), 0);
        let mut p = std::mem::zeroed::<SaProblem>();
        assert_eq!(sa_take_problems(null, &mut p, 1), 0);
        sa_set_target(null, 1);
        sa_set_true_peak_ceiling(null, -2.0);
        sa_reset(null);
        assert_eq!(sa_now_s(null), f64::NEG_INFINITY);

        /* A live engine, null or empty buffers. */
        let e = sa_new();
        assert_eq!(sa_scan(e, ptr::null_mut(), 4), 0);
        assert_eq!(sa_scan(e, slots.as_mut_ptr(), 0), 0);
        sa_set_watched(e, ptr::null(), 3);
        assert_eq!(sa_channels(e), 0);
        assert!(!sa_reading(e, 0, ptr::null_mut()));
        assert!(!sa_reading(e, 0, &mut r), "no channel 0");
        assert_eq!(sa_band_hz(e, ptr::null_mut(), 4), 0);
        assert_eq!(sa_take_columns(e, 0, ptr::null_mut(), 1), 0);
        assert_eq!(sa_take_columns(e, 0, bytes.as_mut_ptr(), 0), 0);
        assert_eq!(sa_take_history(e, 0, ptr::null_mut(), 1), 0);
        assert_eq!(sa_take_clash(e, ptr::null_mut(), 1), 0);
        assert_eq!(sa_take_clash(e, bytes.as_mut_ptr(), 0), 0);
        assert_eq!(sa_take_problems(e, ptr::null_mut(), 1), 0);
        assert_eq!(sa_bands(e), BANDS as u32);
        assert_eq!(sa_band_hz(e, hz.as_mut_ptr(), 4), 4);
        assert!(hz[0] > 9.0 && hz[3] > hz[0]);
        sa_free(e);
    }
}

#[test]
fn the_tables_are_ni_loudness_s_and_the_names_are_static() {
    assert_eq!(sa_target_count(), TARGETS.len() as u32);
    unsafe {
        let mut name = [0 as c_char; 64];
        assert_eq!(sa_target_name(0, name.as_mut_ptr(), 64), 8);
        assert_eq!(CStr::from_ptr(name.as_ptr()).to_str().unwrap(), "EBU R128");
        let mut short = [0 as c_char; 4];
        assert_eq!(
            sa_target_name(0, short.as_mut_ptr(), 4),
            8,
            "the whole length, a truncated copy"
        );
        assert_eq!(CStr::from_ptr(short.as_ptr()).to_str().unwrap(), "EBU");
        assert_eq!(
            sa_target_name(0, ptr::null_mut(), 0),
            8,
            "a length without a copy"
        );
        assert_eq!(sa_target_name(999, name.as_mut_ptr(), 64), 0);

        let mut t = SaTarget {
            loudness: 0.0,
            tolerance: 0.0,
            true_peak: 0.0,
            max_short_term: 0.0,
        };
        assert!(sa_target_info(0, &mut t));
        assert_eq!((t.loudness, t.tolerance, t.true_peak), (-23.0, 0.5, -1.0));
        assert_eq!(
            t.max_short_term,
            f64::NEG_INFINITY,
            "R128 has no short-term limit"
        );
        assert!(sa_target_info(1, &mut t));
        assert_eq!(t.max_short_term, -18.0, "R128 s1 has");
        assert!(sa_target_info(11, &mut t));
        assert_eq!(t.loudness, -14.0, "Spotify");
        assert!(!sa_target_info(999, &mut t));
        assert!(!sa_target_info(0, ptr::null_mut()));

        for k in 0..12 {
            let s = CStr::from_ptr(sa_problem_kind_name(k)).to_str().unwrap();
            assert_eq!(s, Kind::from_u32(k).unwrap().name());
        }
        assert_eq!(
            *sa_problem_kind_name(12),
            0,
            "an unknown kind is the empty string"
        );
    }
    for k in 0..12u32 {
        assert_eq!(Kind::from_u32(k).unwrap() as u32, k);
    }
    assert_eq!(SaProblemKind::Dropout as u32, Kind::Dropout as u32);
    assert_eq!(
        SaSeverity::Critical as u32,
        sa_core::Severity::Critical as u32
    );
}

#[test]
fn a_clipped_bus_end_to_end_through_the_worker() {
    let (mut w, mut p) = Writer::claim(12, 48_000).expect("slot 12");
    w.set_label("Drums");
    unsafe {
        let e = sa_new();
        let mut slots = [no_slot(); 16];
        assert_eq!(sa_scan(e, slots.as_mut_ptr(), 16), 16);
        assert!(slots[11].exists && slots[11].live);
        assert_eq!(
            CStr::from_ptr(slots[11].label.as_ptr()).to_str().unwrap(),
            "Drums"
        );

        sa_set_watched(e, [12u32].as_ptr(), 1);
        assert_eq!(sa_channels(e), 1);
        sa_set_target(e, 11);
        sa_set_true_peak_ceiling(e, -1.5);
        assert!(sa_start(e));
        let audio = tone(1000.0, 2.0, 1.0, true);
        let mut found = Vec::new();
        let (mut cols, mut hist) = (0u32, Vec::new());
        let mut col_buf = vec![0u8; 256 * BANDS];
        let mut hist_buf = vec![std::mem::zeroed::<SaHistoryPoint>(); 100];
        publish(&mut [(&mut p, &audio)], 1.5, || {
            found.extend(problems(e));
            cols += sa_take_columns(e, 0, col_buf.as_mut_ptr(), 256);
            let n = sa_take_history(e, 0, hist_buf.as_mut_ptr(), 100) as usize;
            hist.extend_from_slice(&hist_buf[..n]);
            let kind = |k: SaProblemKind| found.iter().any(|p: &SaProblem| p.kind == k as u32);
            let done = kind(SaProblemKind::Clipping)
                && kind(SaProblemKind::TruePeakOver)
                && cols > 40
                && hist.len() >= 10;
            (hist.len() as f64 / 10.0, done)
        });

        assert!(sa_now_s(e) > 1.4);
        let mut r = std::mem::zeroed::<SaReading>();
        assert!(sa_reading(e, 0, &mut r));
        assert_eq!(r.slot, 12);
        assert!(r.live && !r.starved);
        assert_eq!(r.sample_rate, 48_000);
        assert!(r.momentary.is_finite());
        assert!(r.true_peak_max_db >= -0.1, "{}", r.true_peak_max_db);
        assert!((r.correlation - 1.0).abs() < 1e-6);
        assert_eq!(r.target_verdict, 2, "not yet ten seconds");

        assert!(cols > 40, "{cols} columns");
        assert!(hist.len() >= 10, "{} history points", hist.len());
        assert!(hist.windows(2).all(|w| w[1].t > w[0].t));
        let clip: Vec<&SaProblem> = found
            .iter()
            .filter(|p| p.kind == SaProblemKind::Clipping as u32)
            .collect();
        assert!(!clip.is_empty(), "{}", found.len());
        assert_eq!(clip[0].severity, SaSeverity::Critical as u32);
        assert_eq!(clip[0].slot, 12);
        assert!(found
            .iter()
            .any(|p| p.kind == SaProblemKind::TruePeakOver as u32));

        /* A reset: the clock, the history, the problems. What the bus still
         * holds is measured afresh, on the new clock. */
        sa_reset(e);
        assert!(sa_now_s(e) < 0.1);
        assert!(problems(e).is_empty());
        assert_eq!(sa_take_history(e, 0, hist_buf.as_mut_ptr(), 100), 0);
        sleep(Duration::from_millis(300));
        let n = sa_take_history(e, 0, hist_buf.as_mut_ptr(), 100) as usize;
        let now = sa_now_s(e);
        assert!(
            hist_buf[..n].iter().all(|h| h.t <= now + 0.01),
            "every point on the new clock"
        );
        sa_free(e);
    }
}

#[test]
fn two_buses_compared_through_the_worker() {
    let (_wa, mut pa) = Writer::claim(13, 48_000).expect("slot 13");
    let (_wb, mut pb) = Writer::claim(14, 48_000).expect("slot 14");
    unsafe {
        let e = sa_new();
        sa_set_watched(e, [13u32, 14].as_ptr(), 2);
        sa_set_compare(e, 0, 1);
        assert!(sa_start(e));
        let a = band(1.0, 0.02);
        let b = band(1.0, 0.017);
        let mut found = Vec::new();
        let (mut n, mut lit, mut points) = (0usize, false, 0usize);
        let mut clash = vec![0u8; 256 * BANDS];
        let mut hist_buf = vec![std::mem::zeroed::<SaHistoryPoint>(); 100];
        publish(&mut [(&mut pa, &a), (&mut pb, &b)], 2.0, || {
            found.extend(problems(e));
            let got = sa_take_clash(e, clash.as_mut_ptr(), 256) as usize;
            lit |= clash[..got * BANDS].iter().any(|&c| c > 0);
            n += got;
            points += sa_take_history(e, 0, hist_buf.as_mut_ptr(), 100) as usize;
            let done = n > 40
                && lit
                && found
                    .iter()
                    .any(|p: &SaProblem| p.kind == SaProblemKind::Masking as u32);
            (points as f64 / 10.0, done)
        });
        assert!(
            !found
                .iter()
                .any(|p| p.kind == SaProblemKind::Dropout as u32),
            "paced, the engine loses nothing"
        );

        assert!(n > 40, "{n} clash columns");
        assert!(lit, "the shared band clashes");
        let m = found
            .iter()
            .find(|p| p.kind == SaProblemKind::Masking as u32)
            .unwrap_or_else(|| {
                let kinds: Vec<(u32, u32, f32, f64)> = found
                    .iter()
                    .map(|p| (p.kind, p.slot, p.value, p.start_s))
                    .collect();
                panic!("no masking; found (kind, slot, value, start) {kinds:?}")
            });
        assert_eq!((m.slot, m.other_slot), (13, 14));
        assert!(m.freq_lo_hz < 1000.0 && m.freq_hi_hz > 1000.0);

        sa_set_compare(e, -1, -1);
        sleep(Duration::from_millis(50));
        assert_eq!(
            sa_take_clash(e, clash.as_mut_ptr(), 256),
            0,
            "nothing compared, nothing drawn"
        );
        sa_free(e);
    }
}

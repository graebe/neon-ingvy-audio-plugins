// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The rules over hand-made blocks, where the answer is arithmetic: the event
 * lifecycle, each sustain, each threshold either side. The same rules over
 * real signals are analysis's tests.
 */

use super::*;
use crate::signals::Collect;

const SR: f64 = 48_000.0;

/// A quiet, unremarkable block number `k` (100 ms each, from 0).
fn block(k: u32) -> Block {
    let mut b = Block::empty(SR, f64::from(k) * 0.1);
    b.t_end = b.t_start + 0.1;
    b.frames = 4800;
    b.sample_peak = 0.25;
    b.sum_ll = 4800.0 * 0.01;
    b.sum_rr = 4800.0 * 0.01;
    b.sum_lr = 4800.0 * 0.008;
    b.momentary = -23.0;
    b.short_term = -23.0;
    b.mono_short_term = -23.0;
    b.true_peak = -10.0;
    b
}

fn axis() -> Axis {
    Axis::new(48_000.0, 8192)
}

/// Run `n` blocks made by `make` through fresh detectors.
fn run(n: u32, settings: Settings, make: impl Fn(u32) -> Block) -> Collect {
    let mut d = Detectors::new();
    let mut sink = Collect::default();
    let axis = axis();
    for k in 0..n {
        d.step(&make(k), &axis, &settings, 7, &mut sink);
    }
    sink
}

fn hit(since: f64, value: f32) -> Option<Hit> {
    Some(Hit {
        since,
        severity: Severity::Warning,
        value,
        rank: value,
        freq_lo_hz: 0.0,
        freq_hi_hz: 0.0,
    })
}

#[test]
fn an_event_opens_extends_twice_a_second_and_closes_after_the_hold() {
    let mut t = Tracker::new(Kind::Clipping);
    let mut sink = Collect::default();
    /* Hits for three seconds, then none. */
    for k in 0..60 {
        let end = f64::from(k + 1) * 0.1;
        let h = if k < 30 { hit(0.0, k as f32) } else { None };
        t.update(end, h, 4, 0, &mut sink);
    }
    let p = &sink.problems;
    assert!(p[0].open && p[0].id == 1 && p[0].slot == 4, "{:?}", p[0]);
    assert!(p.iter().all(|x| x.id == 1), "one event, one id throughout");
    let close = p.last().unwrap();
    assert!(!close.open);
    assert!(
        (close.end_s - 3.0).abs() < 1e-9,
        "it ends at the last hit, {}",
        close.end_s
    );
    assert_eq!(close.start_s, 0.0);
    assert_eq!(close.value, 29.0, "the worst value is kept");
    /* Open at 0.1, then 0.6, 1.1, ... 2.6: six deliveries over three seconds
     * while open, never closer than half a second. */
    let open: Vec<f64> = p.iter().filter(|x| x.open).map(|x| x.end_s).collect();
    assert_eq!(open.len(), 6, "{open:?}");
    for w in open.windows(2) {
        assert!(w[1] - w[0] >= EXTEND_INTERVAL_S - 1e-9);
    }
    assert!(!t.is_open());
    assert_eq!(p.len(), 7);
}

#[test]
fn a_gap_shorter_than_the_hold_is_one_event_and_a_longer_one_is_two() {
    let mut t = Tracker::new(Kind::TruePeakOver);
    let mut sink = Collect::default();
    let pattern = |k: u32| matches!(k, 0..=2 | 8..=9 | 30..=31);
    for k in 0..60u32 {
        let end = f64::from(k + 1) * 0.1;
        t.update(
            end,
            pattern(k).then(|| hit(end - 0.1, 1.0)).flatten(),
            1,
            0,
            &mut sink,
        );
    }
    let ids: Vec<u32> = sink.problems.iter().map(|p| p.id).collect();
    assert_eq!(ids.first(), Some(&1));
    assert_eq!(
        ids.last(),
        Some(&2),
        "the hit at 3 s is a new event: {ids:?}"
    );
    let closes: Vec<&Problem> = sink.problems.iter().filter(|p| !p.open).collect();
    assert_eq!(closes.len(), 2);
    assert!(
        (closes[0].end_s - 1.0).abs() < 1e-9,
        "the 0.6 s gap was bridged"
    );
}

#[test]
fn severity_only_rises_and_close_and_forget_do_what_they_say() {
    let mut t = Tracker::new(Kind::Phase);
    let mut sink = Collect::default();
    let mut crit = hit(0.0, 0.9).unwrap();
    crit.severity = Severity::Critical;
    t.update(0.1, hit(0.0, 0.5), 2, 0, &mut sink);
    t.update(0.6, Some(crit), 2, 0, &mut sink);
    t.update(1.1, hit(0.0, 0.1), 2, 0, &mut sink);
    t.close(2, 0, &mut sink);
    let last = sink.problems.last().unwrap();
    assert_eq!(last.severity, Severity::Critical);
    assert!(!last.open);
    assert_eq!(last.value, 0.9);
    t.close(2, 0, &mut sink);
    assert_eq!(sink.problems.len(), 4, "closing nothing says nothing");

    t.update(5.0, hit(4.9, 1.0), 2, 0, &mut sink);
    t.forget();
    assert!(!t.is_open());
    assert_eq!(sink.problems.len(), 5, "forgetting says nothing");
}

#[test]
fn sustain_counts_consecutive_blocks_and_remembers_where_they_began() {
    let mut s = Sustain::new(3);
    assert_eq!(s.step(true, 1.0), None);
    assert_eq!(s.step(true, 1.1), None);
    assert_eq!(s.step(true, 1.2), Some(1.0));
    assert_eq!(s.step(false, 1.3), None);
    assert_eq!(s.step(true, 1.4), None);
    s.clear();
    assert_eq!(s.step(true, 2.0), None);
}

#[test]
fn quiet_ordinary_blocks_raise_nothing() {
    let sink = run(100, Settings::default(), block);
    assert!(sink.problems.is_empty(), "{:?}", sink.kinds());
}

#[test]
fn a_true_peak_over_the_ceiling_is_a_warning_and_over_zero_critical() {
    let once = |k: u32| {
        let mut b = block(k);
        b.true_peak = if k == 1 { -0.5 } else { -3.0 };
        b
    };
    let sink = run(5, Settings::default(), once);
    let p = sink.of(Kind::TruePeakOver);
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].severity, Severity::Warning);
    assert_eq!(p[0].value, -0.5);

    let lax = Settings {
        ceiling_dbtp: 0.0,
        ..Settings::default()
    };
    assert!(
        run(5, lax, once).of(Kind::TruePeakOver).is_empty(),
        "the ceiling is a setting"
    );

    let sink = run(5, Settings::default(), |k| {
        let mut b = block(k);
        b.true_peak = 0.4;
        b
    });
    assert_eq!(sink.of(Kind::TruePeakOver)[0].severity, Severity::Critical);
}

#[test]
fn three_clipped_samples_are_clipping_and_two_are_not() {
    let two = run(5, Settings::default(), |k| {
        let mut b = block(k);
        b.clip_run = 2;
        b
    });
    assert!(two.problems.is_empty());
    let three = run(5, Settings::default(), |k| {
        let mut b = block(k);
        b.clip_run = 3;
        b
    });
    assert_eq!(three.of(Kind::Clipping)[0].severity, Severity::Critical);
}

#[test]
fn short_term_loudness_must_stay_out_for_three_seconds() {
    /* EBU R128: -23 +- 0.5, and 2 LU of slack: short-term above -20.5. */
    let loud = |until: u32| {
        move |k: u32| {
            let mut b = block(k);
            b.short_term = if k < until { -18.0 } else { -23.0 };
            b
        }
    };
    assert!(
        run(29, Settings::default(), loud(29)).problems.is_empty(),
        "2.9 s is not enough"
    );
    let sink = run(31, Settings::default(), loud(31));
    let p = sink.of(Kind::LoudnessAbove);
    assert_eq!(p.len(), 1, "{:?}", p);
    assert_eq!(p[0].start_s, 0.0, "the span starts where the loudness left");
    assert!((p[0].value - 5.0).abs() < 1e-6, "5 LU over the target");

    let sink = run(40, Settings::default(), |k| {
        let mut b = block(k);
        b.short_term = -30.0;
        b
    });
    let below = sink.of(Kind::LoudnessBelow);
    assert_eq!(
        below.len(),
        3,
        "opened at 3 s, re-sent at 3.5 and 4: {below:?}"
    );
    assert!(below.iter().all(|p| p.id == below[0].id && p.open));
    assert!(sink.of(Kind::LoudnessAbove).is_empty());

    /* Under the gate is not judged at all. */
    let sink = run(40, Settings::default(), |k| {
        let mut b = block(k);
        b.short_term = -80.0;
        b
    });
    assert!(sink.problems.is_empty());
}

#[test]
fn the_integrated_value_counts_once_ten_seconds_are_measured() {
    let make = |measured: f64| {
        move |k: u32| {
            let mut b = block(k);
            b.integrated = -21.0;
            b.measured_s = measured;
            b
        }
    };
    assert!(run(5, Settings::default(), make(9.9)).problems.is_empty());
    let sink = run(5, Settings::default(), make(10.0));
    let p = sink.of(Kind::LoudnessAbove);
    assert_eq!(p.len(), 1);
    assert!((p[0].value - 2.0).abs() < 1e-6);

    let quiet = run(5, Settings::default(), |k| {
        let mut b = block(k);
        b.integrated = -26.0;
        b.measured_s = 20.0;
        b
    });
    assert!((quiet.of(Kind::LoudnessBelow)[0].value + 3.0).abs() < 1e-6);

    /* Both hold: the larger deviation is the value. */
    let both = run(31, Settings::default(), |k| {
        let mut b = block(k);
        b.short_term = -19.0;
        b.integrated = -15.0;
        b.measured_s = 20.0;
        b
    });
    let last = both.of(Kind::LoudnessAbove).pop().unwrap();
    assert!((last.value - 8.0).abs() < 1e-6, "{}", last.value);
    let st_larger = run(31, Settings::default(), |k| {
        let mut b = block(k);
        b.short_term = -12.0;
        b.integrated = -21.0;
        b.measured_s = 20.0;
        b
    });
    let last = st_larger.of(Kind::LoudnessAbove).pop().unwrap();
    assert!((last.value - 11.0).abs() < 1e-6, "{}", last.value);
}

#[test]
fn a_short_form_target_is_judged_against_its_own_table_entry() {
    let s1 = Settings {
        target: 1,
        ..Settings::default()
    };
    let sink = run(31, s1, |k| {
        let mut b = block(k);
        b.short_term = -17.7;
        b
    });
    assert_eq!(sink.of(Kind::LoudnessAbove).len(), 1);
    let within = run(31, s1, |k| {
        let mut b = block(k);
        b.short_term = -21.0;
        b
    });
    assert!(within.problems.is_empty());
    /* An index past the table is the last target, not a panic. */
    let past = Settings {
        target: 999,
        ..Settings::default()
    };
    assert!(
        run(31, past, block).of(Kind::LoudnessBelow).len() == 1,
        "Deezer's -15 is far above -23"
    );
}

#[test]
fn phase_is_a_warning_below_minus_point_three_and_critical_below_minus_point_seven() {
    let corr = |c: f64| {
        move |k: u32| {
            let mut b = block(k);
            b.sum_lr = 4800.0 * 0.01 * c;
            b
        }
    };
    assert!(run(30, Settings::default(), corr(-0.2)).problems.is_empty());
    let warn = run(30, Settings::default(), corr(-0.5));
    let p = warn.of(Kind::Phase);
    assert_eq!(p[0].severity, Severity::Warning);
    assert!((p[0].value + 0.5).abs() < 1e-6);
    let crit = run(30, Settings::default(), corr(-0.9));
    assert_eq!(crit.of(Kind::Phase)[0].severity, Severity::Critical);
    assert!(
        run(9, Settings::default(), corr(-0.9)).problems.is_empty(),
        "nine blocks is not a second"
    );
}

#[test]
fn a_mono_sum_three_lu_down_for_three_seconds_is_a_problem() {
    let drop = |d: f64| {
        move |k: u32| {
            let mut b = block(k);
            b.mono_short_term = b.short_term - d;
            b
        }
    };
    assert!(run(40, Settings::default(), drop(2.9)).problems.is_empty());
    let sink = run(40, Settings::default(), drop(4.0));
    assert!((sink.of(Kind::MonoCompatibility)[0].value - 4.0).abs() < 1e-6);
    let sink = run(40, Settings::default(), |k| {
        let mut b = block(k);
        b.mono_short_term = f64::NEG_INFINITY;
        b
    });
    assert_eq!(
        sink.of(Kind::MonoCompatibility)[0].value,
        99.0,
        "a mono sum that cancels completely"
    );
}

#[test]
fn dc_is_judged_over_a_whole_second() {
    let offset = |dc: f64, blocks: u32| {
        move |k: u32| {
            let mut b = block(k);
            if k < blocks {
                b.sum_l = 4800.0 * dc;
            }
            b
        }
    };
    let sink = run(12, Settings::default(), offset(0.01, 12));
    let p = sink.of(Kind::DcOffset);
    assert_eq!(p.len(), 1);
    assert!((p[0].value + 40.0).abs() < 1e-3);
    assert_eq!(p[0].start_s, 0.0);
    assert!(run(12, Settings::default(), offset(0.0009, 12))
        .problems
        .is_empty());
    assert!(
        run(12, Settings::default(), offset(0.005, 1))
            .problems
            .is_empty(),
        "one block's worth over a second"
    );
}

#[test]
fn two_seconds_below_minus_seventy_is_silence() {
    let quiet = |peak: f32| {
        move |k: u32| {
            let mut b = block(k);
            b.sample_peak = peak;
            b
        }
    };
    assert!(
        run(30, Settings::default(), quiet(0.000_32))
            .problems
            .is_empty(),
        "-70 dBFS is not below it"
    );
    assert!(
        run(19, Settings::default(), quiet(0.0)).problems.is_empty(),
        "1.9 s"
    );
    let sink = run(20, Settings::default(), quiet(0.0));
    let p = sink.of(Kind::Silence);
    assert_eq!(p[0].severity, Severity::Info);
    assert_eq!(
        p[0].value, -200.0,
        "digital silence reads as the floor, not -inf"
    );
}

#[test]
fn a_hole_or_lost_frames_are_a_dropout_and_an_ending_is_not() {
    let gap = |frames: u32, dropped: u64| {
        move |k: u32| {
            let mut b = block(k);
            if k == 2 {
                b.zero_gap = frames;
                b.dropped = dropped;
            }
            b
        }
    };
    let sink = run(5, Settings::default(), gap(480, 0));
    let p = sink.of(Kind::Dropout);
    assert!((p[0].value - 10.0).abs() < 1e-3, "10 ms, {}", p[0].value);
    assert!(
        run(5, Settings::default(), gap(200, 0)).problems.is_empty(),
        "4.2 ms is under the minimum"
    );
    assert!(
        run(5, Settings::default(), gap(96_000, 0))
            .problems
            .is_empty(),
        "2 s of zeros is the music stopping"
    );
    let lost = run(5, Settings::default(), gap(0, 960));
    assert!(
        (lost.of(Kind::Dropout)[0].value - 20.0).abs() < 1e-3,
        "20 ms lost on the bus"
    );
    let both = run(5, Settings::default(), gap(480, 960));
    assert!((both.of(Kind::Dropout)[0].value - 20.0).abs() < 1e-3);
}

/* ----------------------------------------------------------- the spectrum */

/// Band levels as pink noise draws them on this axis: a level per FFT bin
/// that falls 3 dB an octave.
fn pink_levels(axis: &Axis, at_1k: f32) -> [f32; BANDS] {
    core::array::from_fn(|i| at_1k - 10.0 * (axis.centres[i] / 1000.0).log10())
}

#[test]
fn pink_noise_is_the_balance_the_low_end_is_judged_against() {
    let axis = axis();
    let pink = pink_levels(&axis, -50.0);
    let e = axis.low_end_excess(&pink).unwrap();
    assert!(e.abs() < 0.5, "pink reads {e} dB over pink");
    let mut heavy = pink;
    for (h, &c) in heavy.iter_mut().zip(&axis.centres) {
        if c < 120.0 {
            *h += 10.0;
        }
    }
    assert!((axis.low_end_excess(&heavy).unwrap() - 10.0).abs() < 0.5);
    assert!(axis.low_end_excess(&[f32::NEG_INFINITY; BANDS]).is_none());
}

#[test]
fn the_low_end_rule_needs_three_seconds_and_some_level() {
    let axis = axis();
    let mut heavy = pink_levels(&axis, -40.0);
    for (h, &c) in heavy.iter_mut().zip(&axis.centres) {
        if c < 120.0 {
            *h += 12.0;
        }
    }
    let make = move |k: u32| {
        let mut b = block(k);
        b.bands = heavy;
        b.bands_valid = true;
        b
    };
    let sink = run(30, Settings::default(), make);
    let p = sink.of(Kind::LowEndExcess);
    assert_eq!(p.len(), 1);
    assert_eq!(
        (p[0].freq_lo_hz, p[0].freq_hi_hz),
        (LOW_END_FLOOR_HZ, LOW_END_SPLIT_HZ)
    );
    assert!(run(29, Settings::default(), make).problems.is_empty());
    let quiet = run(30, Settings::default(), move |k| {
        let mut b = make(k);
        b.sum_ll = 0.0;
        b.sum_rr = 0.0;
        b.sum_lr = 0.0;
        b
    });
    assert!(quiet.problems.is_empty(), "too quiet to judge a balance");
}

#[test]
fn a_band_twelve_db_over_its_neighbours_for_two_seconds_is_a_resonance() {
    let axis = axis();
    let i = axis.band_of(3000.0);
    let mut levels = pink_levels(&axis, -40.0);
    levels[i] += 20.0;
    assert!((axis.prominence(&levels, i) - 20.0).abs() < 1.0);
    let make = move |k: u32| {
        let mut b = block(k);
        b.bands = levels;
        b.bands_valid = true;
        b
    };
    let sink = run(20, Settings::default(), make);
    let p = sink.of(Kind::Resonance);
    assert_eq!(p.len(), 1, "{:?}", sink.kinds());
    assert!(
        p[0].freq_lo_hz <= 3000.0 && p[0].freq_hi_hz >= 3000.0,
        "{:?}",
        p[0]
    );
    assert!(run(19, Settings::default(), make).problems.is_empty());

    let mut ten = pink_levels(&axis, -40.0);
    ten[i] += 10.0;
    let sink = run(30, Settings::default(), move |k| {
        let mut b = block(k);
        b.bands = ten;
        b.bands_valid = true;
        b
    });
    assert!(sink.problems.is_empty(), "10 dB is no resonance");
}

#[test]
fn prominence_over_silence_and_of_silence() {
    let axis = axis();
    let mut levels = [f32::NEG_INFINITY; BANDS];
    assert_eq!(axis.prominence(&levels, 100), f32::NEG_INFINITY);
    levels[100] = -30.0;
    assert_eq!(axis.prominence(&levels, 100), f32::INFINITY);
    assert_eq!(axis.prominence(&levels, 0), f32::NEG_INFINITY);
}

/* ----------------------------------------------------------------- masking */

fn masking_run(steps: u32, a: [f32; BANDS], b: [f32; BANDS]) -> Collect {
    let axis = axis();
    let mut m = Masking::default();
    let mut sink = Collect::default();
    for k in 0..steps {
        m.step(
            f64::from(k + 1) * 0.1,
            Some((&a, &b)),
            &axis,
            (3, 5),
            &mut sink,
        );
    }
    sink
}

/// -80 everywhere but `lo..hi` Hz, at `db`.
fn region(axis: &Axis, lo: f32, hi: f32, db: f32) -> [f32; BANDS] {
    core::array::from_fn(|i| {
        if (lo..hi).contains(&axis.centres[i]) {
            db
        } else {
            -80.0
        }
    })
}

#[test]
fn two_channels_level_in_the_same_half_octave_for_a_second_mask() {
    let axis = axis();
    let a = region(&axis, 800.0, 1250.0, -30.0);
    let b = region(&axis, 800.0, 1250.0, -34.0);
    let sink = masking_run(10, a, b);
    let p = sink.of(Kind::Masking);
    assert_eq!(p.len(), 1);
    assert_eq!((p[0].slot, p[0].other_slot), (3, 5));
    assert!(
        p[0].freq_lo_hz < 850.0 && p[0].freq_hi_hz > 1200.0,
        "{:?}",
        p[0]
    );
    assert!((p[0].value - 4.0).abs() < 1e-3, "4 dB apart");
    assert_eq!(p[0].start_s, 0.0);
    assert!(masking_run(9, a, b).problems.is_empty(), "0.9 s");
}

#[test]
fn separated_bands_far_apart_levels_quiet_or_narrow_overlaps_do_not_mask() {
    let axis = axis();
    let low = region(&axis, 200.0, 300.0, -30.0);
    let high = region(&axis, 3000.0, 4500.0, -30.0);
    assert!(masking_run(30, low, high).problems.is_empty(), "separated");
    let loud = region(&axis, 800.0, 1250.0, -20.0);
    let buried = region(&axis, 800.0, 1250.0, -30.0);
    assert!(
        masking_run(30, loud, buried).problems.is_empty(),
        "10 dB apart: one wins"
    );
    let faint = region(&axis, 800.0, 1250.0, -55.0);
    assert!(
        masking_run(30, faint, faint).problems.is_empty(),
        "both under -50 dB"
    );
    let narrow = region(&axis, 1000.0, 1060.0, -30.0);
    assert!(
        masking_run(30, narrow, narrow).problems.is_empty(),
        "under a third of an octave"
    );
}

#[test]
fn the_widest_of_two_masked_regions_is_reported() {
    let axis = axis();
    let mut a = region(&axis, 300.0, 400.0, -30.0);
    let wide = region(&axis, 2000.0, 4000.0, -30.0);
    for i in 0..BANDS {
        a[i] = a[i].max(wide[i]);
    }
    let p = masking_run(10, a, a).of(Kind::Masking);
    assert!(p[0].freq_lo_hz > 1900.0, "{:?}", p[0]);
}

#[test]
fn masking_closes_when_one_channel_goes_and_reset_forgets() {
    let axis = axis();
    let a = region(&axis, 800.0, 1250.0, -30.0);
    let mut m = Masking::new();
    let mut sink = Collect::default();
    for k in 0..40 {
        let both = (k < 15).then_some((&a, &a));
        m.step(f64::from(k + 1) * 0.1, both, &axis, (1, 2), &mut sink);
    }
    assert!(!sink.problems.last().unwrap().open);
    assert!(!m.is_open());

    for k in 0..12 {
        m.step(
            f64::from(k + 1) * 0.1,
            Some((&a, &a)),
            &axis,
            (1, 2),
            &mut sink,
        );
    }
    assert!(m.is_open());
    let before = sink.problems.len();
    m.reset();
    assert!(!m.is_open());
    m.close(1, 2, &mut sink);
    assert_eq!(sink.problems.len(), before);
}

#[test]
fn detectors_reset_and_close_all() {
    let mut d = Detectors::default();
    let mut sink = Collect::default();
    let axis = axis();
    let mut b = block(0);
    b.clip_run = 5;
    d.step(&b, &axis, &Settings::default(), 9, &mut sink);
    assert!(d.is_open(Kind::Clipping));
    d.close_all(9, &mut sink);
    assert!(!d.is_open(Kind::Clipping));
    assert!(!sink.problems.last().unwrap().open);
    d.step(&b, &axis, &Settings::default(), 9, &mut sink);
    d.reset();
    assert!(!d.is_open(Kind::Clipping));
}

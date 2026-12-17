// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * Every rule against a synthetic signal with a known answer, through the
 * whole analysis -- the meters, the analyzer's columns, the feature blocks --
 * and the negatives: clean, balanced material raises nothing.
 */

use super::*;
use crate::detect::{Masking, Settings};
use crate::signals::*;
use crate::{Kind, Severity};

fn defaults() -> Settings {
    Settings::default()
}

/// The integrated loudness of interleaved stereo, LUFS.
fn loudness(audio: &[f32]) -> f64 {
    let mut m = Meter::new(SR);
    let (l, r): (Vec<f32>, Vec<f32>) = audio
        .as_chunks::<2>()
        .0
        .iter()
        .map(|x| (x[0], x[1]))
        .unzip();
    m.process(&[&l, &r], |_| {});
    m.integrated()
}

/// `audio` scaled to `lufs` integrated.
fn at_loudness(audio: &[f32], lufs: f64) -> Vec<f32> {
    gain(audio, 10f64.powf((lufs - loudness(audio)) / 20.0))
}

/// Partly correlated stereo pink noise: what a balanced mix's bed is like.
fn balanced(seconds: f64, lufs: f64) -> Vec<f32> {
    let common = pink(1, 0.5, seconds);
    let side = pink(2, 0.5, seconds);
    let l = add(&common, &gain(&side, 0.3));
    let r = add(&common, &gain(&side, -0.3));
    at_loudness(&stereo(&l, &r), lufs)
}

#[test]
fn clean_balanced_material_raises_nothing() {
    let audio = balanced(10.5, -23.0);
    let (a, sink) = run(&audio, &defaults());
    assert!(sink.problems.is_empty(), "{:?}", sink.problems);
    let r = a.reading(1, &defaults());
    assert!((r.integrated + 23.0).abs() < 0.3, "{}", r.integrated);
    assert_eq!(r.target_verdict, 0);
    assert!(r.correlation > 0.7, "{}", r.correlation);
    /* The equal-power fold-down: -10 log10(1 + correlation) LU. */
    let expect = -10.0 * (1.0 + r.correlation).log10();
    assert!(
        (r.mono_drop_lu - expect).abs() < 0.3,
        "{} against {expect}",
        r.mono_drop_lu
    );
    assert!(r.range.is_finite());
    assert!(r.true_peak_max_db < -1.0);
    assert_eq!(r.sample_rate, 48_000);
}

#[test]
fn a_sine_at_half_a_db_over_full_scale_between_samples_is_a_true_peak_over() {
    /* A quarter of the rate at 45 degrees: every sample is at 0.707 of the
     * peak, which lies between them. */
    let amp = 10f64.powf(0.5 / 20.0);
    let x = sine(SR / 4.0, amp, 2.0, std::f64::consts::FRAC_PI_4);
    assert!(
        x.iter().all(|s| s.abs() < 0.76),
        "no sample comes near full scale"
    );
    let (_, sink) = run(&dual(&x), &defaults());
    let p = sink.of(Kind::TruePeakOver);
    assert!(!p.is_empty(), "{:?}", sink.kinds());
    let worst = p.last().unwrap();
    assert!((worst.value - 0.5).abs() < 0.3, "{}", worst.value);
    assert_eq!(worst.severity, Severity::Critical);
    assert!(sink.of(Kind::Clipping).is_empty(), "no sample is clipped");
}

#[test]
fn a_hard_clipped_sine_is_clipping() {
    let x: Vec<f32> = sine(1000.0, 2.0, 1.0, 0.0)
        .into_iter()
        .map(|s| s.clamp(-1.0, 1.0))
        .collect();
    let (_, sink) = run(&dual(&x), &defaults());
    let p = sink.of(Kind::Clipping);
    assert!(!p.is_empty());
    assert_eq!(p[0].severity, Severity::Critical);
    assert!(p[0].value >= 3.0);
    assert!(p[0].start_s < 0.15, "{}", p[0].start_s);
}

#[test]
fn pink_noise_at_minus_fourteen_is_above_an_r128_target() {
    let audio = balanced(10.5, -14.0);
    let (a, sink) = run(&audio, &defaults());
    let p = sink.of(Kind::LoudnessAbove);
    assert!(!p.is_empty(), "{:?}", sink.kinds());
    let first = p[0];
    assert!(
        (first.value - 9.0).abs() < 1.0,
        "9 LU over, {}",
        first.value
    );
    /* Short-term fills at 3 s and must stay out for 3 more. */
    assert!(first.end_s > 5.5 && first.end_s < 6.5, "{}", first.end_s);
    assert!(sink.of(Kind::LoudnessBelow).is_empty());
    assert_eq!(a.reading(1, &defaults()).target_verdict, 1);
    /* Against Spotify's -14 it is right. */
    let spotify = Settings {
        target: 11,
        ..defaults()
    };
    let (_, sink) = run(&audio[..48_000 * 7 * 2], &spotify);
    assert!(
        sink.of(Kind::LoudnessAbove).is_empty(),
        "{:?}",
        sink.of(Kind::LoudnessAbove)
    );
    /* And 16 dB down, at -30, it is below R128's. */
    let (a, sink) = run(&gain(&audio, 10f64.powf(-16.0 / 20.0)), &defaults());
    assert!(!sink.of(Kind::LoudnessBelow).is_empty());
    assert_eq!(a.reading(1, &defaults()).target_verdict, -1);
}

/// Two analyses fed in lockstep, a masking step after each 100 ms.
fn pair(a_audio: &[f32], b_audio: &[f32]) -> Vec<crate::Problem> {
    let s = defaults();
    let mut a = Analysis::new(1, SR);
    let mut b = Analysis::new(2, SR);
    let (mut sa, mut sb, mut sm) = (Collect::default(), Collect::default(), Collect::default());
    let mut m = Masking::new();
    let step = (SR / 10.0) as usize * 2;
    let mut t = 0.0;
    for (x, y) in a_audio.chunks(step).zip(b_audio.chunks(step)) {
        a.process(x, t, &s, &mut sa);
        b.process(y, t, &s, &mut sb);
        t += 0.1;
        let levels = match (a.last_block(), b.last_block()) {
            (Some(p), Some(q)) if p.bands_valid && q.bands_valid => Some((&p.bands, &q.bands)),
            _ => None,
        };
        m.step(t, levels, a.axis(), (1, 2), &mut sm);
    }
    sm.problems
}

#[test]
fn two_channels_in_the_same_band_around_1k_mask_and_separated_ones_do_not() {
    let x = band(3, 750.0, 1300.0, 0.03, 3.0);
    let y = band(4, 750.0, 1300.0, 0.025, 3.0);
    let p = pair(&dual(&x), &dual(&y));
    assert!(!p.is_empty(), "no masking found");
    assert_eq!(p[0].kind, Kind::Masking);
    assert_eq!((p[0].slot, p[0].other_slot), (1, 2));
    assert!(
        p[0].freq_lo_hz < 1000.0 && p[0].freq_hi_hz > 1000.0,
        "{:?}",
        p[0]
    );

    let low = band(5, 200.0, 300.0, 0.03, 3.0);
    let high = band(6, 3000.0, 4500.0, 0.03, 3.0);
    assert!(pair(&dual(&low), &dual(&high)).is_empty());
}

#[test]
fn a_heavy_50_hz_is_low_end_excess_and_pink_noise_is_not() {
    let bed = pink(7, 0.1, 5.0);
    let heavy = add(&bed, &sine(50.0, 0.5, 5.0, 0.0));
    let (_, sink) = run(&dual(&heavy), &defaults());
    let p = sink.of(Kind::LowEndExcess);
    assert!(!p.is_empty(), "{:?}", sink.kinds());
    assert!(p[0].value > 6.0);
    let (_, sink) = run(&dual(&bed), &defaults());
    assert!(
        sink.of(Kind::LowEndExcess).is_empty(),
        "{:?}",
        sink.of(Kind::LowEndExcess)
    );
}

#[test]
fn a_narrow_peak_at_3k_over_noise_is_a_resonance() {
    let noise = white(8, 0.05, 4.0);
    let x = add(&noise, &sine(3000.0, 0.05, 4.0, 0.0));
    let (_, sink) = run(&dual(&x), &defaults());
    let p = sink.of(Kind::Resonance);
    assert!(!p.is_empty(), "{:?}", sink.kinds());
    assert!(
        p[0].freq_lo_hz <= 3000.0 && p[0].freq_hi_hz >= 3000.0,
        "{:?}",
        p[0]
    );
    let (_, sink) = run(&dual(&noise), &defaults());
    assert!(sink.of(Kind::Resonance).is_empty());
}

#[test]
fn left_against_minus_right_is_critical_phase_and_decorrelated_noise_is_not() {
    let x = pink(9, 0.3, 2.0);
    let neg = gain(&x, -1.0);
    let (a, sink) = run(&stereo(&x, &neg), &defaults());
    let p = sink.of(Kind::Phase);
    assert!(!p.is_empty());
    assert_eq!(p.last().unwrap().severity, Severity::Critical);
    assert!((a.reading(1, &defaults()).correlation + 1.0).abs() < 1e-6);

    /* Decorrelated pink noise: its correlation over a second wanders (a
     * second of pink is mostly its lowest octaves, few independent samples),
     * and never stays below -0.3 for a second. */
    let (y, z) = (pink(10, 0.3, 5.0), pink(13, 0.3, 5.0));
    let (_, sink) = run(&stereo(&y, &z), &defaults());
    assert!(
        sink.of(Kind::Phase).is_empty(),
        "{:?}",
        sink.of(Kind::Phase)
    );
    /* White noise, decorrelated, reads near zero. */
    let (a, sink) = run(
        &stereo(&white(14, 0.3, 2.0), &white(15, 0.3, 2.0)),
        &defaults(),
    );
    assert!(sink.of(Kind::Phase).is_empty());
    let c = a.reading(1, &defaults()).correlation;
    assert!(c.abs() < 0.05, "{c}");
}

#[test]
fn opposite_channels_fold_to_nothing_in_mono() {
    let x = pink(11, 0.3, 7.0);
    let (a, sink) = run(&stereo(&x, &gain(&x, -1.0)), &defaults());
    assert!(!sink.of(Kind::MonoCompatibility).is_empty());
    assert!(a.reading(1, &defaults()).mono_drop_lu > 20.0);
    /* Identical channels gain 3 LU in the equal-power fold-down. */
    let (a, _) = run(&dual(&x), &defaults());
    assert!((a.reading(1, &defaults()).mono_drop_lu + 3.0).abs() < 0.1);
}

#[test]
fn an_offset_of_one_percent_is_dc() {
    let x: Vec<f32> = pink(12, 0.2, 2.0).into_iter().map(|s| s + 0.01).collect();
    let (a, sink) = run(&dual(&x), &defaults());
    let p = sink.of(Kind::DcOffset);
    assert!(!p.is_empty());
    assert!((p[0].value + 40.0).abs() < 1.5, "{}", p[0].value);
    assert!((a.reading(1, &defaults()).dc_db[0] + 40.0).abs() < 1.5);
}

#[test]
fn silence_on_a_live_bus_is_silence() {
    let (a, sink) = run(&vec![0.0; (SR * 3.0) as usize * 2], &defaults());
    assert_eq!(sink.kinds(), vec![Kind::Silence]);
    let r = a.reading(1, &defaults());
    assert_eq!(r.momentary, f64::NEG_INFINITY);
    assert_eq!(r.correlation, 0.0);
    assert_eq!(r.target_verdict, 2);
}

#[test]
fn ten_milliseconds_of_zeros_in_a_tone_is_a_dropout() {
    let mut x = sine(1000.0, 0.5, 2.5, 0.0);
    let at = 48_000 + 17;
    x[at..at + 480].fill(0.0);
    let (_, sink) = run(&dual(&x), &defaults());
    let p = sink.of(Kind::Dropout);
    assert_eq!(p.len(), 2, "open and close: {:?}", sink.problems);
    assert!((p[0].value - 10.0).abs() < 0.1, "{}", p[0].value);
    assert!((p[0].start_s - 1.0).abs() < 0.11, "{}", p[0].start_s);
}

#[test]
fn frames_the_bus_dropped_are_a_dropout() {
    let x = sine(1000.0, 0.5, 1.0, 0.0);
    let mut a = Analysis::new(1, SR);
    let mut sink = Collect::default();
    let t = feed(&mut a, &dual(&x), 0.0, &defaults(), &mut sink);
    a.add_dropped(4800);
    feed(&mut a, &dual(&x), t, &defaults(), &mut sink);
    let p = sink.of(Kind::Dropout);
    assert!(!p.is_empty());
    assert!((p[0].value - 100.0).abs() < 1e-3);
}

#[test]
fn columns_and_history_come_at_their_rates() {
    let (_, sink) = run(&balanced(2.0, -20.0), &defaults());
    assert_eq!(sink.history.len(), 20, "ten points a second");
    for (k, h) in sink.history.iter().enumerate() {
        assert!((h.t - (k as f64 + 1.0) * 0.1).abs() < 1e-9, "{}", h.t);
    }
    /* ~47 a second, after the 171 ms window fills. */
    assert!((80..=95).contains(&sink.columns), "{}", sink.columns);
    assert!(sink.history.last().unwrap().momentary > -25.0);
}

#[test]
fn a_new_rate_and_a_reset_start_the_measurement_over() {
    let audio = balanced(2.0, -20.0);
    let mut a = Analysis::new(4, SR);
    let mut sink = Collect::default();
    feed(&mut a, &audio, 0.0, &defaults(), &mut sink);
    assert!(a.last_block().is_some());
    assert!(a.reading(4, &defaults()).momentary.is_finite());
    a.reset();
    assert!(a.last_block().is_none());
    assert_eq!(a.reading(4, &defaults()).momentary, f64::NEG_INFINITY);
    a.set_rate(SR);
    assert_eq!(a.rate(), SR, "the same rate is no change");
    a.set_rate(44_100.0);
    assert_eq!(a.rate(), 44_100.0);
    assert_eq!(a.reading(4, &defaults()).sample_rate, 44_100);
    assert_eq!(a.slot(), 4);
    let before = sink.history.len();
    a.process(&audio[..44_100 * 2], 10.0, &defaults(), &mut sink);
    assert_eq!(
        sink.history.len() - before,
        10,
        "100 ms blocks at the new rate"
    );
    assert!(!a.detectors().is_open(Kind::Clipping));
}

#[test]
fn samples_that_are_not_numbers_are_silence() {
    let mut x = sine(1000.0, 0.5, 1.0, 0.0);
    x[100] = f32::NAN;
    x[200] = f32::INFINITY;
    let (a, sink) = run(&dual(&x), &defaults());
    assert!(sink.of(Kind::Clipping).is_empty());
    assert!(a.reading(1, &defaults()).true_peak_max_db < 0.0);
}

#[test]
fn close_all_closes_what_is_open() {
    let x: Vec<f32> = sine(1000.0, 2.0, 0.3, 0.0)
        .into_iter()
        .map(|s| s.clamp(-1.0, 1.0))
        .collect();
    let (mut a, mut sink) = run(&dual(&x), &defaults());
    assert!(sink.problems.last().unwrap().open);
    a.close_all(&mut sink);
    assert!(!sink.problems.last().unwrap().open);
    assert_eq!(a.slot(), 1);
}

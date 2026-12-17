// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The EBU's conformance cases (Tech 3341 for loudness and true peak, Tech 3342
for loudness range), synthesised rather than read from the EBU's WAV files:
each test signal is defined by the EBU in words -- a sine of so many Hz at so
many dBFS for so many seconds -- and is generated here from that definition.
The cases that need the EBU's recorded programmes (authentic material) are
left to the full tier, which has the files.

The expected values and tolerances are the EBU's.
*/

use ni_loudness::Meter;
use std::f64::consts::PI;

const RATE: f64 = 48000.0;

/// A stereo programme made of segments, each (seconds, dBFS, Hz), the same
/// in both channels.
fn programme(segments: &[(f64, f64, f64)], rate: f64) -> Vec<f32> {
    let mut out = Vec::new();
    for &(seconds, dbfs, freq) in segments {
        let a = 10f64.powf(dbfs / 20.0);
        let n = (seconds * rate).round() as usize;
        for i in 0..n {
            let v = if dbfs.is_finite() {
                a * (2.0 * PI * freq * i as f64 / rate).sin()
            } else {
                0.0
            };
            out.push(v as f32);
        }
    }
    out
}

fn measure(channels: &[&[f32]], rate: f64, weights: Option<&[f64]>) -> Meter {
    let mut m = Meter::new(rate);
    if let Some(w) = weights {
        m.set_weights(w);
    }
    let n = channels[0].len();
    let mut i = 0;
    while i < n {
        let e = (i + 1024).min(n);
        let block: Vec<&[f32]> = channels.iter().map(|c| &c[i..e]).collect();
        m.process(&block, |_| {});
        i = e;
    }
    m
}

fn stereo(segments: &[(f64, f64, f64)]) -> Meter {
    let s = programme(segments, RATE);
    measure(&[&s, &s], RATE, None)
}

fn near(what: &str, got: f64, want: f64, tol: f64) {
    assert!(
        (got - want).abs() <= tol,
        "{what}: {got:.3}, want {want} ±{tol}"
    );
}

/* ------------------------------------------------------- Tech 3341 */

#[test]
fn t3341_case_1_sine_at_minus_23() {
    let m = stereo(&[(20.0, -23.0, 1000.0)]);
    near("M", m.momentary(), -23.0, 0.1);
    near("S", m.short_term(), -23.0, 0.1);
    near("I", m.integrated(), -23.0, 0.1);
}

#[test]
fn t3341_case_2_sine_at_minus_33() {
    let m = stereo(&[(20.0, -33.0, 1000.0)]);
    near("M", m.momentary(), -33.0, 0.1);
    near("S", m.short_term(), -33.0, 0.1);
    near("I", m.integrated(), -33.0, 0.1);
}

#[test]
fn t3341_case_3_relative_gate() {
    let m = stereo(&[
        (10.0, -36.0, 1000.0),
        (60.0, -23.0, 1000.0),
        (10.0, -36.0, 1000.0),
    ]);
    near("I", m.integrated(), -23.0, 0.1);
}

#[test]
fn t3341_case_4_both_gates() {
    let m = stereo(&[
        (10.0, -72.0, 1000.0),
        (10.0, -36.0, 1000.0),
        (60.0, -23.0, 1000.0),
        (10.0, -36.0, 1000.0),
        (10.0, -72.0, 1000.0),
    ]);
    near("I", m.integrated(), -23.0, 0.1);
}

#[test]
fn t3341_case_5_energy_mean() {
    let m = stereo(&[
        (20.0, -26.0, 1000.0),
        (20.1, -20.0, 1000.0),
        (20.0, -26.0, 1000.0),
    ]);
    near("I", m.integrated(), -23.0, 0.1);
}

/// Five channels, the surrounds weighted 1.41: L, R at -28 dBFS, C at -24,
/// Ls, Rs at -30 sum to -23 LUFS.
#[test]
fn t3341_case_6_five_channels() {
    let front = programme(&[(20.0, -28.0, 1000.0)], RATE);
    let centre = programme(&[(20.0, -24.0, 1000.0)], RATE);
    let surround = programme(&[(20.0, -30.0, 1000.0)], RATE);
    let m = measure(
        &[&front, &front, &centre, &surround, &surround],
        RATE,
        Some(&[1.0, 1.0, 1.0, 1.41, 1.41]),
    );
    near("I", m.integrated(), -23.0, 0.1);
}

/// Momentary over a 400 ms window: a tone burst of exactly that length reads
/// its level once it fills the window.
#[test]
fn t3341_momentary_is_400ms() {
    let s = programme(
        &[
            (1.0, f64::NEG_INFINITY, 0.0),
            (0.4, -23.0, 1000.0),
            (1.0, f64::NEG_INFINITY, 0.0),
        ],
        RATE,
    );
    let mut m = Meter::new(RATE);
    let mut peak = f64::NEG_INFINITY;
    let mut i = 0;
    while i < s.len() {
        let e = (i + 480).min(s.len());
        m.process(&[&s[i..e], &s[i..e]], |t| peak = peak.max(t.momentary));
        i = e;
    }
    near("max M", peak, -23.0, 0.1);
    near("max M (engine)", m.momentary_max(), -23.0, 0.1);
}

/// Short-term over 3 s: a 3 s burst reads its level, and no more.
#[test]
fn t3341_short_term_is_3s() {
    let m = stereo(&[
        (1.0, f64::NEG_INFINITY, 0.0),
        (3.0, -23.0, 1000.0),
        (2.0, f64::NEG_INFINITY, 0.0),
    ]);
    near("max S", m.short_term_max(), -23.0, 0.1);
}

/// Tech 3341 case 9: (1.34 s at -20, 1.66 s at -30) five times: every 3 s
/// window holds the same energy, so S is -23.0 throughout after 3 s.
#[test]
fn t3341_case_9_short_term_constant() {
    let mut segs = Vec::new();
    for _ in 0..5 {
        segs.push((1.34, -20.0, 1000.0));
        segs.push((1.66, -30.0, 1000.0));
    }
    let s = programme(&segs, RATE);
    let mut m = Meter::new(RATE);
    let mut worst = 0.0f64;
    let mut i = 0;
    while i < s.len() {
        let e = (i + 480).min(s.len());
        m.process(&[&s[i..e], &s[i..e]], |t| {
            if t.time > 3.05 {
                worst = worst.max((t.short_term + 23.0).abs());
            }
        });
        i = e;
    }
    assert!(worst <= 0.1, "S strayed {worst} LU from -23");
}

/// Tech 3341 case 12: (0.18 s at -20, 0.22 s at -30) 25 times: every 400 ms
/// window holds the same energy, so M is -23.0 throughout after 1 s.
#[test]
fn t3341_case_12_momentary_constant() {
    let mut segs = Vec::new();
    for _ in 0..25 {
        segs.push((0.18, -20.0, 1000.0));
        segs.push((0.22, -30.0, 1000.0));
    }
    let s = programme(&segs, RATE);
    let mut m = Meter::new(RATE);
    let mut worst = 0.0f64;
    let mut i = 0;
    while i < s.len() {
        let e = (i + 480).min(s.len());
        m.process(&[&s[i..e], &s[i..e]], |t| {
            if t.time > 1.05 {
                worst = worst.max((t.momentary + 23.0).abs());
            }
        });
        i = e;
    }
    assert!(worst <= 0.1, "M strayed {worst} LU from -23");
}

/// Tech 3341 cases 10 and 13 (file-based): a 3 s / 400 ms burst after i * 150
/// ms / i * 20 ms of silence reads Max S / Max M of -23.0 whatever its offset
/// against the 100 ms sub-block grid.
#[test]
fn t3341_cases_10_and_13_burst_offsets() {
    for i in 0..20 {
        let silence = f64::NEG_INFINITY;
        let m = stereo(&[
            (i as f64 * 0.15, silence, 0.0),
            (3.0, -23.0, 1000.0),
            (1.0, silence, 0.0),
        ]);
        near(
            &format!("case 10, i = {i}: Max S"),
            m.short_term_max(),
            -23.0,
            0.1,
        );
        let m = stereo(&[
            (i as f64 * 0.02, silence, 0.0),
            (0.4, -23.0, 1000.0),
            (1.0, silence, 0.0),
        ]);
        near(
            &format!("case 13, i = {i}: Max M"),
            m.momentary_max(),
            -23.0,
            0.1,
        );
    }
}

/// Integrated loudness at every common rate: the K-weighting is designed for
/// each, so a 1 kHz tone reads the same everywhere.
#[test]
fn t3341_rates() {
    for rate in [44100.0, 48000.0, 88200.0, 96000.0, 192000.0] {
        let s = programme(&[(5.0, -23.0, 1000.0)], rate);
        let m = measure(&[&s, &s], rate, None);
        near(&format!("I at {rate}"), m.integrated(), -23.0, 0.1);
    }
}

/* ------------------------------------------------------ true peak */

/// A raised-cosine fade of `seconds` at both ends: the EBU's true-peak
/// signals fade in and out over 10 ms, because a tone that starts with a jump
/// is not band-limited at its start and genuinely overshoots between samples
/// there (`abrupt_onsets_overshoot`).
fn faded(mut s: Vec<f32>, rate: f64, seconds: f64) -> Vec<f32> {
    let n = (rate * seconds) as usize;
    let len = s.len();
    for i in 0..n.min(len / 2) {
        let g = (0.5 - 0.5 * (PI * i as f64 / n as f64).cos()) as f32;
        s[i] *= g;
        s[len - 1 - i] *= g;
    }
    s
}

fn tone(rate: f64, freq: f64, amplitude: f64, phase: f64, seconds: f64) -> Vec<f32> {
    (0..(rate * seconds) as usize)
        .map(|i| (amplitude * (2.0 * PI * freq * i as f64 / rate + phase).sin()) as f32)
        .collect()
}

fn tone_peak(rate: f64, freq: f64, dbfs: f64, phase: f64) -> f64 {
    let a = 10f64.powf(dbfs / 20.0);
    let s = faded(tone(rate, freq, a, phase, 2.0), rate, 0.01);
    let m = measure(&[&s, &s], rate, None);
    m.true_peak_max()
}

/// Tech 3341's true-peak cases are sines whose crests fall between samples:
/// fs/4 with a 45 degree offset reads 3 dB above its samples.
#[test]
fn t3341_true_peak_between_samples() {
    near(
        "fs/4 at 45°",
        tone_peak(48000.0, 12000.0, -6.0, PI / 4.0),
        -6.0,
        0.2,
    );
    near(
        "fs/4 at 45° (44.1k)",
        tone_peak(44100.0, 11025.0, -6.0, PI / 4.0),
        -6.0,
        0.2,
    );
    for freq in [1000.0, 5000.0, 10000.0, 15000.0, 19000.0] {
        near(
            &format!("{freq} Hz"),
            tone_peak(48000.0, freq, 0.0, 0.3),
            0.0,
            0.2,
        );
    }
}

/// Tech 3341 cases 15 to 19: tones at fs/4, fs/6 and fs/8 whose crests fall
/// between the samples, with 10 ms fades. Expected -6.0 (+3.0 for case 19)
/// +0.2/-0.4 dBTP.
#[test]
fn t3341_cases_15_to_19() {
    let cases: [(f64, f64, f64, f64); 5] = [
        (4.0, 0.5, 0.0, -6.02),
        (4.0, 0.5, 45.0, -6.02),
        (6.0, 0.5, 60.0, -6.02),
        (8.0, 0.5, 67.5, -6.02),
        (4.0, 1.41, 45.0, 2.99),
    ];
    for (i, &(div, amp, deg, want)) in cases.iter().enumerate() {
        let s = faded(
            tone(RATE, RATE / div, amp, deg.to_radians(), 1.0),
            RATE,
            0.01,
        );
        let m = measure(&[&s, &s], RATE, None);
        let got = m.true_peak_max();
        assert!(
            got <= want + 0.2 && got >= want - 0.4,
            "case {}: {got:.3} dBTP, want {want}",
            15 + i
        );
    }
}

/// Tech 3341 cases 20 to 23: fs/6 at 0.5 with one period of fs/4 at 1.0,
/// synthesised at 4 fs, band-limited and decimated at each of the four
/// offsets: the peak is 0 dBTP whichever samples survive.
#[test]
fn t3341_cases_20_to_23() {
    let hi = RATE * 4.0;
    let len = (hi * 1.0) as usize;
    let burst_at = len / 2;
    let burst = (hi / (RATE / 4.0)) as usize; /* one period of fs/4 at 4 fs */
    let mut x: Vec<f64> = (0..len)
        .map(|i| 0.5 * (2.0 * PI * (RATE / 6.0) * i as f64 / hi).sin())
        .collect();
    for (k, v) in x[burst_at..burst_at + burst].iter_mut().enumerate() {
        *v = (2.0 * PI * k as f64 / burst as f64).sin();
    }
    /* Band-limit to the target rate's Nyquist: a long windowed sinc at fs/2. */
    let half = 512usize;
    let h: Vec<f64> = (0..=2 * half)
        .map(|n| {
            let t = (n as f64 - half as f64) / 4.0;
            let sinc = if t == 0.0 {
                1.0
            } else {
                (PI * t).sin() / (PI * t)
            };
            let w = 0.5 - 0.5 * (2.0 * PI * n as f64 / (2 * half) as f64).cos();
            sinc * w / 4.0
        })
        .collect();
    for offset in 0..4 {
        let mut y = Vec::new();
        let mut i = half + offset;
        while i + half < len {
            let mut acc = 0.0;
            for (k, hk) in h.iter().enumerate() {
                acc += hk * x[i + half - k];
            }
            y.push(acc as f32);
            i += 4;
        }
        let y = faded(y, RATE, 0.01);
        let m = measure(&[&y, &y], RATE, None);
        let got = m.true_peak_max();
        assert!(
            (-0.4..=0.2).contains(&got),
            "case {}: {got:.3} dBTP",
            20 + offset
        );
    }
}

/// Why the fades: a full-scale tone switched on at a zero crossing with full
/// slope is a step in its derivative, and its band-limited reconstruction
/// rings above full scale at the switch. Measured, not a meter error.
#[test]
fn abrupt_onsets_overshoot() {
    let s = tone(RATE, 15000.0, 1.0, 0.0, 0.5);
    let m = measure(&[&s, &s], RATE, None);
    assert!(m.true_peak_max() > 0.1, "{}", m.true_peak_max());
}

#[test]
fn sample_peak_reads_the_samples() {
    let s = programme(&[(1.0, -6.0, 12000.0)], RATE);
    /* A sine at fs/4 from phase 0 hits its crest on the samples. */
    let m = measure(&[&s, &s], RATE, None);
    near("SP", m.sample_peak_max(), -6.0, 0.01);
}

/* ------------------------------------------------------- Tech 3342 */

#[test]
fn t3342_case_1() {
    let m = stereo(&[(20.0, -20.0, 1000.0), (20.0, -30.0, 1000.0)]);
    near("LRA", m.range().unwrap().0, 10.0, 1.0);
}

#[test]
fn t3342_case_2() {
    let m = stereo(&[(20.0, -20.0, 1000.0), (20.0, -15.0, 1000.0)]);
    near("LRA", m.range().unwrap().0, 5.0, 1.0);
}

#[test]
fn t3342_case_3() {
    let m = stereo(&[(20.0, -40.0, 1000.0), (20.0, -20.0, 1000.0)]);
    near("LRA", m.range().unwrap().0, 20.0, 1.0);
}

#[test]
fn t3342_case_4() {
    let m = stereo(&[
        (20.0, -50.0, 1000.0),
        (20.0, -35.0, 1000.0),
        (20.0, -20.0, 1000.0),
        (20.0, -35.0, 1000.0),
        (20.0, -50.0, 1000.0),
    ]);
    near("LRA", m.range().unwrap().0, 15.0, 1.0);
}

/* ------------------------------------------------------- ratios */

#[test]
fn plr_and_psr_of_a_sine() {
    /* A sine's crest is 3.01 dB above its RMS; stereo adds 3.01 to the
     * loudness, so a stereo sine's PLR is the crest factor over the
     * channel-sum: 0 dB of peak against... computed, not assumed. */
    let m = stereo(&[(10.0, -10.0, 1000.0)]);
    let tp = m.true_peak_max();
    near("TP", tp, -10.0, 0.05);
    near("PLR", m.plr(), tp - m.integrated(), 1e-9);
    near("PSR", m.psr(), tp - m.short_term(), 0.05);
}

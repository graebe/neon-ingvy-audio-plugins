// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
Every number and figure in papers/loudness-measurement, computed from the
engine. Prints sections of CSV to stdout:

    ## name
    col,col,...
    v,v,...

papers/loudness-measurement/figures/plot.py turns them into the SVG figures
and figures/results.md:

    . scripts/rust-env.sh
    cargo run -p ni-loudness --release --example paper_figures \
        > papers/loudness-measurement/figures/data.csv
    python3 papers/loudness-measurement/figures/plot.py

std and ni-loudness only. Where a figure needs something the engine does not
expose (the true-peak interpolator's individual points, a 32-bit filter, the
literal gating algorithm), the example builds a replica and, where the engine
does the same thing, checks the replica against it sample for sample.
*/

use ni_loudness::histogram::{energy, lufs, Histogram};
use ni_loudness::kweight::{Biquad, KState, KWeighting, HIGHPASS_F0, HIGHPASS_Q};
use ni_loudness::meter::Tick;
use ni_loudness::truepeak::{Interpolator, PeakState, BETA, TAPS};
use ni_loudness::{Meter, TARGETS};
use std::f64::consts::PI;
use std::time::Instant;

fn section(name: &str, header: &str) {
    println!("## {name}");
    println!("{header}");
}

fn db(x: f64) -> f64 {
    20.0 * x.log10()
}

/* ------------------------------------------------------------ signals */

/// A stereo programme of (seconds, dBFS, Hz) segments, as tests/ebu.rs makes it.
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

fn run(
    channels: &[&[f32]],
    rate: f64,
    weights: Option<&[f64]>,
    block: usize,
) -> (Meter, Vec<Tick>) {
    let mut m = Meter::new(rate);
    if let Some(w) = weights {
        m.set_weights(w);
    }
    let mut ticks = Vec::new();
    let n = channels[0].len();
    let mut i = 0;
    while i < n {
        let e = (i + block).min(n);
        let b: Vec<&[f32]> = channels.iter().map(|c| &c[i..e]).collect();
        m.process(&b, |t| ticks.push(*t));
        i = e;
    }
    (m, ticks)
}

fn stereo(segments: &[(f64, f64, f64)], rate: f64) -> (Meter, Vec<Tick>) {
    let s = programme(segments, rate);
    run(&[&s, &s], rate, None, 1024)
}

fn tone(rate: f64, freq: f64, amp: f64, phase: f64, seconds: f64) -> Vec<f32> {
    (0..(rate * seconds) as usize)
        .map(|i| (amp * (2.0 * PI * freq * i as f64 / rate + phase).sin()) as f32)
        .collect()
}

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

/* -------------------------------------------------------- K-weighting */

fn kweighting() {
    let k48 = KWeighting::new(48000.0);
    let k44 = KWeighting::new(44100.0);
    let reused = k48; /* the 48 kHz coefficients, run at 44.1 kHz */

    section("kw_coefficients", "rate,stage,b0,b1,b2,a1,a2,pole_radius");
    for rate in [44100.0, 48000.0, 96000.0, 192000.0] {
        let k = KWeighting::new(rate);
        for (name, q) in [("shelf", k.shelf), ("highpass", k.highpass)] {
            println!(
                "{rate},{name},{:.14},{:.14},{:.14},{:.14},{:.14},{:.8}",
                q.b[0],
                q.b[1],
                q.b[2],
                q.a[0],
                q.a[1],
                q.a[1].sqrt()
            );
        }
    }

    /* The Recommendation's Table 1 and 2. */
    let table = [
        1.535_124_859_586_97,
        -2.691_696_189_406_38,
        1.198_392_810_852_85,
        -1.690_659_293_182_41,
        0.732_480_774_215_85,
        -1.990_047_454_833_98,
        0.990_072_250_366_21,
    ];
    let ours = [
        k48.shelf.b[0],
        k48.shelf.b[1],
        k48.shelf.b[2],
        k48.shelf.a[0],
        k48.shelf.a[1],
        k48.highpass.a[0],
        k48.highpass.a[1],
    ];
    let worst = table
        .iter()
        .zip(&ours)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max);
    section("kw_table_match", "max_abs_coefficient_difference");
    println!("{worst:.3e}");

    section("kw_response", "freq,shelf48,hp48,total48,designed44,reused44,err_designed44,err_reused44,designed96,err_designed96,reused96");
    let k96 = KWeighting::new(96000.0);
    let n = 400;
    for i in 0..=n {
        let f = 10.0 * (2150.0f64).powf(i as f64 / n as f64); /* 10 Hz .. 21.5 kHz */
        let s = db(k48.shelf.magnitude(f, 48000.0));
        let h = db(k48.highpass.magnitude(f, 48000.0));
        let t = k48.gain_db(f, 48000.0);
        let d44 = k44.gain_db(f, 44100.0);
        let r44 = reused.gain_db(f, 44100.0);
        let d96 = k96.gain_db(f, 96000.0);
        let r96 = reused.gain_db(f, 96000.0);
        println!(
            "{f:.3},{s:.5},{h:.5},{t:.5},{d44:.5},{r44:.5},{:.5},{:.5},{d96:.5},{:.5},{r96:.5}",
            d44 - t,
            r44 - t,
            d96 - t
        );
    }

    /* The high pass's numerator is 1, -2, 1 at every rate, so its pass-band
     * gain is the bilinear a0 = 1 + k/Q + k^2, which depends on the rate.
     * Against 48 kHz: the cascade at 997 Hz, the high pass alone, and what
     * scaling the numerator by a0(48k)/a0(rate) would leave. */
    section("kw_rate_gain", "rate,cascade_997_vs_48k_dB,highpass_997_vs_48k_dB,a0_ratio_dB,cascade_997_vs_48k_if_scaled_dB");
    let a0 = |rate: f64| {
        let k = (PI * HIGHPASS_F0 / rate).tan();
        1.0 + k / HIGHPASS_Q + k * k
    };
    for rate in [
        44100.0, 48000.0, 88200.0, 96000.0, 176400.0, 192000.0, 384000.0,
    ] {
        let k = KWeighting::new(rate);
        let c = k.gain_db(997.0, rate) - k48.gain_db(997.0, 48000.0);
        let h = db(k.highpass.magnitude(997.0, rate)) - db(k48.highpass.magnitude(997.0, 48000.0));
        let r = db(a0(48000.0) / a0(rate));
        println!("{rate},{c:.5},{h:.5},{r:.5},{:.5}", c + r);
    }

    /* What the -0.691 takes back. */
    section(
        "kw_calibration",
        "freq,gain48_db,gain44_designed_db,gain44_reused_db",
    );
    for f in [997.0, 1000.0] {
        println!(
            "{f},{:.5},{:.5},{:.5}",
            k48.gain_db(f, 48000.0),
            k44.gain_db(f, 44100.0),
            reused.gain_db(f, 44100.0)
        );
    }

    /* The loudness error of re-using the 48 kHz coefficients, for signals of
     * known spectrum: the power of the weighted signal, integrated over
     * 20 Hz .. 20 kHz, against the 48 kHz curve's. */
    section("kw_reuse_error", "signal,rate,designed_LU,reused_LU");
    let power = |k: &KWeighting, rate: f64, spectrum: &dyn Fn(f64) -> f64, lo: f64, hi: f64| {
        let steps = 20000;
        let mut p = 0.0;
        for i in 0..steps {
            let f = lo * (hi / lo).powf((i as f64 + 0.5) / steps as f64);
            let df = f * (hi / lo).ln() / steps as f64;
            let g = k.shelf.magnitude(f, rate) * k.highpass.magnitude(f, rate);
            p += g * g * spectrum(f) * df;
        }
        p
    };
    let white = |_f: f64| 1.0;
    let pink = |f: f64| 1.0 / f;
    for (name, spec, lo, hi) in [
        (
            "white noise 20 Hz-20 kHz",
            &white as &dyn Fn(f64) -> f64,
            20.0,
            20000.0,
        ),
        ("pink noise 20 Hz-20 kHz", &pink, 20.0, 20000.0),
    ] {
        let reference = power(&k48, 48000.0, spec, lo, hi);
        for rate in [44100.0, 96000.0] {
            let designed = power(&KWeighting::new(rate), rate, spec, lo, hi);
            let re = power(&reused, rate, spec, lo, hi);
            println!(
                "{name},{rate},{:.4},{:.4}",
                10.0 * (designed / reference).log10(),
                10.0 * (re / reference).log10()
            );
        }
    }
    for f in [100.0, 1000.0, 5000.0, 10000.0, 15000.0] {
        let reference = k48.gain_db(f, 48000.0);
        for rate in [44100.0, 96000.0] {
            println!(
                "sine {f} Hz,{rate},{:.4},{:.4}",
                KWeighting::new(rate).gain_db(f, rate) - reference,
                reused.gain_db(f, rate) - reference
            );
        }
    }
}

/// The K-weighting in 32-bit floats, direct form II transposed like the
/// engine's: what the engine's f64 avoids.
struct K32 {
    c: [[f32; 5]; 2],
    s: [[f32; 2]; 2],
}

impl K32 {
    fn new(k: &KWeighting) -> K32 {
        let q = |b: &Biquad| {
            [
                b.b[0] as f32,
                b.b[1] as f32,
                b.b[2] as f32,
                b.a[0] as f32,
                b.a[1] as f32,
            ]
        };
        K32 {
            c: [q(&k.shelf), q(&k.highpass)],
            s: [[0.0; 2]; 2],
        }
    }
    fn tick(&mut self, x: f32) -> f32 {
        let mut v = x;
        for (c, s) in self.c.iter().zip(self.s.iter_mut()) {
            let y = c[0] * v + s[0];
            s[0] = c[1] * v - c[3] * y + s[1];
            s[1] = c[2] * v - c[4] * y;
            v = y;
        }
        v
    }
}

fn precision() {
    section(
        "kw_precision",
        "signal,rate,f64_LUFS,f32_LUFS,difference_LU",
    );
    for rate in [48000.0, 192000.0, 384000.0] {
        let k = KWeighting::new(rate);
        for (name, freq, dbfs) in [
            ("1 kHz sine -23 dBFS", 1000.0, -23.0),
            ("40 Hz sine -60 dBFS", 40.0, -60.0),
            ("25 Hz sine -60 dBFS", 25.0, -60.0),
            ("20 Hz sine -80 dBFS", 20.0, -80.0),
        ] {
            let a = 10f64.powf(dbfs / 20.0);
            let n = (rate * 10.0) as usize;
            let mut s64 = KState::default();
            let mut s32 = K32::new(&k);
            let (mut e64, mut e32) = (0.0f64, 0.0f64);
            let skip = (rate * 2.0) as usize;
            for i in 0..n {
                let x = (a * (2.0 * PI * freq * i as f64 / rate).sin()) as f32;
                let y64 = s64.tick(&k, f64::from(x));
                let y32 = s32.tick(x);
                if i >= skip {
                    e64 += y64 * y64;
                    e32 += f64::from(y32) * f64::from(y32);
                }
            }
            let m = (n - skip) as f64;
            /* Mono: one channel's loudness. */
            let (l64, l32) = (lufs(e64 / m), lufs(e32 / m));
            println!("{name},{rate},{l64:.4},{l32:.4},{:.4}", l32 - l64);
        }
    }
}

/* ---------------------------------------------------------- true peak */

/// An interpolator whose every point can be seen: the engine's design
/// (copied, and checked against the engine below), or any other FIR.
struct Poly {
    l: usize,
    /// The full up-sampling filter: h[k l + p] is phase p's k-th tap.
    h: Vec<f64>,
    /// The filter's delay, in up-sampled points.
    delay: f64,
}

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, half) = (1.0, 1.0, x / 2.0);
    for k in 1..64 {
        term *= half / k as f64;
        let t2 = term * term;
        sum += t2;
        if t2 < sum * 1e-17 {
            break;
        }
    }
    sum
}

impl Poly {
    /// src/truepeak.rs's design for `l` phases.
    fn engine(l: usize) -> Poly {
        let len = l * TAPS;
        let centre = (len / 2) as f64;
        let i0b = bessel_i0(BETA);
        let mut h = vec![0.0; len];
        for (n, v) in h.iter_mut().enumerate() {
            let t = (n as f64 - centre) / l as f64;
            let sinc = if t == 0.0 {
                1.0
            } else {
                (PI * t).sin() / (PI * t)
            };
            let r = (n as f64 - centre) / centre;
            let w = if r.abs() <= 1.0 {
                bessel_i0(BETA * (1.0 - r * r).sqrt()) / i0b
            } else {
                0.0
            };
            *v = sinc * w;
        }
        for p in 0..l {
            let sum: f64 = (0..TAPS).map(|k| h[k * l + p]).sum();
            if sum.abs() > 1e-12 {
                for k in 0..TAPS {
                    h[k * l + p] /= sum;
                }
            }
        }
        Poly {
            l,
            h,
            delay: centre,
        }
    }

    /// BS.1770-5 Annex 2's example: 48 taps, 4 phases.
    fn itu() -> Poly {
        let phases: [[f64; 12]; 4] = [
            [
                0.0017089843750,
                0.0109863281250,
                -0.0196533203125,
                0.0332031250000,
                -0.0594482421875,
                0.1373291015625,
                0.9721679687500,
                -0.1022949218750,
                0.0476074218750,
                -0.0266113281250,
                0.0148925781250,
                -0.0083007812500,
            ],
            [
                -0.0291748046875,
                0.0292968750000,
                -0.0517578125000,
                0.0891113281250,
                -0.1665039062500,
                0.4650878906250,
                0.7797851562500,
                -0.2003173828125,
                0.1015625000000,
                -0.0582275390625,
                0.0330810546875,
                -0.0189208984375,
            ],
            [
                -0.0189208984375,
                0.0330810546875,
                -0.0582275390625,
                0.1015625000000,
                -0.2003173828125,
                0.7797851562500,
                0.4650878906250,
                -0.1665039062500,
                0.0891113281250,
                -0.0517578125000,
                0.0292968750000,
                -0.0291748046875,
            ],
            [
                -0.0083007812500,
                0.0148925781250,
                -0.0266113281250,
                0.0476074218750,
                -0.1022949218750,
                0.9721679687500,
                0.1373291015625,
                -0.0594482421875,
                0.0332031250000,
                -0.0196533203125,
                0.0109863281250,
                0.0017089843750,
            ],
        ];
        let mut h = vec![0.0; 48];
        for (p, col) in phases.iter().enumerate() {
            for (k, v) in col.iter().enumerate() {
                h[k * 4 + p] = *v;
            }
        }
        Poly {
            l: 4,
            h,
            delay: 23.5,
        }
    }

    /// No interpolation: the sample peak.
    fn none() -> Poly {
        Poly {
            l: 1,
            h: vec![1.0],
            delay: 0.0,
        }
    }

    /// Every up-sampled point of `x`: point m = n l + p lies at
    /// (m - delay) / l samples.
    fn points(&self, x: &[f64]) -> Vec<f64> {
        let k_max = self.h.len().div_ceil(self.l);
        let mut out = vec![0.0; x.len() * self.l];
        for n in 0..x.len() {
            for p in 0..self.l {
                let mut acc = 0.0;
                for k in 0..k_max.min(n + 1) {
                    if let Some(hk) = self.h.get(k * self.l + p) {
                        acc += hk * x[n - k];
                    }
                }
                out[n * self.l + p] = acc;
            }
        }
        out
    }
}

/// src/truepeak.rs's parabolic crest.
fn crest(a: f64, b: f64, c: f64) -> f64 {
    let (ma, mb, mc) = (a.abs(), b.abs(), c.abs());
    if mb < ma || mb < mc || a * b < 0.0 || c * b < 0.0 {
        return mb;
    }
    let curve = a - 2.0 * b + c;
    if curve == 0.0 {
        return mb;
    }
    (b - (a - c) * (a - c) / (8.0 * curve)).abs().max(mb)
}

/// The worst under-read and over-read, dB, of every crest of a steady tone
/// of `freq` (amplitude 0.5) at `rate`, read at the interpolated points, with
/// or without the crest refinement.
fn crest_errors(poly: &Poly, rate: f64, freq: f64, refine: bool) -> (f64, f64) {
    let amp = 0.5;
    let seconds = 0.3;
    let phase = 0.1234;
    let x: Vec<f64> = faded(tone(rate, freq, amp, phase, seconds), rate, 0.01)
        .iter()
        .map(|&v| f64::from(v))
        .collect();
    /* The f32 rounding of the samples is part of the signal: compare with
     * the amplitude the samples were made from. */
    let y = poly.points(&x);
    let l = poly.l as f64;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let start = 0.02 * rate; /* past the fade */
    let end = x.len() as f64 - 0.02 * rate;
    let half_period = rate / (2.0 * freq);
    let mut k = ((start * 2.0 * PI * freq / rate + phase - PI / 2.0) / PI).ceil();
    loop {
        let t = (PI / 2.0 + k * PI - phase) * rate / (2.0 * PI * freq);
        k += 1.0;
        if t < start {
            continue;
        }
        if t > end {
            break;
        }
        let centre = t * l + poly.delay;
        let first = (centre - 1.0).ceil().max(1.0) as usize;
        let last = ((centre + 1.0).floor() as usize).min(y.len() - 2);
        let mut r = 0.0f64;
        for m in first..=last {
            let v = if refine {
                crest(y[m - 1], y[m], y[m + 1])
            } else {
                y[m].abs()
            };
            r = r.max(v);
        }
        let e = db(r / amp);
        lo = lo.min(e);
        hi = hi.max(e);
        let _ = half_period;
    }
    (lo, hi)
}

/// The replica against the engine: the largest difference between the
/// engine's per-sample true peak and the replica's, over a tone and noise.
fn check_replica(l_rate: f64, l: usize) -> f64 {
    let poly = Poly::engine(l);
    let f = Interpolator::new(l_rate);
    assert_eq!(f.phases(), l);
    let mut seed = 0x9e37_79b9u32;
    let mut x: Vec<f64> = tone(48000.0, 17000.0, 0.7, 0.3, 0.05)
        .iter()
        .map(|&v| f64::from(v))
        .collect();
    for _ in 0..4000 {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        x.push((seed as f64 / u32::MAX as f64) * 2.0 - 1.0);
    }
    let y = poly.points(&x);
    let mut s = PeakState::default();
    let mut last = [0.0f64; 2];
    let mut worst = 0.0f64;
    for (n, &v) in x.iter().enumerate() {
        let engine = s.tick(&f, v);
        let mut ours = 0.0f64;
        for p in 0..l {
            let a = y[n * l + p];
            ours = ours.max(crest(last[0], last[1], a));
            last = [last[1], a];
        }
        worst = worst.max((engine - ours).abs());
    }
    worst
}

fn true_peak() {
    section("tp_replica_check", "phases,max_abs_difference");
    for (rate, l) in [(96000.0, 4), (48000.0, 8), (22050.0, 16)] {
        println!("{l},{:.3e}", check_replica(rate, l));
    }

    let rate = 48000.0;
    let configs: Vec<(&str, Poly, bool)> = vec![
        ("sample peak", Poly::none(), false),
        ("ITU 4x (48 taps)", Poly::itu(), false),
        ("4x", Poly::engine(4), false),
        ("4x + crest", Poly::engine(4), true),
        ("8x", Poly::engine(8), false),
        ("8x + crest (engine at 44.1/48 kHz)", Poly::engine(8), true),
        ("16x", Poly::engine(16), false),
        ("16x + crest", Poly::engine(16), true),
    ];
    let mut header = String::from("freq");
    for (name, _, _) in &configs {
        header.push_str(&format!(",{name} min,{name} max"));
    }
    for l in [4, 8, 16] {
        header.push_str(&format!(",bound {l}x"));
    }
    section("tp_sweep_48k", &header);
    let mut f = 500.0;
    while f <= 22000.0 {
        let freq = f + 3.7;
        let mut row = format!("{freq:.1}");
        for (_, poly, refine) in &configs {
            let (lo, hi) = crest_errors(poly, rate, freq, *refine);
            row.push_str(&format!(",{lo:.4},{hi:.4}"));
        }
        for l in [4.0, 8.0, 16.0] {
            row.push_str(&format!(",{:.4}", db((PI * freq / (l * rate)).cos())));
        }
        println!("{row}");
        f += if f < 10000.0 { 500.0 } else { 250.0 };
    }

    section("tp_44k", "freq,config,worst_under_dB,worst_over_dB");
    for freq in [10000.0, 15000.0, 18000.0, 19000.0, 20000.0, 21000.0] {
        for (name, poly, refine) in &configs {
            let (lo, hi) = crest_errors(poly, 44100.0, freq + 3.7, *refine);
            println!("{freq},{name},{lo:.3},{hi:.3}");
        }
    }

    /* The ITU filter's pass band: a steady tone's level after it. */
    section("tp_passband", "freq,itu4x_dB,engine4x_dB,engine8x_dB");
    for freq in [1000.0, 10000.0, 15000.0, 18000.0, 20000.0, 21000.0, 22000.0] {
        let gain = |p: &Poly| {
            /* Phase 1's response (a point between samples), at 48 kHz. */
            let mut re = 0.0;
            let mut im = 0.0;
            let w = 2.0 * PI * freq / 48000.0;
            for k in 0..p.h.len() / p.l {
                let hk = p.h[k * p.l + 1];
                re += hk * (w * k as f64).cos();
                im -= hk * (w * k as f64).sin();
            }
            db((re * re + im * im).sqrt())
        };
        println!(
            "{freq},{:.4},{:.4},{:.4}",
            gain(&Poly::itu()),
            gain(&Poly::engine(4)),
            gain(&Poly::engine(8))
        );
    }

    /* The engine end to end: Tech 3341's true-peak signals. */
    section(
        "tp_ebu",
        "case,signal,expected,measured_dBTP,sample_peak_dBFS",
    );
    let cases: [(u32, f64, f64, f64, f64); 5] = [
        (15, 4.0, 0.5, 0.0, -6.02),
        (16, 4.0, 0.5, 45.0, -6.02),
        (17, 6.0, 0.5, 60.0, -6.02),
        (18, 8.0, 0.5, 67.5, -6.02),
        (19, 4.0, 1.41, 45.0, 2.99),
    ];
    for (case, div, amp, deg, want) in cases {
        let s = faded(
            tone(rate, rate / div, amp, deg.to_radians(), 1.0),
            rate,
            0.01,
        );
        let (m, _) = run(&[&s, &s], rate, None, 1024);
        println!(
            "{case},fs/{div} {amp} FFS {deg} deg,{want:.2} +0.2/-0.4,{:.3},{:.3}",
            m.true_peak_max(),
            m.sample_peak_max()
        );
    }
    for (offset, got) in cases_20_to_23().into_iter().enumerate() {
        println!(
            "{},fs/6 + one fs/4 period offset {offset},0.0 +0.2/-0.4,{:.3},{:.3}",
            20 + offset,
            got.0,
            got.1
        );
    }
    /* At 44.1 kHz too. */
    for (div, deg) in [(4.0, 45.0), (6.0, 60.0), (8.0, 67.5)] {
        let r = 44100.0;
        let s = faded(tone(r, r / div, 0.5, f64::to_radians(deg), 1.0), r, 0.01);
        let (m, _) = run(&[&s, &s], r, None, 1024);
        println!(
            "44.1k,fs/{div} 0.5 FFS {deg} deg,-6.02 +0.2/-0.4,{:.3},{:.3}",
            m.true_peak_max(),
            m.sample_peak_max()
        );
    }

    /* Onsets: a tone switched on with a jump genuinely overshoots. */
    section("tp_onset", "freq,start,true_peak_dBTP,sample_peak_dBFS");
    for freq in [1000.0, 5000.0, 10000.0, 15000.0, 20000.0] {
        for (name, fade) in [("abrupt", 0.0), ("10 ms fade", 0.01)] {
            let s = tone(rate, freq, 1.0, 0.0, 0.5);
            let s = if fade > 0.0 { faded(s, rate, fade) } else { s };
            let (m, _) = run(&[&s, &s], rate, None, 1024);
            println!(
                "{freq},{name},{:.3},{:.3}",
                m.true_peak_max(),
                m.sample_peak_max()
            );
        }
    }
}

fn cases_20_to_23() -> Vec<(f64, f64)> {
    let rate = 48000.0;
    let hi = rate * 4.0;
    let len = hi as usize;
    let burst_at = len / 2;
    let burst = (hi / (rate / 4.0)) as usize;
    let mut x: Vec<f64> = (0..len)
        .map(|i| 0.5 * (2.0 * PI * (rate / 6.0) * i as f64 / hi).sin())
        .collect();
    for (k, v) in x[burst_at..burst_at + burst].iter_mut().enumerate() {
        *v = (2.0 * PI * k as f64 / burst as f64).sin();
    }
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
    let mut out = Vec::new();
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
        let y = faded(y, rate, 0.01);
        let (m, _) = run(&[&y, &y], rate, None, 1024);
        out.push((m.true_peak_max(), m.sample_peak_max()));
    }
    out
}

/* ------------------------------------------------------------ loudness */

fn conformance() {
    let r = 48000.0;
    section("ebu_3341", "case,expected,measured");
    for (case, dbfs) in [(1, -23.0), (2, -33.0)] {
        let (m, _) = stereo(&[(20.0, dbfs, 1000.0)], r);
        println!(
            "{case},M S I = {dbfs:.1} ±0.1,M {:.3} / S {:.3} / I {:.3}",
            m.momentary(),
            m.short_term(),
            m.integrated()
        );
    }
    let (m, _) = stereo(
        &[
            (10.0, -36.0, 1000.0),
            (60.0, -23.0, 1000.0),
            (10.0, -36.0, 1000.0),
        ],
        r,
    );
    println!("3,I = -23.0 ±0.1,I {:.3}", m.integrated());
    let (m, _) = stereo(
        &[
            (10.0, -72.0, 1000.0),
            (10.0, -36.0, 1000.0),
            (60.0, -23.0, 1000.0),
            (10.0, -36.0, 1000.0),
            (10.0, -72.0, 1000.0),
        ],
        r,
    );
    println!("4,I = -23.0 ±0.1,I {:.3}", m.integrated());
    let (m, _) = stereo(
        &[
            (20.0, -26.0, 1000.0),
            (20.1, -20.0, 1000.0),
            (20.0, -26.0, 1000.0),
        ],
        r,
    );
    println!("5,I = -23.0 ±0.1,I {:.3}", m.integrated());
    let front = programme(&[(20.0, -28.0, 1000.0)], r);
    let centre = programme(&[(20.0, -24.0, 1000.0)], r);
    let surround = programme(&[(20.0, -30.0, 1000.0)], r);
    let (m, _) = run(
        &[&front, &front, &centre, &surround, &surround],
        r,
        Some(&[1.0, 1.0, 1.0, 1.41, 1.41]),
        1024,
    );
    println!("6,I = -23.0 ±0.1,I {:.3}", m.integrated());

    /* 9 and 12: the worst deviation of S (after 3 s) / M (after 1 s),
     * at every sub-block -- read here from the 100 ms ticks, and from a
     * meter polled every 10 ms. */
    for (case, a, b, reps, after, short) in [
        (9, 1.34, 1.66, 5, 3.05, true),
        (12, 0.18, 0.22, 25, 1.05, false),
    ] {
        let mut segs = Vec::new();
        for _ in 0..reps {
            segs.push((a, -20.0, 1000.0));
            segs.push((b, -30.0, 1000.0));
        }
        let s = programme(&segs, r);
        let mut m = Meter::new(r);
        let mut worst = 0.0f64;
        let mut i = 0;
        while i < s.len() {
            let e = (i + 480).min(s.len());
            m.process(&[&s[i..e], &s[i..e]], |_| {});
            i = e;
            if m.duration() > after {
                let v = if short { m.short_term() } else { m.momentary() };
                worst = worst.max((v + 23.0).abs());
            }
        }
        let what = if short { "S" } else { "M" };
        println!("{case},{what} = -23.0 ±0.1 throughout,worst {what} deviation {worst:.3} LU (polled every 10 ms)");
    }

    /* 10 and 13 (file-based): the burst offsets, on the engine's 10 ms grid
     * and on a 100 ms grid (the ticks). */
    section(
        "ebu_offsets",
        "i,offset_ms,maxS_10ms,maxS_100ms,offset13_ms,maxM_10ms,maxM_100ms",
    );
    let (mut w10s, mut w100s, mut w10m, mut w100m) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for i in 0..20 {
        let sil = f64::NEG_INFINITY;
        let (m, t) = stereo(
            &[
                (i as f64 * 0.15, sil, 0.0),
                (3.0, -23.0, 1000.0),
                (1.0, sil, 0.0),
            ],
            r,
        );
        let s100 = t
            .iter()
            .map(|t| t.short_term)
            .fold(f64::NEG_INFINITY, f64::max);
        let s10 = m.short_term_max();
        let (m, t) = stereo(
            &[
                (i as f64 * 0.02, sil, 0.0),
                (0.4, -23.0, 1000.0),
                (1.0, sil, 0.0),
            ],
            r,
        );
        let m100 = t
            .iter()
            .map(|t| t.momentary)
            .fold(f64::NEG_INFINITY, f64::max);
        let m10 = m.momentary_max();
        w10s = w10s.max((s10 + 23.0).abs());
        w100s = w100s.max((s100 + 23.0).abs());
        w10m = w10m.max((m10 + 23.0).abs());
        w100m = w100m.max((m100 + 23.0).abs());
        println!(
            "{i},{},{s10:.3},{s100:.3},{},{m10:.3},{m100:.3}",
            i * 150,
            i * 20
        );
    }
    section("ebu_offsets_worst", "reading,grid_10ms_LU,grid_100ms_LU");
    println!("Max S (case 10),{w10s:.3},{w100s:.3}");
    println!("Max M (case 13),{w10m:.3},{w100m:.3}");

    section("ebu_rates", "rate,I_1kHz_-23");
    for rate in [44100.0, 48000.0, 88200.0, 96000.0, 192000.0] {
        let (m, _) = stereo(&[(5.0, -23.0, 1000.0)], rate);
        println!("{rate},{:.3}", m.integrated());
    }

    section("ebu_3342", "case,expected,measured_LRA,P10,P95");
    let cases: [(u32, &[f64], f64); 4] = [
        (1, &[-20.0, -30.0], 10.0),
        (2, &[-20.0, -15.0], 5.0),
        (3, &[-40.0, -20.0], 20.0),
        (4, &[-50.0, -35.0, -20.0, -35.0, -50.0], 15.0),
    ];
    for (case, levels, want) in cases {
        let segs: Vec<_> = levels.iter().map(|&l| (20.0, l, 1000.0)).collect();
        let (m, _) = stereo(&segs, r);
        let (lra, lo, hi) = m.range().unwrap();
        println!("{case},{want} ±1,{lra:.3},{lo:.3},{hi:.3}");
    }

    /* The other readings, on a sine. */
    section("ratios", "signal,I,TP,PLR,S,PSR");
    let (m, _) = stereo(&[(10.0, -10.0, 1000.0)], r);
    println!(
        "stereo 1 kHz sine -10 dBFS,{:.3},{:.3},{:.3},{:.3},{:.3}",
        m.integrated(),
        m.true_peak_max(),
        m.plr(),
        m.short_term(),
        m.psr()
    );
    let s = programme(&[(10.0, -10.0, 1000.0)], r);
    let (m, _) = run(&[&s], r, Some(&[1.0]), 1024);
    println!(
        "mono 1 kHz sine -10 dBFS,{:.3},{:.3},{:.3},{:.3},{:.3}",
        m.integrated(),
        m.true_peak_max(),
        m.plr(),
        m.short_term(),
        m.psr()
    );
    let (m, _) = run(&[&s, &s], r, Some(&[1.0, 1.0]), 1024);
    println!(
        "dual mono 1 kHz sine -10 dBFS,{:.3},{:.3},{:.3},{:.3},{:.3}",
        m.integrated(),
        m.true_peak_max(),
        m.plr(),
        m.short_term(),
        m.psr()
    );
}

/// Figures 3 and 4: Tech 3341 case 4 and Tech 3342 case 4, hop by hop.
fn gating() {
    let r = 48000.0;
    let (m, t) = stereo(
        &[
            (10.0, -72.0, 1000.0),
            (10.0, -36.0, 1000.0),
            (60.0, -23.0, 1000.0),
            (10.0, -36.0, 1000.0),
            (10.0, -72.0, 1000.0),
        ],
        r,
    );
    section("gate_case4", "time,block,short_term,integrated");
    for k in &t {
        println!(
            "{:.2},{:.4},{:.4},{:.4}",
            k.time, k.momentary, k.short_term, k.integrated
        );
    }
    /* The ungated and the absolute-gated means, for the figure's lines. */
    let blocks: Vec<f64> = t
        .iter()
        .filter(|k| k.momentary.is_finite())
        .map(|k| energy(k.momentary))
        .collect();
    let abs: Vec<f64> = blocks
        .iter()
        .copied()
        .filter(|&z| lufs(z) > -70.0)
        .collect();
    let abs_mean = lufs(abs.iter().sum::<f64>() / abs.len() as f64);
    section(
        "gate_case4_summary",
        "blocks,abs_gated_blocks,abs_gated_mean,relative_gate,engine_gate,integrated,ungated_mean",
    );
    println!(
        "{},{},{:.4},{:.4},{:.4},{:.4},{:.4}",
        blocks.len(),
        abs.len(),
        abs_mean,
        abs_mean - 10.0,
        m.integrated_gate(),
        m.integrated(),
        lufs(blocks.iter().sum::<f64>() / blocks.len() as f64)
    );

    let (m, t) = stereo(
        &[
            (20.0, -50.0, 1000.0),
            (20.0, -35.0, 1000.0),
            (20.0, -20.0, 1000.0),
            (20.0, -35.0, 1000.0),
            (20.0, -50.0, 1000.0),
        ],
        r,
    );
    section("lra_case4", "short_term");
    for k in &t {
        if k.short_term.is_finite() {
            println!("{:.4}", k.short_term);
        }
    }
    let st: Vec<f64> = t
        .iter()
        .map(|k| k.short_term)
        .filter(|v| v.is_finite())
        .collect();
    let abs: Vec<f64> = st.iter().copied().filter(|&v| v > -70.0).collect();
    let mean = lufs(abs.iter().map(|&v| energy(v)).sum::<f64>() / abs.len() as f64);
    let (lra, lo, hi) = m.range().unwrap();
    section(
        "lra_case4_summary",
        "values,abs_gated_mean,relative_gate,P10,P95,LRA",
    );
    println!(
        "{},{mean:.4},{:.4},{lo:.4},{hi:.4},{lra:.4}",
        st.len(),
        mean - 20.0
    );
}

/// The histogram against the literal algorithm.
fn histogram() {
    /* The literal BS.1770 gate over stored blocks. */
    fn exact(blocks: &[f64], offset: f64) -> f64 {
        let abs: Vec<f64> = blocks
            .iter()
            .copied()
            .filter(|&z| lufs(z) > -70.0)
            .collect();
        let gate = lufs(abs.iter().sum::<f64>() / abs.len() as f64) + offset;
        let rel: Vec<f64> = abs.iter().copied().filter(|&z| lufs(z) > gate).collect();
        lufs(rel.iter().sum::<f64>() / rel.len() as f64)
    }
    let mut seed = 0x2545_f491u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut worst = 0.0f64;
    let mut sum = 0.0;
    let trials = 2000;
    for _ in 0..trials {
        let n = 10 + (next() * 5000.0) as usize;
        let centre = -40.0 + 30.0 * next();
        let spread = 1.0 + 20.0 * next();
        let mut h = Histogram::new();
        let mut blocks = Vec::with_capacity(n);
        for _ in 0..n {
            /* A sum of uniforms: roughly normal levels, with tails. */
            let l = centre + spread * (next() + next() + next() - 1.5);
            let z = energy(l);
            blocks.push(z);
            h.add(z);
        }
        let d = (h.gated_mean(-10.0).unwrap() - exact(&blocks, -10.0)).abs();
        worst = worst.max(d);
        sum += d;
    }
    section(
        "hist_random",
        "trials,mean_abs_difference_LU,max_abs_difference_LU",
    );
    println!("{trials},{:.3e},{:.3e}", sum / trials as f64, worst);

    /* The contrived case: many blocks a hair above the gate. */
    section(
        "hist_boundary",
        "blocks_at_A,blocks_at_B,A,B,gate,exact_LUFS,histogram_LUFS,difference_LU",
    );
    let (na, nb) = (88usize, 12usize);
    let a = -20.0;
    let mut found = None;
    for step in 1..1000 {
        let delta = step as f64 * 1e-5; /* B sits delta above the gate */
        let mut b = -30.5;
        for _ in 0..200 {
            let mean = lufs((na as f64 * energy(a) + nb as f64 * energy(b)) / (na + nb) as f64);
            b = mean - 10.0 + delta;
        }
        let gate = lufs((na as f64 * energy(a) + nb as f64 * energy(b)) / (na + nb) as f64) - 10.0;
        let bin = ((b + 70.0) / 0.01).floor();
        let centre = -70.0 + (bin + 0.5) * 0.01;
        if b > gate && centre <= gate {
            found = Some((b, gate));
            break;
        }
    }
    if let Some((b, gate)) = found {
        let mut h = Histogram::new();
        let mut blocks = Vec::new();
        for _ in 0..na {
            h.add(energy(a));
            blocks.push(energy(a));
        }
        for _ in 0..nb {
            h.add(energy(b));
            blocks.push(energy(b));
        }
        let e = exact(&blocks, -10.0);
        let g = h.gated_mean(-10.0).unwrap();
        println!("{na},{nb},{a},{b:.5},{gate:.5},{e:.4},{g:.4},{:.4}", g - e);
        /* The literal algorithm's own sensitivity: the same programme 0.01 dB
         * quieter in its quiet part. */
        let shifted: Vec<f64> = blocks
            .iter()
            .map(|&z| {
                if lufs(z) < -25.0 {
                    z * 10f64.powf(-0.001)
                } else {
                    z
                }
            })
            .collect();
        section("hist_boundary_literal", "B_shift_dB,exact_LUFS");
        println!("0,{e:.4}");
        println!("-0.01,{:.4}", exact(&shifted, -10.0));
    }
}

/// The cost of a second of audio, this machine.
fn cost() {
    section(
        "cost",
        "rate,channels,seconds_of_audio,wall_seconds,times_real_time",
    );
    for (rate, ch) in [(44100.0, 2usize), (48000.0, 2), (96000.0, 2), (48000.0, 6)] {
        let seconds = 20.0;
        let s = programme(&[(seconds, -20.0, 997.0)], rate);
        let chans: Vec<&[f32]> = (0..ch).map(|_| s.as_slice()).collect();
        let w: Vec<f64> = (0..ch).map(|_| 1.0).collect();
        let t0 = Instant::now();
        let (m, _) = run(&chans, rate, Some(&w), 512);
        let wall = t0.elapsed().as_secs_f64();
        assert!(m.integrated().is_finite());
        println!("{rate},{ch},{seconds},{wall:.4},{:.0}", seconds / wall);
    }
}

fn targets() {
    section(
        "targets",
        "name,loudness,tolerance,true_peak,max_short_term,up,service",
    );
    for t in TARGETS.iter() {
        println!(
            "{},{},{},{},{},{},{}",
            t.name,
            t.loudness,
            t.tolerance,
            t.true_peak,
            t.max_short_term
                .map_or(String::from(""), |v| format!("{v}")),
            t.up,
            t.service
        );
    }
}

fn main() {
    println!(
        "# Written by `cargo run -p ni-loudness --release --example paper_figures`. Do not edit."
    );
    kweighting();
    precision();
    true_peak();
    conformance();
    gating();
    histogram();
    targets();
    cost();
}

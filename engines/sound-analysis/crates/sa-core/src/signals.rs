// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

//! Synthetic signals with known answers, and a sink that keeps everything.

use std::f64::consts::PI;

use crate::detect::Settings;
use crate::{Analysis, HistoryPoint, Kind, Problem, Sink, BANDS};

pub const SR: f64 = 48_000.0;

/// Interleaved stereo from two sides.
pub fn stereo(l: &[f32], r: &[f32]) -> Vec<f32> {
    l.iter().zip(r).flat_map(|(&a, &b)| [a, b]).collect()
}

/// The same signal on both sides.
pub fn dual(x: &[f32]) -> Vec<f32> {
    stereo(x, x)
}

pub fn sine(hz: f64, amp: f64, seconds: f64, phase: f64) -> Vec<f32> {
    let n = (seconds * SR) as usize;
    (0..n)
        .map(|i| (amp * (2.0 * PI * hz * i as f64 / SR + phase).sin()) as f32)
        .collect()
}

/// A generator for `seed`. Spread first: fastrand's generators from two
/// neighbouring seeds are visibly correlated (-0.25 over a second of white
/// noise from seeds 14 and 15), which would make "two independent noises" a
/// lie in exactly the tests that rely on it.
fn rng(seed: u64) -> fastrand::Rng {
    fastrand::Rng::with_seed(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03)
}

/// White noise, uniform, seeded.
pub fn white(seed: u64, amp: f64, seconds: f64) -> Vec<f32> {
    let mut rng = rng(seed);
    let n = (seconds * SR) as usize;
    (0..n)
        .map(|_| ((rng.f64() * 2.0 - 1.0) * amp) as f32)
        .collect()
}

/// Pink noise (Paul Kellett's refined filter over white) from 20 Hz up
/// (a one-pole DC blocker: the filter alone keeps rising below that, and a
/// second of it has an offset no mix has), seeded, scaled to peak about `amp`.
pub fn pink(seed: u64, amp: f64, seconds: f64) -> Vec<f32> {
    let w = white(seed, 1.0, seconds);
    let (mut b0, mut b1, mut b2, mut b3, mut b4, mut b5, mut b6) =
        (0.0f64, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let pole = 1.0 - 2.0 * PI * 20.0 / SR;
    let (mut prev_in, mut prev_out) = (0.0f64, 0.0f64);
    w.iter()
        .map(|&x| {
            let x = f64::from(x);
            b0 = 0.99886 * b0 + x * 0.0555179;
            b1 = 0.99332 * b1 + x * 0.0750759;
            b2 = 0.96900 * b2 + x * 0.1538520;
            b3 = 0.86650 * b3 + x * 0.3104856;
            b4 = 0.55000 * b4 + x * 0.5329522;
            b5 = -0.7616 * b5 - x * 0.0168980;
            let y = b0 + b1 + b2 + b3 + b4 + b5 + b6 + x * 0.5362;
            b6 = x * 0.115926;
            let hp = y - prev_in + pole * prev_out;
            prev_in = y;
            prev_out = hp;
            (hp * 0.11 * amp) as f32
        })
        .collect()
}

/// Many sines between `lo` and `hi` Hz, 10 Hz apart, seeded phases: a band
/// of steady energy, each partial at `amp`.
pub fn band(seed: u64, lo: f64, hi: f64, amp: f64, seconds: f64) -> Vec<f32> {
    let mut rng = rng(seed);
    let n = (seconds * SR) as usize;
    let mut out = vec![0.0f64; n];
    let mut f = lo;
    while f <= hi {
        let ph = rng.f64() * 2.0 * PI;
        for (i, o) in out.iter_mut().enumerate() {
            *o += amp * (2.0 * PI * f * i as f64 / SR + ph).sin();
        }
        f += 10.0;
    }
    out.into_iter().map(|x| x as f32).collect()
}

pub fn add(a: &[f32], b: &[f32]) -> Vec<f32> {
    a.iter().zip(b).map(|(x, y)| x + y).collect()
}

pub fn gain(a: &[f32], g: f64) -> Vec<f32> {
    a.iter().map(|x| (f64::from(*x) * g) as f32).collect()
}

/// Everything an analysis produced.
#[derive(Default)]
pub struct Collect {
    pub id: u32,
    pub problems: Vec<Problem>,
    pub columns: usize,
    pub last_column: Vec<u8>,
    pub history: Vec<HistoryPoint>,
}

impl Sink for Collect {
    fn next_id(&mut self) -> u32 {
        self.id += 1;
        self.id
    }
    fn problem(&mut self, p: Problem) {
        self.problems.push(p);
    }
    fn column(&mut self, col: &[u8]) {
        assert_eq!(col.len(), BANDS);
        self.columns += 1;
        self.last_column = col.to_vec();
    }
    fn history(&mut self, h: HistoryPoint) {
        self.history.push(h);
    }
}

impl Collect {
    /// The kinds that opened, without repeats, in order.
    pub fn kinds(&self) -> Vec<Kind> {
        let mut k: Vec<Kind> = Vec::new();
        for p in &self.problems {
            if !k.contains(&p.kind) {
                k.push(p.kind);
            }
        }
        k
    }

    pub fn of(&self, kind: Kind) -> Vec<Problem> {
        self.problems
            .iter()
            .copied()
            .filter(|p| p.kind == kind)
            .collect()
    }
}

/// Feed `audio` (interleaved) to a fresh analysis in 10 ms pieces, the way
/// the worker would, from session time 0.
pub fn run(audio: &[f32], settings: &Settings) -> (Analysis, Collect) {
    let mut a = Analysis::new(1, SR);
    let mut sink = Collect::default();
    feed(&mut a, audio, 0.0, settings, &mut sink);
    (a, sink)
}

/// Feed `audio` from session time `t`, in 10 ms pieces; returns the time
/// after it.
pub fn feed(
    a: &mut Analysis,
    audio: &[f32],
    t: f64,
    settings: &Settings,
    sink: &mut Collect,
) -> f64 {
    let piece = (SR / 100.0) as usize * 2;
    let mut t = t;
    for chunk in audio.chunks(piece) {
        a.process(chunk, t, settings, sink);
        t += (chunk.len() / 2) as f64 / SR;
    }
    t
}

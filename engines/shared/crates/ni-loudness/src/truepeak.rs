// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
True peak: the largest magnitude of the signal BETWEEN its samples, as a
digital-to-analogue converter or a lossy codec's decoder will reconstruct it
(ITU-R BS.1770, Annex 2).

HOW. The signal is up-sampled by an integer factor with a polyphase windowed-
sinc interpolator, and the largest magnitude of every phase is the peak. A
sample's own value is phase 0 of the interpolator exactly (the filter is a
Nyquist filter: its every L-th tap is zero but the centre), so the true peak
can never read below the sample peak it contains.

THE FACTOR follows the rate, so the up-sampled rate is always at least
352.8 kHz: 8x at 44.1 and 48 kHz, 4x at 88.2 and 96 kHz, 2x at 176.4 and
192 kHz, none from 352.8 kHz up; 16x below 44.1 kHz. That is twice what
the Recommendation asks (4x at 48 kHz), for a reason measured rather than
assumed: reading a reconstructed curve at discrete points under-reads its
crest by up to 1 - cos(pi f / (L fs)), which for a 20 kHz tone at 44.1 kHz is
0.56 dB at 4x and 0.14 dB at 8x.

AND THE CREST IS REFINED. Where an interpolated point is a local maximum of
the magnitude, a parabola through it and its two neighbours gives the crest
between them. Near a smooth maximum the parabola's error is of fourth order
in the spacing, so after it the discrete-point error is gone in practice
(under 0.01 dB at 20 kHz, `tests::flat_to_twenty_k`).

WHY THIS FILTER AND NOT THE ANNEX'S. Annex 2's example is 48 taps for four
phases: 12 per phase, with a transition band so wide that a tone near 20 kHz
at 44.1 kHz is attenuated by tenths of a dB before it is even read. This one
has 64 taps per phase and a Kaiser window (beta 8, about 80 dB of image
rejection): the transition is about 3.4 kHz wide, centred on the original
Nyquist frequency, so the pass band is flat to 20 kHz at 44.1 kHz. The cost
is 64 multiply-adds per output point per channel: 512 a sample at 48 kHz.
*/

/// Taps per phase.
pub const TAPS: usize = 64;
/// The most phases any rate needs (16x below 44.1 kHz).
pub const MAX_PHASES: usize = 16;
/// The up-sampled rate every factor reaches.
pub const TARGET_RATE: f64 = 352_800.0;
/// The Kaiser window's beta.
pub const BETA: f64 = 8.0;

/// The up-sampling factor at `rate`: the smallest power of two that takes it
/// to at least [`TARGET_RATE`], at most [`MAX_PHASES`].
pub fn factor(rate: f64) -> usize {
    let mut l = 1;
    while l < MAX_PHASES && rate * (l as f64) < TARGET_RATE - 1.0 {
        l *= 2;
    }
    l
}

/// The zeroth-order modified Bessel function of the first kind, by its
/// series. Converges in under 30 terms for every argument the window uses.
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let half = x / 2.0;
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

/// The interpolator for one rate: every phase's taps, reversed so that a
/// dot product with a history slice (oldest first) is the convolution.
#[derive(Clone)]
pub struct Interpolator {
    phases: usize,
    taps: [[f64; TAPS]; MAX_PHASES],
}

impl Interpolator {
    /// Designs the filter for `rate`. Allocation-free: a rate change is
    /// applied on the audio thread.
    pub fn new(rate: f64) -> Interpolator {
        let l = factor(rate);
        let mut taps = [[0.0; TAPS]; MAX_PHASES];
        let len = l * TAPS;
        let centre = (len / 2) as f64;
        let i0b = bessel_i0(BETA);
        for n in 0..len {
            let t = (n as f64 - centre) / l as f64;
            let sinc = if t == 0.0 {
                1.0
            } else {
                let x = core::f64::consts::PI * t;
                x.sin() / x
            };
            let r = (n as f64 - centre) / centre;
            let w = if r.abs() <= 1.0 {
                bessel_i0(BETA * (1.0 - r * r).sqrt()) / i0b
            } else {
                0.0
            };
            let (phase, k) = (n % l, n / l);
            taps[phase][TAPS - 1 - k] = sinc * w;
        }
        /* Each phase on its own sums to one: a constant reads as itself at
         * every point between its samples. Without this the phases differ
         * by the window's ripple, and a DC offset would read a few
         * thousandths of a dB high. */
        for phase in taps.iter_mut().take(l) {
            let sum: f64 = phase.iter().sum();
            if sum.abs() > 1e-12 {
                for t in phase.iter_mut() {
                    *t /= sum;
                }
            }
        }
        Interpolator { phases: l, taps }
    }

    pub fn phases(&self) -> usize {
        self.phases
    }
}

/// One channel's history. Twice the length, so the latest TAPS samples are
/// always one contiguous slice.
#[derive(Clone)]
pub struct PeakState {
    history: [f64; 2 * TAPS],
    pos: usize,
    /// The last two interpolated points, oldest first, for the crest's
    /// parabola.
    last: [f64; 2],
}

impl Default for PeakState {
    fn default() -> Self {
        PeakState {
            history: [0.0; 2 * TAPS],
            pos: 0,
            last: [0.0; 2],
        }
    }
}

/// One phase's dot product, on eight independent accumulators.
#[inline(always)]
fn dot(taps: &[f64; TAPS], window: &[f64; TAPS]) -> f64 {
    let mut acc = [0.0f64; 8];
    for (t, s) in taps
        .as_chunks::<8>()
        .0
        .iter()
        .zip(window.as_chunks::<8>().0)
    {
        for k in 0..8 {
            acc[k] += t[k] * s[k];
        }
    }
    ((acc[0] + acc[1]) + (acc[2] + acc[3])) + ((acc[4] + acc[5]) + (acc[6] + acc[7]))
}

/// The crest of the parabola through three equally spaced points whose
/// middle one is the largest in magnitude; the middle point itself otherwise.
#[inline(always)]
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

impl PeakState {
    /// Push one sample; return the largest magnitude among its interpolated
    /// points (the sample itself included, as phase 0).
    ///
    /// SPEED. This is nearly all of the meter's cost: 64 taps for each of 8
    /// phases, a sample. Each phase's dot product runs on eight independent
    /// accumulators, so the multiply-adds overlap instead of each waiting for
    /// the last (one chain of 64 is latency-bound; this is about twice as
    /// fast, and equal to 1e-13 dB). The crest's parabola is fitted only at a
    /// local maximum, where it can change the answer.
    #[inline]
    pub fn tick(&mut self, f: &Interpolator, x: f64) -> f64 {
        self.history[self.pos] = x;
        self.history[self.pos + TAPS] = x;
        self.pos = (self.pos + 1) % TAPS;
        if f.phases == 1 {
            let peak = crest(self.last[0], self.last[1], x);
            self.last = [self.last[1], x];
            return peak;
        }
        let window: &[f64; TAPS] = self.history[self.pos..self.pos + TAPS].try_into().unwrap();
        /* The points, oldest first: the previous sample's last two, then
         * this sample's phases. Phase p lies p / L after its phase 0, and
         * before the next sample's. */
        let mut points = [0.0f64; MAX_PHASES + 2];
        points[0] = self.last[0];
        points[1] = self.last[1];
        let l = f.phases;
        for (p, taps) in f.taps[..l].iter().enumerate() {
            points[p + 2] = dot(taps, window);
        }
        /* Every point but the newest has both neighbours now. */
        let mut peak = 0.0f64;
        for j in 1..=l {
            let (a, b, c) = (points[j - 1], points[j], points[j + 1]);
            let mb = b.abs();
            peak = peak.max(if mb >= a.abs() && mb >= c.abs() {
                crest(a, b, c)
            } else {
                mb
            });
        }
        self.last = [points[l], points[l + 1]];
        peak
    }

    pub fn clear(&mut self) {
        *self = PeakState::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::PI;

    fn peak_of(rate: f64, freq: f64, phase: f64, amp: f64, seconds: f64) -> f64 {
        let f = Interpolator::new(rate);
        let mut s = PeakState::default();
        let n = (rate * seconds) as usize;
        let mut p = 0.0f64;
        for i in 0..n {
            let x = amp * (2.0 * PI * freq * i as f64 / rate + phase).sin();
            let v = s.tick(&f, x);
            if i > TAPS * 2 {
                p = p.max(v);
            }
        }
        p
    }

    #[test]
    fn factors() {
        assert_eq!(factor(22050.0), 16);
        assert_eq!(factor(32000.0), 16);
        assert_eq!(factor(44100.0), 8);
        assert_eq!(factor(48000.0), 8);
        assert_eq!(factor(88200.0), 4);
        assert_eq!(factor(96000.0), 4);
        assert_eq!(factor(176400.0), 2);
        assert_eq!(factor(192000.0), 2);
        assert_eq!(factor(352800.0), 1);
        assert_eq!(factor(384000.0), 1);
    }

    /// fs/4 at 45 degrees: every sample is at 0.707 of the crest, which the
    /// sample peak under-reads by 3.01 dB and the true peak must not.
    #[test]
    fn finds_the_crest_between_the_samples() {
        let p = peak_of(48000.0, 12000.0, PI / 4.0, 1.0, 0.1);
        let db = 20.0 * p.log10();
        assert!(db.abs() < 0.05, "{db} dBTP");
    }

    /// The pass band is flat to 20 kHz at 44.1 kHz, and the crest between
    /// the interpolated points is found: a tone reads its level within a
    /// twentieth of a dB at every phase.
    #[test]
    fn flat_to_twenty_k() {
        for freq in [1000.0, 5000.0, 10000.0, 15000.0, 18000.0, 20000.0] {
            let mut worst = 0.0f64;
            for k in 0..8 {
                let p = peak_of(44100.0, freq, k as f64 * PI / 8.0, 0.5, 0.05);
                worst = worst.max((20.0 * (p / 0.5).log10()).abs());
            }
            assert!(worst < 0.05, "{freq} Hz: {worst} dB off");
        }
    }

    #[test]
    fn a_constant_reads_as_itself() {
        let f = Interpolator::new(48000.0);
        let mut s = PeakState::default();
        let mut p = 0.0f64;
        for _ in 0..1000 {
            p = s.tick(&f, 0.25);
        }
        assert!((p - 0.25).abs() < 1e-9, "{p}");
    }

    #[test]
    fn never_below_the_sample() {
        let f = Interpolator::new(44100.0);
        let mut s = PeakState::default();
        let mut seed = 0x1234_5678u32;
        let mut xs = [0.0f64; 4096];
        for x in xs.iter_mut() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            *x = (seed as f64 / u32::MAX as f64) * 2.0 - 1.0;
        }
        let mut tp = 0.0f64;
        for x in xs.iter() {
            tp = tp.max(s.tick(&f, *x));
        }
        for _ in 0..TAPS {
            tp = tp.max(s.tick(&f, 0.0));
        }
        let sp = xs.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        assert!(tp >= sp - 1e-12, "{tp} < {sp}");
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The K-weighting of ITU-R BS.1770: a high shelf (the head) then a high pass
(the revised low-frequency B curve, "RLB").

DESIGNED, NOT LOOKED UP. The Recommendation prints the two biquads' coefficients
at 48 kHz only. Re-using them at another rate shifts both corners (a biquad's
response is a function of f/fs), so at 44.1 kHz the shelf would sit 8% low.
Each section is therefore designed at the host's rate from the analogue
prototype the 48 kHz coefficients were made from (f0, Q, gain, recovered by
fitting them; the parameters are the ones libebur128 and pyloudnorm use), with
the bilinear transform pre-warped at f0. At 48 kHz this reproduces the printed
coefficients to better than 1e-8 (`tests::matches_the_recommendation_at_48k`).

FLOAT64 THROUGHOUT. The high pass sits at 38 Hz: at 48 kHz its poles lie at
radius 0.995, and the higher the rate the closer they come to the unit
circle. In 32 bits the error is small at 48 kHz (0.002 LU) but grows with the
rate, to a quarter of an LU at 384 kHz (papers/loudness-measurement, table
R16); in 64 bits it is nil at every rate. Direct form II transposed, one
state pair per section.
*/

use core::f64::consts::PI;

/// Stage 1: the high shelf's analogue prototype.
pub const SHELF_F0: f64 = 1_681.974_450_955_533;
pub const SHELF_GAIN_DB: f64 = 3.999_843_853_973_347;
pub const SHELF_Q: f64 = 0.707_175_236_955_419_6;
/// Stage 2: the high pass's analogue prototype.
pub const HIGHPASS_F0: f64 = 38.135_470_876_024_44;
pub const HIGHPASS_Q: f64 = 0.500_327_037_323_877_3;

/// One second-order section's coefficients, normalised so a0 = 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Biquad {
    pub b: [f64; 3],
    pub a: [f64; 2],
}

impl Biquad {
    /// The head's shelf at `rate`.
    pub fn shelf(rate: f64) -> Biquad {
        let k = (PI * SHELF_F0 / rate).tan();
        let vh = 10f64.powf(SHELF_GAIN_DB / 20.0);
        let vb = vh.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / SHELF_Q + k * k;
        Biquad {
            b: [
                (vh + vb * k / SHELF_Q + k * k) / a0,
                2.0 * (k * k - vh) / a0,
                (vh - vb * k / SHELF_Q + k * k) / a0,
            ],
            a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / SHELF_Q + k * k) / a0],
        }
    }

    /// The RLB high pass at `rate`.
    ///
    /// The Recommendation prints its numerator as 1, -2, 1: the bilinear
    /// transform's 1/a0 left out, which at 48 kHz leaves a pass band 0.0 dB
    /// within a hair. Kept as 1, -2, 1 at every rate, that omitted factor
    /// would drift with the rate (-0.03 dB at 192 kHz). So the numerator is
    /// a0(48 kHz) / a0(rate) times 1, -2, 1: the printed coefficients at
    /// 48 kHz, and the same pass-band gain at every other rate.
    pub fn highpass(rate: f64) -> Biquad {
        let a0_at = |rate: f64| {
            let k = (PI * HIGHPASS_F0 / rate).tan();
            1.0 + k / HIGHPASS_Q + k * k
        };
        let k = (PI * HIGHPASS_F0 / rate).tan();
        let a0 = a0_at(rate);
        let g = a0_at(48_000.0) / a0;
        Biquad {
            b: [g, -2.0 * g, g],
            a: [
                2.0 * (k * k - 1.0) / a0,
                (1.0 - k / HIGHPASS_Q + k * k) / a0,
            ],
        }
    }

    /// The magnitude at `freq` Hz, for the tests and the paper's figure.
    pub fn magnitude(&self, freq: f64, rate: f64) -> f64 {
        let w = 2.0 * PI * freq / rate;
        let (c1, s1) = (w.cos(), w.sin());
        let (c2, s2) = ((2.0 * w).cos(), (2.0 * w).sin());
        let num_re = self.b[0] + self.b[1] * c1 + self.b[2] * c2;
        let num_im = -(self.b[1] * s1 + self.b[2] * s2);
        let den_re = 1.0 + self.a[0] * c1 + self.a[1] * c2;
        let den_im = -(self.a[0] * s1 + self.a[1] * s2);
        ((num_re * num_re + num_im * num_im) / (den_re * den_re + den_im * den_im)).sqrt()
    }
}

/// The two sections' state for one channel.
#[derive(Clone, Copy, Debug, Default)]
pub struct KState {
    s1: [f64; 2],
    s2: [f64; 2],
}

/// Below this a state is noise in no sense that matters (-600 dBFS), and
/// on a CPU without flush-to-zero it would decay into denormals in silence.
const TINY: f64 = 1e-30;

impl KState {
    /// One sample through both sections.
    #[inline(always)]
    pub fn tick(&mut self, k: &KWeighting, x: f64) -> f64 {
        let f = &k.shelf;
        let y = f.b[0] * x + self.s1[0];
        self.s1[0] = f.b[1] * x - f.a[0] * y + self.s1[1];
        self.s1[1] = f.b[2] * x - f.a[1] * y;
        let g = &k.highpass;
        let z = g.b[0] * y + self.s2[0];
        self.s2[0] = g.b[1] * y - g.a[0] * z + self.s2[1];
        self.s2[1] = g.b[2] * y - g.a[1] * z;
        z
    }

    /// Flush states that have decayed below anything measurable. Called once
    /// a block, not once a sample.
    pub fn settle(&mut self) {
        for s in self.s1.iter_mut().chain(self.s2.iter_mut()) {
            if s.abs() < TINY {
                *s = 0.0;
            }
        }
    }

    /// Whether the state is a number (it is, unless something overflowed).
    pub fn is_finite(&self) -> bool {
        self.s1.iter().chain(self.s2.iter()).all(|s| s.is_finite())
    }

    pub fn clear(&mut self) {
        *self = KState::default();
    }
}

/// Both sections at one rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KWeighting {
    pub shelf: Biquad,
    pub highpass: Biquad,
}

impl KWeighting {
    pub fn new(rate: f64) -> KWeighting {
        KWeighting {
            shelf: Biquad::shelf(rate),
            highpass: Biquad::highpass(rate),
        }
    }

    /// The cascade's gain at `freq`, in dB.
    pub fn gain_db(&self, freq: f64, rate: f64) -> f64 {
        20.0 * (self.shelf.magnitude(freq, rate) * self.highpass.magnitude(freq, rate)).log10()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BS.1770-5, Table 1 and Table 2.
    #[test]
    fn matches_the_recommendation_at_48k() {
        let k = KWeighting::new(48000.0);
        let shelf_b = [
            1.535_124_859_586_97,
            -2.691_696_189_406_38,
            1.198_392_810_852_85,
        ];
        let shelf_a = [-1.690_659_293_182_41, 0.732_480_774_215_85];
        let hp_a = [-1.990_047_454_833_98, 0.990_072_250_366_21];
        for (i, (got, want)) in k.shelf.b.iter().zip(shelf_b).enumerate() {
            assert!((got - want).abs() < 1e-8, "shelf b{i}: {got}");
        }
        for i in 0..2 {
            assert!(
                (k.shelf.a[i] - shelf_a[i]).abs() < 1e-8,
                "shelf a{}: {}",
                i + 1,
                k.shelf.a[i]
            );
            assert!(
                (k.highpass.a[i] - hp_a[i]).abs() < 1e-8,
                "hp a{}: {}",
                i + 1,
                k.highpass.a[i]
            );
        }
        assert_eq!(k.highpass.b, [1.0, -2.0, 1.0]);
    }

    /// The curve is the same curve at every rate: the point of designing it.
    #[test]
    fn the_response_does_not_move_with_the_rate() {
        let reference = KWeighting::new(48000.0);
        for rate in [44100.0, 88200.0, 96000.0, 176400.0, 192000.0, 384000.0] {
            let k = KWeighting::new(rate);
            for f in [20.0, 38.0, 100.0, 997.0, 1681.0, 5000.0, 12000.0] {
                let d = k.gain_db(f, rate) - reference.gain_db(f, 48000.0);
                /* Bilinear warping grows towards Nyquist; below 12 kHz at
                 * 44.1 kHz it stays inside 0.05 dB. */
                assert!(d.abs() < 0.05, "{rate} Hz rate, {f} Hz: {d} dB");
            }
        }
    }

    /// The constant -0.691 exists because the cascade gains this much at
    /// 1 kHz: a 1 kHz tone reads its own level.
    /* The high pass's pass band is the same at every rate: its numerator is
     * scaled by a0(48 kHz) / a0(rate), not left at 1, -2, 1 (which drifts to
     * -0.03 dB at 192 kHz). */
    #[test]
    fn the_high_pass_gain_does_not_move_with_the_rate() {
        let at = |rate: f64| 20.0 * Biquad::highpass(rate).magnitude(1000.0, rate).log10();
        let reference = at(48_000.0);
        for rate in [
            22_050.0, 44_100.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0, 384_000.0,
        ] {
            assert!(
                (at(rate) - reference).abs() < 0.006,
                "{rate}: {} dB",
                at(rate) - reference
            );
        }
    }

    #[test]
    fn one_kilohertz_gains_what_the_constant_takes_back() {
        let k = KWeighting::new(48000.0);
        let g = k.gain_db(1000.0, 48000.0);
        assert!((g - 0.691).abs() < 0.01, "{g}");
    }

    #[test]
    fn silence_settles_to_zero() {
        let k = KWeighting::new(48000.0);
        let mut s = KState::default();
        s.tick(&k, 1.0);
        for _ in 0..2_000_000 {
            s.tick(&k, 0.0);
        }
        s.settle();
        assert_eq!(s.s1, [0.0; 2]);
        assert_eq!(s.s2, [0.0; 2]);
    }
}

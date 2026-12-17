// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
A channel's stereo stream, cut into 100 ms feature blocks.

THE SAMPLE-LEVEL HALF IS HERE: peaks, clip runs, the sums the DC offset, the
level and the correlation are read from, and the runs of digital zero a
dropout is. The rest of a block -- the meter's momentary, short-term and true
peak, the mono sum's short-term, the per-band level -- is filled in by
`analysis`, which owns the meters and the analyzer and closes each block at
the meter's own 100 ms hop, so both describe the same samples.

Everything is accumulated in f64: a 100 ms block at 192 kHz is 19 200
products, and the correlation of a near-silent pair is a ratio of two small
sums.
*/

use crate::BANDS;

/// Feature blocks a second: one per loudness gating hop (ni-loudness's HOP).
pub const BLOCKS_PER_S: u32 = 10;
/// A sample at or above this magnitude is a clipped one.
pub const CLIP_LEVEL: f32 = 0.999;
/// A run of zeros is a dropout only after signal above this (-40 dBFS).
pub const ZERO_ARM_LEVEL: f32 = 0.01;
/// ... within this long before the run began: a sine's last sample before a
/// gap may sit near its zero crossing, so "the sample before" is not enough.
pub const ZERO_ARM_HOLD_S: f64 = 0.010;
/// Below this mean power (-70 dBFS) on either side there is no correlation
/// to speak of, and a block reports none.
pub const CORRELATION_FLOOR: f64 = 1e-7;

/// One 100 ms block of one channel.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    /// Session seconds of its first sample and just past its last.
    pub t_start: f64,
    pub t_end: f64,
    pub rate: f64,
    pub frames: u32,
    /// The highest |sample| on either side, linear.
    pub sample_peak: f32,
    /// The longest run of consecutive clipped samples on one side; a run
    /// that crosses into this block from the last counts in full.
    pub clip_run: u32,
    pub sum_l: f64,
    pub sum_r: f64,
    pub sum_ll: f64,
    pub sum_rr: f64,
    pub sum_lr: f64,
    /// The longest run of exact zeros (both sides) that ended in this block
    /// and began within [`ZERO_ARM_HOLD_S`] of signal above
    /// [`ZERO_ARM_LEVEL`]: a hole, not an ending. Frames.
    pub zero_gap: u32,
    /// Frames the bus reported lost while this block was read.
    pub dropped: u64,
    /// The stereo meter's readings at the block's end, LUFS, and its true
    /// peak inside the block, dBTP.
    pub momentary: f64,
    pub short_term: f64,
    pub true_peak: f64,
    /// The integrated loudness so far, LUFS, and how long it has measured, s.
    pub integrated: f64,
    pub measured_s: f64,
    /// The mono sum's short-term loudness, LUFS.
    pub mono_short_term: f64,
    /// Each band's level over the block, dB (the spectrogram's columns
    /// averaged in power); meaningful only when `bands_valid`.
    pub bands: [f32; BANDS],
    pub bands_valid: bool,
}

impl Block {
    pub fn empty(rate: f64, t_start: f64) -> Block {
        let none = f64::NEG_INFINITY;
        Block {
            t_start,
            t_end: t_start,
            rate,
            frames: 0,
            sample_peak: 0.0,
            clip_run: 0,
            sum_l: 0.0,
            sum_r: 0.0,
            sum_ll: 0.0,
            sum_rr: 0.0,
            sum_lr: 0.0,
            zero_gap: 0,
            dropped: 0,
            momentary: none,
            short_term: none,
            true_peak: none,
            integrated: none,
            measured_s: 0.0,
            mono_short_term: none,
            bands: [f32::NEG_INFINITY; BANDS],
            bands_valid: false,
        }
    }

    /// Each side's mean, the DC offset.
    pub fn dc(&self) -> [f64; 2] {
        if self.frames == 0 {
            return [0.0; 2];
        }
        let n = f64::from(self.frames);
        [self.sum_l / n, self.sum_r / n]
    }

    /// The RMS over both sides, linear.
    pub fn rms(&self) -> f64 {
        if self.frames == 0 {
            return 0.0;
        }
        ((self.sum_ll + self.sum_rr) / (2.0 * f64::from(self.frames))).sqrt()
    }

    /// The correlation of left and right, -1..=1; `None` when either side is
    /// below [`CORRELATION_FLOOR`].
    pub fn correlation(&self) -> Option<f64> {
        correlation(self.sum_ll, self.sum_rr, self.sum_lr, self.frames as f64)
    }

    /// The sample peak, dBFS.
    pub fn peak_db(&self) -> f64 {
        crate::amp_db(f64::from(self.sample_peak))
    }

    /// The zero gap, seconds.
    pub fn gap_s(&self) -> f64 {
        f64::from(self.zero_gap) / self.rate
    }

    /// The lost frames, seconds.
    pub fn dropped_s(&self) -> f64 {
        self.dropped as f64 / self.rate
    }
}

/// The correlation from the sums of squares and products over `frames`.
pub fn correlation(ll: f64, rr: f64, lr: f64, frames: f64) -> Option<f64> {
    if frames <= 0.0 || ll / frames < CORRELATION_FLOOR || rr / frames < CORRELATION_FLOOR {
        return None;
    }
    Some((lr / (ll * rr).sqrt()).clamp(-1.0, 1.0))
}

/// The sample-level accumulator. `push` the block's samples, then `take` it.
pub struct Features {
    open: Block,
    clip: [u32; 2],
    zeros: u32,
    armed: bool,
    since_loud: u64,
    hold: u64,
}

impl Features {
    pub fn new(rate: f64) -> Features {
        Features {
            open: Block::empty(rate, 0.0),
            clip: [0; 2],
            zeros: 0,
            armed: false,
            since_loud: u64::MAX,
            hold: (ZERO_ARM_HOLD_S * rate).round() as u64,
        }
    }

    /// Start over at `rate`, forgetting every run.
    pub fn reset(&mut self, rate: f64) {
        *self = Features::new(rate);
    }

    /// The block being filled.
    pub fn open(&mut self) -> &mut Block {
        &mut self.open
    }

    /// Accumulate one piece of the open block: two sides, the same length,
    /// finite.
    pub fn push(&mut self, left: &[f32], right: &[f32]) {
        let b = &mut self.open;
        for (&l, &r) in left.iter().zip(right) {
            let (al, ar) = (l.abs(), r.abs());
            let peak = al.max(ar);
            b.sample_peak = b.sample_peak.max(peak);
            for (run, a) in self.clip.iter_mut().zip([al, ar]) {
                if a >= CLIP_LEVEL {
                    *run += 1;
                    b.clip_run = b.clip_run.max(*run);
                } else {
                    *run = 0;
                }
            }
            let (l64, r64) = (f64::from(l), f64::from(r));
            b.sum_l += l64;
            b.sum_r += r64;
            b.sum_ll += l64 * l64;
            b.sum_rr += r64 * r64;
            b.sum_lr += l64 * r64;

            if l == 0.0 && r == 0.0 {
                if self.zeros == 0 {
                    self.armed = self.since_loud <= self.hold;
                }
                self.zeros = self.zeros.saturating_add(1);
            } else {
                if self.zeros > 0 && self.armed {
                    b.zero_gap = b.zero_gap.max(self.zeros);
                }
                self.zeros = 0;
            }
            if peak > ZERO_ARM_LEVEL {
                self.since_loud = 0;
            } else {
                self.since_loud = self.since_loud.saturating_add(1);
            }
            b.frames += 1;
        }
    }

    /// Close the open block, ending at `t_end`, and open the next there.
    /// Runs carry over: a clip or a zero run does not end at a boundary.
    pub fn take(&mut self, t_end: f64) -> Block {
        let rate = self.open.rate;
        let mut done = core::mem::replace(&mut self.open, Block::empty(rate, t_end));
        done.t_end = t_end;
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_run_crosses_a_block_boundary() {
        let mut f = Features::new(48_000.0);
        f.push(&[0.5, 1.0, 1.0], &[0.0; 3]);
        let a = f.take(0.1);
        assert_eq!(a.clip_run, 2);
        f.push(&[1.0, 0.2], &[0.0; 2]);
        let b = f.take(0.2);
        assert_eq!(
            b.clip_run, 3,
            "the run that began in the last block counts in full"
        );
        assert_eq!(b.t_start, 0.1);
        assert_eq!(b.frames, 2);
    }

    #[test]
    fn a_gap_counts_only_after_signal_and_once_it_ends() {
        let rate = 1000.0; // a 10-sample hold
        let mut f = Features::new(rate);
        let mut l = vec![0.5f32; 5];
        l.extend([0.0; 8]);
        f.push(&l, &l.clone());
        assert_eq!(f.take(0.1).zero_gap, 0, "a gap still open is not one yet");
        f.push(&[0.3], &[0.3]);
        assert_eq!(f.take(0.2).zero_gap, 8);

        /* Zeros from the start were never armed: silence, not a hole. */
        let mut g = Features::new(rate);
        g.push(&[0.0; 20], &[0.0; 20]);
        g.push(&[0.5], &[0.5]);
        assert_eq!(g.take(0.1).zero_gap, 0);

        /* Quiet signal before the run does not arm it. */
        let mut h = Features::new(rate);
        h.push(&[0.001; 4], &[0.001; 4]);
        h.push(&[0.0; 6], &[0.0; 6]);
        h.push(&[0.001], &[0.001]);
        assert_eq!(h.take(0.1).zero_gap, 0);
    }

    #[test]
    fn dc_rms_and_correlation() {
        let mut f = Features::new(48_000.0);
        let l: Vec<f32> = (0..4800)
            .map(|i| (i as f32 * core::f32::consts::TAU / 120.0).sin() * 0.5 + 0.01)
            .collect();
        let r: Vec<f32> = l.iter().map(|x| -x).collect();
        f.push(&l, &r);
        let b = f.take(0.1);
        assert!((b.dc()[0] - 0.01).abs() < 1e-3);
        assert!((b.dc()[1] + 0.01).abs() < 1e-3);
        assert!((b.correlation().unwrap() + 1.0).abs() < 1e-9);
        assert!((b.rms() - 0.3537).abs() < 0.01);
        assert!((b.peak_db() + 5.85).abs() < 0.2);
        assert_eq!(b.gap_s(), 0.0);
        assert_eq!(b.dropped_s(), 0.0);

        let silent = Block::empty(48_000.0, 0.0);
        assert!(silent.correlation().is_none());
        assert_eq!(silent.dc(), [0.0; 2]);
        assert_eq!(silent.rms(), 0.0);
        f.reset(44_100.0);
        assert_eq!(f.open().rate, 44_100.0);
    }
}

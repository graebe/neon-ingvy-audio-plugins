// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The meter: every channel through the K-weighting and the true-peak
interpolator, the weighted energies into 10 ms sub-blocks, and every reading
from those.

THE SUB-BLOCK IS THE UNIT, AND IT IS 10 ms. BS.1770's gating blocks are
400 ms long and start every 100 ms (75 % overlap); EBU Tech 3341's momentary
window is the same 400 ms and its short-term window 3 s. All three are whole
numbers of 10 ms sub-blocks, so the meter keeps the last 300 sub-blocks'
energy SUMS and sample COUNTS, and every window is a sum over the newest 40 or
300 of them divided by their samples.

WHY 10 ms AND NOT THE GATING HOP OF 100 ms. The gate is defined on blocks
every 100 ms, and every tenth sub-block feeds it exactly those. But the
momentary and short-term windows SLIDE (Tech 3341), and their maxima are
readings in their own right: on a 100 ms grid a 400 ms burst that starts
20 ms off the grid is never wholly inside one window, and Max M under-reads it
by 0.22 LU; at the worst offset, 50 ms, by 0.58 LU (Tech 3341 case 13 allows
0.1). On a 10 ms grid the worst misalignment is 5 ms, 0.05 LU. Nothing is ever re-filtered or re-summed, and the result does
not depend on how a host cuts its blocks: a sub-block ends on the sample its
boundary falls on, whatever block that sample arrives in
(`tests::block_size_does_not_matter`).

A sub-block's boundary is `round(k * rate / 10)` samples from the start, so a
rate that is not a multiple of 10 Hz (11025 Hz, say) still makes 100 ms
windows on average, a sample longer or shorter each; the energies are
divided by the true sample counts, so nothing is biased by it.

WHEN A WINDOW IS NOT YET FULL its reading is absent, not a guess: Momentary
appears 400 ms after a reset, Short-term after 3 s. A meter that showed a
partial window would read a 100 ms burst as 6 dB louder than it is.

ONE THREAD, NO ALLOCATION after `new` (`tests/no_alloc.rs`).
*/

use crate::histogram::{lufs, Edge, Histogram};
use crate::kweight::{KState, KWeighting};
use crate::truepeak::{Interpolator, PeakState, TAPS};

/// The most channels the meter measures (7.1.4 and some room to spare).
pub const MAX_CHANNELS: usize = 16;
/// Sub-blocks per second.
pub const SUBBLOCKS_PER_SECOND: u32 = 100;
/// Sub-blocks per gating hop (100 ms): the gates, the loudness range and the
/// history are fed once every this many.
pub const HOP: u64 = 10;
/// The momentary window, in sub-blocks.
pub const MOMENTARY: usize = 40;
/// The short-term window, in sub-blocks.
pub const SHORT_TERM: usize = 300;
/// Integrated loudness's relative gate, in LU (BS.1770).
pub const INTEGRATED_GATE: f64 = -10.0;
/// Loudness range's relative gate, in LU (EBU Tech 3342).
pub const RANGE_GATE: f64 = -20.0;
/// Loudness range's percentiles (EBU Tech 3342).
pub const RANGE_LOW: f64 = 0.10;
pub const RANGE_HIGH: f64 = 0.95;

/// Decibels of a linear magnitude; minus infinity for silence.
#[inline]
pub fn db(x: f64) -> f64 {
    if x > 0.0 {
        20.0 * x.log10()
    } else {
        f64::NEG_INFINITY
    }
}

/// A peak over a loudness, LU; absent when either is.
#[inline]
fn ratio(peak: f64, loudness: f64) -> f64 {
    if peak.is_finite() && loudness.is_finite() {
        peak - loudness
    } else {
        f64::NEG_INFINITY
    }
}

/// One gating hop (100 ms), as the history draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    /// Where it ends, in seconds of measured time since the reset.
    pub time: f64,
    /// The windows ending with it; minus infinity before they are full or in
    /// silence.
    pub momentary: f64,
    pub short_term: f64,
    /// The integrated loudness so far.
    pub integrated: f64,
    /// The highest true peak and sample peak inside the hop, over every
    /// channel, in dBTP and dBFS.
    pub true_peak: f64,
    pub sample_peak: f64,
}

/// What the host's transport says, as the meter needs it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Transport {
    /// The host reports no transport: always measure.
    Unknown,
    Playing,
    Stopped,
    /// The processing is bypassed: never measured, and not a transport change.
    Bypassed,
}

/// The meter.
pub struct Meter {
    rate: f64,
    kweighting: KWeighting,
    interpolator: Interpolator,
    channels: usize,
    weights: [f64; MAX_CHANNELS],
    kstate: [KState; MAX_CHANNELS],
    peak: [PeakState; MAX_CHANNELS],

    /* The open sub-block, and the open hop's peaks. */
    hop_true_peak: [f64; MAX_CHANNELS],
    hop_sample_peak: f64,
    open_energy: f64,
    open_samples: u32,
    open_true_peak: [f64; MAX_CHANNELS],
    open_sample_peak: f64,
    /// Samples since the reset, and the sub-blocks closed.
    samples: u64,
    ticks: u64,
    next_boundary: u64,

    /* The last SHORT_TERM sub-blocks, newest at `ring_pos - 1`. */
    ring_energy: [f64; SHORT_TERM],
    ring_samples: [u32; SHORT_TERM],
    ring_true_peak: [f64; SHORT_TERM],
    ring_pos: usize,
    ring_len: usize,

    /* The readings. */
    momentary: f64,
    short_term: f64,
    momentary_max: f64,
    short_term_max: f64,
    integrated: f64,
    range: Option<(f64, f64)>,
    true_peak_max: [f64; MAX_CHANNELS],
    true_peak_recent: [f64; MAX_CHANNELS],
    sample_peak_max: f64,

    integrated_blocks: Histogram,
    range_blocks: Histogram,

    /// Bumped by every reset, so a reader can tell a new measurement from
    /// the same one read again.
    epoch: u32,

    /* How measuring follows the transport. */
    while_playing: bool,
    reset_on_play: bool,
    was_playing: bool,
    measuring: bool,

    /// Samples still to come after a cold start whose interpolated points are
    /// not trusted (the interpolator's window still holds the zeros it
    /// started from, and their step would ring as a false peak).
    warmup: usize,
    /// Samples that were not numbers (NaN, infinite) since the reset, read
    /// as silence.
    invalid: u64,
}

impl Meter {
    /// A stereo meter at `rate`. Allocates (the two histograms): construction
    /// only.
    pub fn new(rate: f64) -> Meter {
        let mut m = Meter {
            rate,
            kweighting: KWeighting::new(rate),
            interpolator: Interpolator::new(rate),
            channels: 2,
            weights: [1.0; MAX_CHANNELS],
            kstate: [KState::default(); MAX_CHANNELS],
            peak: core::array::from_fn(|_| PeakState::default()),
            hop_true_peak: [0.0; MAX_CHANNELS],
            hop_sample_peak: 0.0,
            open_energy: 0.0,
            open_samples: 0,
            open_true_peak: [0.0; MAX_CHANNELS],
            open_sample_peak: 0.0,
            samples: 0,
            ticks: 0,
            next_boundary: 0,
            ring_energy: [0.0; SHORT_TERM],
            ring_samples: [0; SHORT_TERM],
            ring_true_peak: [0.0; SHORT_TERM],
            ring_pos: 0,
            ring_len: 0,
            momentary: f64::NEG_INFINITY,
            short_term: f64::NEG_INFINITY,
            momentary_max: f64::NEG_INFINITY,
            short_term_max: f64::NEG_INFINITY,
            integrated: f64::NEG_INFINITY,
            range: None,
            true_peak_max: [0.0; MAX_CHANNELS],
            true_peak_recent: [0.0; MAX_CHANNELS],
            sample_peak_max: 0.0,
            integrated_blocks: Histogram::new(),
            range_blocks: Histogram::with_edge(Edge::AtOrAbove),
            epoch: 0,
            while_playing: false,
            reset_on_play: false,
            was_playing: false,
            measuring: true,
            warmup: 0,
            invalid: 0,
        };
        m.reset();
        m
    }

    /// Everything measured so far is forgotten.
    ///
    /// THE FILTERS ARE NOT. Their state is the signal's recent past, which a
    /// reset does not change: cleared, the next sample would be a step from
    /// zero, and its ringing in the interpolator a true peak up to a dB above
    /// the signal's -- kept in the maximum, a false over on every Reset
    /// pressed while music plays.
    pub fn reset(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.invalid = 0;
        self.hop_true_peak = [0.0; MAX_CHANNELS];
        self.hop_sample_peak = 0.0;
        self.open_energy = 0.0;
        self.open_samples = 0;
        self.open_true_peak = [0.0; MAX_CHANNELS];
        self.open_sample_peak = 0.0;
        self.samples = 0;
        self.ticks = 0;
        self.next_boundary = self.boundary(1);
        self.ring_energy = [0.0; SHORT_TERM];
        self.ring_samples = [0; SHORT_TERM];
        self.ring_true_peak = [0.0; SHORT_TERM];
        self.ring_pos = 0;
        self.ring_len = 0;
        self.momentary = f64::NEG_INFINITY;
        self.short_term = f64::NEG_INFINITY;
        self.momentary_max = f64::NEG_INFINITY;
        self.short_term_max = f64::NEG_INFINITY;
        self.integrated = f64::NEG_INFINITY;
        self.range = None;
        self.true_peak_max = [0.0; MAX_CHANNELS];
        self.true_peak_recent = [0.0; MAX_CHANNELS];
        self.sample_peak_max = 0.0;
        self.integrated_blocks.clear();
        self.range_blocks.clear();
    }

    /// The host's rate changed: every filter is designed again, and the
    /// measurement starts over -- its windows were counted in the old rate's
    /// samples. Allocation-free.
    pub fn set_sample_rate(&mut self, rate: f64) {
        if rate == self.rate {
            return;
        }
        self.rate = rate;
        self.kweighting = KWeighting::new(rate);
        self.interpolator = Interpolator::new(rate);
        self.cold();
        self.reset();
    }

    /// The filters' state belongs to another rate or layout: start them from
    /// rest, and trust no interpolated point until the interpolator's window
    /// holds only real samples.
    fn cold(&mut self) {
        for k in self.kstate.iter_mut() {
            k.clear();
        }
        for p in self.peak.iter_mut() {
            p.clear();
        }
        self.warmup = TAPS;
    }

    pub fn sample_rate(&self) -> f64 {
        self.rate
    }

    /// The channels and their BS.1770 weights; at most [`MAX_CHANNELS`]. A
    /// change of layout starts the measurement over.
    pub fn set_weights(&mut self, weights: &[f64]) {
        let n = weights.len().min(MAX_CHANNELS);
        let mut next = [1.0; MAX_CHANNELS];
        next[..n].copy_from_slice(&weights[..n]);
        if n == self.channels && next[..n] == self.weights[..n] {
            return;
        }
        self.channels = n;
        self.weights = next;
        self.cold();
        self.reset();
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn weight(&self, channel: usize) -> f64 {
        self.weights[channel]
    }

    /// Measure only while the host plays, and/or start over whenever it
    /// starts playing.
    pub fn set_transport_rules(&mut self, while_playing: bool, reset_on_play: bool) {
        self.while_playing = while_playing;
        self.reset_on_play = reset_on_play;
    }

    /// The top of a block: whether this block is measured.
    pub fn begin_block(&mut self, transport: Transport) -> bool {
        if transport == Transport::Bypassed {
            self.measuring = false;
            return false;
        }
        let playing = transport != Transport::Stopped;
        let started = transport == Transport::Playing && !self.was_playing;
        self.was_playing = transport == Transport::Playing;
        if started && self.reset_on_play {
            self.reset();
        }
        self.measuring = playing || !self.while_playing;
        self.measuring
    }

    /// Samples that were not numbers since the reset, read as silence.
    pub fn invalid(&self) -> u64 {
        self.invalid
    }

    /// Whether the last block was measured.
    pub fn measuring(&self) -> bool {
        self.measuring
    }

    /// Sub-block `k`'s end, in samples from the reset.
    fn boundary(&self, k: u64) -> u64 {
        ((k as f64) * self.rate / f64::from(SUBBLOCKS_PER_SECOND)).round() as u64
    }

    /// One block: `inputs[c]` is channel c's samples, all the same length.
    /// Channels past the layout's are ignored; missing ones are silence.
    /// Every sub-block that closes inside it is handed to `on_tick`.
    ///
    /// A block that is not measured still runs through the filters (see
    /// [`Meter::follow`]). A sample that is not a number is read as silence
    /// and counted ([`Meter::invalid`]): one NaN in a filter's state would
    /// otherwise silence every reading for good.
    pub fn process(&mut self, inputs: &[&[f32]], mut on_tick: impl FnMut(&Tick)) {
        let frames = inputs.iter().map(|c| c.len()).min().unwrap_or(0);
        let channels = self.channels.min(inputs.len());
        if !self.measuring {
            self.follow(inputs, channels, frames);
            return;
        }
        let warmup = self.warmup;
        let mut start = 0usize;
        while start < frames {
            let left = (self.next_boundary - self.samples) as usize;
            let end = frames.min(start + left);
            for (c, input) in inputs.iter().enumerate().take(channels) {
                let k = &self.kweighting;
                let state = &mut self.kstate[c];
                let peak = &mut self.peak[c];
                let mut sum = 0.0f64;
                let mut tp = self.open_true_peak[c];
                let mut sp = self.open_sample_peak;
                let mut invalid = 0u64;
                for (i, &x) in input[start..end].iter().enumerate() {
                    let x = if x.is_finite() {
                        f64::from(x)
                    } else {
                        invalid += 1;
                        0.0
                    };
                    let y = state.tick(k, x);
                    sum += y * y;
                    /* The sample itself always counts: the interpolator
                     * reports it TAPS/2 samples late, and a block's last
                     * samples would otherwise wait for the next one. */
                    let between = peak.tick(&self.interpolator, x);
                    let ax = x.abs();
                    tp = tp.max(if start + i < warmup {
                        ax
                    } else {
                        between.max(ax)
                    });
                    sp = sp.max(ax);
                }
                self.invalid += invalid;
                self.open_true_peak[c] = tp;
                self.open_sample_peak = sp;
                self.open_energy += self.weights[c] * sum;
            }
            let n = end - start;
            self.open_samples += n as u32;
            self.samples += n as u64;
            start = end;
            if self.samples == self.next_boundary {
                if let Some(tick) = self.close() {
                    on_tick(&tick);
                }
            }
        }
        self.settle(channels, frames);
    }

    /// A block that is not measured -- paused by the transport, or bypassed
    /// -- still runs through the filters, and nothing is accumulated. Frozen
    /// instead, they would splice the audio after the pause onto the audio
    /// before it, and the step between the two would read as a true peak
    /// that was never in the signal.
    fn follow(&mut self, inputs: &[&[f32]], channels: usize, frames: usize) {
        for (c, input) in inputs.iter().enumerate().take(channels) {
            let k = &self.kweighting;
            let state = &mut self.kstate[c];
            let peak = &mut self.peak[c];
            for &x in &input[..frames] {
                let x = if x.is_finite() { f64::from(x) } else { 0.0 };
                state.tick(k, x);
                peak.tick(&self.interpolator, x);
            }
        }
        self.settle(channels, frames);
    }

    /// The end of a block: decayed states flushed, a state that is no longer
    /// a number (only reachable through overflow) started afresh.
    fn settle(&mut self, channels: usize, frames: usize) {
        for c in 0..channels {
            if !self.kstate[c].is_finite() {
                self.kstate[c].clear();
            }
            self.kstate[c].settle();
        }
        self.warmup = self.warmup.saturating_sub(frames);
    }

    /// Close the open sub-block and update every reading; at the end of a
    /// hop, the gates too, and the hop for the history.
    fn close(&mut self) -> Option<Tick> {
        let tp = self.open_true_peak[..self.channels]
            .iter()
            .fold(0.0f64, |m, &p| m.max(p));
        self.ring_energy[self.ring_pos] = self.open_energy;
        self.ring_samples[self.ring_pos] = self.open_samples;
        self.ring_true_peak[self.ring_pos] = tp;
        self.ring_pos = (self.ring_pos + 1) % SHORT_TERM;
        self.ring_len = (self.ring_len + 1).min(SHORT_TERM);

        for c in 0..self.channels {
            self.hop_true_peak[c] = self.hop_true_peak[c].max(self.open_true_peak[c]);
            self.true_peak_max[c] = self.true_peak_max[c].max(self.open_true_peak[c]);
        }
        self.hop_sample_peak = self.hop_sample_peak.max(self.open_sample_peak);
        self.sample_peak_max = self.sample_peak_max.max(self.open_sample_peak);

        self.open_energy = 0.0;
        self.open_samples = 0;
        self.open_true_peak = [0.0; MAX_CHANNELS];
        self.open_sample_peak = 0.0;
        self.ticks += 1;
        self.next_boundary = self.boundary(self.ticks + 1);

        /* The sliding windows, every sub-block: their maxima are exact to
         * the sub-block. */
        let momentary = self.window(MOMENTARY);
        let short_term = self.window(SHORT_TERM);
        if let Some(z) = momentary {
            self.momentary = lufs(z);
            self.momentary_max = self.momentary_max.max(self.momentary);
        }
        if let Some(z) = short_term {
            self.short_term = lufs(z);
            self.short_term_max = self.short_term_max.max(self.short_term);
        }
        if !self.ticks.is_multiple_of(HOP) {
            return None;
        }

        /* A hop: a gating block is exactly a momentary window ending on it,
         * and the loudness range samples the short-term window at 10 Hz. */
        if let Some(z) = momentary {
            self.integrated_blocks.add(z);
            self.integrated = self
                .integrated_blocks
                .gated_mean(INTEGRATED_GATE)
                .unwrap_or(f64::NEG_INFINITY);
        }
        if let Some(z) = short_term {
            self.range_blocks.add(z);
            self.range = self
                .range_blocks
                .percentiles(RANGE_GATE, RANGE_LOW, RANGE_HIGH);
        }
        let hop_tp = self.hop_true_peak[..self.channels]
            .iter()
            .fold(0.0f64, |m, &p| m.max(p));
        self.true_peak_recent = self.hop_true_peak;
        let tick = Tick {
            time: self.samples as f64 / self.rate,
            momentary: self.momentary,
            short_term: self.short_term,
            integrated: self.integrated,
            true_peak: db(hop_tp),
            sample_peak: db(self.hop_sample_peak),
        };
        self.hop_true_peak = [0.0; MAX_CHANNELS];
        self.hop_sample_peak = 0.0;
        Some(tick)
    }

    /// The mean square over the newest `n` sub-blocks, once there are `n`.
    fn window(&self, n: usize) -> Option<f64> {
        if self.ring_len < n {
            return None;
        }
        let mut z = 0.0;
        let mut samples = 0u64;
        for i in 1..=n {
            let at = (self.ring_pos + SHORT_TERM - i) % SHORT_TERM;
            z += self.ring_energy[at];
            samples += u64::from(self.ring_samples[at]);
        }
        (samples > 0).then(|| z / samples as f64)
    }

    /* ---------------------------------------------------------- readings */

    /// Momentary loudness (400 ms), LUFS.
    pub fn momentary(&self) -> f64 {
        self.momentary
    }
    /// Short-term loudness (3 s), LUFS.
    pub fn short_term(&self) -> f64 {
        self.short_term
    }
    pub fn momentary_max(&self) -> f64 {
        self.momentary_max
    }
    pub fn short_term_max(&self) -> f64 {
        self.short_term_max
    }
    /// Integrated (programme) loudness, LUFS.
    pub fn integrated(&self) -> f64 {
        self.integrated
    }
    /// Loudness range, LU, and its low and high percentiles in LUFS.
    pub fn range(&self) -> Option<(f64, f64, f64)> {
        self.range.map(|(lo, hi)| (hi - lo, lo, hi))
    }
    /// The highest true peak since the reset, over every channel, dBTP.
    pub fn true_peak_max(&self) -> f64 {
        db(self.true_peak_max[..self.channels]
            .iter()
            .fold(0.0f64, |m, &p| m.max(p)))
    }
    /// Channel `c`'s highest true peak since the reset, dBTP.
    pub fn channel_true_peak_max(&self, c: usize) -> f64 {
        db(self.true_peak_max[c])
    }
    /// Channel `c`'s true peak in the last hop (100 ms), dBTP.
    pub fn channel_true_peak(&self, c: usize) -> f64 {
        db(self.true_peak_recent[c])
    }
    /// The highest sample peak since the reset, dBFS.
    pub fn sample_peak_max(&self) -> f64 {
        db(self.sample_peak_max)
    }
    /// The highest true peak in the short-term window, dBTP.
    pub fn true_peak_short_term(&self) -> f64 {
        let n = self.ring_len;
        let mut p = 0.0f64;
        for i in 1..=n {
            p = p.max(self.ring_true_peak[(self.ring_pos + SHORT_TERM - i) % SHORT_TERM]);
        }
        db(p)
    }
    /// Peak to loudness ratio: the highest true peak over the integrated
    /// loudness (AES TD1004), LU.
    /// Absent (minus infinity) until both are measured.
    pub fn plr(&self) -> f64 {
        ratio(self.true_peak_max(), self.integrated)
    }
    /// Peak to short-term loudness ratio: the highest true peak of the last
    /// 3 s over the short-term loudness, LU.
    /// Absent (minus infinity) until both are measured.
    pub fn psr(&self) -> f64 {
        ratio(self.true_peak_short_term(), self.short_term)
    }
    /// Bumped by every reset: a manual one, a play that resets, a new rate
    /// or a new layout.
    pub fn epoch(&self) -> u32 {
        self.epoch
    }
    /// Measured time since the reset, seconds.
    pub fn duration(&self) -> f64 {
        self.samples as f64 / self.rate
    }
    /// The integrated measurement's relative gate, LUFS.
    pub fn integrated_gate(&self) -> f64 {
        self.integrated_blocks
            .gate(INTEGRATED_GATE)
            .unwrap_or(f64::NEG_INFINITY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::PI;

    fn sine(rate: f64, freq: f64, dbfs: f64, seconds: f64) -> Vec<f32> {
        let a = 10f64.powf(dbfs / 20.0);
        (0..(rate * seconds).round() as usize)
            .map(|i| (a * (2.0 * PI * freq * i as f64 / rate).sin()) as f32)
            .collect()
    }

    fn run(m: &mut Meter, ch: &[Vec<f32>], block: usize) -> Vec<Tick> {
        let mut ticks = Vec::new();
        let n = ch[0].len();
        let mut i = 0;
        while i < n {
            let e = (i + block).min(n);
            let slices: Vec<&[f32]> = ch.iter().map(|c| &c[i..e]).collect();
            m.process(&slices, |t| ticks.push(*t));
            i = e;
        }
        ticks
    }

    /* The senior review's findings, each held to its fix. */

    /// C1: a NaN or an infinity is read as silence and counted; the readings
    /// carry on as if it were not there.
    #[test]
    fn a_sample_that_is_not_a_number_is_silence() {
        let clean = sine(48000.0, 997.0, -23.0, 5.0);
        let mut bad = clean.clone();
        bad[1000] = f32::NAN;
        bad[2000] = f32::INFINITY;
        let mut a = Meter::new(48000.0);
        let mut b = Meter::new(48000.0);
        run(&mut a, &[clean.clone(), clean.clone()], 512);
        run(&mut b, &[bad.clone(), bad], 512);
        assert_eq!(b.invalid(), 4);
        assert!(b.momentary().is_finite() && b.short_term().is_finite());
        assert!(
            (b.integrated() - a.integrated()).abs() < 0.05,
            "{} {}",
            b.integrated(),
            a.integrated()
        );
        assert!(b.true_peak_max().is_finite() && b.true_peak_max() < -19.0);
        b.reset();
        assert_eq!(b.invalid(), 0);
    }

    /// M1: a reset while a signal plays reads its true peak, not the ringing
    /// of a step from zero. The first sample after it is the sine's crest.
    #[test]
    fn a_reset_while_playing_reads_no_false_peak() {
        let s = sine(48000.0, 1000.0, -1.0, 1.0);
        let mut m = Meter::new(48000.0);
        let first: Vec<f32> = s[..12].to_vec();
        run(&mut m, &[first.clone(), first], 12);
        m.reset();
        let rest: Vec<f32> = s[12..].to_vec();
        run(&mut m, &[rest.clone(), rest], 512);
        assert!(m.true_peak_max() < -0.99, "{}", m.true_peak_max());
    }

    /// M1: after a cold start (a new rate) the first interpolated points are
    /// not trusted, and the samples still are.
    #[test]
    fn a_cold_start_reads_no_false_peak() {
        let mut m = Meter::new(44100.0);
        m.set_sample_rate(48000.0);
        let s = sine(48000.0, 1000.0, -1.0, 1.0);
        let rest: Vec<f32> = s[12..].to_vec();
        run(&mut m, &[rest.clone(), rest], 512);
        assert!(m.true_peak_max() < -0.99, "{}", m.true_peak_max());
        assert!(m.true_peak_max() > -1.01, "{}", m.true_peak_max());
    }

    /// M2: a pause does not splice the audio after it onto the audio before
    /// it. Stopped on the sine's crest and resumed on its trough, the filters
    /// have followed it through, and its true peak is its own.
    #[test]
    fn a_pause_does_not_splice() {
        let s = sine(48000.0, 1000.0, -6.02, 1.0);
        let mut m = Meter::new(48000.0);
        m.set_transport_rules(true, false);
        let part = |a: usize, b: usize| -> Vec<f32> { s[a..b].to_vec() };
        m.begin_block(Transport::Playing);
        let p = part(0, 13);
        run(&mut m, &[p.clone(), p], 13);
        assert!(!m.begin_block(Transport::Stopped));
        let p = part(13, 36);
        run(&mut m, &[p.clone(), p], 23);
        m.begin_block(Transport::Playing);
        let p = part(36, s.len());
        run(&mut m, &[p.clone(), p], 512);
        assert!(m.true_peak_max() < -6.0, "{}", m.true_peak_max());
    }

    /// M2: a bypass is not measured, and is no transport change: switching
    /// the plugin on again while playing does not start over.
    #[test]
    fn a_bypass_is_not_a_transport_change() {
        let s = sine(48000.0, 1000.0, -20.0, 1.0);
        let mut m = Meter::new(48000.0);
        m.set_transport_rules(true, true);
        m.begin_block(Transport::Playing);
        run(&mut m, &[s.clone(), s.clone()], 512);
        let epoch = m.epoch();
        let measured = m.duration();
        assert!(!m.begin_block(Transport::Bypassed));
        assert!(!m.measuring());
        run(&mut m, &[s.clone(), s.clone()], 512);
        assert_eq!(m.duration(), measured);
        assert!(m.begin_block(Transport::Playing));
        assert_eq!(m.epoch(), epoch);
    }

    /// m3: a block's last sample counts as a peak at once, not TAPS/2
    /// samples later.
    #[test]
    fn the_last_sample_counts_at_once() {
        let mut m = Meter::new(48000.0);
        let mut s = vec![0.0f32; 480];
        s[479] = 0.5;
        run(&mut m, &[s.clone(), s], 480);
        assert!(m.true_peak_max() >= db(0.5) - 1e-9, "{}", m.true_peak_max());
        assert!(m.true_peak_max() >= m.sample_peak_max());
    }

    #[test]
    fn windows_appear_when_full() {
        let mut m = Meter::new(48000.0);
        let s = sine(48000.0, 1000.0, -23.0, 0.35);
        run(&mut m, &[s.clone(), s.clone()], 512);
        assert_eq!(m.momentary(), f64::NEG_INFINITY);
        let s = sine(48000.0, 1000.0, -23.0, 0.1);
        run(&mut m, &[s.clone(), s], 512);
        assert!(m.momentary().is_finite());
        assert_eq!(m.short_term(), f64::NEG_INFINITY);
    }

    #[test]
    fn block_size_does_not_matter() {
        let s = sine(44100.0, 997.0, -18.0, 5.0);
        let mut a = Meter::new(44100.0);
        let mut b = Meter::new(44100.0);
        let ta = run(&mut a, &[s.clone(), s.clone()], 4410);
        let tb = run(&mut b, &[s.clone(), s.clone()], 37);
        assert_eq!(ta.len(), tb.len());
        for (x, y) in ta.iter().zip(&tb) {
            assert!((x.momentary - y.momentary).abs() < 1e-9 || x.momentary == y.momentary);
        }
        assert!((a.integrated() - b.integrated()).abs() < 1e-9);
    }

    #[test]
    fn a_rate_that_is_not_a_multiple_of_ten() {
        let mut m = Meter::new(11025.0);
        let s = sine(11025.0, 1000.0, -23.0, 10.0);
        let ticks = run(&mut m, &[s.clone(), s], 1000);
        assert_eq!(ticks.len(), 100);
        assert!((m.integrated() + 23.0).abs() < 0.1, "{}", m.integrated());
    }

    #[test]
    fn the_lfe_is_not_measured() {
        let mut m = Meter::new(48000.0);
        m.set_weights(&[1.0, 1.0, 1.0, 0.0, 1.41, 1.41]);
        let s = sine(48000.0, 1000.0, -20.0, 2.0);
        let z = vec![0.0f32; s.len()];
        run(
            &mut m,
            &[z.clone(), z.clone(), z.clone(), s, z.clone(), z],
            480,
        );
        assert_eq!(m.integrated(), f64::NEG_INFINITY);
    }

    #[test]
    fn transport_rules() {
        let mut m = Meter::new(48000.0);
        m.set_transport_rules(true, true);
        assert!(!m.begin_block(Transport::Stopped));
        let s = sine(48000.0, 1000.0, -20.0, 1.0);
        run(&mut m, &[s.clone(), s.clone()], 480);
        assert_eq!(m.duration(), 0.0);
        assert!(m.begin_block(Transport::Playing));
        run(&mut m, &[s.clone(), s.clone()], 480);
        assert!((m.duration() - 1.0).abs() < 1e-9);
        /* Still playing: no reset. */
        assert!(m.begin_block(Transport::Playing));
        run(&mut m, &[s.clone(), s.clone()], 480);
        assert!((m.duration() - 2.0).abs() < 1e-9);
        /* Stopped, then played again: a reset. */
        assert!(!m.begin_block(Transport::Stopped));
        assert!(m.begin_block(Transport::Playing));
        assert_eq!(m.duration(), 0.0);
        /* No transport at all: always measured. */
        assert!(m.begin_block(Transport::Unknown));
    }

    #[test]
    fn a_rate_change_starts_over() {
        let mut m = Meter::new(48000.0);
        let s = sine(48000.0, 1000.0, -20.0, 1.0);
        run(&mut m, &[s.clone(), s], 480);
        m.set_sample_rate(96000.0);
        assert_eq!(m.duration(), 0.0);
        assert_eq!(m.integrated(), f64::NEG_INFINITY);
    }
}

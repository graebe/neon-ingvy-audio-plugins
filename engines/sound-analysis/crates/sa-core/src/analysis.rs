// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
One stereo signal, analysed: the stereo meter, the mono sum's meter, the
spectrogram's analyzer, the feature blocks and the detectors. It knows no bus
-- `channel` reads one into it -- so the tests feed it synthetic signals
directly and know exactly what time each sample is.

THE BLOCKS ARE THE METER'S HOPS. A block closes every round(k * rate / 10)
samples since the reset, which is where ni-loudness's 100 ms gating hop ends,
so a block's momentary, short-term and true peak describe the same samples as
its sample-level features. Meter, mono meter and features are reset together
for that reason.

THE BAND LEVELS ARE THE SPECTROGRAM'S COLUMNS, averaged in power over the
block, not a second transform. The detectors then judge exactly what the
picture shows; one 8192-point FFT per hop per channel is the analysis's whole
spectral cost; and a column byte's 0.38 dB step is far finer than any
threshold here (6 dB and more). The price is the analyzer's window: 171 ms at
48 kHz, so a band level trails the sample features by about 85 ms, which no
rule measured over a second or more can notice.

THE MONO SUM IS (L + R) / sqrt 2 on both loudspeakers: the equal-power
fold-down. Uncorrelated stereo then loses nothing in mono, identical channels
gain 3 LU, and a mono drop of 3 LU means real cancellation (a correlation of
-0.5 across the spectrum, or worse in part of it).
*/

use ni_loudness::{Meter, TARGETS};
use ni_spectro::{byte_to_db, pick_fft_size, pick_hop, Analyzer, Config};

use crate::detect::{correlation_of, Axis, Detectors, Settings, INTEGRATED_AFTER_S};
use crate::features::{Block, Features, BLOCKS_PER_S};
use crate::{amp_db, HistoryPoint, Reading, Sink, BANDS, F_MAX, F_MIN};

/// Frames handled at once; it sizes the scratch.
pub const CHUNK: usize = 1024;
/// Columns drained from the analyzer at once.
const COLS: usize = 16;
/// Blocks the reading's correlation and DC are taken over: one second.
const RECENT: usize = BLOCKS_PER_S as usize;

/// The spectrogram analyzer's configuration at `rate`.
pub fn spectro_config(rate: f64) -> Config {
    let rate = rate as f32;
    let fft_size = pick_fft_size(rate);
    Config {
        sample_rate: rate,
        fft_size,
        hop: pick_hop(rate, fft_size),
        bands: BANDS,
        f_min: F_MIN,
        f_max: F_MAX,
        ..Config::default()
    }
}

pub struct Analysis {
    slot: u32,
    rate: f64,
    meter: Meter,
    mono: Meter,
    analyzer: Analyzer,
    axis: Box<Axis>,
    features: Features,
    detectors: Box<Detectors>,
    /// Frames since the reset, and where the open block ends.
    frames: u64,
    block: u64,
    boundary: u64,
    left: Box<[f32]>,
    right: Box<[f32]>,
    mid: Box<[f32]>,
    sum: Box<[f32]>,
    cols: Box<[u8]>,
    /// Byte to power, for averaging columns.
    power: [f64; 256],
    band_power: Box<[f64; BANDS]>,
    band_cols: u32,
    /// The last second's blocks (their sums), newest at `recent_pos - 1`.
    recent: Box<[Block; RECENT]>,
    recent_pos: usize,
    recent_len: usize,
    last: Box<Block>,
    has_last: bool,
    dropped: u64,
}

impl Analysis {
    /// A channel on bus `slot` at `rate`. Allocates: construction only.
    pub fn new(slot: u32, rate: f64) -> Analysis {
        let cfg = spectro_config(rate);
        let mut mono = Meter::new(rate);
        mono.set_weights(&[2.0]);
        let db = ni_spectro::Config::default();
        Analysis {
            slot,
            rate,
            meter: Meter::new(rate),
            mono,
            analyzer: Analyzer::new(cfg),
            axis: Box::new(Axis::new(cfg.sample_rate, cfg.fft_size)),
            features: Features::new(rate),
            detectors: Box::new(Detectors::new()),
            frames: 0,
            block: 0,
            boundary: boundary(1, rate),
            left: vec![0.0; CHUNK].into_boxed_slice(),
            right: vec![0.0; CHUNK].into_boxed_slice(),
            mid: vec![0.0; CHUNK].into_boxed_slice(),
            sum: vec![0.0; CHUNK].into_boxed_slice(),
            cols: vec![0u8; COLS * BANDS].into_boxed_slice(),
            power: core::array::from_fn(|b| {
                let d = byte_to_db(b as u8, db.db_floor, db.db_ceil);
                if d.is_finite() {
                    10f64.powf(f64::from(d) / 10.0)
                } else {
                    0.0
                }
            }),
            band_power: Box::new([0.0; BANDS]),
            band_cols: 0,
            recent: Box::new([Block::empty(rate, 0.0); RECENT]),
            recent_pos: 0,
            recent_len: 0,
            last: Box::new(Block::empty(rate, 0.0)),
            has_last: false,
            dropped: 0,
        }
    }

    pub fn slot(&self) -> u32 {
        self.slot
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    pub fn axis(&self) -> &Axis {
        &self.axis
    }

    pub fn detectors(&self) -> &Detectors {
        &self.detectors
    }

    /// The newest closed block, if there is one.
    pub fn last_block(&self) -> Option<&Block> {
        self.has_last.then_some(&*self.last)
    }

    /// A new sample rate: the analyzer is built again (it allocates) and the
    /// measurement starts over. The detectors keep their open events.
    pub fn set_rate(&mut self, rate: f64) {
        if rate == self.rate {
            return;
        }
        let cfg = spectro_config(rate);
        self.rate = rate;
        self.analyzer = Analyzer::new(cfg);
        *self.axis = Axis::new(cfg.sample_rate, cfg.fft_size);
        self.meter.set_sample_rate(rate);
        self.mono.set_sample_rate(rate);
        self.restart();
    }

    /// Meters, blocks and detectors start over; open events are forgotten.
    pub fn reset(&mut self) {
        self.meter.reset();
        self.mono.reset();
        self.detectors.reset();
        self.restart();
    }

    /// Close every open event now.
    pub fn close_all(&mut self, sink: &mut dyn Sink) {
        self.detectors.close_all(self.slot, sink);
    }

    fn restart(&mut self) {
        self.features.reset(self.rate);
        self.frames = 0;
        self.block = 0;
        self.boundary = boundary(1, self.rate);
        *self.band_power = [0.0; BANDS];
        self.band_cols = 0;
        self.recent_pos = 0;
        self.recent_len = 0;
        self.has_last = false;
        self.dropped = 0;
    }

    /// Frames the bus lost: they go into the block being filled.
    pub fn add_dropped(&mut self, frames: u64) {
        self.dropped = self.dropped.saturating_add(frames);
    }

    /// Stereo interleaved audio whose first frame is at session time
    /// `t_first`. Allocation-free.
    pub fn process(
        &mut self,
        interleaved: &[f32],
        t_first: f64,
        settings: &Settings,
        sink: &mut dyn Sink,
    ) {
        let total = interleaved.len() / 2;
        if self.frames == 0 && self.block == 0 {
            /* The first block starts where the audio does. */
            self.features.open().t_start = t_first;
        }
        let mut done = 0usize;
        while done < total {
            let to_boundary = (self.boundary - self.frames) as usize;
            let n = (total - done).min(CHUNK).min(to_boundary);
            let src = &interleaved[done * 2..(done + n) * 2];
            for (i, lr) in src.as_chunks::<2>().0.iter().enumerate() {
                let l = if lr[0].is_finite() { lr[0] } else { 0.0 };
                let r = if lr[1].is_finite() { lr[1] } else { 0.0 };
                self.left[i] = l;
                self.right[i] = r;
                self.mid[i] = 0.5 * (l + r);
                self.sum[i] = (l + r) * core::f32::consts::FRAC_1_SQRT_2;
            }
            let (l, r) = (&self.left[..n], &self.right[..n]);
            self.meter.process(&[l, r], |_| {});
            self.mono.process(&[&self.sum[..n]], |_| {});
            self.features.push(l, r);
            self.analyzer.push(&self.mid[..n]);
            self.drain_columns(sink);
            done += n;
            self.frames += n as u64;
            if self.frames == self.boundary {
                let t_end = t_first + done as f64 / self.rate;
                self.close_block(t_end, settings, sink);
            }
        }
    }

    fn drain_columns(&mut self, sink: &mut dyn Sink) {
        loop {
            let got = self.analyzer.take_columns(&mut self.cols, COLS);
            for col in self.cols.as_chunks::<BANDS>().0.iter().take(got) {
                for (acc, &b) in self.band_power.iter_mut().zip(col) {
                    *acc += self.power[b as usize];
                }
                self.band_cols += 1;
                sink.column(col);
            }
            if got < COLS {
                break;
            }
        }
    }

    fn close_block(&mut self, t_end: f64, settings: &Settings, sink: &mut dyn Sink) {
        let mut b = self.features.take(t_end);
        let m = &self.meter;
        b.momentary = m.momentary();
        b.short_term = m.short_term();
        b.true_peak = m.channel_true_peak(0).max(m.channel_true_peak(1));
        b.integrated = m.integrated();
        b.measured_s = m.duration();
        b.mono_short_term = self.mono.short_term();
        b.dropped = core::mem::take(&mut self.dropped);
        if self.band_cols > 0 {
            let n = f64::from(self.band_cols);
            for (out, &p) in b.bands.iter_mut().zip(self.band_power.iter()) {
                *out = crate::power_db(p / n) as f32;
            }
            b.bands_valid = true;
        }
        *self.band_power = [0.0; BANDS];
        self.band_cols = 0;

        self.detectors
            .step(&b, &self.axis, settings, self.slot, sink);
        sink.history(HistoryPoint {
            t: b.t_end,
            momentary: b.momentary as f32,
            short_term: b.short_term as f32,
        });

        self.recent[self.recent_pos] = b;
        self.recent_pos = (self.recent_pos + 1) % RECENT;
        self.recent_len = (self.recent_len + 1).min(RECENT);
        *self.last = b;
        self.has_last = true;
        self.block += 1;
        self.boundary = boundary(self.block + 1, self.rate);
    }

    /// The reading, as of the last block.
    pub fn reading(&self, slot: u32, settings: &Settings) -> Reading {
        let m = &self.meter;
        let none = f64::NEG_INFINITY;
        let mut r = Reading::empty(slot);
        r.sample_rate = self.rate as u32;
        r.momentary = m.momentary();
        r.short_term = m.short_term();
        r.integrated = m.integrated();
        r.range = m.range().map_or(none, |(lu, _, _)| lu);
        r.true_peak_db = [m.channel_true_peak(0), m.channel_true_peak(1)];
        r.true_peak_max_db = m.true_peak_max();
        r.sample_peak_db = m.sample_peak_max();
        r.plr = m.plr();
        r.psr = m.psr();
        let recent = &self.recent[..self.recent_len];
        r.correlation = correlation_of(recent).unwrap_or(0.0);
        let n: f64 = recent.iter().map(|b| f64::from(b.frames)).sum();
        if n > 0.0 {
            let l: f64 = recent.iter().map(|b| b.sum_l).sum();
            let rr: f64 = recent.iter().map(|b| b.sum_r).sum();
            r.dc_db = [amp_db((l / n).abs()), amp_db((rr / n).abs())];
        }
        let mono = self.mono.short_term();
        r.mono_drop_lu = if r.short_term.is_finite() {
            r.short_term - mono
        } else {
            none
        };
        let target = TARGETS[settings.target.min(TARGETS.len() - 1)];
        r.target_verdict = if !r.integrated.is_finite() || m.duration() < INTEGRATED_AFTER_S {
            2
        } else if r.integrated > target.loudness + target.tolerance {
            1
        } else if r.integrated < target.loudness - target.tolerance {
            -1
        } else {
            0
        };
        r
    }
}

/// Where block `k` ends, in frames since the reset: the meter's hop k.
fn boundary(k: u64, rate: f64) -> u64 {
    ((k as f64) * rate / f64::from(BLOCKS_PER_S)).round() as u64
}

#[cfg(test)]
mod tests;

// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
What counts as a problem: every rule of ADR 0009's table, each a pure,
deterministic state machine over 100 ms feature blocks -- one channel's
(`Detectors`), or two channels' band levels (`Masking`).

A RULE SAYS WHETHER A BLOCK IS A HIT; A `Tracker` MAKES HITS INTO EVENTS. An
event opens on the first hit, with its start where the rule's condition began
(a sustained rule fires late by design, and its span should not); it extends
while hits come, and is re-sent at most every [`EXTEND_INTERVAL_S`]; it
closes once no hit has come for [`EVENT_HOLD_S`], with its end at the last
hit's block. The hold is what keeps a loud master's thirty overs a second one
event rather than thirty.

Each threshold is a named constant here, documented in the README. They are
conservative: a detector is advice, and a rule that cries wolf is ignored.
*/

use ni_loudness::targets::SHORT_TERM_TOLERANCE;
use ni_loudness::TARGETS;

use crate::features::{correlation, Block, BLOCKS_PER_S};
use crate::{power_db, Kind, Problem, Severity, Sink, BANDS, F_MAX, F_MIN};

/* ------------------------------------------------------------ constants */

/// The true-peak ceiling by default, dBTP (settable).
pub const TRUE_PEAK_CEILING_DBTP: f64 = -1.0;
/// Above this the over is critical: it clips any converter, dBTP.
pub const TRUE_PEAK_CRITICAL_DBTP: f64 = 0.0;
/// Consecutive samples at or above `features::CLIP_LEVEL` that are clipping.
pub const CLIP_RUN: u32 = 3;
/// How long short-term loudness must sit outside the target, s.
pub const LOUDNESS_SUSTAIN_S: f64 = 3.0;
/// Short-term loudness swings with the music; it must leave the target's
/// tolerance by this much more to count, LU.
pub const SHORT_TERM_SLACK_LU: f64 = 2.0;
/// The integrated value is judged once this much is measured, s.
pub const INTEGRATED_AFTER_S: f64 = 10.0;
/// Below this nothing is loud enough to judge (BS.1770's absolute gate), LUFS.
pub const LOUDNESS_GATE_LUFS: f64 = -70.0;
/// Masking: the two channels' band levels within this of each other, dB ...
pub const MASK_WITHIN_DB: f32 = 6.0;
/// ... both above this, dB ...
pub const MASK_FLOOR_DB: f32 = -50.0;
/// ... both sustained this long, s ...
pub const MASK_SUSTAIN_S: f64 = 1.0;
/// ... over a run of bands at least this wide, octaves.
pub const MASK_MIN_OCTAVES: f32 = 1.0 / 3.0;
/// Low end: the energy below this ...
pub const LOW_END_SPLIT_HZ: f32 = 120.0;
/// ... (from here, the bottom of what anyone hears) ...
pub const LOW_END_FLOOR_HZ: f32 = 20.0;
/// ... against the energy from the split to here ...
pub const LOW_END_TOP_HZ: f32 = 4000.0;
/// ... this much above where pink noise puts it, dB ...
pub const LOW_END_EXCESS_DB: f64 = 6.0;
/// ... for this long, s.
pub const LOW_END_SUSTAIN_S: f64 = 3.0;
/// Rules over the spectrum's balance hold their peace below this level of
/// the block (RMS), dBFS.
pub const BALANCE_FLOOR_DBFS: f64 = -60.0;
/// Resonance: a band this far above the median of its neighbours, dB ...
pub const RESONANCE_DB: f32 = 12.0;
/// ... the neighbours within this, either side, octaves ...
pub const RESONANCE_OCTAVES: f32 = 1.0 / 3.0;
/// ... for this long, s ...
pub const RESONANCE_SUSTAIN_S: f64 = 2.0;
/// ... and the band itself above this, dB.
pub const RESONANCE_FLOOR_DB: f32 = -60.0;
/// Phase: correlation below this is a warning ...
pub const PHASE_WARNING: f64 = -0.3;
/// ... below this critical ...
pub const PHASE_CRITICAL: f64 = -0.7;
/// ... sustained this long, s.
pub const PHASE_SUSTAIN_S: f64 = 1.0;
/// Mono: the mono sum this much quieter than the stereo short-term, LU ...
pub const MONO_DROP_LU: f64 = 3.0;
/// ... for this long, s ...
pub const MONO_SUSTAIN_S: f64 = 3.0;
/// ... with the stereo short-term above this, LUFS.
pub const MONO_FLOOR_LUFS: f64 = -50.0;
/// DC: |mean| above this (-60 dBFS) ...
pub const DC_LEVEL: f64 = 0.001;
/// ... over this long, s.
pub const DC_WINDOW_S: f64 = 1.0;
/// Silence: a live bus whose peak stays below this, dBFS ...
pub const SILENCE_DBFS: f64 = -70.0;
/// ... for this long, s.
pub const SILENCE_SUSTAIN_S: f64 = 2.0;
/// Dropout: a zero gap at least this long, s ...
pub const DROPOUT_MIN_S: f64 = 0.005;
/// ... and at most this long: longer is the music stopping, which the
/// silence rule reports.
pub const DROPOUT_MAX_S: f64 = 1.0;
/// An event closes once no hit has come for this long, s.
pub const EVENT_HOLD_S: f64 = 1.0;
/// An open event is re-sent at most this often, s (twice a second).
pub const EXTEND_INTERVAL_S: f64 = 0.5;

/// Blocks in `seconds`.
const fn blocks(seconds: f64) -> u32 {
    (seconds * BLOCKS_PER_S as f64 + 0.5) as u32
}

/* --------------------------------------------------------- the settings */

/// What the owner chose, which every rule reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// An index into ni-loudness's TARGETS.
    pub target: usize,
    pub ceiling_dbtp: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            target: 0,
            ceiling_dbtp: TRUE_PEAK_CEILING_DBTP,
        }
    }
}

/* ------------------------------------------------------------- the axis */

/// The bands' centres and edges, and the arithmetic the spectral rules
/// share. Built once per sample rate (it allocates nothing, it is plain
/// arrays).
#[derive(Clone)]
pub struct Axis {
    pub centres: [f32; BANDS],
    pub edges: [f32; BANDS + 1],
    /// Band i's neighbours for the resonance rule: i - reach ..= i + reach.
    reach: usize,
    /// Where pink noise puts the low energy against the mid, dB.
    pink_low_db: f64,
}

impl Axis {
    /// The axis ni-spectro draws at `rate` with `fft_size` points.
    pub fn new(rate: f32, fft_size: usize) -> Axis {
        let mut centres = [0.0f32; BANDS];
        let n = ni_spectro::centres_for(&mut centres, BANDS, fft_size / 2 + 1, rate, F_MIN, F_MAX);
        debug_assert_eq!(n, BANDS);
        let mut edges = [0.0f32; BANDS + 1];
        for i in 1..BANDS {
            edges[i] = (centres[i - 1] * centres[i]).sqrt();
        }
        edges[0] = centres[0] * centres[0] / edges[1];
        edges[BANDS] = centres[BANDS - 1] * centres[BANDS - 1] / edges[BANDS - 1];
        let band_oct = (centres[1] / centres[0]).log2();
        let reach = ((RESONANCE_OCTAVES / band_oct).floor() as usize).clamp(1, 32);
        let mut axis = Axis {
            centres,
            edges,
            reach,
            pink_low_db: 0.0,
        };
        /* Pink noise is equal energy per octave, so its share is the share of
         * octaves each range covers on this axis. */
        let (mut lo, mut mid) = (0.0f64, 0.0f64);
        for i in 0..BANDS {
            let oct = f64::from((axis.edges[i + 1] / axis.edges[i]).log2());
            match axis.range_of(i) {
                Range::Low => lo += oct,
                Range::Mid => mid += oct,
                Range::Out => {}
            }
        }
        axis.pink_low_db = 10.0 * (lo / mid).log10();
        axis
    }

    fn range_of(&self, i: usize) -> Range {
        let c = self.centres[i];
        if (LOW_END_FLOOR_HZ..LOW_END_SPLIT_HZ).contains(&c) {
            Range::Low
        } else if (LOW_END_SPLIT_HZ..LOW_END_TOP_HZ).contains(&c) {
            Range::Mid
        } else {
            Range::Out
        }
    }

    /// The band whose centre is nearest `hz`.
    pub fn band_of(&self, hz: f32) -> usize {
        let mut best = 0;
        for (i, &c) in self.centres.iter().enumerate() {
            if (c - hz).abs() < (self.centres[best] - hz).abs() {
                best = i;
            }
        }
        best
    }

    /// The low end's excess over pink noise, dB; `None` when there is no
    /// mid to weigh it against.
    pub fn low_end_excess(&self, bands: &[f32; BANDS]) -> Option<f64> {
        let (mut lo, mut mid) = (0.0f64, 0.0f64);
        for (i, &db) in bands.iter().enumerate() {
            if !db.is_finite() {
                continue;
            }
            /* A band's value is a level per FFT bin (ni-spectro reduces by
             * peak), so its energy is that level times its width. */
            let e = 10f64.powf(f64::from(db) / 10.0) * f64::from(self.edges[i + 1] - self.edges[i]);
            match self.range_of(i) {
                Range::Low => lo += e,
                Range::Mid => mid += e,
                Range::Out => {}
            }
        }
        (mid > 0.0).then(|| power_db(lo / mid) - self.pink_low_db)
    }

    /// Band i's height over the median of its neighbours, dB.
    pub fn prominence(&self, bands: &[f32; BANDS], i: usize) -> f32 {
        let mut near = [0.0f32; 64];
        let mut n = 0;
        let lo = i.saturating_sub(self.reach);
        let hi = (i + self.reach).min(BANDS - 1);
        for (j, &v) in bands.iter().enumerate().take(hi + 1).skip(lo) {
            if j != i {
                near[n] = v;
                n += 1;
            }
        }
        let near = &mut near[..n];
        let mid = n / 2;
        let (_, median, _) = near.select_nth_unstable_by(mid, f32::total_cmp);
        let median = *median;
        if !bands[i].is_finite() {
            return f32::NEG_INFINITY;
        }
        if !median.is_finite() {
            return f32::INFINITY;
        }
        bands[i] - median
    }
}

enum Range {
    Low,
    Mid,
    Out,
}

/* ------------------------------------------------------------ the parts */

/// One block's verdict from a rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Where the condition began, session seconds.
    pub since: f64,
    pub severity: Severity,
    pub value: f32,
    /// Larger is worse: the event keeps the value of its worst hit.
    pub rank: f32,
    pub freq_lo_hz: f32,
    pub freq_hi_hz: f32,
}

impl Hit {
    fn new(since: f64, severity: Severity, value: f64, rank: f64) -> Hit {
        Hit {
            since,
            severity,
            value: value as f32,
            rank: rank as f32,
            freq_lo_hz: 0.0,
            freq_hi_hz: 0.0,
        }
    }

    fn band(mut self, lo: f32, hi: f32) -> Hit {
        self.freq_lo_hz = lo;
        self.freq_hi_hz = hi;
        self
    }
}

/// A condition that must hold for `n` blocks in a row.
#[derive(Clone, Copy, Debug)]
pub struct Sustain {
    n: u32,
    count: u32,
    since: f64,
}

impl Sustain {
    pub const fn new(n: u32) -> Sustain {
        Sustain {
            n,
            count: 0,
            since: 0.0,
        }
    }

    /// The condition for the block starting at `t_start`: where the run
    /// began once it has lasted `n` blocks.
    pub fn step(&mut self, holds: bool, t_start: f64) -> Option<f64> {
        if !holds {
            self.count = 0;
            return None;
        }
        if self.count == 0 {
            self.since = t_start;
        }
        self.count = self.count.saturating_add(1);
        (self.count >= self.n).then_some(self.since)
    }

    pub fn clear(&mut self) {
        self.count = 0;
    }
}

#[derive(Clone, Copy, Debug)]
struct Open {
    id: u32,
    start: f64,
    end: f64,
    sent: f64,
    severity: Severity,
    value: f32,
    rank: f32,
    lo: f32,
    hi: f32,
}

/// Hits into events: open, extend (throttled), close.
#[derive(Clone, Copy, Debug)]
pub struct Tracker {
    kind: Kind,
    open: Option<Open>,
}

impl Tracker {
    pub const fn new(kind: Kind) -> Tracker {
        Tracker { kind, open: None }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    fn problem(&self, o: &Open, slot: u32, other: u32, open: bool) -> Problem {
        Problem {
            id: o.id,
            kind: self.kind,
            severity: o.severity,
            slot,
            other_slot: other,
            start_s: o.start,
            end_s: o.end,
            freq_lo_hz: o.lo,
            freq_hi_hz: o.hi,
            value: o.value,
            open,
        }
    }

    /// The verdict on the block ending at `t`.
    pub fn update(&mut self, t: f64, hit: Option<Hit>, slot: u32, other: u32, sink: &mut dyn Sink) {
        match (hit, self.open.as_mut()) {
            (Some(h), None) => {
                let o = Open {
                    id: sink.next_id(),
                    start: h.since.min(t),
                    end: t,
                    sent: t,
                    severity: h.severity,
                    value: h.value,
                    rank: h.rank,
                    lo: h.freq_lo_hz,
                    hi: h.freq_hi_hz,
                };
                sink.problem(self.problem(&o, slot, other, true));
                self.open = Some(o);
            }
            (Some(h), Some(o)) => {
                o.end = t;
                o.severity = o.severity.max(h.severity);
                if h.rank > o.rank {
                    o.rank = h.rank;
                    o.value = h.value;
                    o.lo = h.freq_lo_hz;
                    o.hi = h.freq_hi_hz;
                }
                if t - o.sent >= EXTEND_INTERVAL_S - 1e-9 {
                    o.sent = t;
                    let o = *o;
                    sink.problem(self.problem(&o, slot, other, true));
                }
            }
            (None, Some(o)) => {
                if t - o.end >= EVENT_HOLD_S - 1e-9 {
                    let o = *o;
                    sink.problem(self.problem(&o, slot, other, false));
                    self.open = None;
                }
            }
            (None, None) => {}
        }
    }

    /// Close an open event now (its channel stopped being watched).
    pub fn close(&mut self, slot: u32, other: u32, sink: &mut dyn Sink) {
        if let Some(o) = self.open.take() {
            sink.problem(self.problem(&o, slot, other, false));
        }
    }

    /// Forget an open event without a word (a reset discards them all).
    pub fn forget(&mut self) {
        self.open = None;
    }
}

/* ------------------------------------------------- one channel's rules */

const DC_BLOCKS: usize = blocks(DC_WINDOW_S) as usize;

/// Every single-channel rule, with its tracker.
pub struct Detectors {
    trackers: [Tracker; 11],
    loud_above: Sustain,
    loud_below: Sustain,
    int_above: Sustain,
    int_below: Sustain,
    low_end: Sustain,
    phase: Sustain,
    phase_critical: Sustain,
    mono: Sustain,
    silence: Sustain,
    resonance: [Sustain; BANDS],
    /* The last second's sums for the DC rule: (sum_l, sum_r, frames, t_start). */
    dc: [(f64, f64, f64, f64); DC_BLOCKS],
    dc_len: usize,
    dc_pos: usize,
}

/* The trackers' order. */
const TP: usize = 0;
const CLIP: usize = 1;
const ABOVE: usize = 2;
const BELOW: usize = 3;
const LOW: usize = 4;
const RES: usize = 5;
const PHASE: usize = 6;
const MONO: usize = 7;
const DC: usize = 8;
const SILENCE: usize = 9;
const DROPOUT: usize = 10;

impl Default for Detectors {
    fn default() -> Self {
        Self::new()
    }
}

impl Detectors {
    pub fn new() -> Detectors {
        Detectors {
            trackers: [
                Tracker::new(Kind::TruePeakOver),
                Tracker::new(Kind::Clipping),
                Tracker::new(Kind::LoudnessAbove),
                Tracker::new(Kind::LoudnessBelow),
                Tracker::new(Kind::LowEndExcess),
                Tracker::new(Kind::Resonance),
                Tracker::new(Kind::Phase),
                Tracker::new(Kind::MonoCompatibility),
                Tracker::new(Kind::DcOffset),
                Tracker::new(Kind::Silence),
                Tracker::new(Kind::Dropout),
            ],
            loud_above: Sustain::new(blocks(LOUDNESS_SUSTAIN_S)),
            loud_below: Sustain::new(blocks(LOUDNESS_SUSTAIN_S)),
            int_above: Sustain::new(1),
            int_below: Sustain::new(1),
            low_end: Sustain::new(blocks(LOW_END_SUSTAIN_S)),
            phase: Sustain::new(blocks(PHASE_SUSTAIN_S)),
            phase_critical: Sustain::new(blocks(PHASE_SUSTAIN_S)),
            mono: Sustain::new(blocks(MONO_SUSTAIN_S)),
            silence: Sustain::new(blocks(SILENCE_SUSTAIN_S)),
            resonance: [Sustain::new(blocks(RESONANCE_SUSTAIN_S)); BANDS],
            dc: [(0.0, 0.0, 0.0, 0.0); DC_BLOCKS],
            dc_len: 0,
            dc_pos: 0,
        }
    }

    /// Forget everything, open events included, without a word.
    pub fn reset(&mut self) {
        *self = Detectors::new();
    }

    /// Close every open event now.
    pub fn close_all(&mut self, slot: u32, sink: &mut dyn Sink) {
        for t in &mut self.trackers {
            t.close(slot, 0, sink);
        }
    }

    /// Whether an event of `kind` is open (tests, and the README's claims).
    pub fn is_open(&self, kind: Kind) -> bool {
        self.trackers.iter().any(|t| t.kind == kind && t.is_open())
    }

    /// One block's verdicts.
    pub fn step(
        &mut self,
        b: &Block,
        axis: &Axis,
        settings: &Settings,
        slot: u32,
        sink: &mut dyn Sink,
    ) {
        let hits = self.hits(b, axis, settings);
        for (tracker, hit) in self.trackers.iter_mut().zip(hits) {
            tracker.update(b.t_end, hit, slot, 0, sink);
        }
    }

    fn hits(&mut self, b: &Block, axis: &Axis, s: &Settings) -> [Option<Hit>; 11] {
        let mut h = [None; 11];
        let t0 = b.t_start;

        /* True-peak over. */
        if b.true_peak > s.ceiling_dbtp {
            let sev = if b.true_peak > TRUE_PEAK_CRITICAL_DBTP {
                Severity::Critical
            } else {
                Severity::Warning
            };
            h[TP] = Some(Hit::new(t0, sev, b.true_peak, b.true_peak));
        }

        /* Clipping. */
        if b.clip_run >= CLIP_RUN {
            let run = f64::from(b.clip_run);
            h[CLIP] = Some(Hit::new(t0, Severity::Critical, run, run));
        }

        /* Loudness above / below the target. */
        let target = TARGETS[s.target.min(TARGETS.len() - 1)];
        let (lo, hi) = (
            target.loudness - target.tolerance,
            target.loudness + target.tolerance,
        );
        let st = b.short_term;
        let judged_st = st.is_finite() && st > LOUDNESS_GATE_LUFS;
        let st_above = judged_st
            && (st > hi + SHORT_TERM_SLACK_LU
                || target
                    .max_short_term
                    .is_some_and(|m| st > m + SHORT_TERM_TOLERANCE));
        let st_below = judged_st && st < lo - SHORT_TERM_SLACK_LU;
        let judged_int = b.measured_s >= INTEGRATED_AFTER_S && b.integrated.is_finite();
        let int_above = judged_int && b.integrated > hi;
        let int_below = judged_int && b.integrated < lo;
        let st_dev = st - target.loudness;
        let int_dev = b.integrated - target.loudness;
        for (st_sus, int_sus, st_holds, int_holds, at) in [
            (
                &mut self.loud_above,
                &mut self.int_above,
                st_above,
                int_above,
                ABOVE,
            ),
            (
                &mut self.loud_below,
                &mut self.int_below,
                st_below,
                int_below,
                BELOW,
            ),
        ] {
            let a = st_sus.step(st_holds, t0);
            let i = int_sus.step(int_holds, t0);
            let since = match (a, i) {
                (Some(x), Some(y)) => Some(x.min(y)),
                (x, y) => x.or(y),
            };
            if let Some(since) = since {
                /* The larger deviation of the two that hold. */
                let dev = match (a.is_some(), i.is_some()) {
                    (true, true) if int_dev.abs() > st_dev.abs() => int_dev,
                    (true, _) => st_dev,
                    _ => int_dev,
                };
                h[at] = Some(Hit::new(since, Severity::Warning, dev, dev.abs()));
            }
        }

        let level_db = crate::amp_db(b.rms());
        let balanced = b.bands_valid && level_db > BALANCE_FLOOR_DBFS;

        /* Low-end excess. */
        let excess = if balanced {
            axis.low_end_excess(&b.bands)
        } else {
            None
        };
        let holds = excess.is_some_and(|e| e > LOW_END_EXCESS_DB);
        if let Some(since) = self.low_end.step(holds, t0) {
            let e = excess.unwrap_or(0.0);
            h[LOW] = Some(
                Hit::new(since, Severity::Info, e, e).band(LOW_END_FLOOR_HZ, LOW_END_SPLIT_HZ),
            );
        }

        /* Resonance: the most prominent band that has held for long enough. */
        let mut worst: Option<(usize, f32, f64)> = None;
        for i in 0..BANDS {
            let holds = balanced
                && b.bands[i] > RESONANCE_FLOOR_DB
                && axis.prominence(&b.bands, i) > RESONANCE_DB;
            if let Some(since) = self.resonance[i].step(holds, t0) {
                let p = axis.prominence(&b.bands, i).min(120.0);
                if worst.is_none_or(|(_, w, _)| p > w) {
                    worst = Some((i, p, since));
                }
            }
        }
        if let Some((i, p, since)) = worst {
            let p = f64::from(p);
            h[RES] =
                Some(Hit::new(since, Severity::Info, p, p).band(axis.edges[i], axis.edges[i + 1]));
        }

        /* Phase. */
        let corr = b.correlation();
        let warn = self.phase.step(corr.is_some_and(|c| c < PHASE_WARNING), t0);
        let crit = self
            .phase_critical
            .step(corr.is_some_and(|c| c < PHASE_CRITICAL), t0);
        if let Some(since) = warn {
            let c = corr.unwrap_or(0.0);
            let sev = if crit.is_some() {
                Severity::Critical
            } else {
                Severity::Warning
            };
            h[PHASE] = Some(Hit::new(since, sev, c, -c));
        }

        /* Mono compatibility. */
        let drop = st - b.mono_short_term;
        let holds = st.is_finite() && st > MONO_FLOOR_LUFS && drop >= MONO_DROP_LU;
        if let Some(since) = self.mono.step(holds, t0) {
            let d = drop.min(99.0);
            h[MONO] = Some(Hit::new(since, Severity::Warning, d, d));
        }

        /* DC offset, over the last second. */
        self.dc[self.dc_pos] = (b.sum_l, b.sum_r, f64::from(b.frames), t0);
        self.dc_pos = (self.dc_pos + 1) % DC_BLOCKS;
        self.dc_len = (self.dc_len + 1).min(DC_BLOCKS);
        if self.dc_len == DC_BLOCKS {
            let (l, r, n) = self
                .dc
                .iter()
                .fold((0.0, 0.0, 0.0), |(l, r, n), d| (l + d.0, r + d.1, n + d.2));
            let mean = if n > 0.0 {
                (l / n).abs().max((r / n).abs())
            } else {
                0.0
            };
            if mean > DC_LEVEL {
                let since = self.dc[self.dc_pos].3;
                let db = crate::amp_db(mean);
                h[DC] = Some(Hit::new(since, Severity::Warning, db, db));
            }
        }

        /* Silence. */
        let peak = b.peak_db();
        if let Some(since) = self.silence.step(peak < SILENCE_DBFS, t0) {
            h[SILENCE] = Some(Hit::new(since, Severity::Info, peak.max(-200.0), 0.0));
        }

        /* Dropout: a hole of digital zero, or frames the bus lost. */
        let gap = b.gap_s();
        let hole = (DROPOUT_MIN_S..=DROPOUT_MAX_S).contains(&gap);
        if hole || b.dropped > 0 {
            let ms = 1000.0
                * if hole {
                    gap.max(b.dropped_s())
                } else {
                    b.dropped_s()
                };
            h[DROPOUT] = Some(Hit::new(t0, Severity::Warning, ms, ms));
        }
        h
    }
}

/// The correlation of the last second, from blocks' sums, for the reading.
pub fn correlation_of(blocks: &[Block]) -> Option<f64> {
    let (mut ll, mut rr, mut lr, mut n) = (0.0, 0.0, 0.0, 0.0);
    for b in blocks {
        ll += b.sum_ll;
        rr += b.sum_rr;
        lr += b.sum_lr;
        n += f64::from(b.frames);
    }
    correlation(ll, rr, lr, n)
}

/* ------------------------------------------------------------- masking */

/// Two channels fighting over the same bands.
pub struct Masking {
    bands: [Sustain; BANDS],
    tracker: Tracker,
}

impl Default for Masking {
    fn default() -> Self {
        Self::new()
    }
}

impl Masking {
    pub fn new() -> Masking {
        Masking {
            bands: [Sustain::new(blocks(MASK_SUSTAIN_S)); BANDS],
            tracker: Tracker::new(Kind::Masking),
        }
    }

    pub fn is_open(&self) -> bool {
        self.tracker.is_open()
    }

    pub fn reset(&mut self) {
        *self = Masking::new();
    }

    pub fn close(&mut self, slot: u32, other: u32, sink: &mut dyn Sink) {
        self.tracker.close(slot, other, sink);
    }

    /// One 100 ms step ending at `t`. `levels` is both channels' band
    /// levels, `None` when either has no fresh block.
    pub fn step(
        &mut self,
        t: f64,
        levels: Option<(&[f32; BANDS], &[f32; BANDS])>,
        axis: &Axis,
        slots: (u32, u32),
        sink: &mut dyn Sink,
    ) {
        let t0 = t - 1.0 / f64::from(BLOCKS_PER_S);
        let mut since = [None; BANDS];
        for (i, (sus, s)) in self.bands.iter_mut().zip(since.iter_mut()).enumerate() {
            let holds = levels.is_some_and(|(a, b)| {
                a[i] > MASK_FLOOR_DB
                    && b[i] > MASK_FLOOR_DB
                    && (a[i] - b[i]).abs() <= MASK_WITHIN_DB
            });
            *s = sus.step(holds, t0);
        }
        /* The widest run of sustained bands. */
        let mut best: Option<(usize, usize)> = None;
        let mut i = 0;
        while i < BANDS {
            if since[i].is_none() {
                i += 1;
                continue;
            }
            let start = i;
            while i < BANDS && since[i].is_some() {
                i += 1;
            }
            let width = |(lo, hi): (usize, usize)| (axis.edges[hi] / axis.edges[lo]).log2();
            if best.is_none_or(|b| width((start, i)) > width(b)) {
                best = Some((start, i));
            }
        }
        let hit = best.and_then(|(lo, hi)| {
            let octaves = (axis.edges[hi] / axis.edges[lo]).log2();
            if octaves < MASK_MIN_OCTAVES - 1e-4 {
                return None;
            }
            let (a, b) = levels?;
            let diff: f32 = (lo..hi).map(|k| (a[k] - b[k]).abs()).sum::<f32>() / (hi - lo) as f32;
            let start = since[lo..hi]
                .iter()
                .flatten()
                .fold(f64::INFINITY, |m, &s| m.min(s));
            Some(Hit {
                since: start,
                severity: Severity::Info,
                value: diff,
                rank: octaves,
                freq_lo_hz: axis.edges[lo],
                freq_hi_hz: axis.edges[hi],
            })
        });
        self.tracker.update(t, hit, slots.0, slots.1, sink);
    }
}

#[cfg(test)]
mod tests;

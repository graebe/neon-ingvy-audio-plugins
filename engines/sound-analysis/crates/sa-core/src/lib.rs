// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
NI Sound Analysis's engine: any number of Listen-In buses, each measured the
way NI Loudness Meter measures, drawn the way NI Spectrogram draws, and
watched for problems (docs/adr/0009-sound-analysis-app.md).

  - `features`  a channel's stereo stream cut into 100 ms feature blocks
  - `detect`    every problem rule, a pure state machine over those blocks
  - `analysis`  one stereo signal: meters, analyzer, features, detectors
  - `channel`   one watched bus: its reader, around an `Analysis`
  - `engine`    the worker's state and the message thread's handle on it
  - `worker`    the thread that runs the engine every 10 ms

THE WORKER OWNS EVERYTHING THAT MEASURES. The message thread holds only the
other ends of rtrb rings (columns, history, problems, the clash picture) and
of one triple buffer per channel (the latest reading), and posts settings
through one command ring. No locks. The worker allocates when the watch list
or a sample rate changes, and never in the steady state (`tests/no_alloc.rs`).
*/

pub mod analysis;
pub mod channel;
pub mod detect;
pub mod engine;
pub mod features;
pub mod worker;

#[cfg(test)]
mod signals;

pub use analysis::Analysis;
pub use engine::{Core, Engine, SlotInfo};
pub use features::Block;

/// Bands in every spectrogram column and every feature block: ni-spectro's
/// default axis, 10 Hz .. 20 kHz, about 23 to the octave.
pub const BANDS: usize = 256;
/// The lowest and highest band edge, Hz.
pub const F_MIN: f32 = 10.0;
pub const F_MAX: f32 = 20_000.0;
/// The most buses one engine watches: every slot there is.
pub const MAX_CHANNELS: usize = bus_core::MAX_SLOT as usize;

/// What kind of problem an event is. The values are the C ABI's.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    TruePeakOver = 0,
    Clipping = 1,
    LoudnessAbove = 2,
    LoudnessBelow = 3,
    Masking = 4,
    LowEndExcess = 5,
    Resonance = 6,
    Phase = 7,
    MonoCompatibility = 8,
    DcOffset = 9,
    Silence = 10,
    Dropout = 11,
}

/// How many kinds there are.
pub const KIND_COUNT: u32 = 12;

impl Kind {
    /// The name the event list shows.
    pub fn name(self) -> &'static str {
        match self {
            Kind::TruePeakOver => "True-peak over",
            Kind::Clipping => "Clipping",
            Kind::LoudnessAbove => "Loudness above target",
            Kind::LoudnessBelow => "Loudness below target",
            Kind::Masking => "Masking",
            Kind::LowEndExcess => "Low-end excess",
            Kind::Resonance => "Resonance",
            Kind::Phase => "Phase",
            Kind::MonoCompatibility => "Mono compatibility",
            Kind::DcOffset => "DC offset",
            Kind::Silence => "Silence",
            Kind::Dropout => "Dropout",
        }
    }

    pub fn from_u32(k: u32) -> Option<Kind> {
        const ALL: [Kind; KIND_COUNT as usize] = [
            Kind::TruePeakOver,
            Kind::Clipping,
            Kind::LoudnessAbove,
            Kind::LoudnessBelow,
            Kind::Masking,
            Kind::LowEndExcess,
            Kind::Resonance,
            Kind::Phase,
            Kind::MonoCompatibility,
            Kind::DcOffset,
            Kind::Silence,
            Kind::Dropout,
        ];
        ALL.get(k as usize).copied()
    }
}

/// How bad. The values are the C ABI's, and order matters: higher is worse.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info = 0,
    Warning = 1,
    Critical = 2,
}

/// One problem event, as it is delivered: when it opens, while it grows
/// (same `id`, at most twice a second) and when it closes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Problem {
    pub id: u32,
    pub kind: Kind,
    pub severity: Severity,
    pub slot: u32,
    /// The other channel's slot for a pair (masking), 0 for none.
    pub other_slot: u32,
    /// Session seconds.
    pub start_s: f64,
    pub end_s: f64,
    /// The frequency range, Hz; both 0 when the problem has none.
    pub freq_lo_hz: f32,
    pub freq_hi_hz: f32,
    /// The value that triggered it, at its worst (see each rule in `detect`).
    pub value: f32,
    pub open: bool,
}

/// One 100 ms point of a channel's loudness history.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HistoryPoint {
    /// Session seconds at the end of the block.
    pub t: f64,
    pub momentary: f32,
    pub short_term: f32,
}

/// A channel's latest reading. Levels in LUFS, LU, dBTP or dBFS; a reading
/// that does not exist (yet) is minus infinity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub slot: u32,
    /// Audio arrived within the last [`channel::LIVE_S`].
    pub live: bool,
    /// Nothing arrived for [`channel::STARVED_S`].
    pub starved: bool,
    /// Frames the bus reported lost since the channel was watched or reset.
    pub dropped: u64,
    pub sample_rate: u32,
    pub momentary: f64,
    pub short_term: f64,
    pub integrated: f64,
    pub range: f64,
    /// Each channel's true peak in the last 100 ms.
    pub true_peak_db: [f64; 2],
    /// The highest true peak and sample peak since the reset.
    pub true_peak_max_db: f64,
    pub sample_peak_db: f64,
    pub plr: f64,
    pub psr: f64,
    /// Over the last second; 0 for silence.
    pub correlation: f64,
    /// |mean| of each channel over the last second, dBFS.
    pub dc_db: [f64; 2],
    /// Stereo short-term minus the mono sum's, LU: positive when mono is
    /// quieter.
    pub mono_drop_lu: f64,
    /// -1 below, 0 within, 1 above the target, 2 not yet measured.
    pub target_verdict: i32,
}

impl Reading {
    pub fn empty(slot: u32) -> Reading {
        let none = f64::NEG_INFINITY;
        Reading {
            slot,
            live: false,
            starved: true,
            dropped: 0,
            sample_rate: 0,
            momentary: none,
            short_term: none,
            integrated: none,
            range: none,
            true_peak_db: [none; 2],
            true_peak_max_db: none,
            sample_peak_db: none,
            plr: none,
            psr: none,
            correlation: 0.0,
            dc_db: [none; 2],
            mono_drop_lu: none,
            target_verdict: 2,
        }
    }
}

/// Where a channel's analysis sends what it produces. The engine's sink
/// writes into the rings; a test's collects.
pub trait Sink {
    /// A fresh event id: unique for the engine's life, never 0.
    fn next_id(&mut self) -> u32;
    fn problem(&mut self, p: Problem);
    /// One spectrogram column, [`BANDS`] bytes.
    fn column(&mut self, col: &[u8]);
    fn history(&mut self, h: HistoryPoint);
}

/// Decibels of a power; minus infinity for none.
#[inline]
pub(crate) fn power_db(p: f64) -> f64 {
    if p > 0.0 {
        10.0 * p.log10()
    } else {
        f64::NEG_INFINITY
    }
}

/// Decibels of an amplitude; minus infinity for none.
#[inline]
pub(crate) fn amp_db(a: f64) -> f64 {
    if a > 0.0 {
        20.0 * a.log10()
    } else {
        f64::NEG_INFINITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_name_and_round_trips() {
        for k in 0..KIND_COUNT {
            let kind = Kind::from_u32(k).expect("in range");
            assert_eq!(kind as u32, k);
            assert!(!kind.name().is_empty());
        }
        assert!(Kind::from_u32(KIND_COUNT).is_none());
    }

    #[test]
    fn decibels_of_nothing_are_minus_infinity() {
        assert_eq!(power_db(0.0), f64::NEG_INFINITY);
        assert_eq!(amp_db(-1.0), f64::NEG_INFINITY);
        assert!((amp_db(0.5) + 6.0206).abs() < 1e-3);
        assert!((power_db(0.1) + 10.0).abs() < 1e-9);
        assert!(Severity::Critical > Severity::Warning);
        let r = Reading::empty(3);
        assert_eq!(r.slot, 3);
        assert_eq!(r.target_verdict, 2);
    }
}

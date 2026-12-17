// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
One watched bus: its `Reader`, and the `Analysis` its audio goes into.

A BUS THAT IS NOT THERE YET is watched anyway: the reader is opened once a
second until it exists. A BUS THAT GOES QUIET for [`REATTACH_S`] is asked to
`reattach`, as spectro-recv does: a Listen-In removed and added again in Live
made a new segment under the same name, and a reader on the old one would
hear nothing forever. Both make system calls and may map memory, which is
why they happen only for a bus that is not delivering -- never in the steady
state.

A RESYNC (the sender claimed afresh, or changed rate) is where the rate is
read again; a new rate rebuilds the analysis's analyzer and restarts its
meters.

THE SESSION TIME OF A SAMPLE. A pump reads what the bus holds, up to a
quarter second; when it reached the live edge, its last frame is "now". The
stream keeps its own time from frame counts while it stays within
[`RESYNC_S`] of that, so blocks are exactly 100 ms apart, and is anchored to
now again when it drifts further (a sender that stalled, a resync). A pump
that did not reach the live edge (a backlog) continues the stream's time.
*/

use bus_core::Reader;

use crate::analysis::Analysis;
use crate::detect::Settings;
use crate::{Reading, Sink};

/// A bus is live while audio arrived within this, s.
pub const LIVE_S: f64 = 1.0;
/// A bus is starved once nothing arrived for this, s (spectro-recv's grace).
pub const STARVED_S: f64 = 0.2;
/// A quiet bus (or one not there) is looked for again this often, s.
pub const REATTACH_S: f64 = 1.0;
/// The stream's own time may drift this far from the wall clock, s.
pub const RESYNC_S: f64 = 0.25;
/// The most one pump reads, s of audio.
pub const PUMP_S: f64 = 0.25;
/// The rates a bus may carry; anything else is read and discarded.
pub const MIN_RATE: u32 = 8_000;
pub const MAX_RATE: u32 = 768_000;
/// The rate assumed before a bus has said.
const DEFAULT_RATE: f64 = 48_000.0;

fn usable(rate: u32) -> bool {
    (MIN_RATE..=MAX_RATE).contains(&rate)
}

pub struct Channel {
    slot: u32,
    reader: Option<Reader>,
    analysis: Analysis,
    /// Whether the bus's rate is one the analysis runs at.
    usable: bool,
    stage: Box<[f32]>,
    /// Session time of the next frame; `None` until anchored.
    next_t: Option<f64>,
    last_audio: f64,
    look_at: f64,
    dropped: u64,
    ever: bool,
}

impl Channel {
    /// Watch bus `slot`. Opens its reader if it exists. Allocates.
    pub fn new(slot: u32, now: f64) -> Channel {
        let reader = Reader::open(slot);
        let rate = reader.as_ref().map_or(0, Reader::sample_rate);
        let mut ch = Channel {
            slot,
            reader,
            analysis: Analysis::new(
                slot,
                if usable(rate) {
                    f64::from(rate)
                } else {
                    DEFAULT_RATE
                },
            ),
            usable: usable(rate),
            stage: Box::new([]),
            next_t: None,
            last_audio: f64::NEG_INFINITY,
            look_at: now + REATTACH_S,
            dropped: 0,
            ever: false,
        };
        ch.size_stage();
        ch
    }

    pub fn slot(&self) -> u32 {
        self.slot
    }

    pub fn analysis(&self) -> &Analysis {
        &self.analysis
    }

    fn size_stage(&mut self) {
        let frames = (self.analysis.rate() * PUMP_S).ceil() as usize;
        if self.stage.len() != frames * 2 {
            self.stage = vec![0.0; frames * 2].into_boxed_slice();
        }
    }

    /// The bus's rate, as the sender states it now.
    fn adopt_rate(&mut self) {
        let rate = self.reader.as_ref().map_or(0, Reader::sample_rate);
        self.usable = usable(rate);
        if self.usable && f64::from(rate) != self.analysis.rate() {
            self.analysis.set_rate(f64::from(rate));
            self.size_stage();
        }
        self.next_t = None;
    }

    /// Read what the bus has and analyse it, at session time `now`.
    pub fn pump(&mut self, now: f64, settings: &Settings, sink: &mut dyn Sink) {
        if self.reader.is_none() {
            if now >= self.look_at {
                self.look_at = now + REATTACH_S;
                self.reader = Reader::open(self.slot);
                if self.reader.is_some() {
                    self.adopt_rate();
                }
            }
            return;
        }

        let mut have = 0usize;
        let mut live_edge = false;
        while let Some(reader) = self.reader.as_mut() {
            let room = self.stage.len() - have * 2;
            if room == 0 {
                break;
            }
            let r = reader.read(&mut self.stage[have * 2..]);
            if r.dropped > 0 {
                self.dropped = self.dropped.saturating_add(r.dropped);
                if self.usable {
                    self.analysis.add_dropped(r.dropped);
                }
            }
            let got = r.frames as usize;
            if r.resynced {
                /* What came before the restart belongs to the old stream. */
                self.analyse(have, now, false, settings, sink);
                self.stage.copy_within(have * 2..(have + got) * 2, 0);
                let before = self.stage.len();
                self.adopt_rate();
                /* A new rate sizes a new stage, and what was read into the
                 * old one is let go. */
                have = if self.stage.len() == before { got } else { 0 };
                if got == 0 {
                    live_edge = true;
                    break;
                }
                continue;
            }
            have += got;
            if got == 0 {
                live_edge = true;
                break;
            }
        }

        if have > 0 {
            self.last_audio = now;
            self.ever = true;
            self.analyse(have, now, live_edge, settings, sink);
        } else if now >= self.look_at && now - self.last_audio >= REATTACH_S {
            self.look_at = now + REATTACH_S;
            if let Some(reader) = self.reader.as_mut() {
                if reader.reattach() {
                    self.adopt_rate();
                }
            }
        }
    }

    fn analyse(
        &mut self,
        frames: usize,
        now: f64,
        live_edge: bool,
        settings: &Settings,
        sink: &mut dyn Sink,
    ) {
        if frames == 0 {
            return;
        }
        if !self.usable {
            return;
        }
        let rate = self.analysis.rate();
        let span = frames as f64 / rate;
        let t = match self.next_t {
            Some(t) if !live_edge || (t + span - now).abs() <= RESYNC_S => t,
            _ => now - span,
        };
        self.analysis
            .process(&self.stage[..frames * 2], t, settings, sink);
        self.next_t = Some(t + span);
    }

    /// Start over: meters, blocks, detectors and the dropped count.
    pub fn reset(&mut self) {
        self.analysis.reset();
        self.dropped = 0;
        self.next_t = None;
    }

    /// Close every open event now.
    pub fn close_all(&mut self, sink: &mut dyn Sink) {
        self.analysis.close_all(sink);
    }

    /// Nothing arrived for [`STARVED_S`] (or ever).
    pub fn starved(&self, now: f64) -> bool {
        !self.ever || now - self.last_audio >= STARVED_S
    }

    pub fn reading(&self, now: f64, settings: &Settings) -> Reading {
        let mut r = self.analysis.reading(self.slot, settings);
        r.live = self.ever && now - self.last_audio < LIVE_S;
        r.starved = self.starved(now);
        r.dropped = self.dropped;
        if !self.usable {
            r.sample_rate = self.reader.as_ref().map_or(0, Reader::sample_rate);
        }
        r
    }
}

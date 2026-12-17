// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * What the end-to-end tests share: signals with known answers, a sender on a
 * real bus (in this checkout's private namespace, .cargo/config.toml), and
 * the pacing that keeps a test from measuring the test machine.
 *
 * PACED BY THE PROGRAM, not only by the clock -- sa-capi's tests' `publish`,
 * across a process boundary. The program under test says how many seconds
 * it has analysed (analyse --progress, watch --ndjson's readings, the MCP
 * readings tool), and no more than AHEAD_S is published beyond that: a
 * loaded machine slows the test down instead of lapping the bus and
 * manufacturing dropouts. Until the program reports anything it has not
 * attached yet, and what is published before that it never reads (a reader
 * starts at the live edge), so until then the clock alone paces; the first
 * report fixes how far ahead the program's count starts.
 */
#![allow(dead_code)]

use std::f64::consts::PI;
use std::time::{Duration, Instant};

use bus_core::{Pusher, Writer};

pub const SR: f64 = 48_000.0;
/// The most a test runs for, whatever happens.
pub const DEADLINE: Duration = Duration::from_secs(90);
/// How far publishing may run ahead of what the program analysed, s.
const AHEAD_S: f64 = 0.5;

/// A 1 kHz tone at twice full scale, clipped: clipping and a true-peak over.
pub fn clipped(seconds: f64) -> Vec<f32> {
    let n = (seconds * SR) as usize;
    (0..n)
        .flat_map(|i| {
            let x = (2.0 * (2.0 * PI * 1000.0 * i as f64 / SR).sin()).clamp(-1.0, 1.0) as f32;
            [x, x]
        })
        .collect()
}

/// Pink-ish noise, deterministic and clean: 60 sines from 60 Hz to 12 kHz,
/// log-spaced, amplitude falling 3 dB an octave, phases spread, peak well
/// below -6 dBFS and no DC. Nothing of warning severity in it.
pub fn clean(seconds: f64) -> Vec<f32> {
    let n = (seconds * SR) as usize;
    let parts: Vec<(f64, f64, f64)> = (0..60)
        .map(|k| {
            let f = 60.0 * (200.0f64).powf(k as f64 / 59.0);
            (f, 0.02 * (60.0 / f).sqrt(), k as f64 * 2.399)
        })
        .collect();
    (0..n)
        .flat_map(|i| {
            let t = i as f64 / SR;
            let x: f64 = parts
                .iter()
                .map(|(f, a, p)| a * (2.0 * PI * f * t + p).sin())
                .sum();
            [x as f32, x as f32]
        })
        .collect()
}

/// A sender on a real bus, looping its audio.
pub struct Feed {
    _writer: Writer,
    pusher: Pusher,
    audio: Vec<f32>,
}

impl Feed {
    pub fn claim(slot: u32, label: &str, audio: Vec<f32>) -> Feed {
        let (mut w, p) =
            Writer::claim(slot, SR as u32).unwrap_or_else(|e| panic!("slot {slot}: {e:?}"));
        w.set_label(label);
        Feed {
            _writer: w,
            pusher: p,
            audio,
        }
    }
}

/// Publishes 10 ms at a time to every feed, paced as the note above says.
pub struct Pacer {
    start: Instant,
    k: usize,
    offset: Option<f64>,
}

impl Default for Pacer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pacer {
    pub fn new() -> Pacer {
        Pacer {
            start: Instant::now(),
            k: 0,
            offset: None,
        }
    }

    pub fn published_s(&self) -> f64 {
        self.k as f64 / 100.0
    }

    /// Publish what is due, given the program has analysed `analysed` s.
    pub fn step(&mut self, feeds: &mut [&mut Feed], analysed: f64) {
        if analysed > 0.0 && self.offset.is_none() {
            self.offset = Some((self.published_s() - analysed).max(0.0));
        }
        let clock = (self.start.elapsed().as_secs_f64() * 100.0) as usize;
        let limit = match self.offset {
            None => clock,
            Some(o) => clock.min(((analysed + o + AHEAD_S) * 100.0) as usize),
        };
        let piece = 480 * 2;
        while self.k <= limit {
            for f in feeds.iter_mut() {
                let at = (self.k * piece) % f.audio.len();
                let end = (at + piece).min(f.audio.len());
                f.pusher.push(&f.audio[at..end]);
            }
            self.k += 1;
        }
    }

    pub fn expired(&self) -> bool {
        self.start.elapsed() > DEADLINE
    }
}

pub fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ni-sound-analysis")
}

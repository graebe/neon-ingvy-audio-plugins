// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
One measurement: an engine, what it watches, and what it has delivered so
far -- the message thread's side of ADR 0009, as the app's EngineModel is,
for a program with no window.

THE RINGS MUST BE DRAINED. The engine's streams are rings that drop the new
item when full, so a reader that looks only now and then would find eleven
seconds of stale spectrogram and no new columns. `pump` drains every ring;
whoever owns a session calls it every [`PUMP`] -- the command line from its
loop, the MCP server from a thread of its own -- and keeps what a report
needs: each channel's analysed seconds (its history points, ten a second),
its last second of columns, and every problem's latest delivery by id.

TIME IS THE STREAM'S. "Measure for N seconds" means N seconds of each
channel's audio, counted by its history points, not N seconds of wall clock:
a loaded machine, or a worker that fell behind, measures the same audio as
an idle one. A channel whose analysis has not moved for [`IDLE_GRACE_S`] is
done once the wall clock has passed N seconds -- slow is not idle, stopped
is -- so an idle bus cannot hold a measurement open; nothing holds one past
[`deadline`].
*/

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sa_core::analysis::spectro_config;
use sa_core::features::BLOCKS_PER_S;
use sa_core::{Engine, HistoryPoint, Problem, Reading, SlotInfo, BANDS};

use crate::resolve::label_of;

/// How often a session's rings are drained.
pub const PUMP: Duration = Duration::from_millis(50);
/// Columns kept per channel: a little over a second at any rate.
const RECENT: usize = 96;
/// A channel whose analysis has not moved for this long is idle, and done
/// once the measurement's seconds have passed on the wall clock, s.
pub const IDLE_GRACE_S: f64 = 3.0;

/// The wall-clock limit of a measurement of `seconds`: only a guard
/// against a measurement that cannot end, so generous -- a machine loaded
/// far past its cores still analyses live audio, only slower, and that
/// measurement is the one asked for.
pub fn deadline(seconds: f64) -> f64 {
    seconds * 4.0 + 30.0
}

/// Every slot, as a scan finds it.
pub fn scan() -> Vec<SlotInfo> {
    let mut out = [SlotInfo {
        slot: 0,
        exists: false,
        live: false,
        sample_rate: 0,
        label: [0; 33],
    }; sa_core::MAX_CHANNELS];
    let n = Engine::scan(&mut out);
    out[..n].to_vec()
}

struct Channel {
    slot: u32,
    label: String,
    /// History points since the watch or the reset.
    points: u64,
    /// When `points` last grew (or the measurement began).
    moved: Instant,
    recent: VecDeque<[u8; BANDS]>,
}

pub struct Session {
    engine: Engine,
    channels: Vec<Channel>,
    problems: BTreeMap<u32, Problem>,
    target: usize,
    ceiling: f64,
    since: Instant,
    history: Vec<HistoryPoint>,
    columns: Vec<u8>,
    deliveries: Vec<Problem>,
}

impl Session {
    /// A running engine watching nothing.
    pub fn new() -> Result<Session, String> {
        let mut engine = Engine::new();
        if !engine.start() {
            return Err("the analysis thread could not be started".into());
        }
        let blank = Problem {
            id: 0,
            kind: sa_core::Kind::Clipping,
            severity: sa_core::Severity::Info,
            slot: 0,
            other_slot: 0,
            start_s: 0.0,
            end_s: 0.0,
            freq_lo_hz: 0.0,
            freq_hi_hz: 0.0,
            value: 0.0,
            open: false,
        };
        Ok(Session {
            engine,
            channels: Vec::new(),
            problems: BTreeMap::new(),
            target: 0,
            ceiling: sa_core::detect::TRUE_PEAK_CEILING_DBTP,
            since: Instant::now(),
            history: vec![
                HistoryPoint {
                    t: 0.0,
                    momentary: 0.0,
                    short_term: 0.0
                };
                256
            ],
            columns: vec![0; 64 * BANDS],
            deliveries: vec![blank; 256],
        })
    }

    /// Watch `slots` from now on, a fresh measurement: everything before is
    /// forgotten, and the session clock starts again.
    pub fn watch(&mut self, slots: &[u32]) -> Result<(), String> {
        if !self.engine.set_watched(slots) {
            return Err("the analysis is busy; try again".into());
        }
        let scan = scan();
        self.channels = (0..self.engine.channels())
            .filter_map(|ch| self.engine.slot_of(ch))
            .map(|slot| Channel {
                slot,
                label: scan
                    .iter()
                    .find(|s| s.slot == slot)
                    .map(label_of)
                    .unwrap_or_default(),
                points: 0,
                moved: Instant::now(),
                recent: VecDeque::with_capacity(RECENT),
            })
            .collect();
        self.reset();
        Ok(())
    }

    /// Meters, history, problems and the clock start over.
    pub fn reset(&mut self) {
        self.engine.reset();
        self.problems.clear();
        for c in &mut self.channels {
            c.points = 0;
            c.moved = Instant::now();
            c.recent.clear();
        }
        self.since = Instant::now();
    }

    pub fn set_target(&mut self, i: usize) {
        self.engine.set_target(i);
        self.target = self.engine.settings().target;
    }

    pub fn set_ceiling(&mut self, dbtp: f64) {
        self.engine.set_true_peak_ceiling(dbtp);
        self.ceiling = self.engine.settings().ceiling_dbtp;
    }

    pub fn target(&self) -> usize {
        self.target
    }

    pub fn ceiling(&self) -> f64 {
        self.ceiling
    }

    pub fn watched(&self) -> Vec<u32> {
        self.channels.iter().map(|c| c.slot).collect()
    }

    /// The label a slot had when it was watched (or last refreshed).
    pub fn label(&self, slot: u32) -> String {
        self.channels
            .iter()
            .find(|c| c.slot == slot)
            .map(|c| c.label.clone())
            .unwrap_or_default()
    }

    /// Who a problem is about: "Drums", "slot 3", or "Kick + Bass".
    pub fn who(&self, p: &Problem) -> String {
        let name = |slot: u32| {
            let l = self.label(slot);
            if l.is_empty() {
                format!("slot {slot}")
            } else {
                l
            }
        };
        if p.other_slot != 0 {
            format!("{} + {}", name(p.slot), name(p.other_slot))
        } else {
            name(p.slot)
        }
    }

    /// The labels as the buses say them now (a Listen-In renamed).
    pub fn refresh_labels(&mut self) {
        let scan = scan();
        for c in &mut self.channels {
            if let Some(s) = scan.iter().find(|s| s.slot == c.slot && s.exists) {
                c.label = label_of(s);
            }
        }
    }

    /// Drain every ring into what the session keeps.
    pub fn pump(&mut self) {
        for (ch, c) in self.channels.iter_mut().enumerate() {
            loop {
                let n = self.engine.take_history(ch, &mut self.history);
                c.points += n as u64;
                if n > 0 {
                    c.moved = Instant::now();
                }
                if n < self.history.len() {
                    break;
                }
            }
            loop {
                let n = self.engine.take_columns(ch, &mut self.columns, 64);
                for col in self.columns[..n * BANDS].as_chunks::<BANDS>().0 {
                    if c.recent.len() == RECENT {
                        c.recent.pop_front();
                    }
                    c.recent.push_back(*col);
                }
                if n < 64 {
                    break;
                }
            }
        }
        loop {
            let n = self.engine.take_problems(&mut self.deliveries);
            for p in &self.deliveries[..n] {
                self.problems.insert(p.id, *p);
            }
            if n < self.deliveries.len() {
                break;
            }
        }
    }

    /// Seconds of audio channel `ch` has analysed.
    pub fn analysed_s(&self, ch: usize) -> f64 {
        self.channels
            .get(ch)
            .map_or(0.0, |c| c.points as f64 / f64::from(BLOCKS_PER_S))
    }

    /// The fewest seconds any watched channel has analysed (0 for none).
    pub fn min_analysed_s(&self) -> f64 {
        (0..self.channels.len())
            .map(|ch| self.analysed_s(ch))
            .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.min(v))))
            .unwrap_or(0.0)
    }

    pub fn channels(&self) -> usize {
        self.channels.len()
    }

    pub fn channel_of(&self, slot: u32) -> Option<usize> {
        self.channels.iter().position(|c| c.slot == slot)
    }

    pub fn reading(&mut self, ch: usize) -> Option<Reading> {
        self.engine.reading(ch)
    }

    /// Every problem so far, its latest delivery, by id.
    pub fn problems(&self) -> impl Iterator<Item = &Problem> {
        self.problems.values()
    }

    /// Channel `ch`'s last second of columns, newest last, and the seconds
    /// they span.
    pub fn last_second(&mut self, ch: usize) -> (Vec<[u8; BANDS]>, f64) {
        let rate = self
            .reading(ch)
            .map(|r| r.sample_rate)
            .filter(|&r| r > 0)
            .unwrap_or(48_000);
        let cfg = spectro_config(f64::from(rate));
        let per_s = f64::from(rate) / cfg.hop as f64;
        let Some(c) = self.channels.get(ch) else {
            return (Vec::new(), 0.0);
        };
        let n = (per_s.ceil() as usize).min(c.recent.len());
        let cols: Vec<[u8; BANDS]> = c.recent.iter().skip(c.recent.len() - n).copied().collect();
        (cols, n as f64 / per_s)
    }

    /// Wall-clock seconds since the watch or the reset.
    pub fn wall_s(&self) -> f64 {
        self.since.elapsed().as_secs_f64()
    }

    /// The engine's session clock.
    pub fn now_s(&self) -> f64 {
        self.engine.now_s()
    }

    /// Whether `seconds` of every channel are measured (see the module
    /// note), and whether the deadline has passed.
    pub fn finished(&self, seconds: f64) -> (bool, bool) {
        let wall = self.wall_s();
        let all = self.channels.iter().all(|c| {
            c.points as f64 / f64::from(BLOCKS_PER_S) >= seconds - 1e-9
                || (wall >= seconds && c.moved.elapsed().as_secs_f64() >= IDLE_GRACE_S)
        });
        (all, wall >= deadline(seconds))
    }

    /// Pump until `seconds` are measured (or forever for `None`), `stop` is
    /// raised, or the deadline passes. `tick` runs after every pump. Whether
    /// the measurement is complete.
    pub fn run(
        &mut self,
        seconds: Option<f64>,
        stop: &AtomicBool,
        mut tick: impl FnMut(&mut Session),
    ) -> bool {
        loop {
            std::thread::sleep(PUMP);
            self.pump();
            tick(self);
            if stop.load(Ordering::Relaxed) {
                return false;
            }
            if let Some(s) = seconds {
                let (done, late) = self.finished(s);
                if done {
                    return true;
                }
                if late {
                    return false;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_idle_session_finishes_at_the_grace_and_nothing_watched_is_done_at_once() {
        let mut s = Session::new().unwrap();
        assert_eq!(s.channels(), 0);
        assert_eq!(s.min_analysed_s(), 0.0);
        assert_eq!(
            s.finished(1.0),
            (true, false),
            "no channel, nothing to wait for"
        );
        /* A slot nobody sends on in this namespace's tests. */
        s.watch(&[16]).unwrap();
        assert_eq!(s.watched(), vec![16]);
        assert_eq!(s.channel_of(16), Some(0));
        assert_eq!(s.analysed_s(5), 0.0);
        assert!(
            !s.finished(0.05).0,
            "within the grace an idle bus may still start"
        );
        let stop = AtomicBool::new(false);
        let mut ticks = 0;
        let t = Instant::now();
        assert!(
            s.run(Some(0.05), &stop, |_| ticks += 1),
            "done once the grace passes"
        );
        assert!(t.elapsed().as_secs_f64() >= IDLE_GRACE_S);
        assert!(ticks > 10);
        let (cols, secs) = s.last_second(0);
        assert!(cols.is_empty() && secs == 0.0);
        assert_eq!(s.last_second(9).0.len(), 0);
        assert_eq!(s.problems().count(), 0);
    }

    #[test]
    fn stop_ends_a_run_incomplete_and_settings_stick() {
        let mut s = Session::new().unwrap();
        s.set_target(11);
        s.set_ceiling(-2.0);
        s.set_ceiling(f64::NAN);
        assert_eq!((s.target(), s.ceiling()), (11, -2.0));
        let stop = AtomicBool::new(true);
        assert!(!s.run(None, &stop, |_| {}));
        assert!(s.now_s() >= 0.0 && s.wall_s() >= 0.0);
        assert_eq!(deadline(10.0), 70.0);
        let p = Problem {
            id: 1,
            kind: sa_core::Kind::Masking,
            severity: sa_core::Severity::Info,
            slot: 3,
            other_slot: 4,
            start_s: 0.0,
            end_s: 1.0,
            freq_lo_hz: 0.0,
            freq_hi_hz: 0.0,
            value: 1.0,
            open: false,
        };
        assert_eq!(s.who(&p), "slot 3 + slot 4");
        s.refresh_labels();
    }
}

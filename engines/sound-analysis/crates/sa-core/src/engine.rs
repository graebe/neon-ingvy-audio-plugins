// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The engine, as two halves: the worker's `Core`, which owns every channel,
pair and detector, and the message thread's `Engine`, which holds the other
ends of the rings and posts commands.

TWO KINDS OF WAY OUT. A reading is a STATE -- only the newest matters -- so
each channel has a triple buffer. Columns, history points, problems and the
clash picture are STREAMS -- every item matters -- so each is an rtrb ring;
one that is full drops the new item and counts it, never blocks.

A RESET MUST NOT LET THE OLD MEASUREMENT BACK IN. Between the message thread
posting it and the worker applying it, the worker may still push history and
problems of the old one. So each of those carries the generation it was made
in, and the message thread discards any that is not of its own. The clash
picture is stamped the same way with the comparison it answers, so a change
of A or B never draws the old pair's columns under the new pair's names.

A CHANGE OF THE WATCH LIST is built on the message thread (the rings, the
triple buffers) and applied by the worker, which opens the readers and builds
the meters and analyzers -- allocation the ADR allows it there. A channel
that stays watched keeps its measurement; one that goes closes its open
events first.
*/

use std::time::Instant;

use ni_spectro::{clash_column, db_span_to_byte, db_to_byte, Config};
use rtrb::{Consumer, Producer, RingBuffer};
use triple_buffer::{Input, Output, TripleBuffer};

use crate::analysis::spectro_config;
use crate::channel::Channel;
use crate::detect::{Masking, Settings};
use crate::features::BLOCKS_PER_S;
use crate::worker::Worker;
use crate::{HistoryPoint, Problem, Reading, Sink, BANDS, MAX_CHANNELS};

/// Commands waiting for the worker.
pub const COMMANDS: usize = 64;
/// Columns a channel's ring holds: about eleven seconds.
pub const COLUMN_RING: usize = 512;
/// History points a channel's ring holds: almost seven minutes.
pub const HISTORY_RING: usize = 4096;
/// Problem deliveries the ring holds.
pub const PROBLEM_RING: usize = 4096;
/// Clash columns the ring holds.
pub const CLASH_RING: usize = 512;
/// A channel's columns the worker keeps from one tick for the clash.
const FRESH: usize = 64;
/// The clash picture's two numbers, as NI Spectrogram draws its own: both
/// sources above this level, dB ...
pub const CLASH_FLOOR_DB: f32 = -60.0;
/// ... and within this of each other, dB.
pub const CLASH_BALANCE_DB: f32 = 12.0;
/// Two channels' blocks are the same moment for the pair rule within this, s.
pub const PAIR_FRESH_S: f64 = 0.3;
/// A clash record: the comparison's epoch, then the column.
const CLASH_RECORD: usize = 4 + BANDS;

/// One item of a stream, with the generation it was made in.
#[derive(Clone, Copy, Debug)]
pub struct Stamped<T> {
    pub gen: u32,
    pub item: T,
}

/// What the message thread asks of the worker.
pub enum Command {
    Watch(Box<Watch>),
    Settings(Settings),
    /// The pair to compare, by slot, and the epoch its picture is stamped with.
    Compare(Option<(u32, u32)>, u32),
    Reset {
        gen: u32,
        origin: Instant,
    },
}

/// A new watch list: the slots, in order, and each one's way out.
pub struct Watch {
    pub slots: Vec<u32>,
    pub outs: Vec<ChannelTx>,
}

/// The worker's end of one channel's outputs.
pub struct ChannelTx {
    reading: Input<Reading>,
    columns: Producer<u8>,
    history: Producer<Stamped<HistoryPoint>>,
}

/// The message thread's end of one channel's outputs.
struct ChannelRx {
    slot: u32,
    reading: Output<Reading>,
    columns: Consumer<u8>,
    history: Consumer<Stamped<HistoryPoint>>,
}

fn channel_rings(slot: u32) -> (ChannelTx, ChannelRx) {
    let (reading, reading_rx) = TripleBuffer::new(&Reading::empty(slot)).split();
    let (columns, columns_rx) = RingBuffer::new(COLUMN_RING * BANDS);
    let (history, history_rx) = RingBuffer::new(HISTORY_RING);
    (
        ChannelTx {
            reading,
            columns,
            history,
        },
        ChannelRx {
            slot,
            reading: reading_rx,
            columns: columns_rx,
            history: history_rx,
        },
    )
}

/* ------------------------------------------------------------- the worker */

struct Slot {
    ch: Channel,
    tx: ChannelTx,
    /// The newest column, for the clash against this channel.
    latest: Box<[u8; BANDS]>,
    /// This tick's columns, for the clash of this channel against another.
    fresh: Box<[u8]>,
    fresh_n: usize,
}

struct Pair {
    a: u32,
    b: u32,
    /// Where the pair rule last stepped, session seconds.
    last_t: f64,
    masking: Box<Masking>,
}

/// Counts of what the rings could not hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lost {
    pub columns: u64,
    pub history: u64,
    pub problems: u64,
    pub clash: u64,
}

/// The worker's half: everything that measures.
pub struct Core {
    commands: Consumer<Command>,
    slots: Vec<Slot>,
    pairs: Vec<Pair>,
    problems: Producer<Stamped<Problem>>,
    clash: Producer<u8>,
    settings: Settings,
    gen: u32,
    compare: Option<(u32, u32)>,
    clash_epoch: u32,
    clash_floor: u8,
    clash_balance: u8,
    next_id: u32,
    origin: Instant,
    lost: Lost,
}

/// The sink one channel's analysis writes into.
struct RingSink<'a> {
    next_id: &'a mut u32,
    gen: u32,
    problems: &'a mut Producer<Stamped<Problem>>,
    lost: &'a mut Lost,
    tx: Option<&'a mut ChannelTx>,
    latest: Option<&'a mut [u8; BANDS]>,
    fresh: Option<(&'a mut [u8], &'a mut usize)>,
}

impl Sink for RingSink<'_> {
    fn next_id(&mut self) -> u32 {
        *self.next_id = self.next_id.wrapping_add(1).max(1);
        *self.next_id
    }

    fn problem(&mut self, p: Problem) {
        if self
            .problems
            .push(Stamped {
                gen: self.gen,
                item: p,
            })
            .is_err()
        {
            self.lost.problems += 1;
        }
    }

    fn column(&mut self, col: &[u8]) {
        if let Some(tx) = self.tx.as_mut() {
            match tx.columns.write_chunk_uninit(BANDS) {
                Ok(chunk) => {
                    chunk.fill_from_iter(col.iter().copied());
                }
                Err(_) => self.lost.columns += 1,
            }
        }
        if let Some(latest) = self.latest.as_mut() {
            latest.copy_from_slice(col);
        }
        if let Some((fresh, n)) = self.fresh.as_mut() {
            if **n < FRESH {
                fresh[**n * BANDS..(**n + 1) * BANDS].copy_from_slice(col);
                **n += 1;
            }
        }
    }

    fn history(&mut self, h: HistoryPoint) {
        if let Some(tx) = self.tx.as_mut() {
            if tx
                .history
                .push(Stamped {
                    gen: self.gen,
                    item: h,
                })
                .is_err()
            {
                self.lost.history += 1;
            }
        }
    }
}

impl Core {
    /// Session seconds now.
    pub fn now(&self) -> f64 {
        self.origin.elapsed().as_secs_f64()
    }

    /// What the rings could not hold so far.
    pub fn lost(&self) -> Lost {
        self.lost
    }

    /// Apply what was posted, read every bus, publish. The worker calls it
    /// every 10 ms with the session time. Allocation-free unless a command
    /// changes the watch list or a bus changes its rate or reappears.
    pub fn tick(&mut self, now: f64) {
        let mut now = now;
        while let Ok(cmd) = self.commands.pop() {
            now = self.apply(cmd, now);
        }

        for s in &mut self.slots {
            s.fresh_n = 0;
            let mut sink = RingSink {
                next_id: &mut self.next_id,
                gen: self.gen,
                problems: &mut self.problems,
                lost: &mut self.lost,
                tx: Some(&mut s.tx),
                latest: Some(&mut s.latest),
                fresh: Some((&mut s.fresh, &mut s.fresh_n)),
            };
            s.ch.pump(now, &self.settings, &mut sink);
        }

        self.clash_picture();

        self.pair_step(now);

        for s in &mut self.slots {
            let r = s.ch.reading(now, &self.settings);
            s.tx.reading.write(r);
        }
    }

    /// Apply one command; returns `now` on the session clock as it stands
    /// after it. A reset moves the clock's origin, and a block stamped with
    /// the time read before it would land in the new session's future.
    fn apply(&mut self, cmd: Command, now: f64) -> f64 {
        match cmd {
            Command::Watch(w) => self.watch(*w, now),
            Command::Settings(s) => self.settings = s,
            Command::Compare(pair, epoch) => {
                self.compare = pair;
                self.clash_epoch = epoch;
            }
            Command::Reset { gen, origin } => {
                /* The same instant, measured from the new origin. */
                let shift = origin
                    .checked_duration_since(self.origin)
                    .map_or(0.0, |d| d.as_secs_f64());
                self.gen = gen;
                self.origin = origin;
                for s in &mut self.slots {
                    s.ch.reset();
                }
                for p in &mut self.pairs {
                    p.masking.reset();
                    p.last_t = f64::NEG_INFINITY;
                }
                return now - shift;
            }
        }
        now
    }

    fn sink<'a>(
        next_id: &'a mut u32,
        gen: u32,
        problems: &'a mut Producer<Stamped<Problem>>,
        lost: &'a mut Lost,
    ) -> RingSink<'a> {
        RingSink {
            next_id,
            gen,
            problems,
            lost,
            tx: None,
            latest: None,
            fresh: None,
        }
    }

    fn watch(&mut self, w: Watch, now: f64) {
        let mut old = core::mem::take(&mut self.slots);
        let mut slots = Vec::with_capacity(MAX_CHANNELS);
        for (slot, tx) in w.slots.into_iter().zip(w.outs) {
            let kept = old
                .iter()
                .position(|s| s.ch.slot() == slot)
                .map(|i| old.swap_remove(i));
            slots.push(match kept {
                Some(mut s) => {
                    s.tx = tx;
                    s
                }
                None => Slot {
                    ch: Channel::new(slot, now),
                    tx,
                    latest: Box::new([0; BANDS]),
                    fresh: vec![0; FRESH * BANDS].into_boxed_slice(),
                    fresh_n: 0,
                },
            });
        }
        let mut sink = Self::sink(
            &mut self.next_id,
            self.gen,
            &mut self.problems,
            &mut self.lost,
        );
        for mut gone in old {
            gone.ch.close_all(&mut sink);
        }

        let mut old_pairs = core::mem::take(&mut self.pairs);
        let mut pairs = Vec::with_capacity(slots.len() * slots.len().saturating_sub(1) / 2);
        for i in 0..slots.len() {
            for j in i + 1..slots.len() {
                let (a, b) = (slots[i].ch.slot(), slots[j].ch.slot());
                let kept = old_pairs
                    .iter()
                    .position(|p| (p.a, p.b) == (a, b) || (p.a, p.b) == (b, a))
                    .map(|k| old_pairs.swap_remove(k));
                pairs.push(kept.unwrap_or_else(|| Pair {
                    a,
                    b,
                    last_t: f64::NEG_INFINITY,
                    masking: Box::new(Masking::new()),
                }));
            }
        }
        for mut gone in old_pairs {
            gone.masking.close(gone.a, gone.b, &mut sink);
        }
        self.slots = slots;
        self.pairs = pairs;
    }

    fn find(&self, slot: u32) -> Option<usize> {
        self.slots.iter().position(|s| s.ch.slot() == slot)
    }

    fn clash_picture(&mut self) {
        let Some((a, b)) = self.compare else { return };
        let (Some(ia), Some(ib)) = (self.find(a), self.find(b)) else {
            return;
        };
        let epoch = self.clash_epoch.to_le_bytes();
        let (sa, sb) = (&self.slots[ia], &self.slots[ib]);
        let mut out = [0u8; BANDS];
        for col in sa.fresh.as_chunks::<BANDS>().0.iter().take(sa.fresh_n) {
            clash_column(
                col,
                &sb.latest[..],
                &mut out,
                self.clash_floor,
                self.clash_balance,
            );
            match self.clash.write_chunk_uninit(CLASH_RECORD) {
                Ok(chunk) => {
                    chunk.fill_from_iter(epoch.iter().chain(out.iter()).copied());
                }
                Err(_) => self.lost.clash += 1,
            }
        }
    }

    /*
     * THE PAIR RULE STEPS ON THE STREAMS' TIME, not the wall clock's: once
     * per 100 ms of the newer channel's blocks, with both channels' latest
     * band levels when the two blocks are within PAIR_FRESH_S of each other.
     * A worker that runs late (a loaded machine) then judges the same
     * moments it would have judged on time, rather than calling every block
     * stale. A pair whose channels both went quiet steps on the wall clock
     * with nothing, so its event closes.
     */
    fn pair_step(&mut self, now: f64) {
        let step = 1.0 / f64::from(BLOCKS_PER_S);
        let mut sink = Self::sink(
            &mut self.next_id,
            self.gen,
            &mut self.problems,
            &mut self.lost,
        );
        for p in &mut self.pairs {
            let a = self.slots.iter().find(|s| s.ch.slot() == p.a);
            let b = self.slots.iter().find(|s| s.ch.slot() == p.b);
            let (Some(a), Some(b)) = (a, b) else { continue };
            let (x, y) = (a.ch.analysis().last_block(), b.ch.analysis().last_block());
            let newest = x
                .map_or(f64::NEG_INFINITY, |x| x.t_end)
                .max(y.map_or(f64::NEG_INFINITY, |y| y.t_end));
            let axis = a.ch.analysis().axis();
            if newest >= p.last_t + step - 1e-6 {
                p.last_t = newest;
                let levels = match (x, y) {
                    (Some(x), Some(y))
                        if x.bands_valid
                            && y.bands_valid
                            && (x.t_end - y.t_end).abs() <= PAIR_FRESH_S =>
                    {
                        Some((&x.bands, &y.bands))
                    }
                    _ => None,
                };
                p.masking.step(newest, levels, axis, (p.a, p.b), &mut sink);
            } else if p.masking.is_open()
                && a.ch.starved(now)
                && b.ch.starved(now)
                && now >= p.last_t + step
            {
                p.last_t = now;
                p.masking.step(now, None, axis, (p.a, p.b), &mut sink);
            }
        }
    }
}

/* ------------------------------------------------------- the message side */

/// One slot as `scan` sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotInfo {
    pub slot: u32,
    pub exists: bool,
    pub live: bool,
    pub sample_rate: u32,
    /// The sender's label, NUL-terminated.
    pub label: [u8; 33],
}

/// The message thread's half.
pub struct Engine {
    commands: Producer<Command>,
    /// The worker's half until `start` hands it to the thread.
    core: Option<Box<Core>>,
    worker: Option<Worker>,
    channels: Vec<ChannelRx>,
    problems: Consumer<Stamped<Problem>>,
    clash: Consumer<u8>,
    settings: Settings,
    gen: u32,
    compare: Option<(u32, u32)>,
    clash_epoch: u32,
    origin: Instant,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Engine {
        let (commands, commands_rx) = RingBuffer::new(COMMANDS);
        let (problems, problems_rx) = RingBuffer::new(PROBLEM_RING);
        let (clash, clash_rx) = RingBuffer::new(CLASH_RING * CLASH_RECORD);
        let origin = Instant::now();
        let db = Config::default();
        let core = Core {
            commands: commands_rx,
            slots: Vec::with_capacity(MAX_CHANNELS),
            pairs: Vec::new(),
            problems,
            clash,
            settings: Settings::default(),
            gen: 0,
            compare: None,
            clash_epoch: 0,
            clash_floor: db_to_byte(CLASH_FLOOR_DB, db.db_floor, db.db_ceil),
            clash_balance: db_span_to_byte(CLASH_BALANCE_DB, db.db_floor, db.db_ceil),
            next_id: 0,
            origin,
            lost: Lost::default(),
        };
        Engine {
            commands,
            core: Some(Box::new(core)),
            worker: None,
            channels: Vec::new(),
            problems: problems_rx,
            clash: clash_rx,
            settings: Settings::default(),
            gen: 0,
            compare: None,
            clash_epoch: 0,
            origin,
        }
    }

    /// Start the worker. True once it runs (again true if it already did).
    pub fn start(&mut self) -> bool {
        if self.worker.is_some() {
            return true;
        }
        let Some(mut core) = self.core.take() else {
            return false;
        };
        /* The session clock starts with the analysis. */
        let origin = Instant::now();
        core.origin = origin;
        self.origin = origin;
        match Worker::start(core) {
            Ok(w) => {
                self.worker = Some(w);
                true
            }
            Err(core) => {
                self.core = Some(core);
                false
            }
        }
    }

    pub fn running(&self) -> bool {
        self.worker.is_some()
    }

    /// One worker tick on this thread, for an engine whose worker was not
    /// started: what the tests drive. False once the worker runs.
    pub fn step(&mut self) -> bool {
        match self.core.as_mut() {
            Some(core) => {
                let now = core.now();
                core.tick(now);
                true
            }
            None => false,
        }
    }

    /// `step` at a session time of the caller's choosing.
    pub fn step_at(&mut self, now: f64) -> bool {
        match self.core.as_mut() {
            Some(core) => {
                core.tick(now);
                true
            }
            None => false,
        }
    }

    /// The core, while no worker holds it (tests).
    pub fn core(&self) -> Option<&Core> {
        self.core.as_deref()
    }

    fn post(&mut self, cmd: Command) -> bool {
        self.commands.push(cmd).is_ok()
    }

    /// Every slot, 1 ..= 16, into `out`; returns how many were written.
    pub fn scan(out: &mut [SlotInfo]) -> usize {
        let mut n = 0;
        for (slot, o) in (1..=bus_core::MAX_SLOT).zip(out.iter_mut()) {
            let mut info = SlotInfo {
                slot,
                exists: false,
                live: false,
                sample_rate: 0,
                label: [0; 33],
            };
            if let Some(p) = bus_core::probe(slot) {
                info.exists = true;
                info.live = p.live;
                info.sample_rate = p.sample_rate;
                let bytes = p.label.as_bytes();
                let len = bytes.len().min(32);
                info.label[..len].copy_from_slice(&bytes[..len]);
            }
            *o = info;
            n += 1;
        }
        n
    }

    /// Watch these slots, in this order: duplicates and slots outside
    /// 1 ..= 16 are left out. False if the worker's queue was full (nothing
    /// changed).
    pub fn set_watched(&mut self, slots: &[u32]) -> bool {
        let mut list: Vec<u32> = Vec::with_capacity(MAX_CHANNELS);
        for &s in slots {
            if (1..=bus_core::MAX_SLOT).contains(&s)
                && !list.contains(&s)
                && list.len() < MAX_CHANNELS
            {
                list.push(s);
            }
        }
        let (txs, rxs): (Vec<_>, Vec<_>) = list.iter().map(|&s| channel_rings(s)).unzip();
        if !self.post(Command::Watch(Box::new(Watch {
            slots: list.clone(),
            outs: txs,
        }))) {
            return false;
        }
        self.channels = rxs;
        if let Some((a, b)) = self.compare {
            if !list.contains(&a) || !list.contains(&b) {
                self.compare = None;
                self.clash_epoch = self.clash_epoch.wrapping_add(1);
                self.post(Command::Compare(None, self.clash_epoch));
            }
        }
        true
    }

    pub fn channels(&self) -> usize {
        self.channels.len()
    }

    /// The slot channel `ch` watches.
    pub fn slot_of(&self, ch: usize) -> Option<u32> {
        self.channels.get(ch).map(|c| c.slot)
    }

    /// Channel `ch`'s latest reading.
    pub fn reading(&mut self, ch: usize) -> Option<Reading> {
        self.channels.get_mut(ch).map(|c| *c.reading.read())
    }

    /// Bands in a column.
    pub fn bands(&self) -> usize {
        BANDS
    }

    /// The band centres, Hz, as at 48 kHz (every rate from 40 to 176.4 kHz
    /// has the same axis). Returns how many were written.
    pub fn band_hz(out: &mut [f32]) -> usize {
        let cfg = spectro_config(48_000.0);
        ni_spectro::centres_for(
            out,
            BANDS,
            cfg.fft_size / 2 + 1,
            cfg.sample_rate,
            cfg.f_min,
            cfg.f_max,
        )
    }

    /// Channel `ch`'s new columns, oldest first, `BANDS` bytes each, at most
    /// `max_cols` and as many as `out` holds.
    pub fn take_columns(&mut self, ch: usize, out: &mut [u8], max_cols: usize) -> usize {
        let Some(c) = self.channels.get_mut(ch) else {
            return 0;
        };
        let n = (c.columns.slots() / BANDS)
            .min(max_cols)
            .min(out.len() / BANDS);
        if n == 0 {
            return 0;
        }
        let Ok(chunk) = c.columns.read_chunk(n * BANDS) else {
            return 0;
        };
        let (x, y) = chunk.as_slices();
        out[..x.len()].copy_from_slice(x);
        out[x.len()..x.len() + y.len()].copy_from_slice(y);
        chunk.commit_all();
        n
    }

    /// Channel `ch`'s new history points of this measurement, oldest first.
    pub fn take_history(&mut self, ch: usize, out: &mut [HistoryPoint]) -> usize {
        let gen = self.gen;
        let Some(c) = self.channels.get_mut(ch) else {
            return 0;
        };
        let mut n = 0;
        while n < out.len() {
            let Ok(h) = c.history.pop() else { break };
            if h.gen == gen {
                out[n] = h.item;
                n += 1;
            }
        }
        n
    }

    /// Compare channel `a` against channel `b` (indices now; remembered by
    /// slot). -1 for either, or one out of range, or the two the same: none.
    pub fn set_compare(&mut self, a: i32, b: i32) {
        let slot = |i: i32| usize::try_from(i).ok().and_then(|i| self.slot_of(i));
        let pair = match (slot(a), slot(b)) {
            (Some(x), Some(y)) if x != y => Some((x, y)),
            _ => None,
        };
        self.clash_epoch = self.clash_epoch.wrapping_add(1);
        if self.post(Command::Compare(pair, self.clash_epoch)) {
            self.compare = pair;
        }
    }

    /// The compared pair, by slot.
    pub fn compare(&self) -> Option<(u32, u32)> {
        self.compare
    }

    /// The clash picture's new columns, aligned with A's.
    pub fn take_clash(&mut self, out: &mut [u8], max_cols: usize) -> usize {
        let epoch = self.clash_epoch.to_le_bytes();
        let mut kept = 0;
        while kept < max_cols && (kept + 1) * BANDS <= out.len() {
            let Ok(chunk) = self.clash.read_chunk(CLASH_RECORD) else {
                break;
            };
            let (x, y) = chunk.as_slices();
            let mut bytes = x.iter().chain(y).copied();
            let stamp: [u8; 4] = core::array::from_fn(|_| bytes.next().unwrap_or(0));
            if stamp == epoch {
                for (o, b) in out[kept * BANDS..(kept + 1) * BANDS].iter_mut().zip(bytes) {
                    *o = b;
                }
                kept += 1;
            }
            chunk.commit_all();
        }
        kept
    }

    /// New problem deliveries of this measurement, oldest first.
    pub fn take_problems(&mut self, out: &mut [Problem]) -> usize {
        let mut n = 0;
        while n < out.len() {
            let Ok(p) = self.problems.pop() else { break };
            if p.gen == self.gen {
                out[n] = p.item;
                n += 1;
            }
        }
        n
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }

    /// Judge loudness against target `i` of ni-loudness's TARGETS (ignored
    /// out of range).
    pub fn set_target(&mut self, i: usize) {
        if i < ni_loudness::TARGETS.len() {
            let s = Settings {
                target: i,
                ..self.settings
            };
            if self.post(Command::Settings(s)) {
                self.settings = s;
            }
        }
    }

    /// The true-peak ceiling, dBTP (ignored unless finite).
    pub fn set_true_peak_ceiling(&mut self, dbtp: f64) {
        if dbtp.is_finite() {
            let s = Settings {
                ceiling_dbtp: dbtp,
                ..self.settings
            };
            if self.post(Command::Settings(s)) {
                self.settings = s;
            }
        }
    }

    /// Meters, history and problems start over, and so does the clock.
    pub fn reset(&mut self) {
        let gen = self.gen.wrapping_add(1);
        let origin = Instant::now();
        if self.post(Command::Reset { gen, origin }) {
            self.gen = gen;
            self.origin = origin;
            while self.problems.pop().is_ok() {}
            for c in &mut self.channels {
                while c.history.pop().is_ok() {}
            }
        }
    }

    /// Session seconds.
    pub fn now_s(&self) -> f64 {
        self.origin.elapsed().as_secs_f64()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        /* The core comes back and is freed here, on the message thread. */
        if let Some(mut w) = self.worker.take() {
            drop(w.stop());
        }
    }
}

#[cfg(test)]
mod tests;

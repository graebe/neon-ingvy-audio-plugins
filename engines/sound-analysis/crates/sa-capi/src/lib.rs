// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The `sa_*` C ABI: NI Sound Analysis's engine as its JUCE app holds it. The
contract is docs/adr/0009-sound-analysis-app.md's ABI block; this file is it.

WHAT THIS CRATE IS ALLOWED TO DO: null-check, bound-check, copy into C memory,
and hand the call to `sa-core`. What anything measures or detects is decided
there.

THE HEADER IS GENERATED. `build.rs` runs cbindgen over this file and writes
`sa_capi.h` at build time; engines/sound-analysis/tests/test_core.c compiles
against it and links this archive.

ONE THREAD CALLS ALL OF IT: the app's message thread. The engine's own
worker thread is started by `sa_start` and joined by `sa_free`; it is reached
only through wait-free rings and triple buffers, never through these calls.
So nothing here locks, and the handle is not to be shared between threads.
The pure functions -- `sa_problem_kind_name`, `sa_target_*` -- may be called
from any thread.

  sa_new, sa_start, sa_free                 the engine's life
  sa_scan                                   every slot, by probing (1 Hz)
  sa_set_watched, sa_set_compare,           posted to the worker: applied at
  sa_set_target, sa_set_true_peak_ceiling,  its next tick (within 10 ms)
  sa_reset
  sa_reading                                a channel's latest reading
  sa_take_columns, sa_take_history,         drain a ring: each item is
  sa_take_clash, sa_take_problems           delivered once

EVERY POINTER MAY BE NULL: a null handle or buffer does nothing and returns
0, false or minus infinity. Nothing here unwinds into C (the workspace sets
`panic = "abort"`).
*/

use std::os::raw::c_char;

use ni_loudness::TARGETS;
use sa_core::{Engine, HistoryPoint, Kind, Problem, Reading, SlotInfo, BANDS};

/// Slots a bus can be on: 1 ..= SA_MAX_SLOTS.
pub const SA_MAX_SLOTS: u32 = 16;

/// The engine handle. Opaque to C.
pub struct SaEngine {
    engine: Engine,
}

/// The handle's C name, as the ADR spells it.
#[allow(non_camel_case_types)]
pub type sa_engine_t = SaEngine;

/// One slot, as `sa_scan` sees it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SaSlotInfo {
    pub slot: u32,
    /// A bus has existed on the slot since the machine started.
    pub exists: bool,
    /// Its sender holds it now.
    pub live: bool,
    pub sample_rate: u32,
    /// The sender's label, UTF-8, NUL-terminated.
    pub label: [c_char; 33],
}

/// A channel's latest reading. Levels in LUFS, LU, dBTP or dBFS; one that
/// does not exist (yet) is minus infinity.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SaReading {
    pub slot: u32,
    /// Audio arrived within the last second.
    pub live: bool,
    /// Nothing arrived for 200 ms (or ever).
    pub starved: bool,
    /// Frames the bus reported lost since the channel was watched or reset.
    pub dropped: u64,
    pub sample_rate: u32,
    pub momentary: f64,
    pub short_term: f64,
    pub integrated: f64,
    /// Loudness range, LU.
    pub range: f64,
    /// Left's and right's true peak in the last 100 ms.
    pub true_peak_db: [f64; 2],
    /// The highest true peak and sample peak since the reset.
    pub true_peak_max_db: f64,
    pub sample_peak_db: f64,
    pub plr: f64,
    pub psr: f64,
    /// Over the last second, -1 ..= 1; 0 in silence.
    pub correlation: f64,
    /// |mean| of each side over the last second, dBFS.
    pub dc_db: [f64; 2],
    /// Stereo short-term minus the mono sum's ((L + R) / sqrt 2), LU:
    /// positive when mono is quieter.
    pub mono_drop_lu: f64,
    /// -1 below, 0 within, 1 above the target, 2 not yet (10 s measured).
    pub target_verdict: i32,
}

/// One 100 ms point of a channel's loudness history.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SaHistoryPoint {
    /// Session seconds.
    pub t: f64,
    pub momentary: f32,
    pub short_term: f32,
}

/// One problem delivery: when it opens, while it grows (the same `id`, at
/// most twice a second) and when it closes (`open` false).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SaProblem {
    pub id: u32,
    /// An `SaProblemKind`.
    pub kind: u32,
    /// An `SaSeverity`.
    pub severity: u32,
    pub slot: u32,
    /// The other channel's slot for a pair (masking); 0 for none.
    pub other_slot: u32,
    /// Session seconds.
    pub start_s: f64,
    pub end_s: f64,
    /// Hz; both 0 when the problem has no frequency range.
    pub freq_lo_hz: f32,
    pub freq_hi_hz: f32,
    /// What triggered it, at its worst: dBTP, samples, LU, dB, correlation,
    /// dBFS or milliseconds, by kind (engines/sound-analysis/README.md).
    pub value: f32,
    pub open: bool,
}

/// What `SaProblem::kind` holds.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaProblemKind {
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

/// What `SaProblem::severity` holds.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaSeverity {
    Info = 0,
    Warning = 1,
    Critical = 2,
}

/// A delivery target, as ni-loudness's table states it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SaTarget {
    /// The integrated loudness aimed at, LUFS.
    pub loudness: f64,
    /// How far from it still complies, LU (either side).
    pub tolerance: f64,
    /// The highest true peak allowed, dBTP.
    pub true_peak: f64,
    /// The highest short-term loudness allowed, LUFS; minus infinity for none.
    pub max_short_term: f64,
}

/* ------------------------------------------------------------ the engine */

/// A new engine, watching nothing, its worker not yet started.
#[no_mangle]
pub extern "C" fn sa_new() -> *mut sa_engine_t {
    Box::into_raw(Box::new(SaEngine {
        engine: Engine::new(),
    }))
}

/// Start the worker; the session clock starts with it. True once it runs
/// (also when it already did).
///
/// # Safety
/// `e` is null or from `sa_new`.
#[no_mangle]
pub unsafe extern "C" fn sa_start(e: *mut sa_engine_t) -> bool {
    e.as_mut().is_some_and(|e| e.engine.start())
}

/// Stop and join the worker, and free everything.
///
/// # Safety
/// `e` is null or from `sa_new`, and not used after.
#[no_mangle]
pub unsafe extern "C" fn sa_free(e: *mut sa_engine_t) {
    if !e.is_null() {
        drop(Box::from_raw(e));
    }
}

/* ------------------------------------------------------------- discovery */

/// Probe slots 1 .. into `out`, at most `max` of them, existing or not:
/// returns how many were written. Opens nothing it does not close.
///
/// # Safety
/// `e` is null or live; `out` is null or has room for `max`.
#[no_mangle]
pub unsafe extern "C" fn sa_scan(e: *mut sa_engine_t, out: *mut SaSlotInfo, max: u32) -> u32 {
    if e.is_null() || out.is_null() || max == 0 {
        return 0;
    }
    let mut infos = [SlotInfo {
        slot: 0,
        exists: false,
        live: false,
        sample_rate: 0,
        label: [0; 33],
    }; SA_MAX_SLOTS as usize];
    let n = Engine::scan(&mut infos[..(max as usize).min(SA_MAX_SLOTS as usize)]);
    for (i, s) in infos.iter().take(n).enumerate() {
        out.add(i).write(SaSlotInfo {
            slot: s.slot,
            exists: s.exists,
            live: s.live,
            sample_rate: s.sample_rate,
            label: s.label.map(|b| b as c_char),
        });
    }
    n as u32
}

/// Watch these `n` slots, in this order (duplicates and slots outside
/// 1 ..= 16 are left out). Channel indices follow the order. A channel that
/// stays keeps its measurement.
///
/// # Safety
/// `e` is null or live; `slots` is null or holds `n` values.
#[no_mangle]
pub unsafe extern "C" fn sa_set_watched(e: *mut sa_engine_t, slots: *const u32, n: u32) {
    let Some(e) = e.as_mut() else { return };
    let list: &[u32] = if slots.is_null() || n == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(slots, n as usize)
    };
    e.engine.set_watched(list);
}

/// The watched channels: the count `sa_set_watched` kept.
///
/// # Safety
/// `e` is null or live.
#[no_mangle]
pub unsafe extern "C" fn sa_channels(e: *const sa_engine_t) -> u32 {
    e.as_ref().map_or(0, |e| e.engine.channels() as u32)
}

/* ------------------------------------------------------------- readings */

fn c_reading(r: &Reading) -> SaReading {
    SaReading {
        slot: r.slot,
        live: r.live,
        starved: r.starved,
        dropped: r.dropped,
        sample_rate: r.sample_rate,
        momentary: r.momentary,
        short_term: r.short_term,
        integrated: r.integrated,
        range: r.range,
        true_peak_db: r.true_peak_db,
        true_peak_max_db: r.true_peak_max_db,
        sample_peak_db: r.sample_peak_db,
        plr: r.plr,
        psr: r.psr,
        correlation: r.correlation,
        dc_db: r.dc_db,
        mono_drop_lu: r.mono_drop_lu,
        target_verdict: r.target_verdict,
    }
}

/// Channel `ch`'s latest reading into `out`. False for a channel out of
/// range.
///
/// # Safety
/// `e` is null or live; `out` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn sa_reading(e: *mut sa_engine_t, ch: u32, out: *mut SaReading) -> bool {
    let (Some(e), Some(out)) = (e.as_mut(), out.as_mut()) else {
        return false;
    };
    match e.engine.reading(ch as usize) {
        Some(r) => {
            *out = c_reading(&r);
            true
        }
        None => false,
    }
}

/* ---------------------------------------------------------- spectrograms */

/// Bytes in one column: the bands, 10 Hz .. 20 kHz.
///
/// # Safety
/// `e` is null or live.
#[no_mangle]
pub unsafe extern "C" fn sa_bands(e: *const sa_engine_t) -> u32 {
    e.as_ref().map_or(0, |e| e.engine.bands() as u32)
}

/// The band centres, Hz, ascending, into `out`; returns how many.
///
/// # Safety
/// `e` is null or live; `out` is null or has room for `max`.
#[no_mangle]
pub unsafe extern "C" fn sa_band_hz(e: *const sa_engine_t, out: *mut f32, max: u32) -> u32 {
    if e.is_null() || out.is_null() || max == 0 {
        return 0;
    }
    let out = std::slice::from_raw_parts_mut(out, max as usize);
    Engine::band_hz(out) as u32
}

/// Channel `ch`'s new columns, oldest first, `sa_bands` bytes each (0 is
/// the -96 dB floor, 255 is 0 dB), at most `max_cols`; returns how many.
///
/// # Safety
/// `e` is null or live; `out` is null or has room for `max_cols` columns.
#[no_mangle]
pub unsafe extern "C" fn sa_take_columns(
    e: *mut sa_engine_t,
    ch: u32,
    out: *mut u8,
    max_cols: u32,
) -> u32 {
    let Some(e) = e.as_mut() else { return 0 };
    if out.is_null() || max_cols == 0 {
        return 0;
    }
    let out = std::slice::from_raw_parts_mut(out, max_cols as usize * BANDS);
    e.engine.take_columns(ch as usize, out, max_cols as usize) as u32
}

/// Channel `ch`'s new loudness history points (10 a second), oldest first;
/// returns how many.
///
/// # Safety
/// `e` is null or live; `out` is null or has room for `max`.
#[no_mangle]
pub unsafe extern "C" fn sa_take_history(
    e: *mut sa_engine_t,
    ch: u32,
    out: *mut SaHistoryPoint,
    max: u32,
) -> u32 {
    let Some(e) = e.as_mut() else { return 0 };
    if out.is_null() {
        return 0;
    }
    let mut scratch = [HistoryPoint {
        t: 0.0,
        momentary: 0.0,
        short_term: 0.0,
    }; 64];
    let mut n = 0usize;
    while n < max as usize {
        let want = (max as usize - n).min(scratch.len());
        let got = e.engine.take_history(ch as usize, &mut scratch[..want]);
        for h in &scratch[..got] {
            out.add(n).write(SaHistoryPoint {
                t: h.t,
                momentary: h.momentary,
                short_term: h.short_term,
            });
            n += 1;
        }
        if got < want {
            break;
        }
    }
    n as u32
}

/// Compare channel `a` against channel `b` (indices now; the pair is then
/// followed by slot through later watch lists). -1 for either -- or an
/// index out of range, or the same channel twice -- compares nothing.
///
/// # Safety
/// `e` is null or live.
#[no_mangle]
pub unsafe extern "C" fn sa_set_compare(e: *mut sa_engine_t, a: i32, b: i32) {
    if let Some(e) = e.as_mut() {
        e.engine.set_compare(a, b);
    }
}

/// The clash picture's new columns, `sa_bands` bytes each, one for each of
/// A's columns and in step with them: where A and B are both present and
/// within 12 dB of each other, as NI Spectrogram paints it. Returns how many.
///
/// # Safety
/// `e` is null or live; `out` is null or has room for `max_cols` columns.
#[no_mangle]
pub unsafe extern "C" fn sa_take_clash(e: *mut sa_engine_t, out: *mut u8, max_cols: u32) -> u32 {
    let Some(e) = e.as_mut() else { return 0 };
    if out.is_null() || max_cols == 0 {
        return 0;
    }
    let out = std::slice::from_raw_parts_mut(out, max_cols as usize * BANDS);
    e.engine.take_clash(out, max_cols as usize) as u32
}

/* -------------------------------------------------------------- problems */

fn c_problem(p: &Problem) -> SaProblem {
    SaProblem {
        id: p.id,
        kind: p.kind as u32,
        severity: p.severity as u32,
        slot: p.slot,
        other_slot: p.other_slot,
        start_s: p.start_s,
        end_s: p.end_s,
        freq_lo_hz: p.freq_lo_hz,
        freq_hi_hz: p.freq_hi_hz,
        value: p.value,
        open: p.open,
    }
}

/// New problem deliveries since the last call (or the last reset), oldest
/// first; returns how many.
///
/// # Safety
/// `e` is null or live; `out` is null or has room for `max`.
#[no_mangle]
pub unsafe extern "C" fn sa_take_problems(
    e: *mut sa_engine_t,
    out: *mut SaProblem,
    max: u32,
) -> u32 {
    let Some(e) = e.as_mut() else { return 0 };
    if out.is_null() {
        return 0;
    }
    let none = Problem {
        id: 0,
        kind: Kind::Clipping,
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
    let mut scratch = [none; 64];
    let mut n = 0usize;
    while n < max as usize {
        let want = (max as usize - n).min(scratch.len());
        let got = e.engine.take_problems(&mut scratch[..want]);
        for p in &scratch[..got] {
            out.add(n).write(c_problem(p));
            n += 1;
        }
        if got < want {
            break;
        }
    }
    n as u32
}

/// The kinds' names, NUL-terminated, in `SaProblemKind` order.
static KIND_NAMES: [&str; 12] = [
    "True-peak over\0",
    "Clipping\0",
    "Loudness above target\0",
    "Loudness below target\0",
    "Masking\0",
    "Low-end excess\0",
    "Resonance\0",
    "Phase\0",
    "Mono compatibility\0",
    "DC offset\0",
    "Silence\0",
    "Dropout\0",
];

/// A kind's name, static and NUL-terminated; "" for a kind that does not
/// exist (never null). Any thread.
#[no_mangle]
pub extern "C" fn sa_problem_kind_name(kind: u32) -> *const c_char {
    KIND_NAMES
        .get(kind as usize)
        .map_or(c"".as_ptr(), |s| s.as_ptr().cast())
}

/* --------------------------------------------------------------- targets */

/// How many loudness targets there are. Any thread.
#[no_mangle]
pub extern "C" fn sa_target_count() -> u32 {
    TARGETS.len() as u32
}

/// Target `i`'s name into `out` (at most `cap - 1` bytes and a NUL); returns
/// the name's whole length in bytes, 0 for an index out of range. Any thread.
///
/// # Safety
/// `out` is null or has room for `cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn sa_target_name(i: u32, out: *mut c_char, cap: u32) -> u32 {
    let Some(t) = TARGETS.get(i as usize) else {
        return 0;
    };
    let name = t.name.as_bytes();
    if !out.is_null() && cap > 0 {
        let n = name.len().min(cap as usize - 1);
        for (k, &b) in name[..n].iter().enumerate() {
            out.add(k).write(b as c_char);
        }
        out.add(n).write(0);
    }
    name.len() as u32
}

/// Target `i`'s numbers into `out`. False for an index out of range or a
/// null `out`. Any thread.
///
/// # Safety
/// `out` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn sa_target_info(i: u32, out: *mut SaTarget) -> bool {
    let (Some(t), Some(out)) = (TARGETS.get(i as usize), out.as_mut()) else {
        return false;
    };
    *out = SaTarget {
        loudness: t.loudness,
        tolerance: t.tolerance,
        true_peak: t.true_peak,
        max_short_term: t.max_short_term.unwrap_or(f64::NEG_INFINITY),
    };
    true
}

/// Judge loudness against target `i` (ignored out of range). EBU R128 (0)
/// until set.
///
/// # Safety
/// `e` is null or live.
#[no_mangle]
pub unsafe extern "C" fn sa_set_target(e: *mut sa_engine_t, i: u32) {
    if let Some(e) = e.as_mut() {
        e.engine.set_target(i as usize);
    }
}

/// The true-peak ceiling, dBTP (ignored unless finite). -1.0 until set.
///
/// # Safety
/// `e` is null or live.
#[no_mangle]
pub unsafe extern "C" fn sa_set_true_peak_ceiling(e: *mut sa_engine_t, dbtp: f64) {
    if let Some(e) = e.as_mut() {
        e.engine.set_true_peak_ceiling(dbtp);
    }
}

/// Meters, history and problems start over, and the session clock with
/// them. Undelivered history and problems are discarded.
///
/// # Safety
/// `e` is null or live.
#[no_mangle]
pub unsafe extern "C" fn sa_reset(e: *mut sa_engine_t) {
    if let Some(e) = e.as_mut() {
        e.engine.reset();
    }
}

/// Session seconds: since `sa_start`, or the last `sa_reset`. Minus
/// infinity for a null handle.
///
/// # Safety
/// `e` is null or live.
#[no_mangle]
pub unsafe extern "C" fn sa_now_s(e: *const sa_engine_t) -> f64 {
    e.as_ref().map_or(f64::NEG_INFINITY, |e| e.engine.now_s())
}

#[cfg(test)]
mod tests;

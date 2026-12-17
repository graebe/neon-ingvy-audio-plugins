// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The `lm_*` C ABI: NI Loudness Meter's engine as its JUCE shell holds it.

WHAT THIS CRATE IS ALLOWED TO DO: null-check, bound-check, copy into C memory,
and hand the call to `ni-loudness`. What anything measures is decided there;
the parameter table (`params`) is this product's own.

THE HEADER IS GENERATED. `build.rs` runs cbindgen over this file and writes
`lm_capi.h` at build time; the C test compiles against it and links this
archive.

THREE THREADS AND WHAT EACH MAY CALL:

  any              lm_param_*, lm_target_*,        tables and pure functions
                   lm_normalise, lm_db
  the audio thread lm_shell_begin, lm_core_*,      one block, in that order:
                   lm_shell_end                    begin, rules, layout,
                                                   transport, audio, end
  the message      lm_shell_read, lm_shell_drain,  the latest reading; the
  thread           lm_shell_post_reset             hops since the last drain
  construction     lm_shell_create, _destroy,
                   lm_shell_post_sample_rate

THE WAY OUT IS TWO PATHS, as NI Chord-Detector's is. The readings are a STATE:
only the latest matters, so they are a frame in shell-core's triple buffer
(`LmReading`), published at 100 Hz. The history is a STREAM: every 100 ms hop
matters, so the hops go through an rtrb ring (`LmTick`) the processor drains
on the message thread whether or not a window is open, and one that does not
fit is counted, never silently lost.

EVERY ENTRY POINT THE AUDIO THREAD CALLS IS ALLOCATION-FREE
(`tests/no_alloc.rs`). The workspace sets `panic = "abort"`, because unwinding
out of `extern "C"` is undefined.
*/

use std::os::raw::{c_char, c_int};
use std::sync::Mutex;

use ni_dsp::ffi::{cstr, drop_box, usable_rate};
use ni_loudness::meter::db;
use ni_loudness::{Meter, Speaker, Transport, MAX_CHANNELS, TARGETS};
use shell_core::{capi, Bridge, Model};

pub mod params;
use params::{Param, PARAM_COUNT};

#[cfg(test)]
mod tests;

/* --------------------------------------------------------------- the frame */

/// The most channels a reading reports.
pub const LM_MAX_CHANNELS: usize = 16;

/// What the editor draws from, published by the audio thread. Every level is
/// in LUFS, LU, dBTP or dBFS; a reading that does not exist yet (a window not
/// yet full, silence, nothing measured) is minus infinity.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LmReading {
    /// Bumped by every reset: a new measurement.
    pub epoch: u32,
    /// Hops the history ring could not hold since the instance began.
    pub dropped: u32,
    /// Samples since the reset that were not numbers (NaN, infinite) and were
    /// read as silence; saturates.
    pub invalid: u32,
    /// 1 while the last block was measured (not paused by the transport).
    pub measuring: u8,
    /// How many channels are measured.
    pub channels: u8,
    pub sample_rate: f64,
    /// Measured time since the reset, seconds.
    pub duration: f64,
    pub momentary: f64,
    pub short_term: f64,
    pub integrated: f64,
    pub momentary_max: f64,
    pub short_term_max: f64,
    /// Loudness range (LU) and its 10th and 95th percentiles (LUFS); all
    /// minus infinity until there is one.
    pub range: f64,
    pub range_low: f64,
    pub range_high: f64,
    /// The integrated measurement's relative gate, LUFS.
    pub integrated_gate: f64,
    pub true_peak_max: f64,
    pub true_peak_short_term: f64,
    pub sample_peak_max: f64,
    pub plr: f64,
    pub psr: f64,
    /// Each channel's true peak in the last 100 ms, and its highest since
    /// the reset, dBTP.
    pub channel_true_peak: [f64; LM_MAX_CHANNELS],
    pub channel_true_peak_max: [f64; LM_MAX_CHANNELS],
}

impl LmReading {
    fn empty() -> LmReading {
        let none = f64::NEG_INFINITY;
        LmReading {
            epoch: u32::MAX,
            dropped: 0,
            invalid: 0,
            measuring: 0,
            channels: 0,
            sample_rate: 0.0,
            duration: 0.0,
            momentary: none,
            short_term: none,
            integrated: none,
            momentary_max: none,
            short_term_max: none,
            range: none,
            range_low: none,
            range_high: none,
            integrated_gate: none,
            true_peak_max: none,
            true_peak_short_term: none,
            sample_peak_max: none,
            plr: none,
            psr: none,
            channel_true_peak: [none; LM_MAX_CHANNELS],
            channel_true_peak_max: [none; LM_MAX_CHANNELS],
        }
    }
}

/// One 100 ms hop of the history, in the measurement `epoch`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LmTick {
    pub epoch: u32,
    /// Where it ends, in seconds of measured time.
    pub time: f64,
    pub momentary: f64,
    pub short_term: f64,
    pub integrated: f64,
    /// The highest true peak and sample peak inside it, dBTP and dBFS.
    pub true_peak: f64,
    pub sample_peak: f64,
}

/// A loudspeaker position, as the shell reads it from the host's layout; it
/// decides the channel's BS.1770 weight. The values are ni-loudness's `Speaker`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LmSpeaker {
    Left = 0,
    Right,
    Centre,
    Lfe,
    LeftSurround,
    RightSurround,
    LeftSide,
    RightSide,
    LeftRear,
    RightRear,
    Other,
}

/* --------------------------------------------------------------- the model */

/// The ring's size: about 27 minutes of hops, so a host that starves the
/// message thread for a long while still loses nothing.
const TICKS: usize = 16384;
/// Commands between two blocks.
const QUEUE: usize = 16;

/// The opaque engine handle the audio thread holds between begin and end.
pub struct LmCore {
    meter: Meter,
    ticks: rtrb::Producer<LmTick>,
    dropped: u32,
}

/// What another thread may ask of the engine.
#[derive(Clone, Copy)]
pub enum Command {
    SampleRate(f64),
    Reset,
}

impl Model for LmCore {
    type Command = Command;
    type Frame = LmReading;

    fn new_frame(&self) -> LmReading {
        LmReading::empty()
    }

    fn apply(&mut self, cmd: &Command) {
        match *cmd {
            Command::SampleRate(rate) => self.meter.set_sample_rate(rate),
            Command::Reset => self.meter.reset(),
        }
    }

    fn publish(&self, f: &mut LmReading) {
        let m = &self.meter;
        let none = f64::NEG_INFINITY;
        f.epoch = m.epoch();
        f.dropped = self.dropped;
        f.invalid = m.invalid().min(u64::from(u32::MAX)) as u32;
        f.measuring = m.measuring() as u8;
        f.channels = m.channels() as u8;
        f.sample_rate = m.sample_rate();
        f.duration = m.duration();
        f.momentary = m.momentary();
        f.short_term = m.short_term();
        f.integrated = m.integrated();
        f.momentary_max = m.momentary_max();
        f.short_term_max = m.short_term_max();
        let (range, low, high) = m.range().unwrap_or((none, none, none));
        f.range = range;
        f.range_low = low;
        f.range_high = high;
        f.integrated_gate = m.integrated_gate();
        f.true_peak_max = m.true_peak_max();
        f.true_peak_short_term = m.true_peak_short_term();
        f.sample_peak_max = m.sample_peak_max();
        f.plr = m.plr();
        f.psr = m.psr();
        for c in 0..LM_MAX_CHANNELS {
            let measured = c < m.channels();
            f.channel_true_peak[c] = if measured {
                m.channel_true_peak(c)
            } else {
                none
            };
            f.channel_true_peak_max[c] = if measured {
                m.channel_true_peak_max(c)
            } else {
                none
            };
        }
    }

    /* Nothing a command changes is read back from a view: every reading
     * comes from the engine's latest frame. */
    fn restore(&mut self, _: &LmReading) {}
}

/* --------------------------------------------------------------- the shell */

/// The handle a plugin instance holds.
pub struct LmShell {
    bridge: Bridge<LmCore>,
    /// The message thread's end of the history ring. The audio thread never
    /// touches this lock; it only keeps two message-thread callers apart.
    ticks: Mutex<rtrb::Consumer<LmTick>>,
}

/// A new stereo engine at `sample_rate` (44.1 kHz if that is not positive).
/// Construction only: it allocates.
#[no_mangle]
pub extern "C" fn lm_shell_create(sample_rate: f64) -> *mut LmShell {
    let rate = usable_rate(sample_rate).unwrap_or(44100.0);
    let (producer, consumer) = rtrb::RingBuffer::new(TICKS);
    let core = LmCore {
        meter: Meter::new(rate),
        ticks: producer,
        dropped: 0,
    };
    let bridge = capi::create(core, rate, QUEUE);
    Box::into_raw(Box::new(LmShell {
        bridge,
        ticks: Mutex::new(consumer),
    }))
}

/// # Safety
/// `shell` is null or from `lm_shell_create`, and no thread uses it after.
#[no_mangle]
pub unsafe extern "C" fn lm_shell_destroy(shell: *mut LmShell) {
    drop_box(shell);
}

/// The host's rate, applied at the top of the next block: the measurement
/// starts over. Not the audio thread.
///
/// # Safety
/// `shell` is null or live.
#[no_mangle]
pub unsafe extern "C" fn lm_shell_post_sample_rate(shell: *const LmShell, sample_rate: f64) {
    if let Some(shell) = shell.as_ref() {
        capi::post_sample_rate(&shell.bridge, sample_rate, Command::SampleRate);
    }
}

/// Start the measurement over, at the top of the next block. Not the audio
/// thread.
///
/// # Safety
/// `shell` is null or live.
#[no_mangle]
pub unsafe extern "C" fn lm_shell_post_reset(shell: *const LmShell) {
    if let Some(shell) = shell.as_ref() {
        shell.bridge.post(Command::Reset);
    }
}

/// The audio thread, at the top of a block: the engine, for this block only.
///
/// # Safety
/// `shell` is null or live; the audio thread only, one block at a time; the
/// pointer is not used after `lm_shell_end`.
#[no_mangle]
pub unsafe extern "C" fn lm_shell_begin(shell: *const LmShell) -> *mut LmCore {
    capi::begin(shell.as_ref().map(|s| &s.bridge))
}

/// The audio thread, at the end of a block of `frames`: publishes a frame
/// when one is due.
///
/// # Safety
/// As `lm_shell_begin`, after it.
#[no_mangle]
pub unsafe extern "C" fn lm_shell_end(shell: *const LmShell, frames: u32) {
    if let Some(shell) = shell.as_ref() {
        shell.bridge.end(frames);
    }
}

/// Copy the latest reading into `out`. Not the audio thread.
///
/// # Safety
/// `shell` is null or live; `out` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn lm_shell_read(shell: *const LmShell, out: *mut LmReading) -> bool {
    capi::read_into(shell.as_ref().map(|s| &s.bridge), out.as_mut())
}

/// Move up to `max` hops, oldest first, into `out`; returns how many. The
/// message thread.
///
/// # Safety
/// `shell` is null or live; `out` is null or has room for `max` hops.
#[no_mangle]
pub unsafe extern "C" fn lm_shell_drain(
    shell: *const LmShell,
    out: *mut LmTick,
    max: usize,
) -> usize {
    let Some(shell) = shell.as_ref() else {
        return 0;
    };
    if out.is_null() || max == 0 {
        return 0;
    }
    let Ok(mut ticks) = shell.ticks.lock() else {
        return 0;
    };
    let mut n = 0;
    while n < max {
        let Ok(tick) = ticks.pop() else { break };
        out.add(n).write(tick);
        n += 1;
    }
    n
}

/* ---------------------------------------------- the audio thread, per block */

/// How measuring follows the host: only while it plays, and/or start over
/// whenever it starts. Cheap when unchanged.
///
/// # Safety
/// `core` is null or from `lm_shell_begin`, inside that block.
#[no_mangle]
pub unsafe extern "C" fn lm_core_set_rules(
    core: *mut LmCore,
    while_playing: bool,
    reset_on_play: bool,
) {
    if let Some(core) = core.as_mut() {
        core.meter.set_transport_rules(while_playing, reset_on_play);
    }
}

/// The channels' positions (`LmSpeaker` values), `count` of them, at most 16:
/// their BS.1770 weights. A single channel counts twice when `dual_mono`
/// (a mono signal meant for two loudspeakers). A change starts the
/// measurement over; the same layout again costs a comparison.
///
/// # Safety
/// As `lm_core_set_rules`; `speakers` is null or holds `count` values.
#[no_mangle]
pub unsafe extern "C" fn lm_core_set_layout(
    core: *mut LmCore,
    speakers: *const i32,
    count: usize,
    dual_mono: bool,
) {
    let Some(core) = core.as_mut() else { return };
    if speakers.is_null() || count == 0 {
        return;
    }
    let n = count.min(MAX_CHANNELS);
    let positions = std::slice::from_raw_parts(speakers, n);
    let mut weights = [0.0f64; MAX_CHANNELS];
    for (w, &s) in weights.iter_mut().zip(positions) {
        *w = Speaker::from_i32(s).weight();
    }
    if n == 1 && dual_mono {
        weights[0] *= 2.0;
    }
    core.meter.set_weights(&weights[..n]);
}

/// The host's transport for this block: 0 unknown, 1 playing, 2 stopped,
/// 3 bypassed (never measured, and no transport change). Returns whether this
/// block is measured. A block that is not measured is still processed: the
/// filters follow the audio through a pause.
///
/// # Safety
/// As `lm_core_set_rules`.
#[no_mangle]
pub unsafe extern "C" fn lm_core_begin_block(core: *mut LmCore, transport: i32) -> bool {
    let Some(core) = core.as_mut() else {
        return false;
    };
    core.meter.begin_block(match transport {
        1 => Transport::Playing,
        2 => Transport::Stopped,
        3 => Transport::Bypassed,
        _ => Transport::Unknown,
    })
}

/// Silence for a null channel pointer, in pieces of at most its length.
static ZEROS: [f32; 1024] = [0.0; 1024];

/// One block of `frames` samples on `count` channels (`channels[c]` each).
/// A null channel is silence.
///
/// # Safety
/// As `lm_core_set_rules`; `channels` is null or holds `count` pointers, each
/// null or to `frames` samples.
#[no_mangle]
pub unsafe extern "C" fn lm_core_process(
    core: *mut LmCore,
    channels: *const *const f32,
    count: usize,
    frames: usize,
) {
    let Some(core) = core.as_mut() else { return };
    if channels.is_null() || count == 0 || frames == 0 {
        return;
    }
    let n = count.min(MAX_CHANNELS);
    let pointers = std::slice::from_raw_parts(channels, n);
    let LmCore {
        meter,
        ticks,
        dropped,
    } = core;
    /* A reset happens only between blocks (a command, the transport), so
     * the whole block is in one measurement. */
    let epoch = meter.epoch();
    let mut start = 0usize;
    while start < frames {
        let len = (frames - start).min(ZEROS.len());
        let empty: &[f32] = &[];
        let mut chunk: [&[f32]; MAX_CHANNELS] = [empty; MAX_CHANNELS];
        for (slot, &p) in chunk.iter_mut().zip(pointers) {
            *slot = if p.is_null() {
                &ZEROS[..len]
            } else {
                std::slice::from_raw_parts(p.add(start), len)
            };
        }
        meter.process(&chunk[..n], |t| {
            let tick = LmTick {
                epoch,
                time: t.time,
                momentary: t.momentary,
                short_term: t.short_term,
                integrated: t.integrated,
                true_peak: t.true_peak,
                sample_peak: t.sample_peak,
            };
            if ticks.push(tick).is_err() {
                *dropped = dropped.wrapping_add(1);
            }
        });
        start += len;
    }
}

/// Start the measurement over now: the shell's reset, on the audio thread.
///
/// # Safety
/// As `lm_core_set_rules`.
#[no_mangle]
pub unsafe extern "C" fn lm_core_reset(core: *mut LmCore) {
    if let Some(core) = core.as_mut() {
        core.meter.reset();
    }
}

/* ------------------------------------------------------------ the targets */

/// The longest target name, with its NUL.
pub const LM_TARGET_NAME_MAX: usize = 48;

/// One delivery target (ni-loudness's `targets`). `max_short_term` is minus
/// infinity for a target without a short-term limit.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LmTarget {
    pub name: [c_char; LM_TARGET_NAME_MAX],
    pub loudness: f64,
    pub tolerance: f64,
    pub true_peak: f64,
    pub max_short_term: f64,
    /// 1 when a playback service also raises quiet programmes.
    pub up: u8,
    /// 1 when it raises with a limiter, whatever the true peak (Spotify Loud).
    pub limiter: u8,
    /// 1 for a playback service, 0 for a delivery standard.
    pub service: u8,
}

/// How many targets there are. Any thread.
#[no_mangle]
pub extern "C" fn lm_target_count() -> i32 {
    TARGETS.len() as i32
}

/// Describe target `index` into `out`. False for an index out of range or a
/// null `out`. Any thread.
///
/// # Safety
/// `out` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn lm_target_info(index: i32, out: *mut LmTarget) -> bool {
    let (Some(t), Some(out)) = (
        usize::try_from(index).ok().and_then(|i| TARGETS.get(i)),
        out.as_mut(),
    ) else {
        return false;
    };
    out.name = [0; LM_TARGET_NAME_MAX];
    for (dst, src) in out
        .name
        .iter_mut()
        .zip(t.name.bytes().take(LM_TARGET_NAME_MAX - 1))
    {
        *dst = src as c_char;
    }
    out.loudness = t.loudness;
    out.tolerance = t.tolerance;
    out.true_peak = t.true_peak;
    out.max_short_term = t.max_short_term.unwrap_or(f64::NEG_INFINITY);
    out.up = t.up as u8;
    out.limiter = t.limiter as u8;
    out.service = t.service as u8;
    true
}

/// What a playback normaliser would do (ni-loudness's `Target::normalise`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LmNormalisation {
    /// 0 until there is an integrated loudness.
    pub valid: u8,
    pub gain: f64,
    pub wanted: f64,
    pub true_peak_after: f64,
}

/// The playback gain target `index` would apply to a programme of
/// `integrated` LUFS and highest true peak `true_peak` dBTP. Any thread; a
/// pure function.
#[no_mangle]
pub extern "C" fn lm_normalise(index: i32, integrated: f64, true_peak: f64) -> LmNormalisation {
    let none = LmNormalisation {
        valid: 0,
        gain: 0.0,
        wanted: 0.0,
        true_peak_after: f64::NEG_INFINITY,
    };
    let Some(t) = usize::try_from(index).ok().and_then(|i| TARGETS.get(i)) else {
        return none;
    };
    t.normalise(integrated, true_peak)
        .map_or(none, |n| LmNormalisation {
            valid: 1,
            gain: n.gain,
            wanted: n.wanted,
            true_peak_after: n.true_peak_after,
        })
}

/// Decibels of a linear magnitude, as the engine computes them (minus
/// infinity for silence). Any thread.
#[no_mangle]
pub extern "C" fn lm_db(linear: f64) -> f64 {
    db(linear)
}

/* ------------------------------------------------------ the parameter table */

pub use ni_params::{NiParamInfo, NiParamKind};

fn kind(index: i32) -> Option<ni_params::Kind> {
    Param::from_i32(index).map(|p| p.info().kind)
}

/// How many parameters there are.
#[no_mangle]
pub extern "C" fn lm_param_count() -> i32 {
    PARAM_COUNT as i32
}

/// Describe parameter `index`: every one a choice. Any thread.
///
/// # Safety
/// `out` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn lm_param_info(index: i32, out: *mut NiParamInfo) -> bool {
    ni_params::c_info(kind(index), out)
}

/// Parameter `index`'s stable key into `out`: its length, or -1.
///
/// # Safety
/// `out` is null or has room for `cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn lm_param_key(index: i32, out: *mut c_char, cap: c_int) -> c_int {
    ni_params::c_text(Param::from_i32(index).map(|p| p.info().key), out, cap)
}

/// Parameter `index`'s display name, as `lm_param_key`.
///
/// # Safety
/// As `lm_param_key`.
#[no_mangle]
pub unsafe extern "C" fn lm_param_name(index: i32, out: *mut c_char, cap: c_int) -> c_int {
    ni_params::c_text(Param::from_i32(index).map(|p| p.info().name), out, cap)
}

/// The label of option `option` of parameter `index`, as `lm_param_key`.
///
/// # Safety
/// As `lm_param_key`.
#[no_mangle]
pub unsafe extern "C" fn lm_param_label(
    index: i32,
    option: i32,
    out: *mut c_char,
    cap: c_int,
) -> c_int {
    ni_params::c_text(kind(index).and_then(|k| k.label(option)), out, cap)
}

/// `value` of parameter `index` as its label, as `lm_param_key`.
///
/// # Safety
/// As `lm_param_key`.
#[no_mangle]
pub unsafe extern "C" fn lm_param_text(
    index: i32,
    value: f64,
    out: *mut c_char,
    cap: c_int,
) -> c_int {
    ni_params::c_text(kind(index).and_then(|k| k.choice_text(value)), out, cap)
}

/// What a user typed, read as parameter `index`'s value into `out`.
///
/// # Safety
/// `text` is null or NUL-terminated; `out` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn lm_param_parse(index: i32, text: *const c_char, out: *mut f64) -> bool {
    let (Some(v), Some(out)) = (
        kind(index).and_then(|k| k.choice_of(cstr(text))),
        out.as_mut(),
    ) else {
        return false;
    };
    *out = v;
    true
}

/// `value` as a fraction 0..1 of parameter `index`'s options. Any thread.
#[no_mangle]
pub extern "C" fn lm_param_normalise(index: i32, value: f64) -> f64 {
    kind(index).map_or(0.0, |k| k.normalise(value))
}

/// The option nearest `value`. Any thread.
#[no_mangle]
pub extern "C" fn lm_param_snap(index: i32, value: f64) -> f64 {
    kind(index).map_or(0.0, |k| k.snap(value))
}

/// The option at fraction `normalised`. Any thread.
#[no_mangle]
pub extern "C" fn lm_param_denormalise(index: i32, normalised: f64) -> f64 {
    kind(index).map_or(0.0, |k| k.denormalise(normalised))
}

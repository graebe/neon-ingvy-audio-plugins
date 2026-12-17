// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The engine end to end over real buses, in-process: a bus_core::Writer
 * publishes as NI Listen-In does, and the engine's core is ticked on this
 * thread at session times the test chooses -- so what the worker would do
 * every 10 ms happens exactly when the test says.
 *
 * EACH TEST ITS OWN SLOTS. The tests of one binary run side by side, and the
 * workspace gives the binary a private namespace (NIA_BUS_NS), so slots must
 * only be distinct within this file: 1 ..= 12 here.
 */

use super::*;
use crate::signals::*;
use crate::Kind;

use bus_core::{Pusher, Writer};

fn claim(slot: u32, rate: u32) -> (Writer, Pusher) {
    Writer::claim(slot, rate).unwrap_or_else(|e| panic!("slot {slot} could not be claimed: {e:?}"))
}

/// Publish `audio` (interleaved) in 10 ms pieces, ticking the engine after
/// each, from session time `t`; returns the time after.
fn play(e: &mut Engine, pushers: &mut [(&mut Pusher, &[f32])], t: f64, seconds: f64) -> f64 {
    let piece = 480 * 2;
    let steps = (seconds * 100.0).round() as usize;
    let mut t = t;
    for k in 0..steps {
        for (p, audio) in pushers.iter_mut() {
            let at = (k * piece) % audio.len().max(1);
            let end = (at + piece).min(audio.len());
            p.push(&audio[at..end]);
        }
        t += 0.01;
        e.step_at(t);
    }
    t
}

fn idle(e: &mut Engine, t: f64, seconds: f64) -> f64 {
    let mut t = t;
    for _ in 0..(seconds * 100.0).round() as usize {
        t += 0.01;
        e.step_at(t);
    }
    t
}

fn problems(e: &mut Engine) -> Vec<Problem> {
    let mut out = vec![
        Problem {
            id: 0,
            kind: Kind::Clipping,
            severity: crate::Severity::Info,
            slot: 0,
            other_slot: 0,
            start_s: 0.0,
            end_s: 0.0,
            freq_lo_hz: 0.0,
            freq_hi_hz: 0.0,
            value: 0.0,
            open: false
        };
        1024
    ];
    let n = e.take_problems(&mut out);
    out.truncate(n);
    out
}

fn clipped(seconds: f64) -> Vec<f32> {
    let x: Vec<f32> = sine(1000.0, 2.0, seconds, 0.0)
        .into_iter()
        .map(|s| s.clamp(-1.0, 1.0))
        .collect();
    dual(&x)
}

#[test]
fn a_clipped_bus_is_measured_drawn_and_reported() {
    let (_w, mut p) = claim(1, 48_000);
    let mut e = Engine::new();
    assert!(e.set_watched(&[1, 1, 0, 99]));
    assert_eq!(
        e.channels(),
        1,
        "duplicates and slots that cannot be are left out"
    );
    assert_eq!(e.slot_of(0), Some(1));
    e.step_at(0.0);
    let audio = clipped(2.0);
    play(&mut e, &mut [(&mut p, &audio)], 0.0, 2.0);

    let r = e.reading(0).unwrap();
    assert_eq!(r.slot, 1);
    assert!(r.live && !r.starved);
    assert_eq!(r.sample_rate, 48_000);
    assert!(r.momentary.is_finite());
    assert!(r.true_peak_max_db >= 0.0);
    assert!(e.reading(1).is_none());

    let found = problems(&mut e);
    let clip: Vec<&Problem> = found.iter().filter(|p| p.kind == Kind::Clipping).collect();
    assert!(!clip.is_empty(), "{found:?}");
    assert_eq!(clip[0].slot, 1);
    assert!(clip[0].start_s < 0.3, "{}", clip[0].start_s);

    let mut cols = vec![0u8; 200 * BANDS];
    let n = e.take_columns(0, &mut cols, 200);
    assert!((80..=95).contains(&n), "{n} columns in 2 s");
    assert!(
        cols[..n * BANDS].iter().any(|&b| b > 200),
        "a loud 1 kHz is drawn"
    );
    assert_eq!(e.take_columns(0, &mut cols, 200), 0, "each column once");
    assert_eq!(e.take_columns(5, &mut cols, 200), 0);

    let mut hist = vec![
        HistoryPoint {
            t: 0.0,
            momentary: 0.0,
            short_term: 0.0
        };
        100
    ];
    let n = e.take_history(0, &mut hist);
    assert!((19..=21).contains(&n), "{n} points in 2 s");
    assert!(hist[..n]
        .windows(2)
        .all(|w| (w[1].t - w[0].t - 0.1).abs() < 1e-6));
    assert_eq!(e.take_history(3, &mut hist), 0);
    assert_eq!(e.core().unwrap().lost(), Lost::default());
}

#[test]
fn two_buses_in_one_band_mask_and_the_clash_follows_a() {
    let (_wa, mut pa) = claim(2, 48_000);
    let (_wb, mut pb) = claim(3, 48_000);
    let mut e = Engine::new();
    e.set_watched(&[2, 3]);
    e.set_compare(0, 1);
    assert_eq!(e.compare(), Some((2, 3)));
    e.step_at(0.0);
    let a = dual(&band(1, 750.0, 1300.0, 0.03, 3.0));
    let b = dual(&band(2, 750.0, 1300.0, 0.025, 3.0));
    play(&mut e, &mut [(&mut pa, &a), (&mut pb, &b)], 0.0, 3.0);

    let found = problems(&mut e);
    let m: Vec<&Problem> = found.iter().filter(|p| p.kind == Kind::Masking).collect();
    assert!(!m.is_empty(), "{found:?}");
    assert_eq!((m[0].slot, m[0].other_slot), (2, 3));

    let mut a_cols = vec![0u8; 300 * BANDS];
    let na = e.take_columns(0, &mut a_cols, 300);
    let mut clash = vec![0u8; 300 * BANDS];
    let nc = e.take_clash(&mut clash, 300);
    assert_eq!(nc, na, "one clash column for each of A's");
    let lit = clash[..nc * BANDS].iter().filter(|&&c| c > 0).count();
    assert!(lit > 0, "the shared band clashes");

    /* A new pair: the old pair's undelivered columns are not handed out. */
    play(&mut e, &mut [(&mut pa, &a), (&mut pb, &b)], 3.0, 0.3);
    e.set_compare(1, 0);
    assert_eq!(e.compare(), Some((3, 2)));
    assert_eq!(e.take_clash(&mut clash, 300), 0);
    e.set_compare(-1, 0);
    assert_eq!(e.compare(), None);
    e.set_compare(1, 1);
    assert_eq!(
        e.compare(),
        None,
        "a channel against itself is no comparison"
    );
    e.set_compare(0, 7);
    assert_eq!(e.compare(), None);
}

#[test]
fn a_sender_that_quits_and_comes_back_is_followed() {
    let mut e = Engine::new();
    e.set_watched(&[4]);
    let audio = dual(&sine(440.0, 0.3, 0.5, 0.0));
    let t = {
        let (_w, mut p) = claim(4, 48_000);
        e.step_at(0.0);
        play(&mut e, &mut [(&mut p, &audio)], 0.0, 0.5)
    };
    assert!(e.reading(0).unwrap().live);
    let t = idle(&mut e, t, 1.5);
    let r = e.reading(0).unwrap();
    assert!(!r.live && r.starved, "the sender is gone");

    let (_w, mut p) = claim(4, 48_000);
    let t = play(&mut e, &mut [(&mut p, &audio)], t, 1.5);
    let r = e.reading(0).unwrap();
    assert!(r.live && !r.starved, "the new segment was found");
    let mut hist = vec![
        HistoryPoint {
            t: 0.0,
            momentary: 0.0,
            short_term: 0.0
        };
        100
    ];
    let n = e.take_history(0, &mut hist);
    assert!(
        hist[..n].last().unwrap().t > t - 0.5,
        "and is measured: {:?}",
        hist[n - 1]
    );
}

#[test]
fn a_change_of_sample_rate_reconfigures_the_channel() {
    let (mut w, mut p) = claim(5, 48_000);
    let mut e = Engine::new();
    e.set_watched(&[5]);
    e.step_at(0.0);
    let audio = dual(&sine(440.0, 0.3, 1.0, 0.0));
    let t = play(&mut e, &mut [(&mut p, &audio)], 0.0, 1.0);
    assert_eq!(e.reading(0).unwrap().sample_rate, 48_000);
    w.set_sample_rate(44_100);
    play(&mut e, &mut [(&mut p, &audio)], t, 1.0);
    let r = e.reading(0).unwrap();
    assert_eq!(r.sample_rate, 44_100);
    assert!(r.live);
    assert!(r.momentary.is_finite(), "measuring again at the new rate");
}

#[test]
fn frames_the_bus_lost_are_counted_and_reported() {
    let (_w, mut p) = claim(6, 48_000);
    let mut e = Engine::new();
    e.set_watched(&[6]);
    e.step_at(0.0);
    let tone = dual(&sine(440.0, 0.3, 0.5, 0.0));
    let t = play(&mut e, &mut [(&mut p, &tone)], 0.0, 0.5);
    /* More than the ring holds, with no tick between. */
    let burst = dual(&sine(440.0, 0.3, 4.0, 0.0));
    for piece in burst.chunks(8192 * 2) {
        p.push(piece);
    }
    play(&mut e, &mut [(&mut p, &tone)], t, 1.0);
    let r = e.reading(0).unwrap();
    assert!(r.dropped > 0, "{}", r.dropped);
    let found = problems(&mut e);
    assert!(found.iter().any(|p| p.kind == Kind::Dropout), "{found:?}");
}

#[test]
fn a_bus_that_appears_after_it_was_watched_is_opened() {
    let mut e = Engine::new();
    e.set_watched(&[7]);
    let t = idle(&mut e, 0.0, 0.5);
    let r = e.reading(0).unwrap();
    assert!(!r.live && r.starved);
    assert_eq!(r.sample_rate, 0, "nothing said a rate yet");
    let (_w, mut p) = claim(7, 48_000);
    let audio = dual(&sine(440.0, 0.3, 2.0, 0.0));
    play(&mut e, &mut [(&mut p, &audio)], t, 2.0);
    assert!(e.reading(0).unwrap().live);
}

#[test]
fn a_reset_clears_problems_and_history_and_ids_keep_counting() {
    let (_w, mut p) = claim(8, 48_000);
    let mut e = Engine::new();
    e.set_watched(&[8]);
    e.step_at(0.0);
    let audio = clipped(1.0);
    let t = play(&mut e, &mut [(&mut p, &audio)], 0.0, 0.5);
    let before = problems(&mut e);
    let first_id = before[0].id;
    /* Undelivered problems of the old measurement, then the reset. */
    let t = play(&mut e, &mut [(&mut p, &audio)], t, 0.5);
    e.reset();
    assert!(e.now_s() < 0.5);
    let mut hist = vec![
        HistoryPoint {
            t: 0.0,
            momentary: 0.0,
            short_term: 0.0
        };
        100
    ];
    assert_eq!(e.take_history(0, &mut hist), 0, "the old history is gone");
    assert!(problems(&mut e).is_empty(), "and so are the old problems");
    e.step_at(0.0);
    assert_eq!(
        e.reading(0).unwrap().momentary,
        f64::NEG_INFINITY,
        "the meter starts over"
    );
    play(&mut e, &mut [(&mut p, &audio)], 0.0, 0.5);
    let after = problems(&mut e);
    assert!(!after.is_empty());
    assert!(
        after.iter().all(|p| p.id > first_id),
        "ids are never reused"
    );
    assert!(
        after[0].start_s < 0.5,
        "times are on the new clock: {}",
        after[0].start_s
    );
    let _ = t;
}

#[test]
fn a_channel_that_stays_keeps_its_measurement_and_one_that_goes_closes() {
    let (_w9, mut p9) = claim(9, 48_000);
    let (_w10, mut p10) = claim(10, 48_000);
    let mut e = Engine::new();
    e.set_watched(&[9, 10]);
    e.set_compare(0, 1);
    e.step_at(0.0);
    let clip = clipped(1.0);
    let tone = dual(&sine(440.0, 0.3, 1.0, 0.0));
    let t = play(&mut e, &mut [(&mut p9, &clip), (&mut p10, &tone)], 0.0, 1.0);
    problems(&mut e);
    e.set_watched(&[10]);
    assert_eq!(e.compare(), None, "the pair lost a member");
    e.step_at(t);
    let closed = problems(&mut e);
    assert!(
        closed
            .iter()
            .any(|p| p.slot == 9 && p.kind == Kind::Clipping && !p.open),
        "{closed:?}"
    );
    let r = e.reading(0).unwrap();
    assert_eq!(r.slot, 10);
    assert!(r.momentary.is_finite(), "slot 10 kept its meter");
}

#[test]
fn settings_out_of_range_are_ignored() {
    let mut e = Engine::new();
    e.set_target(3);
    e.set_target(999);
    e.set_true_peak_ceiling(-2.0);
    e.set_true_peak_ceiling(f64::NAN);
    assert_eq!(
        e.settings(),
        Settings {
            target: 3,
            ceiling_dbtp: -2.0
        }
    );
    e.step();
    assert_eq!(e.bands(), BANDS);
    let mut hz = [0.0f32; BANDS];
    assert_eq!(Engine::band_hz(&mut hz), BANDS);
    assert!(hz[0] > 9.0 && hz[BANDS - 1] < 20_001.0 && hz.windows(2).all(|w| w[1] > w[0]));
}

#[test]
fn a_scan_shows_every_slot_and_what_is_on_it() {
    let (mut w, _p) = claim(11, 44_100);
    w.set_label("Bass");
    let mut out = [SlotInfo {
        slot: 0,
        exists: false,
        live: false,
        sample_rate: 0,
        label: [0; 33],
    }; 16];
    assert_eq!(Engine::scan(&mut out), 16);
    let s = out[10];
    assert_eq!(s.slot, 11);
    assert!(s.exists && s.live);
    assert_eq!(s.sample_rate, 44_100);
    assert_eq!(&s.label[..5], b"Bass\0");
    assert_eq!(Engine::scan(&mut out[..3]), 3);
}

#[test]
fn the_worker_runs_and_is_joined() {
    let mut e = Engine::default();
    assert!(!e.running());
    assert!(e.step());
    assert!(e.start());
    assert!(e.running());
    assert!(e.start(), "starting twice is starting once");
    assert!(!e.step(), "the worker has the core now");
    assert!(!e.step_at(1.0));
    assert!(e.core().is_none());
    std::thread::sleep(std::time::Duration::from_millis(30));
    assert!(e.now_s() > 0.0);
    drop(e);
}

#[test]
fn a_full_command_queue_changes_nothing() {
    let mut e = Engine::new();
    for _ in 0..COMMANDS {
        e.set_target(2);
    }
    assert!(!e.set_watched(&[1]), "the queue is full");
    assert_eq!(e.channels(), 0);
    e.step();
    assert!(e.set_watched(&[1]));
}

/*
 * THE WORKER READS THE CLOCK, THEN APPLIES WHAT WAS POSTED. A reset among the
 * posted commands moves the clock's origin, so the time it read is on the old
 * clock; a block cut on that tick must still land on the new one. (Found
 * under load: the first history point after a reset sat a session's length
 * in the future.)
 */
#[test]
fn a_block_cut_on_the_reset_tick_is_on_the_new_clock() {
    let (_w, mut p) = claim(12, 48_000);
    let mut e = Engine::new();
    e.set_watched(&[12]);
    e.step_at(0.0);
    std::thread::sleep(std::time::Duration::from_millis(400));
    p.push(&clipped(0.3));
    let stale = e.now_s();
    assert!(stale >= 0.4);
    e.reset();
    e.step_at(stale);
    let mut hist = vec![
        HistoryPoint {
            t: 0.0,
            momentary: 0.0,
            short_term: 0.0
        };
        100
    ];
    let n = e.take_history(0, &mut hist);
    assert!(n >= 2, "{n} blocks cut on the reset tick");
    let now = e.now_s();
    assert!(
        hist[..n].iter().all(|h| h.t <= now + 0.01),
        "on the new clock: {:?} against {now}",
        hist[..n].iter().map(|h| h.t).collect::<Vec<_>>()
    );
}

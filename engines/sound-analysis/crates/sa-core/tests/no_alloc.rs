// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The worker's steady state under the allocation guard: two live buses, one
 * clipping (events opening, extending, closing), both in one band (the pair
 * rule), compared (the clash picture), read, analysed and published every
 * 10 ms for four seconds. Building the channels -- the watch list's change,
 * which the ADR lets allocate -- happens before the guard.
 */

use std::f64::consts::PI;

use assert_no_alloc::{assert_no_alloc, violation_count, AllocDisabler};
use bus_core::Writer;
use sa_core::{Engine, HistoryPoint, Kind, Problem, Severity, BANDS};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

fn signal(seconds: f64, clip: bool) -> Vec<f32> {
    let n = (seconds * 48_000.0) as usize;
    (0..n)
        .flat_map(|i| {
            let t = i as f64 / 48_000.0;
            let mut x = 0.0;
            for k in 0..30 {
                x += 0.02 * (2.0 * PI * (800.0 + 15.0 * k as f64) * t + k as f64).sin();
            }
            /* Three samples pinned at full scale every 0.3 s: clipping that
             * leaves the band's level as it was. */
            if clip && i % 14_400 < 3 {
                x = 1.0;
            }
            [x as f32, x as f32]
        })
        .collect()
}

#[test]
fn the_worker_allocates_nothing_in_the_steady_state() {
    let (_wa, mut pa) = Writer::claim(15, 48_000).expect("slot 15");
    let (_wb, mut pb) = Writer::claim(16, 48_000).expect("slot 16");
    let a = signal(1.0, true);
    let b = signal(1.0, false);

    let mut e = Engine::new();
    e.set_watched(&[15, 16]);
    e.set_compare(0, 1);
    let mut cols = vec![0u8; 64 * BANDS];
    let mut hist = vec![
        HistoryPoint {
            t: 0.0,
            momentary: 0.0,
            short_term: 0.0
        };
        64
    ];
    let none = Problem {
        id: 0,
        kind: Kind::Clipping,
        severity: Severity::Info,
        slot: 0,
        other_slot: 0,
        start_s: 0.0,
        end_s: 0.0,
        freq_lo_hz: 0.0,
        freq_hi_hz: 0.0,
        value: 0.0,
        open: false,
    };
    let mut problems = vec![none; 256];
    let mut seen = Vec::new();

    let piece = 480 * 2;
    let mut t = 0.0;
    for k in 0..500usize {
        let at = (k * piece) % a.len();
        let mut tick = || {
            pa.push(&a[at..at + piece]);
            pb.push(&b[at..at + piece]);
        };
        t += 0.01;
        if k < 100 {
            /* The watch list is applied and the buses opened here. */
            tick();
            e.step_at(t);
        } else {
            assert_no_alloc(|| {
                tick();
                e.step_at(t);
            });
        }
        e.take_columns(0, &mut cols, 64);
        e.take_columns(1, &mut cols, 64);
        e.take_clash(&mut cols, 64);
        e.take_history(0, &mut hist);
        e.take_history(1, &mut hist);
        let n = e.take_problems(&mut problems);
        seen.extend_from_slice(&problems[..n]);
        let _ = e.reading(0);
    }
    let violations = violation_count();
    assert_eq!(
        violations, 0,
        "the worker allocated or freed {violations} times"
    );
    assert!(
        seen.iter().any(|p| p.kind == Kind::Clipping),
        "the clipping was seen"
    );
    assert!(
        seen.iter().any(|p| p.kind == Kind::Masking),
        "and the masking"
    );
}

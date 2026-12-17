// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
A channel's spectrum as an assistant can reason over it: the spectrogram's
latest second, averaged, reduced to the 31 third-octave bands of IEC 61260
(20 Hz to 20 kHz), with the loudest of them and the low-end balance the
low-end rule judges.

THE COLUMNS ARE THE SPECTROGRAM'S BYTES, linear in dB between ni-spectro's
floor and ceiling; a byte of 0 is "at or below the floor", which is silence
here and adds no power. Averaging is in power, over the columns and then over
the engine's bands inside each third -- each band level is a level per FFT
bin (ni-spectro reduces a band by its peak bin), so the mean of those is the
third's level per bin too, comparable from band to band. The low-end figure
is sa-core's own (`Axis::low_end_excess`), so it is the number the rule
fires on, not a second opinion.
*/

use sa_core::analysis::spectro_config;
use sa_core::detect::Axis;
use sa_core::BANDS;
use serde::Serialize;

/// The third-octave bands' nominal centres, Hz (IEC 61260-1, base 10).
pub const THIRDS: [f32; 31] = [
    20.0, 25.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0,
    500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0,
    8000.0, 10000.0, 12500.0, 16000.0, 20000.0,
];

/// Band `n`'s exact centre: 1 kHz * 10^(n/10), n = -17 (20 Hz) ..= 13 (20 kHz).
fn exact_centre(i: usize) -> f64 {
    1000.0 * 10f64.powf((i as f64 - 17.0) / 10.0)
}

/// The edges of third `i`, Hz.
pub fn third_edges(i: usize) -> (f64, f64) {
    let c = exact_centre(i);
    (c * 10f64.powf(-0.05), c * 10f64.powf(0.05))
}

/// The engine's band levels (dB, per band centre) reduced to thirds: each
/// third the power mean of the bands whose centre falls inside it; minus
/// infinity where they are all silent, and `None` where no band falls inside.
pub fn to_thirds(levels_db: &[f32], centres: &[f32]) -> [Option<f64>; 31] {
    let mut out = [None; 31];
    for (i, o) in out.iter_mut().enumerate() {
        let (lo, hi) = third_edges(i);
        let (mut sum, mut n) = (0.0f64, 0usize);
        for (&c, &db) in centres.iter().zip(levels_db) {
            let c = f64::from(c);
            if c >= lo && c < hi {
                n += 1;
                if db.is_finite() {
                    sum += 10f64.powf(f64::from(db) / 10.0);
                }
            }
        }
        if n > 0 {
            *o = Some(if sum > 0.0 {
                10.0 * (sum / n as f64).log10()
            } else {
                f64::NEG_INFINITY
            });
        }
    }
    out
}

/// Columns (each [`BANDS`] bytes) averaged in power, back to dB per band.
pub fn average_columns<'a>(columns: impl Iterator<Item = &'a [u8; BANDS]>) -> Option<[f32; BANDS]> {
    let cfg = spectro_config(48_000.0);
    let mut sum = [0.0f64; BANDS];
    let mut n = 0usize;
    for col in columns {
        n += 1;
        for (s, &b) in sum.iter_mut().zip(col.iter()) {
            let db = ni_spectro::byte_to_db(b, cfg.db_floor, cfg.db_ceil);
            if db.is_finite() {
                *s += 10f64.powf(f64::from(db) / 10.0);
            }
        }
    }
    if n == 0 {
        return None;
    }
    let mut out = [f32::NEG_INFINITY; BANDS];
    for (o, &s) in out.iter_mut().zip(&sum) {
        if s > 0.0 {
            *o = (10.0 * (s / n as f64).log10()) as f32;
        }
    }
    Some(out)
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Band {
    /// The nominal centre, Hz.
    pub hz: f32,
    /// The level, dB per FFT bin re full scale; `null` for silence.
    pub db: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Spectrum {
    pub slot: u32,
    pub label: String,
    /// How many spectrogram columns were averaged, and the seconds they span.
    pub columns: usize,
    pub seconds: f64,
    /// The 31 third-octave bands, 20 Hz to 20 kHz.
    pub thirds: Vec<Band>,
    /// The three loudest thirds, loudest first.
    pub loudest: Vec<Band>,
    /// The energy-weighted mean frequency, Hz.
    pub centroid_hz: Option<f64>,
    /// The energy 20-120 Hz against 120 Hz-4 kHz, dB over pink noise's
    /// share: the low-end rule's own number (it fires above +6 for 3 s).
    pub low_end_over_pink_db: Option<f64>,
    /// The same, said in a sentence.
    pub summary: String,
}

/// The engine's band centres, Hz, and its axis.
pub fn axis() -> (Vec<f32>, Axis) {
    let mut centres = vec![0.0f32; BANDS];
    sa_core::Engine::band_hz(&mut centres);
    let cfg = spectro_config(48_000.0);
    (centres, Axis::new(48_000.0, cfg.fft_size))
}

/// The summary of `levels` (dB per engine band, the average of `columns`).
pub fn summarise(
    slot: u32,
    label: &str,
    levels: &[f32; BANDS],
    columns: usize,
    seconds: f64,
) -> Spectrum {
    let (centres, axis) = axis();
    let thirds: Vec<Band> = to_thirds(levels, &centres)
        .iter()
        .zip(THIRDS)
        .map(|(db, hz)| Band {
            hz,
            db: db.filter(|d| d.is_finite()),
        })
        .collect();
    let mut loudest: Vec<Band> = thirds.iter().filter(|b| b.db.is_some()).cloned().collect();
    loudest.sort_by(|a, b| b.db.partial_cmp(&a.db).unwrap_or(std::cmp::Ordering::Equal));
    loudest.truncate(3);

    let (mut e, mut ef) = (0.0f64, 0.0f64);
    for (i, &db) in levels.iter().enumerate() {
        if db.is_finite() {
            let w = f64::from(axis.edges[i + 1] - axis.edges[i]);
            let p = 10f64.powf(f64::from(db) / 10.0) * w;
            e += p;
            ef += p * f64::from(centres[i]);
        }
    }
    let centroid_hz = (e > 0.0).then(|| ef / e);
    let low_end_over_pink_db = axis.low_end_excess(levels).filter(|v| v.is_finite());

    let summary = if loudest.is_empty() {
        format!("Slot {slot} ({label}): silent over the last {seconds:.1} s.")
    } else {
        let top: Vec<String> = loudest
            .iter()
            .map(|b| {
                format!(
                    "{} ({:.1} dB)",
                    crate::words::hz(b.hz),
                    b.db.unwrap_or(f64::NAN)
                )
            })
            .collect();
        let low = match low_end_over_pink_db {
            Some(v) if v > sa_core::detect::LOW_END_EXCESS_DB => format!(
                "the low end is {v:+.1} dB over a pink balance, past the rule's +{:.0}",
                sa_core::detect::LOW_END_EXCESS_DB
            ),
            Some(v) => format!("the low end is {v:+.1} dB against a pink balance"),
            None => "no low end to judge".to_string(),
        };
        format!(
            "Slot {slot} ({label}), last {seconds:.1} s: loudest around {}; centre of energy {}; {low}.",
            top.join(", "),
            centroid_hz
                .map(|c| crate::words::hz(c as f32))
                .unwrap_or_else(|| crate::words::NONE.into()),
        )
    };
    Spectrum {
        slot,
        label: label.to_string(),
        columns,
        seconds,
        thirds,
        loudest,
        centroid_hz,
        low_end_over_pink_db,
        summary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thirds_are_iec_and_tile_the_axis() {
        for (i, &nominal) in THIRDS.iter().enumerate() {
            let c = exact_centre(i);
            assert!(
                (c / f64::from(nominal) - 1.0).abs() < 0.03,
                "{nominal} vs {c}"
            );
        }
        for i in 1..THIRDS.len() {
            assert!(
                (third_edges(i).0 / third_edges(i - 1).1 - 1.0).abs() < 1e-12,
                "contiguous"
            );
        }
    }

    #[test]
    fn a_flat_spectrum_is_flat_in_thirds() {
        let (centres, _) = axis();
        let flat = vec![-20.0f32; BANDS];
        for t in to_thirds(&flat, &centres) {
            let v = t.expect("every third holds a band on this axis");
            assert!((v + 20.0).abs() < 1e-4, "{v}");
        }
    }

    #[test]
    fn one_band_is_its_power_shared_by_its_third() {
        /* A known table: ten bands per third, one of them at 0 dB. */
        let centres: Vec<f32> = (0..310)
            .map(|k| {
                let (lo, hi) = third_edges(k / 10);
                (lo * (hi / lo).powf((k % 10) as f64 / 10.0 + 0.05)) as f32
            })
            .collect();
        let mut levels = vec![f32::NEG_INFINITY; 310];
        levels[175] = 0.0; /* in third 17, 1 kHz */
        let t = to_thirds(&levels, &centres);
        assert!(
            (t[17].unwrap() + 10.0).abs() < 1e-9,
            "1/10 of the power: -10 dB"
        );
        assert_eq!(t[16], Some(f64::NEG_INFINITY), "silent, not absent");
        assert_eq!(
            to_thirds(&levels[..5], &centres[..5])[30],
            None,
            "no band inside: absent"
        );
    }

    #[test]
    fn columns_average_in_power_and_silence_adds_nothing() {
        let cfg = spectro_config(48_000.0);
        let loud = [255u8; BANDS];
        let quiet = [0u8; BANDS];
        let avg = average_columns([&loud, &quiet].into_iter()).unwrap();
        let expect = cfg.db_ceil - 10.0 * 2f32.log10();
        assert!((avg[0] - expect).abs() < 1e-3, "{} vs {expect}", avg[0]);
        let silent = average_columns([&quiet].into_iter()).unwrap();
        assert!(silent.iter().all(|v| *v == f32::NEG_INFINITY));
        assert!(average_columns(std::iter::empty()).is_none());
    }

    #[test]
    fn a_summary_names_the_loudest_and_the_low_end() {
        let (centres, _) = axis();
        let (lo, hi) = third_edges(17);
        let levels: [f32; BANDS] = core::array::from_fn(|i| {
            let f = f64::from(centres[i]);
            if (lo..hi).contains(&f) {
                -10.0
            } else {
                -60.0
            }
        });
        let s = summarise(3, "Lead", &levels, 47, 1.0);
        assert_eq!(s.thirds.len(), 31);
        assert_eq!(s.loudest[0].hz, 1000.0);
        assert!(
            (s.loudest[0].db.unwrap() + 10.0).abs() < 1e-4,
            "the whole third at -10 dB"
        );
        let c = s.centroid_hz.unwrap();
        assert!(c > 300.0 && c < 3000.0, "{c}");
        assert!(s.low_end_over_pink_db.is_some());
        assert!(
            s.summary.contains("loudest around 1.0 kHz"),
            "{}",
            s.summary
        );

        let bassy: [f32; BANDS] =
            core::array::from_fn(|i| if centres[i] < 120.0 { -6.0 } else { -50.0 });
        let b = summarise(1, "Sub", &bassy, 47, 1.0);
        assert!(b.low_end_over_pink_db.unwrap() > 6.0);
        assert!(b.summary.contains("past the rule's +6"), "{}", b.summary);

        let silent = summarise(2, "Off", &[f32::NEG_INFINITY; BANDS], 0, 0.0);
        assert!(silent.loudest.is_empty() && silent.centroid_hz.is_none());
        assert!(silent.summary.contains("silent"));
        assert!(silent.thirds.iter().all(|b| b.db.is_none()));
    }
}

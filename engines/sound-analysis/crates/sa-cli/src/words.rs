// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The numbers and words the command line and the MCP server say: the same as
the app's (apps/sound-analysis/src/Format.cpp), so an event reads the same in
the window, in a terminal and to an assistant -- and the same as the manual's
table (apps/sound-analysis/docs/problems.md).

Two differences, both for machines: a minus is ASCII, and a reading that does
not exist is "—" in text and `null` in JSON (never a number made up from
part of a window).
*/

use sa_core::detect::{
    CLIP_RUN, INTEGRATED_AFTER_S, LOUDNESS_SUSTAIN_S, LOW_END_EXCESS_DB, LOW_END_SPLIT_HZ,
    LOW_END_SUSTAIN_S, MASK_FLOOR_DB, MASK_SUSTAIN_S, MASK_WITHIN_DB, MONO_DROP_LU, MONO_SUSTAIN_S,
    PHASE_CRITICAL, PHASE_SUSTAIN_S, PHASE_WARNING, RESONANCE_DB, RESONANCE_SUSTAIN_S,
    SHORT_TERM_SLACK_LU, SILENCE_DBFS, SILENCE_SUSTAIN_S, TRUE_PEAK_CRITICAL_DBTP,
};
use sa_core::detect::{DC_LEVEL, DROPOUT_MIN_S};
use sa_core::features::{CLIP_LEVEL, ZERO_ARM_LEVEL};
use sa_core::{Kind, Problem, Severity};

/// What a reading that does not exist reads as.
pub const NONE: &str = "—";

/// `v` with `decimals`, or [`NONE`].
pub fn num(v: f64, decimals: usize) -> String {
    if v.is_finite() {
        let s = format!("{v:.decimals$}");
        /* "-0.0" is a zero. */
        if s.trim_start_matches('-')
            .chars()
            .all(|c| c == '0' || c == '.')
        {
            s.trim_start_matches('-').to_string()
        } else {
            s
        }
    } else {
        NONE.to_string()
    }
}

/// `v` with a sign always, or [`NONE`].
pub fn signed(v: f64, decimals: usize) -> String {
    let s = num(v, decimals);
    if v.is_finite() && v > 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0') {
        format!("+{s}")
    } else {
        s
    }
}

/// A finite value, or `None` (JSON `null`).
pub fn finite(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

/// Session seconds as the app's clock reads them: m:ss.t.
pub fn clock(seconds: f64) -> String {
    let s = if seconds.is_finite() && seconds > 0.0 {
        seconds
    } else {
        0.0
    };
    let tenths = (s * 10.0 + 1e-6).floor() as u64;
    let whole = tenths / 10;
    format!("{}:{:02}.{}", whole / 60, whole % 60, tenths % 10)
}

/// A frequency, as the app labels one.
pub fn hz(f: f32) -> String {
    if f >= 1000.0 {
        format!("{:.1} kHz", f / 1000.0)
    } else {
        format!("{} Hz", (f + 0.5).floor() as i64)
    }
}

/// A problem's frequency range, or `None` when it has none.
pub fn freq_range(lo: f32, hi: f32) -> Option<String> {
    /* NaN, zero and below are all "no range". */
    if lo.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
        && hi.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
    {
        return None;
    }
    let hi = if hi > lo { hi } else { lo };
    let k = hi >= 1000.0;
    let n = |f: f32| {
        if k {
            format!("{:.1}", f / 1000.0)
        } else {
            format!("{}", (f + 0.5).floor() as i64)
        }
    };
    let unit = if k { " kHz" } else { " Hz" };
    if (hi - lo).abs() < 0.5 {
        Some(format!("{}{unit}", n(lo)))
    } else {
        Some(format!("{}–{}{unit}", n(lo), n(hi)))
    }
}

/// The key a machine matches on: stable, snake case.
pub fn kind_key(k: Kind) -> &'static str {
    match k {
        Kind::TruePeakOver => "true_peak_over",
        Kind::Clipping => "clipping",
        Kind::LoudnessAbove => "loudness_above",
        Kind::LoudnessBelow => "loudness_below",
        Kind::Masking => "masking",
        Kind::LowEndExcess => "low_end_excess",
        Kind::Resonance => "resonance",
        Kind::Phase => "phase",
        Kind::MonoCompatibility => "mono_compatibility",
        Kind::DcOffset => "dc_offset",
        Kind::Silence => "silence",
        Kind::Dropout => "dropout",
    }
}

/// The name a person reads: the app's event list's.
pub fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::LoudnessAbove => "Too loud",
        Kind::LoudnessBelow => "Too quiet",
        other => other.name(),
    }
}

pub fn severity_name(s: Severity) -> &'static str {
    match s {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Critical => "critical",
    }
}

/// The value that fired a problem, in its unit.
pub fn value(p: &Problem) -> String {
    let v = f64::from(p.value);
    if !v.is_finite() {
        return NONE.to_string();
    }
    match p.kind {
        Kind::TruePeakOver => format!("{} dBTP", num(v, 1)),
        Kind::Clipping => format!("{} smp", v.round() as i64),
        Kind::LoudnessAbove | Kind::LoudnessBelow => format!("{} LU", signed(v, 1)),
        Kind::Masking | Kind::LowEndExcess | Kind::Resonance => format!("{} dB", num(v, 1)),
        Kind::Phase => signed(v, 2),
        Kind::MonoCompatibility => format!("{} LU", num(v, 1)),
        Kind::DcOffset | Kind::Silence => format!("{} dBFS", num(v, 1)),
        Kind::Dropout => format!("{} ms", num(v, 1)),
    }
}

/// The target a loudness problem was judged against.
pub struct TargetRef<'a> {
    pub name: &'a str,
    pub loudness: f64,
    pub tolerance: f64,
}

fn db(amplitude: f64) -> f64 {
    20.0 * amplitude.log10()
}

/// What fired and why, in one paragraph: the app's explanation, word for
/// word but for the ASCII minus. `who` is the channel, or the pair.
pub fn explain(p: &Problem, who: &str, ceiling: f64, target: &TargetRef) -> String {
    let at = if p.open {
        format!("{} (still open)", clock(p.start_s))
    } else {
        format!("{} to {}", clock(p.start_s), clock(p.end_s))
    };
    let within = freq_range(p.freq_lo_hz, p.freq_hi_hz)
        .map(|b| format!(" around {b}"))
        .unwrap_or_default();
    let v = value(p);
    let why = match p.kind {
        Kind::TruePeakOver => format!(
            "True peak reached {v}, above the {} dBTP ceiling: a lossy encoder may clip it (critical above {} dBTP).",
            num(ceiling, 1),
            num(TRUE_PEAK_CRITICAL_DBTP, 1)
        ),
        Kind::Clipping => format!(
            "{CLIP_RUN} or more samples in a row at full scale (|x| ≥ {CLIP_LEVEL:.3}): the signal is clipped."
        ),
        Kind::LoudnessAbove | Kind::LoudnessBelow => format!(
            "Loudness {v} from {}'s {} LUFS: short-term {SHORT_TERM_SLACK_LU:.0} LU past its ±{:.1} LU for {LOUDNESS_SUSTAIN_S:.0} s, or integrated outside it after {INTEGRATED_AFTER_S:.0} s.",
            target.name,
            num(target.loudness, 1),
            target.tolerance
        ),
        Kind::Masking => format!(
            "Both channels within {MASK_WITHIN_DB:.0} dB of each other ({v} apart){within}, both above {} dB for {MASK_SUSTAIN_S:.0} s: they fight for the same band.",
            num(f64::from(MASK_FLOOR_DB), 0)
        ),
        Kind::LowEndExcess => format!(
            "Energy below {LOW_END_SPLIT_HZ:.0} Hz is {v} over a pink balance (limit {LOW_END_EXCESS_DB:.0} dB) for {LOW_END_SUSTAIN_S:.0} s."
        ),
        Kind::Resonance => format!(
            "A band{within} stands {v} above its neighbours (limit {RESONANCE_DB:.0} dB) for {RESONANCE_SUSTAIN_S:.0} s: a ringing resonance."
        ),
        Kind::Phase => format!(
            "Correlation {v} stayed below {} for {PHASE_SUSTAIN_S:.0} s (critical below {}): left and right cancel in mono.",
            num(PHASE_WARNING, 1),
            num(PHASE_CRITICAL, 1)
        ),
        Kind::MonoCompatibility => format!(
            "The mono sum is {v} quieter than the stereo (limit {MONO_DROP_LU:.0} LU) for {MONO_SUSTAIN_S:.0} s."
        ),
        Kind::DcOffset => format!(
            "The mean sits at {v}, above {} dBFS over a second: a DC offset eats headroom.",
            num(db(DC_LEVEL), 0)
        ),
        Kind::Silence => format!(
            "A live bus peaking at {v}, below {} dBFS for {SILENCE_SUSTAIN_S:.0} s: muted, or nothing routed.",
            num(SILENCE_DBFS, 0)
        ),
        Kind::Dropout => format!(
            "A signal above {} dBFS fell to digital zero for {v} (at least {:.0} ms), or the bus dropped frames.",
            num(db(f64::from(ZERO_ARM_LEVEL)), 0),
            DROPOUT_MIN_S * 1000.0
        ),
    };
    format!("{} on {who}, {at}. {why}", kind_name(p.kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(kind: Kind, value: f32) -> Problem {
        Problem {
            id: 1,
            kind,
            severity: Severity::Warning,
            slot: 3,
            other_slot: 0,
            start_s: 7.5,
            end_s: 7.9,
            freq_lo_hz: 0.0,
            freq_hi_hz: 0.0,
            value,
            open: false,
        }
    }

    #[test]
    fn numbers_have_no_negative_zero_and_none_is_a_dash() {
        assert_eq!(num(-0.04, 1), "0.0");
        assert_eq!(num(-1.25, 1), "-1.2");
        assert_eq!(num(f64::NEG_INFINITY, 1), NONE);
        assert_eq!(num(f64::NAN, 1), NONE);
        assert_eq!(signed(0.5, 2), "+0.50");
        assert_eq!(signed(0.0, 1), "0.0");
        assert_eq!(signed(-0.3, 1), "-0.3");
        assert_eq!(signed(f64::INFINITY, 1), NONE);
        assert_eq!(finite(f64::NEG_INFINITY), None);
        assert_eq!(finite(-3.0), Some(-3.0));
    }

    #[test]
    fn the_clock_reads_like_the_app_s() {
        assert_eq!(clock(0.0), "0:00.0");
        assert_eq!(clock(7.5), "0:07.5");
        assert_eq!(clock(61.26), "1:01.2");
        assert_eq!(clock(-3.0), "0:00.0");
        assert_eq!(clock(f64::NAN), "0:00.0");
    }

    #[test]
    fn frequencies_and_ranges() {
        assert_eq!(hz(49.6), "50 Hz");
        assert_eq!(hz(1250.0), "1.2 kHz");
        assert_eq!(freq_range(0.0, 0.0), None);
        assert_eq!(freq_range(55.0, 110.0).as_deref(), Some("55–110 Hz"));
        assert_eq!(freq_range(900.0, 1100.0).as_deref(), Some("0.9–1.1 kHz"));
        assert_eq!(freq_range(500.0, 500.2).as_deref(), Some("500 Hz"));
        assert_eq!(freq_range(500.0, 0.0).as_deref(), Some("500 Hz"));
    }

    #[test]
    fn every_kind_has_a_key_a_name_a_value_and_an_explanation() {
        let t = TargetRef {
            name: "EBU R128",
            loudness: -23.0,
            tolerance: 0.5,
        };
        let mut keys = Vec::new();
        for k in 0..sa_core::KIND_COUNT {
            let kind = Kind::from_u32(k).unwrap();
            let p = problem(kind, -0.3);
            keys.push(kind_key(kind));
            assert!(!kind_name(kind).is_empty());
            assert_ne!(value(&p), NONE);
            let e = explain(&p, "Vocals", -1.0, &t);
            assert!(
                e.starts_with(&format!(
                    "{} on Vocals, 0:07.5 to 0:07.9. ",
                    kind_name(kind)
                )),
                "{e}"
            );
        }
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), sa_core::KIND_COUNT as usize);
        assert_eq!(kind_name(Kind::LoudnessAbove), "Too loud");
        assert_eq!(kind_name(Kind::Clipping), "Clipping");
        assert_eq!(severity_name(Severity::Critical), "critical");
        assert_eq!(severity_name(Severity::Info), "info");
        assert_eq!(severity_name(Severity::Warning), "warning");
    }

    #[test]
    fn the_manual_s_example_word_for_word() {
        let t = TargetRef {
            name: "EBU R128",
            loudness: -23.0,
            tolerance: 0.5,
        };
        let p = problem(Kind::TruePeakOver, -0.3);
        assert_eq!(
            explain(&p, "Vocals", -1.0, &t),
            "True-peak over on Vocals, 0:07.5 to 0:07.9. True peak reached -0.3 dBTP, above the \
             -1.0 dBTP ceiling: a lossy encoder may clip it (critical above 0.0 dBTP)."
        );
        let mut m = problem(Kind::Masking, 2.5);
        m.freq_lo_hz = 55.0;
        m.freq_hi_hz = 110.0;
        m.open = true;
        assert_eq!(
            explain(&m, "Kick + Bass", -1.0, &t),
            "Masking on Kick + Bass, 0:07.5 (still open). Both channels within 6 dB of each other \
             (2.5 dB apart) around 55–110 Hz, both above -50 dB for 1 s: they fight for the same band."
        );
        let l = problem(Kind::LoudnessAbove, 4.1);
        assert!(
            explain(&l, "Mix", -1.0, &t).contains("Loudness +4.1 LU from EBU R128's -23.0 LUFS")
        );
        assert_eq!(value(&problem(Kind::Clipping, 3.4)), "3 smp");
        assert_eq!(value(&problem(Kind::Dropout, 12.0)), "12.0 ms");
        assert_eq!(value(&problem(Kind::Clipping, f32::NAN)), NONE);
        assert!(explain(&problem(Kind::DcOffset, -50.0), "x", -1.0, &t).contains("above -60 dBFS"));
        assert!(explain(&problem(Kind::Dropout, 9.0), "x", -1.0, &t).contains("above -40 dBFS"));
    }
}

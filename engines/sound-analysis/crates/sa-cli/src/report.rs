// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
What a measurement found, as one value: every channel's readings, every
problem explained, the pairs that mask each other -- and the exit code a
script branches on. The command line prints it as text or JSON; the MCP
server returns the JSON.

EXIT CODES. 0: measured, and nothing of warning severity or worse. 1:
measured, and at least one warning or critical problem. 2: it could not be
measured as asked -- a usage error, a bus that does not exist, an engine
that would not start (main.rs).
*/

use std::collections::BTreeMap;

use sa_core::{Kind, Problem, Reading, Severity};
use serde::Serialize;

use crate::session::Session;
use crate::words::{self, finite, num, signed, TargetRef};

pub const EXIT_CLEAN: u8 = 0;
pub const EXIT_PROBLEMS: u8 = 1;
pub const EXIT_USAGE: u8 = 2;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TargetInfo {
    pub index: usize,
    pub name: &'static str,
    pub loudness_lufs: f64,
    pub tolerance_lu: f64,
    pub true_peak_dbtp: f64,
    pub max_short_term_lufs: Option<f64>,
    /// A streaming service's playback normalisation, rather than a delivery
    /// standard.
    pub service: bool,
}

impl TargetInfo {
    pub fn of(index: usize) -> TargetInfo {
        let t = &ni_loudness::TARGETS[index.min(ni_loudness::TARGETS.len() - 1)];
        TargetInfo {
            index,
            name: t.name,
            loudness_lufs: t.loudness,
            tolerance_lu: t.tolerance,
            true_peak_dbtp: t.true_peak,
            max_short_term_lufs: t.max_short_term,
            service: t.service,
        }
    }

    pub fn all() -> Vec<TargetInfo> {
        (0..ni_loudness::TARGETS.len())
            .map(TargetInfo::of)
            .collect()
    }

    fn as_ref(&self) -> TargetRef<'_> {
        TargetRef {
            name: self.name,
            loudness: self.loudness_lufs,
            tolerance: self.tolerance_lu,
        }
    }
}

/// One channel's readings. Levels are LUFS, LU, dBTP or dBFS; a reading that
/// does not exist yet is `null`.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ChannelReport {
    pub slot: u32,
    pub label: String,
    /// Audio arrived within the last second.
    pub live: bool,
    pub sample_rate: u32,
    /// Seconds of audio measured since the watch or the reset.
    pub analysed_s: f64,
    /// Frames the bus lost (the analysis fell behind, or the sender did).
    pub dropped_frames: u64,
    pub momentary_lufs: Option<f64>,
    pub short_term_lufs: Option<f64>,
    pub integrated_lufs: Option<f64>,
    pub loudness_range_lu: Option<f64>,
    /// The last 100 ms, left and right.
    pub true_peak_dbtp: [Option<f64>; 2],
    /// The highest since the start.
    pub true_peak_max_dbtp: Option<f64>,
    pub sample_peak_dbfs: Option<f64>,
    pub plr_lu: Option<f64>,
    pub psr_lu: Option<f64>,
    /// +1 identical sides, 0 unrelated, -1 opposite; over the last second.
    pub correlation: f64,
    pub dc_dbfs: [Option<f64>; 2],
    /// How much quieter the mono sum is than the stereo, LU.
    pub mono_drop_lu: Option<f64>,
    /// The integrated loudness against the target: "within", "above",
    /// "below", or "not yet" (it is judged after 10 s).
    pub verdict: &'static str,
    /// Integrated minus the target's loudness, LU.
    pub off_target_lu: Option<f64>,
}

impl ChannelReport {
    pub fn of(r: &Reading, label: String, analysed_s: f64, target: &TargetInfo) -> ChannelReport {
        ChannelReport {
            slot: r.slot,
            label,
            live: r.live,
            sample_rate: r.sample_rate,
            analysed_s,
            dropped_frames: r.dropped,
            momentary_lufs: finite(r.momentary),
            short_term_lufs: finite(r.short_term),
            integrated_lufs: finite(r.integrated),
            loudness_range_lu: finite(r.range),
            true_peak_dbtp: [finite(r.true_peak_db[0]), finite(r.true_peak_db[1])],
            true_peak_max_dbtp: finite(r.true_peak_max_db),
            sample_peak_dbfs: finite(r.sample_peak_db),
            plr_lu: finite(r.plr),
            psr_lu: finite(r.psr),
            correlation: r.correlation,
            dc_dbfs: [finite(r.dc_db[0]), finite(r.dc_db[1])],
            mono_drop_lu: finite(r.mono_drop_lu),
            verdict: verdict(r.target_verdict),
            off_target_lu: finite(r.integrated - target.loudness_lufs),
        }
    }
}

pub fn verdict(v: i32) -> &'static str {
    match v {
        -1 => "below",
        0 => "within",
        1 => "above",
        _ => "not yet",
    }
}

/// One problem, explained.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ProblemReport {
    pub id: u32,
    /// Stable: true_peak_over, clipping, loudness_above, loudness_below,
    /// masking, low_end_excess, resonance, phase, mono_compatibility,
    /// dc_offset, silence, dropout.
    pub kind: &'static str,
    pub name: &'static str,
    /// info, warning or critical.
    pub severity: &'static str,
    pub slot: u32,
    pub label: String,
    /// The other channel of a pair (masking).
    pub other_slot: Option<u32>,
    pub other_label: Option<String>,
    /// Session seconds; `end_s` is the latest so far while it is open.
    pub start_s: f64,
    pub end_s: f64,
    pub open: bool,
    pub freq_lo_hz: Option<f32>,
    pub freq_hi_hz: Option<f32>,
    pub band: Option<String>,
    pub value: f32,
    pub value_text: String,
    /// What fired and why.
    pub explanation: String,
}

impl ProblemReport {
    pub fn of(p: &Problem, s: &Session, target: &TargetInfo) -> ProblemReport {
        let label = |slot: u32| s.label(slot);
        ProblemReport {
            id: p.id,
            kind: words::kind_key(p.kind),
            name: words::kind_name(p.kind),
            severity: words::severity_name(p.severity),
            slot: p.slot,
            label: label(p.slot),
            other_slot: (p.other_slot != 0).then_some(p.other_slot),
            other_label: (p.other_slot != 0).then(|| label(p.other_slot)),
            start_s: p.start_s,
            end_s: p.end_s,
            open: p.open,
            freq_lo_hz: (p.freq_lo_hz > 0.0).then_some(p.freq_lo_hz),
            freq_hi_hz: (p.freq_hi_hz > 0.0).then_some(p.freq_hi_hz),
            band: words::freq_range(p.freq_lo_hz, p.freq_hi_hz),
            value: p.value,
            value_text: words::value(p),
            explanation: words::explain(p, &s.who(p), s.ceiling(), &target.as_ref()),
        }
    }
}

/// Two channels that mask each other, over the whole measurement.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct MaskingPair {
    pub slot_a: u32,
    pub label_a: String,
    pub slot_b: u32,
    pub label_b: String,
    pub events: usize,
    /// Seconds of masking, summed over its events.
    pub seconds: f64,
    /// Each event's band.
    pub bands: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Counts {
    pub critical: usize,
    pub warning: usize,
    pub info: usize,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Report {
    pub version: &'static str,
    pub target: TargetInfo,
    pub ceiling_dbtp: f64,
    /// The seconds asked for (`null`: until stopped).
    pub seconds: Option<f64>,
    /// Every channel measured them (false: stopped, or the deadline passed).
    pub complete: bool,
    /// The engine's session clock at the end.
    pub session_s: f64,
    pub channels: Vec<ChannelReport>,
    /// Every problem, by start time.
    pub problems: Vec<ProblemReport>,
    pub masking: Vec<MaskingPair>,
    pub counts: Counts,
    /// 0 clean, 1 a warning or worse.
    pub exit_code: u8,
}

/// The version as the house spells it: v2026.12.17.1 for 2026.12.17+1.
pub fn version() -> &'static str {
    concat!("v", env!("CARGO_PKG_VERSION"))
}

pub fn house_version() -> String {
    version().replace('+', ".")
}

/// The problems' counts by severity, and the exit code they make.
pub fn count<'a>(problems: impl Iterator<Item = &'a Problem>) -> (Counts, u8) {
    let mut c = Counts::default();
    let mut worst = None;
    for p in problems {
        match p.severity {
            Severity::Critical => c.critical += 1,
            Severity::Warning => c.warning += 1,
            Severity::Info => c.info += 1,
        }
        worst = worst.max(Some(p.severity));
    }
    let code = if worst >= Some(Severity::Warning) {
        EXIT_PROBLEMS
    } else {
        EXIT_CLEAN
    };
    (c, code)
}

pub fn masking(problems: &[ProblemReport]) -> Vec<MaskingPair> {
    let mut pairs: BTreeMap<(u32, u32), MaskingPair> = BTreeMap::new();
    for p in problems
        .iter()
        .filter(|p| p.kind == words::kind_key(Kind::Masking))
    {
        let Some(b) = p.other_slot else { continue };
        let e = pairs.entry((p.slot, b)).or_insert_with(|| MaskingPair {
            slot_a: p.slot,
            label_a: p.label.clone(),
            slot_b: b,
            label_b: p.other_label.clone().unwrap_or_default(),
            events: 0,
            seconds: 0.0,
            bands: Vec::new(),
        });
        e.events += 1;
        e.seconds += (p.end_s - p.start_s).max(0.0);
        if let Some(band) = &p.band {
            if !e.bands.contains(band) {
                e.bands.push(band.clone());
            }
        }
    }
    pairs.into_values().collect()
}

impl Report {
    /// What `s` has measured so far.
    pub fn of(s: &mut Session, seconds: Option<f64>, complete: bool) -> Report {
        s.refresh_labels();
        let target = TargetInfo::of(s.target());
        let channels = (0..s.channels())
            .filter_map(|ch| {
                let r = s.reading(ch)?;
                let label = s.label(r.slot);
                Some(ChannelReport::of(&r, label, s.analysed_s(ch), &target))
            })
            .collect();
        let mut sorted: Vec<&Problem> = s.problems().collect();
        sorted.sort_by(|a, b| a.start_s.total_cmp(&b.start_s).then(a.id.cmp(&b.id)));
        let problems: Vec<ProblemReport> = sorted
            .iter()
            .map(|p| ProblemReport::of(p, s, &target))
            .collect();
        let (counts, exit_code) = count(sorted.into_iter());
        Report {
            version: version(),
            ceiling_dbtp: s.ceiling(),
            target,
            seconds,
            complete,
            session_s: s.now_s(),
            channels,
            masking: masking(&problems),
            problems,
            counts,
            exit_code,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// The report for a person.
    pub fn to_text(&self) -> String {
        let t = &self.target;
        let mut o = String::new();
        let span = match self.seconds {
            Some(s) => format!("{s:.1} s asked for"),
            None => "until stopped".to_string(),
        };
        o += &format!(
            "NI Sound Analysis {} -- {span}, {} on the session clock{}\n",
            house_version(),
            words::clock(self.session_s),
            if self.complete { "" } else { " (incomplete)" }
        );
        o += &format!(
            "Target {} ({} LUFS, ±{:.1} LU, {} dBTP); ceiling {} dBTP\n\n",
            t.name,
            num(t.loudness_lufs, 1),
            t.tolerance_lu,
            num(t.true_peak_dbtp, 1),
            num(self.ceiling_dbtp, 1)
        );
        o += &table(&self.channels);
        o += "\n";
        if self.problems.is_empty() {
            o += "No problems.\n";
        } else {
            o += &format!("Problems ({}):\n", self.problems.len());
            for p in &self.problems {
                o += &format!("  {:<8}  {}\n", p.severity, p.explanation);
            }
        }
        if !self.masking.is_empty() {
            o += "\nMasking:\n";
            for m in &self.masking {
                o += &format!(
                    "  {} + {}: {} event{}, {:.1} s{}\n",
                    name(m.slot_a, &m.label_a),
                    name(m.slot_b, &m.label_b),
                    m.events,
                    if m.events == 1 { "" } else { "s" },
                    m.seconds,
                    if m.bands.is_empty() {
                        String::new()
                    } else {
                        format!(", {}", m.bands.join(", "))
                    }
                );
            }
        }
        let c = &self.counts;
        o += &format!(
            "\n{} critical, {} warning, {} info -> exit {}\n",
            c.critical, c.warning, c.info, self.exit_code
        );
        o
    }
}

fn name(slot: u32, label: &str) -> String {
    if label.is_empty() {
        format!("slot {slot}")
    } else {
        label.to_string()
    }
}

fn opt(v: Option<f64>, decimals: usize) -> String {
    num(v.unwrap_or(f64::NAN), decimals)
}

/// The readings as a table, one row per channel.
pub fn table(channels: &[ChannelReport]) -> String {
    let mut o = format!(
        "{:>4}  {:<14} {:>6} {:>6} {:>6} {:>5} {:>6} {:>5} {:>5} {:>6} {:>6} {:>5}  {}\n",
        "slot",
        "label",
        "M",
        "S",
        "I",
        "LRA",
        "TPmax",
        "PLR",
        "PSR",
        "corr",
        "DC",
        "mono",
        "verdict"
    );
    for c in channels {
        let dc = c.dc_dbfs[0]
            .into_iter()
            .chain(c.dc_dbfs[1])
            .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
        let mut label: String = c.label.chars().take(14).collect();
        if !c.live {
            label = format!("{}*", label.chars().take(13).collect::<String>());
        }
        let verdict = match (c.verdict, c.off_target_lu) {
            ("above" | "below", Some(off)) => format!("{} ({} LU)", c.verdict, signed(off, 1)),
            (v, _) => v.to_string(),
        };
        o += &format!(
            "{:>4}  {:<14} {:>6} {:>6} {:>6} {:>5} {:>6} {:>5} {:>5} {:>6} {:>6} {:>5}  {}\n",
            c.slot,
            label,
            opt(c.momentary_lufs, 1),
            opt(c.short_term_lufs, 1),
            opt(c.integrated_lufs, 1),
            opt(c.loudness_range_lu, 1),
            opt(c.true_peak_max_dbtp, 1),
            opt(c.plr_lu, 1),
            opt(c.psr_lu, 1),
            signed(c.correlation, 2),
            opt(dc, 0),
            opt(c.mono_drop_lu, 1),
            verdict
        );
    }
    if channels.iter().any(|c| !c.live) {
        o += "      * no audio in the last second\n";
    }
    o
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn problem(id: u32, kind: Kind, severity: Severity) -> Problem {
        Problem {
            id,
            kind,
            severity,
            slot: 3,
            other_slot: 0,
            start_s: 1.0,
            end_s: 2.5,
            freq_lo_hz: 0.0,
            freq_hi_hz: 0.0,
            value: 3.0,
            open: false,
        }
    }

    fn reading() -> Reading {
        Reading {
            live: true,
            sample_rate: 48_000,
            momentary: -14.04,
            short_term: -15.0,
            integrated: -9.0,
            range: 3.2,
            true_peak_db: [0.3, 0.1],
            true_peak_max_db: 0.6,
            sample_peak_db: 0.0,
            plr: 9.6,
            psr: 15.6,
            correlation: 1.0,
            dc_db: [f64::NEG_INFINITY, -80.0],
            mono_drop_lu: -3.0,
            target_verdict: 1,
            ..Reading::empty(3)
        }
    }

    #[test]
    fn exit_codes_follow_the_worst_severity() {
        let info = problem(1, Kind::Masking, Severity::Info);
        let warn = problem(2, Kind::DcOffset, Severity::Warning);
        let crit = problem(3, Kind::Clipping, Severity::Critical);
        assert_eq!(count([].iter()).1, EXIT_CLEAN);
        assert_eq!(count([info].iter()).1, EXIT_CLEAN, "info is advice");
        assert_eq!(count([info, warn].iter()).1, EXIT_PROBLEMS);
        let (c, code) = count([info, warn, crit].iter());
        assert_eq!(code, EXIT_PROBLEMS);
        assert_eq!(
            c,
            Counts {
                critical: 1,
                warning: 1,
                info: 1
            }
        );
        assert_eq!((EXIT_CLEAN, EXIT_PROBLEMS, EXIT_USAGE), (0, 1, 2));
    }

    #[test]
    fn a_reading_s_absent_values_are_null_in_json_and_a_dash_in_text() {
        let target = TargetInfo::of(0);
        let empty = ChannelReport::of(&Reading::empty(5), "Pad".into(), 0.0, &target);
        let j = serde_json::to_value(&empty).unwrap();
        assert!(j["momentary_lufs"].is_null());
        assert!(j["true_peak_dbtp"][0].is_null());
        assert!(j["off_target_lu"].is_null());
        assert_eq!(j["verdict"], "not yet");
        assert_eq!(j["correlation"], 0.0);
        let text = table(&[empty]);
        assert!(text.contains("Pad*"), "{text}");
        assert!(text.contains("—"));
        assert!(text.contains("no audio in the last second"));

        let full = ChannelReport::of(&reading(), "Mix".into(), 12.0, &target);
        assert_eq!(full.off_target_lu, Some(14.0));
        assert_eq!(full.dc_dbfs, [None, Some(-80.0)]);
        let text = table(&[full]);
        assert!(text.contains("above (+14.0 LU)"), "{text}");
        assert!(
            text.contains("-14.0") && text.contains("+1.00") && text.contains("-80"),
            "{text}"
        );
        assert_eq!(verdict(-1), "below");
        assert_eq!(verdict(0), "within");
        assert_eq!(verdict(2), "not yet");
    }

    #[test]
    fn masking_pairs_sum_their_events() {
        let target = TargetInfo::of(0);
        let mk = |id, start: f64, lo: f32| ProblemReport {
            id,
            kind: "masking",
            name: "Masking",
            severity: "info",
            slot: 3,
            label: "Kick".into(),
            other_slot: Some(4),
            other_label: Some("Bass".into()),
            start_s: start,
            end_s: start + 1.5,
            open: false,
            freq_lo_hz: Some(lo),
            freq_hi_hz: Some(lo * 2.0),
            band: words::freq_range(lo, lo * 2.0),
            value: 2.0,
            value_text: "2.0 dB".into(),
            explanation: String::new(),
        };
        let mut other = mk(9, 0.0, 55.0);
        other.kind = "clipping";
        let pairs = masking(&[mk(1, 0.0, 55.0), mk(2, 3.0, 55.0), mk(3, 5.0, 400.0), other]);
        assert_eq!(pairs.len(), 1);
        let p = &pairs[0];
        assert_eq!((p.slot_a, p.slot_b, p.events), (3, 4, 3));
        assert!((p.seconds - 4.5).abs() < 1e-9);
        assert_eq!(
            p.bands,
            vec!["55–110 Hz".to_string(), "400–800 Hz".to_string()]
        );

        let report = Report {
            version: version(),
            target: target.clone(),
            ceiling_dbtp: -1.0,
            seconds: None,
            complete: false,
            session_s: 61.0,
            channels: vec![],
            problems: vec![mk(1, 0.0, 55.0)],
            masking: pairs,
            counts: Counts {
                critical: 0,
                warning: 0,
                info: 1,
            },
            exit_code: 0,
        };
        let text = report.to_text();
        assert!(
            text.contains("until stopped, 1:01.0 on the session clock (incomplete)"),
            "{text}"
        );
        assert!(
            text.contains("Kick + Bass: 3 events, 4.5 s, 55–110 Hz, 400–800 Hz"),
            "{text}"
        );
        assert!(text.contains("0 critical, 0 warning, 1 info -> exit 0"));
        let json: serde_json::Value = serde_json::from_str(&report.to_json()).unwrap();
        assert!(json["seconds"].is_null());
        assert_eq!(json["masking"][0]["events"], 3);
        assert_eq!(json["target"]["name"], "EBU R128");
    }

    #[test]
    fn the_version_is_the_house_s() {
        /* versions.json spells it v<YYYY.MM.DD>.<n>; Cargo, <YYYY.MM.DD>+<n>. */
        let v = house_version();
        let parts: Vec<&str> = v.trim_start_matches('v').split('.').collect();
        assert_eq!(parts.len(), 4, "{v}");
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()), "{v}");
        assert_eq!(version().replace('+', "."), v);
        assert_eq!(TargetInfo::all().len(), ni_loudness::TARGETS.len());
        assert_eq!(TargetInfo::of(1).max_short_term_lufs, Some(-18.0));
        assert!(TargetInfo::of(11).service);
        assert_eq!(name(4, ""), "slot 4");
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The command line's commands. Each writes to the writers it is given, so the
tests read what a terminal would; each returns the exit code, or an error
that main.rs prints and exits 2 with.
*/

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use serde::Serialize;
use serde_json::json;

use crate::cli::{Analyse, Measure, Watch};
use crate::report::{self, ChannelReport, ProblemReport, Report, TargetInfo};
use crate::resolve::{self, label_of};
use crate::session::{self, Session};
use crate::words;

/// A failed write is a closed pipe (`| head`): nothing more to say.
type Out<'a> = &'a mut dyn Write;

/// One bus, as `buses` lists it.
#[derive(Debug, Serialize, PartialEq)]
pub struct Bus {
    pub slot: u32,
    /// A sender holds the slot and audio is arriving.
    pub live: bool,
    pub sample_rate: u32,
    pub label: String,
}

/// Every bus that exists.
pub fn buses() -> Vec<Bus> {
    session::scan()
        .iter()
        .filter(|s| s.exists)
        .map(|s| Bus {
            slot: s.slot,
            live: s.live,
            sample_rate: s.sample_rate,
            label: label_of(s),
        })
        .collect()
}

pub fn print_buses(list: &[Bus], as_json: bool, out: Out) -> std::io::Result<()> {
    if as_json {
        return writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(list).unwrap_or_default()
        );
    }
    if list.is_empty() {
        return writeln!(
            out,
            "No buses. Put NI Listen-In on a track in Live and pick a bus."
        );
    }
    writeln!(out, "{:>4}  {:<5} {:>9}  label", "slot", "state", "rate")?;
    for b in list {
        let rate = if b.sample_rate > 0 {
            format!("{:.1} kHz", f64::from(b.sample_rate) / 1000.0)
        } else {
            words::NONE.to_string()
        };
        writeln!(
            out,
            "{:>4}  {:<5} {:>9}  {}",
            b.slot,
            if b.live { "live" } else { "idle" },
            rate,
            b.label
        )?;
    }
    Ok(())
}

pub fn print_targets(as_json: bool, out: Out) -> std::io::Result<()> {
    let all = TargetInfo::all();
    if as_json {
        return writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&all).unwrap_or_default()
        );
    }
    writeln!(
        out,
        "{:>2}  {:<26} {:>6} {:>5} {:>5}  kind",
        "#", "name", "LUFS", "±LU", "dBTP"
    )?;
    for t in &all {
        writeln!(
            out,
            "{:>2}  {:<26} {:>6} {:>5.1} {:>5}  {}{}",
            t.index,
            t.name,
            words::num(t.loudness_lufs, 1),
            t.tolerance_lu,
            words::num(t.true_peak_dbtp, 1),
            if t.service { "service" } else { "standard" },
            t.max_short_term_lufs
                .map(|s| format!(", short-term at most {} LUFS", words::num(s, 0)))
                .unwrap_or_default()
        )?;
    }
    Ok(())
}

/// A session watching what `m` names, with its target and ceiling.
pub fn start(m: &Measure, must_exist: bool) -> Result<Session, String> {
    let slots = resolve::resolve_slots(&m.buses, &session::scan(), must_exist)?;
    let target = m
        .target
        .as_deref()
        .map(resolve::resolve_target)
        .transpose()?;
    let ceiling = resolve::check_ceiling(m.ceiling)?;
    let mut s = Session::new()?;
    if let Some(t) = target {
        s.set_target(t);
    }
    s.set_ceiling(ceiling);
    s.watch(&slots)?;
    Ok(s)
}

pub fn analyse(
    a: &Analyse,
    stop: &AtomicBool,
    out: Out,
    err: Out,
    err_tty: bool,
) -> Result<u8, String> {
    let mut s = start(&a.measure, true)?;
    let mut last = Instant::now();
    let complete = s.run(Some(a.seconds), stop, |s| {
        if last.elapsed().as_secs_f64() < 0.1 {
            return;
        }
        last = Instant::now();
        let done = s.min_analysed_s();
        if a.progress {
            let _ = writeln!(err, "{}", json!({"analysed_s": done, "seconds": a.seconds}));
        } else if err_tty {
            let _ = write!(err, "\ranalysing {done:.1} / {:.1} s", a.seconds);
            let _ = err.flush();
        }
    });
    if err_tty && !a.progress {
        let _ = write!(err, "\r\x1b[K");
    }
    let r = Report::of(&mut s, Some(a.seconds), complete);
    let _ = if a.json {
        writeln!(out, "{}", r.to_json())
    } else {
        write!(out, "{}", r.to_text())
    };
    Ok(r.exit_code)
}

/// How a watch shows itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    /// A table redrawn in place, problems scrolling above it.
    Terminal,
    /// Lines, for a pipe or a file.
    Plain,
    /// One JSON object per line.
    Ndjson,
    /// Nothing until the summary, which is one JSON document.
    Json,
}

impl Style {
    pub fn of(w: &Watch, tty: bool) -> Style {
        if w.ndjson {
            Style::Ndjson
        } else if w.json {
            Style::Json
        } else if tty {
            Style::Terminal
        } else {
            Style::Plain
        }
    }
}

/// What happened to a problem since the last look.
fn transitions(s: &Session, seen: &mut HashMap<u32, bool>) -> Vec<(&'static str, u32)> {
    let mut out = Vec::new();
    for p in s.problems() {
        match seen.insert(p.id, p.open) {
            None => out.push((if p.open { "opened" } else { "closed" }, p.id)),
            Some(true) if !p.open => out.push(("closed", p.id)),
            _ => {}
        }
    }
    out
}

pub fn watch(w: &Watch, stop: &AtomicBool, tty: bool, out: Out) -> Result<u8, String> {
    let style = Style::of(w, tty);
    let mut s = start(&w.measure, false)?;
    let mut seen: HashMap<u32, bool> = HashMap::new();
    let mut drawn = 0usize;
    let mut last = Instant::now();
    let complete = s.run(w.seconds, stop, |s| {
        let target = TargetInfo::of(s.target());
        /* Problems as they open and close, every pump. */
        let changed = transitions(s, &mut seen);
        let mut lines = Vec::new();
        for (event, id) in &changed {
            let Some(p) = s.problems().find(|p| p.id == *id).copied() else {
                continue;
            };
            let r = ProblemReport::of(&p, s, &target);
            match style {
                Style::Ndjson => lines.push(ndjson_problem(event, &r)),
                Style::Terminal | Style::Plain => lines.push(format!(
                    "{} {:<6} {:<8} {}",
                    words::clock(s.now_s()),
                    event,
                    r.severity,
                    r.explanation
                )),
                Style::Json => {}
            }
        }
        let due = last.elapsed().as_secs_f64() >= w.interval;
        if style == Style::Terminal && (due || !lines.is_empty()) {
            /* Up over the old table, clear it, the news, the new table. */
            if drawn > 0 {
                lines.insert(0, format!("\x1b[{drawn}F\x1b[J"));
            }
            let t = report::table(&channels(s, &target));
            drawn = t.lines().count();
            let _ = write!(out, "{}{t}", join(&lines));
        } else if !lines.is_empty() {
            let _ = writeln!(out, "{}", lines.join("\n"));
        }
        if due {
            last = Instant::now();
            match style {
                Style::Ndjson => {
                    for c in channels(s, &target) {
                        let _ = writeln!(out, "{}", ndjson_reading(s.now_s(), &c));
                    }
                }
                Style::Plain => {
                    for c in channels(s, &target) {
                        let _ = writeln!(out, "{}", plain_reading(s.now_s(), &c));
                    }
                }
                Style::Terminal | Style::Json => {}
            }
        }
        let _ = out.flush();
    });
    let r = Report::of(&mut s, w.seconds, complete);
    let _ = match style {
        Style::Ndjson => {
            let mut v = serde_json::to_value(&r).unwrap_or_default();
            v["type"] = json!("summary");
            writeln!(out, "{v}")
        }
        Style::Json => writeln!(out, "{}", r.to_json()),
        Style::Terminal | Style::Plain => write!(out, "\n{}", r.to_text()),
    };
    Ok(report::EXIT_CLEAN)
}

fn join(lines: &[String]) -> String {
    lines
        .iter()
        .map(|l| {
            if l.starts_with('\x1b') {
                l.clone()
            } else {
                format!("{l}\n")
            }
        })
        .collect()
}

fn channels(s: &mut Session, target: &TargetInfo) -> Vec<ChannelReport> {
    (0..s.channels())
        .filter_map(|ch| {
            let r = s.reading(ch)?;
            Some(ChannelReport::of(
                &r,
                s.label(r.slot),
                s.analysed_s(ch),
                target,
            ))
        })
        .collect()
}

fn ndjson_reading(t: f64, c: &ChannelReport) -> String {
    let mut v = serde_json::to_value(c).unwrap_or_default();
    v["type"] = json!("reading");
    v["t"] = json!(t);
    v.to_string()
}

fn ndjson_problem(event: &str, p: &ProblemReport) -> String {
    let mut v = serde_json::to_value(p).unwrap_or_default();
    v["type"] = json!("problem");
    v["event"] = json!(event);
    v.to_string()
}

fn plain_reading(t: f64, c: &ChannelReport) -> String {
    let o = |v: Option<f64>| words::num(v.unwrap_or(f64::NAN), 1);
    format!(
        "{} {:>2} {:<14} M {} S {} I {} LRA {} TPmax {} corr {} {}",
        words::clock(t),
        c.slot,
        if c.label.is_empty() { "-" } else { &c.label },
        o(c.momentary_lufs),
        o(c.short_term_lufs),
        o(c.integrated_lufs),
        o(c.loudness_range_lu),
        o(c.true_peak_max_dbtp),
        words::signed(c.correlation, 2),
        c.verdict
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::tests::problem;
    use sa_core::{Kind, Reading, Severity};

    fn text(f: impl FnOnce(Out) -> std::io::Result<()>) -> String {
        let mut v = Vec::new();
        f(&mut v).unwrap();
        String::from_utf8(v).unwrap()
    }

    #[test]
    fn the_bus_list_in_text_and_json() {
        let list = vec![
            Bus {
                slot: 2,
                live: true,
                sample_rate: 48_000,
                label: "Drums".into(),
            },
            Bus {
                slot: 7,
                live: false,
                sample_rate: 0,
                label: String::new(),
            },
        ];
        let t = text(|o| print_buses(&list, false, o));
        assert!(t.contains("   2  live   48.0 kHz  Drums"), "{t}");
        assert!(t.contains("   7  idle"), "{t}");
        let j: serde_json::Value =
            serde_json::from_str(&text(|o| print_buses(&list, true, o))).unwrap();
        assert_eq!(j[0]["label"], "Drums");
        assert_eq!(j[1]["live"], false);
        assert!(text(|o| print_buses(&[], false, o)).contains("No buses"));
    }

    #[test]
    fn the_target_list() {
        let t = text(|o| print_targets(false, o));
        assert!(t.contains("EBU R128 s1"), "{t}");
        assert!(t.contains("short-term at most -18 LUFS"));
        assert!(t.contains("Spotify") && t.contains("service"));
        let j: serde_json::Value = serde_json::from_str(&text(|o| print_targets(true, o))).unwrap();
        assert_eq!(j.as_array().unwrap().len(), ni_loudness::TARGETS.len());
        assert_eq!(j[0]["loudness_lufs"], -23.0);
        assert!(j[0]["max_short_term_lufs"].is_null());
    }

    #[test]
    fn styles_follow_the_flags_and_the_terminal() {
        use clap::Parser;
        let w = |args: &[&str]| match crate::cli::Cli::parse_from(
            ["ni-sound-analysis", "watch", "1"]
                .iter()
                .chain(args.iter()),
        )
        .command
        {
            crate::cli::Command::Watch(w) => w,
            _ => unreachable!(),
        };
        assert_eq!(Style::of(&w(&[]), true), Style::Terminal);
        assert_eq!(Style::of(&w(&[]), false), Style::Plain);
        assert_eq!(Style::of(&w(&["--ndjson"]), true), Style::Ndjson);
        assert_eq!(Style::of(&w(&["--json"]), false), Style::Json);
    }

    #[test]
    fn lines_for_machines_and_people() {
        let target = TargetInfo::of(0);
        let c = ChannelReport::of(&Reading::empty(4), "Keys".into(), 1.5, &target);
        let v: serde_json::Value = serde_json::from_str(&ndjson_reading(2.0, &c)).unwrap();
        assert_eq!(
            (v["type"].as_str(), v["t"].as_f64(), v["slot"].as_u64()),
            (Some("reading"), Some(2.0), Some(4))
        );
        assert!(v["integrated_lufs"].is_null());
        let p = plain_reading(2.0, &c);
        assert!(
            p.starts_with("0:02.0  4 Keys") && p.contains("M — S —") && p.ends_with("not yet"),
            "{p}"
        );
        let anon = ChannelReport::of(&Reading::empty(4), String::new(), 0.0, &target);
        assert!(plain_reading(0.0, &anon).contains(" 4 -"));

        let s = Session::new().unwrap();
        let r = ProblemReport::of(&problem(5, Kind::Clipping, Severity::Critical), &s, &target);
        let v: serde_json::Value = serde_json::from_str(&ndjson_problem("opened", &r)).unwrap();
        assert_eq!(
            (v["type"].as_str(), v["event"].as_str(), v["kind"].as_str()),
            (Some("problem"), Some("opened"), Some("clipping"))
        );
        assert_eq!(join(&["\x1b[2F".into(), "a".into()]), "\x1b[2Fa\n");
    }

    #[test]
    fn start_refuses_what_cannot_be_measured() {
        let m = |buses: &[&str], target: Option<&str>, ceiling: f64| Measure {
            buses: buses.iter().map(|b| b.to_string()).collect(),
            target: target.map(str::to_string),
            ceiling,
        };
        let err = |r: Result<Session, String>| r.err().unwrap_or_default();
        assert!(err(start(&m(&["16"], None, -1.0), true)).contains("slot 16 has no bus"));
        assert!(err(start(&m(&["16"], Some("nope"), -1.0), false)).contains("no target"));
        assert!(err(start(&m(&["16"], None, 1.0), false)).contains("ceiling"));
        let s = start(&m(&["16"], Some("tidal"), -2.0), false).unwrap();
        assert_eq!((s.watched(), s.target(), s.ceiling()), (vec![16], 16, -2.0));
    }
}

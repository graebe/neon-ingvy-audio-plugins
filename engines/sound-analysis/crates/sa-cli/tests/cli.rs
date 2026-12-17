// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The command line end to end: the built binary, run as a script would run
 * it, against real buses (slots 1 ..= 6 of this checkout's namespace) that
 * this test publishes into.
 */

mod common;

use std::io::{BufRead, BufReader};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use common::{bin, clean, clipped, Feed, Pacer};
use serde_json::Value;

fn run(args: &[&str]) -> Output {
    Command::new(bin())
        .args(args)
        .output()
        .expect("the binary runs")
}

/// Run `args` with stdout or stderr streamed: `progress` reads the
/// program's analysed seconds from each line of `from_stderr`'s stream.
/// Publishes to `feeds`, paced, until the program exits.
fn run_paced(
    args: &[&str],
    feeds: &mut [&mut Feed],
    from_stderr: bool,
    progress: fn(&Value) -> Option<f64>,
) -> (i32, String, Vec<Value>) {
    let mut child = Command::new(bin())
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");
    let lines = Arc::new(Mutex::new(Vec::<Value>::new()));
    let analysed = Arc::new(Mutex::new(0.0f64));
    let (streamed, other) = if from_stderr {
        (
            Box::new(child.stderr.take().unwrap()) as Box<dyn std::io::Read + Send>,
            Box::new(child.stdout.take().unwrap()) as Box<dyn std::io::Read + Send>,
        )
    } else {
        (
            Box::new(child.stdout.take().unwrap()) as Box<dyn std::io::Read + Send>,
            Box::new(child.stderr.take().unwrap()) as Box<dyn std::io::Read + Send>,
        )
    };
    let reader = {
        let (lines, analysed) = (Arc::clone(&lines), Arc::clone(&analysed));
        thread::spawn(move || {
            for line in BufReader::new(streamed).lines() {
                let Ok(line) = line else { break };
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if let Some(a) = progress(&v) {
                        let mut g = analysed.lock().unwrap();
                        *g = g.max(a);
                    }
                    lines.lock().unwrap().push(v);
                }
            }
        })
    };
    let rest = thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::Read::read_to_string(&mut BufReader::new(other), &mut s);
        s
    });
    let mut pacer = Pacer::new();
    let status = loop {
        if let Some(st) = child.try_wait().unwrap() {
            break st;
        }
        if pacer.expired() {
            let _ = child.kill();
            panic!("{args:?} did not finish");
        }
        let a = *analysed.lock().unwrap();
        pacer.step(feeds, a);
        thread::sleep(Duration::from_millis(5));
    };
    reader.join().unwrap();
    let rest = rest.join().unwrap();
    let lines = std::mem::take(&mut *lines.lock().unwrap());
    (status.code().unwrap_or(-1), rest, lines)
}

#[test]
fn version_targets_and_usage_errors() {
    let v = run(&["--version"]);
    assert!(v.status.success());
    assert!(String::from_utf8_lossy(&v.stdout).starts_with("ni-sound-analysis v20"));

    let t = run(&["targets", "--json"]);
    assert!(t.status.success());
    let j: Value = serde_json::from_slice(&t.stdout).unwrap();
    assert_eq!(j.as_array().unwrap().len(), 18);
    assert_eq!(j[11]["name"], "Spotify");

    for bad in [
        &["analyse", "1"][..],
        &["analyse", "1", "--seconds", "-1"],
        &["watch"],
        &["nonsense"],
        &["analyse", "no-such-label-anywhere", "--seconds", "1"],
        &["analyse", "1", "--seconds", "1", "--ceiling", "3"],
        &["analyse", "1", "--seconds", "1", "--target", "nope"],
    ] {
        let o = run(bad);
        assert_eq!(
            o.status.code(),
            Some(2),
            "{bad:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(!o.stderr.is_empty(), "{bad:?} says why");
    }
}

#[test]
fn buses_lists_what_exists_with_labels() {
    let _a = Feed::claim(1, "CLI Kick", clean(1.0));
    let _b = Feed::claim(2, "CLI Keys", clean(1.0));
    let o = run(&["buses", "--json"]);
    assert!(o.status.success());
    let j: Value = serde_json::from_slice(&o.stdout).unwrap();
    let find = |slot: u64| {
        j.as_array()
            .unwrap()
            .iter()
            .find(|b| b["slot"] == slot)
            .cloned()
    };
    let kick = find(1).expect("slot 1 listed");
    assert_eq!(kick["label"], "CLI Kick");
    assert_eq!(kick["sample_rate"], 48_000);
    assert_eq!(find(2).unwrap()["label"], "CLI Keys");

    let text = run(&["buses"]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(
        text.contains("CLI Kick") && text.contains("48.0 kHz"),
        "{text}"
    );
}

fn progress(v: &Value) -> Option<f64> {
    v["analysed_s"].as_f64()
}

#[test]
fn analyse_finds_the_clipping_and_exits_1() {
    let mut f = Feed::claim(3, "CLI Clipped", clipped(1.0));
    let (code, stdout, _) = run_paced(
        &[
            "analyse",
            "cli clip",
            "--seconds",
            "2",
            "--json",
            "--progress",
        ],
        &mut [&mut f],
        true,
        progress,
    );
    let r: Value = serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{e}: {stdout}"));
    assert_eq!(code, 1, "{stdout}");
    assert_eq!(r["exit_code"], 1);
    assert_eq!(r["complete"], true, "{stdout}");
    let ch = &r["channels"][0];
    assert_eq!(
        (ch["slot"].as_u64(), ch["label"].as_str()),
        (Some(3), Some("CLI Clipped"))
    );
    assert!(ch["analysed_s"].as_f64().unwrap() >= 2.0);
    assert!(ch["true_peak_max_dbtp"].as_f64().unwrap() > -0.5);
    assert_eq!(ch["dropped_frames"], 0, "paced, nothing is lost");
    let problems = r["problems"].as_array().unwrap();
    let clip = problems
        .iter()
        .find(|p| p["kind"] == "clipping")
        .expect("clipping found");
    assert_eq!(clip["severity"], "critical");
    assert_eq!(clip["slot"], 3);
    assert!(clip["explanation"]
        .as_str()
        .unwrap()
        .starts_with("Clipping on CLI Clipped, "));
    assert!(problems.iter().any(|p| p["kind"] == "true_peak_over"));
    assert!(r["counts"]["critical"].as_u64().unwrap() >= 1);
}

#[test]
fn analyse_of_a_clean_bus_exits_0_and_reads_as_text() {
    let mut f = Feed::claim(4, "CLI Clean", clean(1.0));
    let (code, stdout, _) = run_paced(
        &["analyse", "4", "--seconds", "2", "--progress"],
        &mut [&mut f],
        true,
        progress,
    );
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("CLI Clean"), "{stdout}");
    assert!(stdout.contains("-> exit 0"), "{stdout}");
    assert!(
        !stdout.contains("critical  ") && !stdout.contains("warning  "),
        "{stdout}"
    );
}

#[test]
fn watch_streams_ndjson_readings_and_a_summary() {
    let mut a = Feed::claim(5, "CLI Watch Clip", clipped(1.0));
    let mut b = Feed::claim(6, "CLI Watch Clean", clean(1.0));
    let (code, stderr, lines) = run_paced(
        &[
            "watch",
            "5",
            "cli watch clean",
            "--ndjson",
            "--seconds",
            "1",
            "--interval",
            "0.2",
        ],
        &mut [&mut a, &mut b],
        false,
        |v| {
            (v["type"] == "reading")
                .then(|| v["analysed_s"].as_f64())
                .flatten()
        },
    );
    assert_eq!(code, 0, "{stderr}");
    let readings: Vec<&Value> = lines.iter().filter(|l| l["type"] == "reading").collect();
    assert!(readings.len() >= 4, "{} readings", readings.len());
    assert!(readings.iter().any(|r| r["slot"] == 5) && readings.iter().any(|r| r["slot"] == 6));
    assert!(readings
        .iter()
        .all(|r| r["t"].is_number() && r.get("momentary_lufs").is_some()));
    let opened = lines
        .iter()
        .find(|l| l["type"] == "problem" && l["kind"] == "clipping")
        .expect("the clipping, as it opened");
    assert_eq!(
        (opened["event"].as_str(), opened["slot"].as_u64()),
        (Some("opened"), Some(5))
    );
    let summary = lines.last().unwrap();
    assert_eq!(summary["type"], "summary");
    assert_eq!(summary["complete"], true, "{summary}");
    assert_eq!(summary["channels"].as_array().unwrap().len(), 2);
}

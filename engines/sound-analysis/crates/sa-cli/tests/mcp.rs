// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The MCP server end to end: `ni-sound-analysis mcp` spawned as an assistant
 * spawns it, spoken to in JSON-RPC over its stdin and stdout, against real
 * buses (slots 7 ..= 9 of this checkout's namespace) this test publishes
 * into -- paced by the server's own readings (tests/common says why).
 */

mod common;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use common::{bin, clean, clipped, Feed, Pacer};
use serde_json::{json, Value};

struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: Receiver<Value>,
    got: HashMap<u64, Value>,
    next: u64,
}

impl Client {
    fn start() -> Client {
        let mut child = Command::new(bin())
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("the server runs");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let v: Value = serde_json::from_str(&line)
                    .unwrap_or_else(|e| panic!("not JSON-RPC: {e}: {line}"));
                if tx.send(v).is_err() {
                    break;
                }
            }
        });
        Client {
            child,
            stdin,
            rx,
            got: HashMap::new(),
            next: 1,
        }
    }

    fn send(&mut self, v: Value) {
        let s = self.stdin.as_mut().expect("open");
        writeln!(s, "{v}").unwrap();
        s.flush().unwrap();
    }

    /// Send a request; its id.
    fn request(&mut self, method: &str, params: Value) -> u64 {
        let id = self.next;
        self.next += 1;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }

    /// The response to `id`, if it has come.
    fn poll(&mut self, id: u64) -> Option<Value> {
        while let Ok(v) = self.rx.try_recv() {
            if let Some(i) = v["id"].as_u64() {
                self.got.insert(i, v);
            }
        }
        self.got.remove(&id)
    }

    fn wait(&mut self, id: u64) -> Value {
        let start = Instant::now();
        loop {
            if let Some(v) = self.poll(id) {
                return v;
            }
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "no response to {id}"
            );
            if let Ok(v) = self.rx.recv_timeout(Duration::from_millis(20)) {
                if let Some(i) = v["id"].as_u64() {
                    self.got.insert(i, v);
                }
            }
        }
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.request(method, params);
        let v = self.wait(id);
        assert!(v.get("error").is_none(), "{method}: {v}");
        v["result"].clone()
    }

    /// A tool's result: (is it an error, its structured content or text).
    fn tool(&mut self, name: &str, args: Value) -> (bool, Value) {
        let r = self.call("tools/call", json!({"name": name, "arguments": args}));
        unpack(&r)
    }
}

fn unpack(r: &Value) -> (bool, Value) {
    let err = r["isError"].as_bool().unwrap_or(false);
    let body = match r.get("structuredContent") {
        Some(v) if !v.is_null() => v.clone(),
        _ => json!(r["content"][0]["text"].as_str().unwrap_or_default()),
    };
    (err, body)
}

/// The fewest seconds any watched channel has analysed.
fn analysed(c: &mut Client) -> f64 {
    let (_, r) = c.tool("readings", json!({}));
    r["channels"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| c["analysed_s"].as_f64())
                .fold(f64::INFINITY, f64::min)
        })
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

#[test]
fn the_protocol_end_to_end() {
    let mut clip = Feed::claim(7, "MCP Clip", clipped(1.0));
    let mut pad = Feed::claim(8, "MCP Pad", clean(1.0));
    let _other = Feed::claim(9, "MCP Pad Two", clean(1.0));
    let mut c = Client::start();

    /* The handshake. */
    let init = c.call(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}),
    );
    assert_eq!(init["serverInfo"]["name"], "NI Sound Analysis");
    assert!(init["serverInfo"]["version"]
        .as_str()
        .unwrap()
        .starts_with("v20"));
    assert!(init["capabilities"]["tools"].is_object());
    assert!(init["instructions"]
        .as_str()
        .unwrap()
        .contains("list_buses"));
    c.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));

    /* Every tool, each with a schema and a description. */
    let tools = c.call("tools/list", json!({}));
    let mut names: Vec<&str> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            assert_eq!(t["inputSchema"]["type"], "object", "{t}");
            assert!(t["description"].as_str().unwrap().len() > 40, "{t}");
            t["name"].as_str().unwrap()
        })
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "analyse",
            "list_buses",
            "list_targets",
            "problems",
            "readings",
            "reset",
            "spectrum",
            "watch"
        ]
    );
    let watch_schema = &tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "watch")
        .unwrap()["inputSchema"];
    assert_eq!(watch_schema["required"], json!(["buses"]));

    /* What there is. */
    let (err, buses) = c.tool("list_buses", json!({}));
    assert!(!err);
    let labels: Vec<(u64, &str)> = buses["buses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (b["slot"].as_u64().unwrap(), b["label"].as_str().unwrap()))
        .collect();
    assert!(
        labels.contains(&(7, "MCP Clip")) && labels.contains(&(8, "MCP Pad")),
        "{labels:?}"
    );
    let (_, targets) = c.tool("list_targets", json!({}));
    assert_eq!(targets["targets"].as_array().unwrap().len(), 18);

    /* Nothing watched, unknown and ambiguous names: tool errors that say why. */
    let (err, msg) = c.tool("readings", json!({}));
    assert!(
        err && msg.as_str().unwrap().contains("Nothing is watched"),
        "{msg}"
    );
    let (err, msg) = c.tool("problems", json!({}));
    assert!(err, "{msg}");
    let (err, msg) = c.tool("spectrum", json!({"bus": 7}));
    assert!(err, "{msg}");
    let (err, msg) = c.tool("watch", json!({"buses": ["nobody"]}));
    assert!(
        err && msg
            .as_str()
            .unwrap()
            .contains("no bus is labelled \"nobody\""),
        "{msg}"
    );
    let (err, msg) = c.tool("watch", json!({"buses": ["mcp pad t", "mcp"]}));
    assert!(err && msg.as_str().unwrap().contains("ambiguous"), "{msg}");
    let (err, msg) = c.tool("watch", json!({"buses": [7], "target": "netflix"}));
    assert!(err && msg.as_str().unwrap().contains("no target"), "{msg}");
    let (err, msg) = c.tool("analyse", json!({"buses": [7], "seconds": 500}));
    assert!(err && msg.as_str().unwrap().contains("0.5 to 120"), "{msg}");
    let (err, msg) = c.tool("analyse", json!({"buses": [15], "seconds": 1}));
    assert!(
        err && msg.as_str().unwrap().contains("slot 15 has no bus"),
        "{msg}"
    );

    /* Watch two, by label and by slot, against Spotify. */
    let (err, w) = c.tool(
        "watch",
        json!({"buses": ["mcp clip", 8, 16], "target": "spotify", "ceiling_dbtp": -1.5}),
    );
    assert!(!err, "{w}");
    assert_eq!(w["watching"][0]["slot"], 7);
    assert_eq!(w["watching"][1]["label"], "MCP Pad");
    assert_eq!(w["watching"][2]["exists"], false);
    assert!(w["note"].as_str().unwrap().contains("16"));
    assert_eq!(w["target"]["name"], "Spotify");
    assert_eq!(w["ceiling_dbtp"], -1.5);
    let (err, _) = c.tool("watch", json!({"buses": ["mcp clip", 8]}));
    assert!(!err, "the target and ceiling stay");

    /* Play until the clipping is found and a second and a half is measured. */
    let mut pacer = Pacer::new();
    let mut found = Value::Null;
    loop {
        assert!(!pacer.expired(), "no clipping found; last problems {found}");
        let a = analysed(&mut c);
        pacer.step(&mut [&mut clip, &mut pad], a);
        let (_, p) = c.tool("problems", json!({}));
        let clipping = p["problems"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["kind"] == "clipping");
        found = p;
        if clipping && a >= 1.5 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    let (err, r) = c.tool("readings", json!({}));
    assert!(!err);
    assert_eq!(r["target"]["name"], "Spotify");
    let ch = &r["channels"][0];
    assert_eq!(
        (ch["slot"].as_u64(), ch["label"].as_str()),
        (Some(7), Some("MCP Clip"))
    );
    assert!(ch["live"].as_bool().unwrap());
    assert!(ch["momentary_lufs"].is_number());
    assert!(ch["integrated_lufs"].is_number());
    assert_eq!(ch["verdict"], "not yet", "judged after 10 s");

    let clipping = found["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "clipping")
        .unwrap();
    assert_eq!(clipping["severity"], "critical");
    assert_eq!(clipping["slot"], 7);
    assert!(clipping["explanation"]
        .as_str()
        .unwrap()
        .contains("the signal is clipped"));
    let tp = found["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "true_peak_over")
        .unwrap();
    assert!(
        tp["explanation"]
            .as_str()
            .unwrap()
            .contains("above the -1.5 dBTP ceiling"),
        "{tp}"
    );
    let last = found["last_id"].as_u64().unwrap();
    let (_, newer) = c.tool("problems", json!({"since_id": last + 1000}));
    assert!(newer["problems"].as_array().unwrap().is_empty());
    assert_eq!(newer["last_id"], last + 1000);

    /* The clipped tone's spectrum: its loudest third is 1 kHz. */
    let (err, s) = c.tool("spectrum", json!({"bus": "MCP Clip"}));
    assert!(!err, "{s}");
    assert_eq!(s["thirds"].as_array().unwrap().len(), 31);
    assert_eq!(s["loudest"][0]["hz"], 1000.0, "{s}");
    assert!(s["summary"].as_str().unwrap().contains("1.0 kHz"));
    assert!(s["columns"].as_u64().unwrap() > 10);
    let (err, msg) = c.tool("spectrum", json!({"bus": 9}));
    assert!(
        err && msg.as_str().unwrap().contains("not watched"),
        "{msg}"
    );
    let (err, msg) = c.tool("spectrum", json!({"bus": "zzz"}));
    assert!(err, "{msg}");

    /* A one-shot analysis of the clean bus, while the session keeps
     * watching and pacing goes on through it. */
    let id = c.request(
        "tools/call",
        json!({"name": "analyse", "arguments": {"buses": ["MCP Pad"], "seconds": 1}}),
    );
    let report = loop {
        assert!(!pacer.expired(), "the analysis did not return");
        if let Some(v) = c.poll(id) {
            break v;
        }
        let a = analysed(&mut c);
        pacer.step(&mut [&mut clip, &mut pad], a);
        std::thread::sleep(Duration::from_millis(20));
    };
    let (err, report) = unpack(&report["result"]);
    assert!(!err, "{report}");
    assert_eq!(report["exit_code"], 0, "{report}");
    assert_eq!(report["complete"], true);
    assert_eq!(
        report["target"]["name"], "EBU R128",
        "its own engine, its own target"
    );
    assert!(report["channels"][0]["analysed_s"].as_f64().unwrap() >= 1.0);

    /* A reset forgets the problems. */
    let (err, r) = c.tool("reset", json!({}));
    assert!(!err && r["reset"] == true);
    let (_, p) = c.tool("problems", json!({}));
    assert!(p["problems"].as_array().unwrap().is_empty(), "{p}");

    /* stdin closed: the server ends, cleanly. */
    drop(c.stdin.take());
    let start = Instant::now();
    let status = loop {
        if let Some(s) = c.child.try_wait().unwrap() {
            break s;
        }
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "the server did not end on EOF"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success(), "{status}");
}

#[test]
fn a_garbled_request_is_a_protocol_error_not_a_crash() {
    let mut c = Client::start();
    c.call(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}),
    );
    c.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    let id = c.request(
        "tools/call",
        json!({"name": "no_such_tool", "arguments": {}}),
    );
    let v = c.wait(id);
    assert!(
        v.get("error").is_some() || v["result"]["isError"] == true,
        "{v}"
    );
    let id = c.request(
        "tools/call",
        json!({"name": "watch", "arguments": {"buses": "not a list"}}),
    );
    let v = c.wait(id);
    assert!(
        v.get("error").is_some() || v["result"]["isError"] == true,
        "{v}"
    );
    let (err, _) = c.tool("list_targets", json!({}));
    assert!(!err, "still serving");
    drop(c.stdin.take());
    assert!(c.child.wait().unwrap().success());
}

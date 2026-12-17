// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
`ni-sound-analysis mcp`: NI Sound Analysis as a Model Context Protocol
server on stdin and stdout, on the official Rust SDK (rmcp; docs/adr/0010).

ONE LONG-LIVED SESSION. The server keeps one engine for its life: `watch`
says what it listens to, `readings`, `problems` and `spectrum` read it,
`reset` starts it over. A thread drains its rings every 50 ms whether or not
anything is asked (session.rs says why). `analyse` is the exception: a
one-shot measurement on an engine of its own, run on the runtime's blocking
pool, so it neither disturbs the session nor holds up other calls.

ERRORS ARE THE TOOL'S, NOT THE PROTOCOL'S. A bus that does not exist, a
label nobody has, nothing watched: the call succeeds at the protocol level
and returns `isError` with a sentence an assistant can act on. Only a
request the protocol cannot route is a JSON-RPC error, and rmcp makes those.

STDOUT IS THE PROTOCOL'S. Nothing else may write to it; the engine prints
nothing, and this module never does.
*/

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{schemars, tool, tool_handler, tool_router, ErrorData, ServerHandler, ServiceExt};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::commands;
use crate::report::{self, ChannelReport, ProblemReport, Report, TargetInfo};
use crate::resolve;
use crate::session::{self, Session};
use crate::spectrum;

/// The longest one-shot measurement, s: a tool call should not outlast the
/// assistant's patience.
pub const MAX_ANALYSE_S: f64 = 120.0;

const INSTRUCTIONS: &str =
    "NI Sound Analysis listens to the audio buses NI Listen-In publishes from \
tracks in Ableton Live (16 slots, each with a label), measures loudness the way an EBU R128 / \
BS.1770 meter does, and detects mix problems (clipping, true-peak overs, loudness off target, \
masking between two tracks, low-end excess, resonances, phase and mono problems, DC offset, \
silence, dropouts). Start with list_buses. Then either analyse (a one-shot report over N \
seconds), or watch some buses and read them with readings, problems and spectrum while the \
music plays. Buses are named by slot number or by label. Times are seconds on the session clock, \
which starts at watch or reset. Levels: LUFS for loudness, dBTP for true peak, dBFS for sample \
levels; null means not measured yet. Problems are advice, not verdicts: a distorted guitar is \
clipped on purpose.";

/// A bus, by its slot or its label.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(untagged)]
pub enum BusName {
    /// The slot, 1 to 16.
    Slot(u32),
    /// The Listen-In label: case-insensitive, an exact name or a unique
    /// beginning of one ("dru" for "Drums").
    Label(String),
}

impl BusName {
    fn spec(&self) -> String {
        match self {
            BusName::Slot(n) => n.to_string(),
            BusName::Label(l) => l.clone(),
        }
    }
}

/// A loudness target, by its index in list_targets or its name.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(untagged)]
pub enum TargetName {
    Index(usize),
    /// The name, case-insensitive, or a unique beginning ("spotify",
    /// "EBU R128", "apple music").
    Name(String),
}

impl TargetName {
    fn index(&self) -> Result<usize, String> {
        match self {
            TargetName::Index(i) => resolve::resolve_target(&i.to_string()),
            TargetName::Name(n) => resolve::resolve_target(n),
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct WatchArgs {
    /// The buses to listen to, in order: slot numbers (1-16) or labels.
    /// Replaces whatever was watched and starts a fresh measurement.
    pub buses: Vec<BusName>,
    /// The loudness target to judge against (default: the current one,
    /// EBU R128 at first).
    pub target: Option<TargetName>,
    /// The true-peak ceiling, dBTP, from -3.0 to -0.1 (default: the current
    /// one, -1.0 at first).
    pub ceiling_dbtp: Option<f64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct ProblemsArgs {
    /// Only problems with an id above this: pass the last_id of the
    /// previous call to get what is new. Omit for every problem.
    pub since_id: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct AnalyseArgs {
    /// The buses to measure: slot numbers (1-16) or labels. Each must exist.
    pub buses: Vec<BusName>,
    /// Seconds of audio to measure, 0.5 to 120. The call returns when every
    /// bus has delivered that much (an idle bus is given up on a little
    /// after), so play the music while it runs.
    pub seconds: f64,
    /// The loudness target (default EBU R128).
    pub target: Option<TargetName>,
    /// The true-peak ceiling, dBTP, -3.0 to -0.1 (default -1.0).
    pub ceiling_dbtp: Option<f64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct SpectrumArgs {
    /// A watched bus: its slot number or its label.
    pub bus: BusName,
}

#[derive(Clone)]
pub struct Server {
    session: Arc<Mutex<Session>>,
    #[allow(dead_code, reason = "read by the tool_handler macro")]
    tool_router: ToolRouter<Server>,
}

fn ok(v: Value) -> Result<CallToolResult, ErrorData> {
    Ok(CallToolResult::structured(v))
}

fn fail(message: impl Into<String>) -> Result<CallToolResult, ErrorData> {
    Ok(CallToolResult::error(vec![ContentBlock::text(
        message.into(),
    )]))
}

const NOTHING_WATCHED: &str = "Nothing is watched: call watch with the buses to listen to first \
(list_buses shows them), or use analyse for a one-shot measurement.";

#[tool_router]
impl Server {
    pub fn new(session: Arc<Mutex<Session>>) -> Server {
        Server {
            session,
            tool_router: Self::tool_router(),
        }
    }

    fn session(&self) -> MutexGuard<'_, Session> {
        /* A poisoned lock only means a tool panicked mid-read; the session
         * itself is plain data and still whole. */
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[tool(
        description = "List every audio bus that exists: slot (1-16), whether audio is arriving \
                       (live), sample rate and the label set in NI Listen-In. Call this first to \
                       learn what can be watched or analysed."
    )]
    async fn list_buses(&self) -> Result<CallToolResult, ErrorData> {
        let list = commands::buses();
        let note = if list.is_empty() {
            "No buses: no NI Listen-In is running. Ask the user to put NI Listen-In on the tracks \
             to analyse in Live and give each a bus."
        } else {
            "live = audio arriving now; an idle bus exists but nothing plays through it."
        };
        ok(json!({ "buses": list, "note": note }))
    }

    #[tool(
        description = "List the loudness targets (broadcast standards and streaming services) a \
                       measurement can be judged against: index, name, integrated loudness \
                       (LUFS), tolerance (LU), true-peak limit (dBTP)."
    )]
    async fn list_targets(&self) -> Result<CallToolResult, ErrorData> {
        ok(json!({ "targets": TargetInfo::all() }))
    }

    #[tool(
        description = "Start listening to some buses in this server's long-lived session, \
                       replacing whatever was watched; the measurement and the session clock \
                       start fresh. Optionally set the loudness target and the true-peak \
                       ceiling. Then call readings, problems and spectrum while audio plays."
    )]
    async fn watch(
        &self,
        Parameters(a): Parameters<WatchArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let specs: Vec<String> = a.buses.iter().map(BusName::spec).collect();
        let scan = session::scan();
        let slots = match resolve::resolve_slots(&specs, &scan, false) {
            Ok(s) => s,
            Err(e) => return fail(e),
        };
        let target = match a.target.as_ref().map(TargetName::index).transpose() {
            Ok(t) => t,
            Err(e) => return fail(e),
        };
        let ceiling = match a.ceiling_dbtp.map(resolve::check_ceiling).transpose() {
            Ok(c) => c,
            Err(e) => return fail(e),
        };
        let mut s = self.session();
        if let Some(t) = target {
            s.set_target(t);
        }
        if let Some(c) = ceiling {
            s.set_ceiling(c);
        }
        if let Err(e) = s.watch(&slots) {
            return fail(e);
        }
        let watching: Vec<Value> = slots
            .iter()
            .map(|&slot| {
                let info = scan.iter().find(|i| i.slot == slot && i.exists);
                json!({
                    "slot": slot,
                    "label": info.map(resolve::label_of).unwrap_or_default(),
                    "exists": info.is_some(),
                    "live": info.is_some_and(|i| i.live),
                })
            })
            .collect();
        let missing: Vec<u32> = slots
            .iter()
            .copied()
            .filter(|&slot| !scan.iter().any(|i| i.slot == slot && i.exists))
            .collect();
        let mut v = json!({
            "watching": watching,
            "target": TargetInfo::of(s.target()),
            "ceiling_dbtp": s.ceiling(),
        });
        if !missing.is_empty() {
            v["note"] = json!(format!(
                "No bus on slot {missing:?} yet; it is picked up within a second of a Listen-In \
                 claiming it."
            ));
        }
        ok(v)
    }

    #[tool(
        description = "The latest readings of every watched bus: momentary (400 ms), short-term \
                       (3 s) and integrated loudness (LUFS), loudness range (LU), true peak \
                       (dBTP, last 100 ms and the maximum), sample peak, PLR and PSR, stereo \
                       correlation, DC offset, mono drop, seconds analysed, and the verdict \
                       against the target (judged after 10 s). null = not measured yet."
    )]
    async fn readings(&self) -> Result<CallToolResult, ErrorData> {
        let mut s = self.session();
        if s.channels() == 0 {
            return fail(NOTHING_WATCHED);
        }
        s.refresh_labels();
        let target = TargetInfo::of(s.target());
        let channels: Vec<ChannelReport> = (0..s.channels())
            .filter_map(|ch| {
                let r = s.reading(ch)?;
                Some(ChannelReport::of(
                    &r,
                    s.label(r.slot),
                    s.analysed_s(ch),
                    &target,
                ))
            })
            .collect();
        ok(json!({
            "session_s": s.now_s(),
            "target": target,
            "ceiling_dbtp": s.ceiling(),
            "channels": channels,
        }))
    }

    #[tool(
        description = "Problems found on the watched buses since watch or reset, each with its \
                       kind, severity (info, warning, critical), bus (and the other bus for \
                       masking), start and end on the session clock, whether it is still open, \
                       its frequency band, the value that fired it, and a plain-language \
                       explanation of the rule and why it fired. Pass since_id = the previous \
                       last_id for only the new ones."
    )]
    async fn problems(
        &self,
        Parameters(a): Parameters<ProblemsArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let mut s = self.session();
        if s.channels() == 0 {
            return fail(NOTHING_WATCHED);
        }
        s.refresh_labels();
        let target = TargetInfo::of(s.target());
        let since = a.since_id.unwrap_or(0);
        let all: Vec<sa_core::Problem> = s.problems().copied().collect();
        let (counts, _) = report::count(all.iter());
        let last_id = all.iter().map(|p| p.id).max().unwrap_or(since).max(since);
        let list: Vec<ProblemReport> = all
            .iter()
            .filter(|p| p.id > since)
            .map(|p| ProblemReport::of(p, &s, &target))
            .collect();
        ok(json!({
            "session_s": s.now_s(),
            "problems": list,
            "last_id": last_id,
            "counts": counts,
        }))
    }

    #[tool(
        description = "Measure some buses for a number of seconds of audio (0.5 to 120) and \
                       return a full report: each bus's final readings, the integrated loudness \
                       against the target, every problem with times, band, value and \
                       explanation, and which pairs mask each other. exit_code is 0 when \
                       nothing of warning severity or worse was found, else 1. Independent of \
                       the watch session. Audio must be playing while it runs."
    )]
    async fn analyse(
        &self,
        Parameters(a): Parameters<AnalyseArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        if !(a.seconds.is_finite() && (0.5..=MAX_ANALYSE_S).contains(&a.seconds)) {
            return fail(format!(
                "seconds must be from 0.5 to {MAX_ANALYSE_S}, not {}",
                a.seconds
            ));
        }
        let specs: Vec<String> = a.buses.iter().map(BusName::spec).collect();
        let prepared = (|| {
            let slots = resolve::resolve_slots(&specs, &session::scan(), true)?;
            let target = a.target.as_ref().map(TargetName::index).transpose()?;
            let ceiling = a.ceiling_dbtp.map(resolve::check_ceiling).transpose()?;
            Ok::<_, String>((slots, target, ceiling))
        })();
        let (slots, target, ceiling) = match prepared {
            Ok(p) => p,
            Err(e) => return fail(e),
        };
        let seconds = a.seconds;
        let run = tokio::task::spawn_blocking(move || -> Result<Report, String> {
            let mut s = Session::new()?;
            if let Some(t) = target {
                s.set_target(t);
            }
            if let Some(c) = ceiling {
                s.set_ceiling(c);
            }
            s.watch(&slots)?;
            let complete = s.run(Some(seconds), &AtomicBool::new(false), |_| {});
            Ok(Report::of(&mut s, Some(seconds), complete))
        })
        .await;
        match run {
            Ok(Ok(r)) => ok(serde_json::to_value(&r).unwrap_or_default()),
            Ok(Err(e)) => fail(e),
            Err(e) => fail(format!("the measurement failed: {e}")),
        }
    }

    #[tool(
        description = "A compact summary of a watched bus's spectrum over its last second: the \
                       31 third-octave band levels from 20 Hz to 20 kHz (dB re full scale, per \
                       FFT bin, so bands compare directly), the three loudest bands, the centre \
                       of energy, and the low end (20-120 Hz) against a pink-noise balance in \
                       dB (the low-end-excess rule fires above +6)."
    )]
    async fn spectrum(
        &self,
        Parameters(a): Parameters<SpectrumArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let mut s = self.session();
        if s.channels() == 0 {
            return fail(NOTHING_WATCHED);
        }
        let watched = s.watched();
        let slot = match a.bus {
            BusName::Slot(n) => n,
            BusName::Label(ref l) => {
                match resolve::resolve_slots(std::slice::from_ref(l), &session::scan(), false) {
                    Ok(v) => v[0],
                    Err(e) => return fail(e),
                }
            }
        };
        let Some(ch) = s.channel_of(slot) else {
            return fail(format!(
                "slot {slot} is not watched; the watched buses are {watched:?}. Call watch to add it."
            ));
        };
        let (cols, secs) = s.last_second(ch);
        let Some(levels) = spectrum::average_columns(cols.iter()) else {
            return fail(format!(
                "no audio has arrived on slot {slot} yet: is the track playing?"
            ));
        };
        let label = s.label(slot);
        ok(
            serde_json::to_value(spectrum::summarise(slot, &label, &levels, cols.len(), secs))
                .unwrap_or_default(),
        )
    }

    #[tool(
        description = "Start the watched measurement over: every meter, the problems and the \
                       session clock. Use it after a change to the mix, to measure only what \
                       follows."
    )]
    async fn reset(&self) -> Result<CallToolResult, ErrorData> {
        let mut s = self.session();
        s.reset();
        ok(json!({ "reset": true, "watching": s.watched() }))
    }
}

#[tool_handler]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(
                Implementation::new("NI Sound Analysis", report::house_version())
                    .with_title("NI Sound Analysis")
                    .with_description(
                        "Loudness, spectra and mix problems of the tracks NI Listen-In publishes from Ableton Live",
                    ),
            )
            .with_instructions(INSTRUCTIONS)
    }
}

/// Serve on stdin and stdout until the client closes stdin.
pub fn serve() -> Result<(), String> {
    let session = Arc::new(Mutex::new(Session::new()?));
    let stop = Arc::new(AtomicBool::new(false));
    let pump = {
        let (session, stop) = (Arc::clone(&session), Arc::clone(&stop));
        std::thread::Builder::new()
            .name("sa-mcp-pump".into())
            .spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(session::PUMP);
                    session.lock().unwrap_or_else(|e| e.into_inner()).pump();
                }
            })
            .map_err(|e| format!("could not start the pump thread: {e}"))?
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("could not start the runtime: {e}"))?;
    let served = runtime.block_on(async {
        let service = Server::new(Arc::clone(&session))
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|e| format!("the MCP handshake failed: {e}"))?;
        service
            .waiting()
            .await
            .map(|_| ())
            .map_err(|e| format!("the MCP session ended with an error: {e}"))
    });
    stop.store(true, Ordering::Relaxed);
    let _ = pump.join();
    /* The blocking pool may hold an analyse still measuring; it ends at its
     * deadline, and the process need not wait for it. */
    runtime.shutdown_background();
    served
}

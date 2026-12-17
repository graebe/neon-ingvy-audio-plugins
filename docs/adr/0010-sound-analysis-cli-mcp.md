# 0010. NI Sound Analysis on the command line, and as an MCP server

- Status: accepted, 2026-12-17 (the owner asked for a command line and an
  MCP server for NI Sound Analysis)
- Decided by: Torben Gräber
- For: NI Sound Analysis; an addendum to
  [ADR 0009](0009-sound-analysis-app.md). Nothing in the app or the engine
  changes.

## Context

ADR 0009 made NI Sound Analysis a window. Two more readers want the same
measurement without one: a **script** (a CI step that fails a bounce with a
true-peak over, a shell loop over takes) and an **AI assistant** that is
asked "is my kick masking the bass?" while the song plays. Both need the
buses listed, readings, problems with their reasons, and a verdict -- as
text a person reads, and as JSON a machine parses.

## Decision

**One binary, `ni-sound-analysis`, in a new crate `sa-cli`**
(`engines/sound-analysis/crates/sa-cli`), on `sa-core` directly, in Rust.
The C ABI stays the app's contract; a Rust program has no reason to go
through it. The crate is part of the sound-analysis engine and shares its
version.

**Commands.** `buses`, `targets`, `watch` (live; a table redrawn on a
terminal, lines in a pipe, NDJSON for machines; Ctrl-C ends it with a
summary), `analyse` (measure N seconds, then a report) and `mcp`. A bus is
named by slot or by its Listen-In label: case-insensitive, exact first, then
a unique prefix, and an ambiguity is an error naming the candidates, never a
guess.

**Exit codes, for scripts.** `analyse`: 0 measured and clean, 1 a problem of
warning severity or worse (critical included), 2 a usage error, a bus that
does not exist or an engine that would not start. Info is advice (masking,
resonance, low end, silence) and never fails a build.

**Seconds of audio, not of the clock.** "Measure N seconds" ends when every
channel has delivered N seconds (its history points, ten a second), so a
loaded machine measures the same audio as an idle one. A channel whose
analysis has not moved for three seconds is given up on once N seconds of
wall clock have passed (slow is not idle; stopped is), and nothing runs past
4N + 30 s of wall clock (a guard against a measurement that cannot end, not
a timeout: a machine loaded far past its cores still measures, only slower);
the report says whether it was complete.

**The MCP server uses the official Rust SDK, `rmcp`** (Apache-2.0), with
only `server`, `macros` and `transport-io`: tokio on one thread, schemars
for the tools' input schemas. Its whole tree passes `cargo deny check
licenses bans sources`; the notices are cargo-about's as for every crate.
Writing JSON-RPC by hand was the alternative and lost: the protocol
negotiates versions and capabilities, and keeping up with it is the SDK's
job, not this repository's.

**One long-lived session per server.** The tools are `list_buses`,
`list_targets`, `watch`, `readings`, `problems` (with `since_id` to poll for
what is new), `spectrum` (the last second in 31 third-octave bands, the
loudest, the centre of energy, and the low-end rule's own number), `reset`,
and `analyse` (a one-shot report on an engine of its own, at most 120 s, on
the runtime's blocking pool so other calls are still answered). A thread
drains the session's rings every 50 ms: the engine's rings drop new items
when full, so a reader that only looks when asked would read eleven seconds
of stale spectrum. A failed call -- no such bus, nothing watched -- is a
tool error with a sentence the assistant can act on, not a protocol error.

**The words are the app's.** Problem names, values and explanations are
`Format.cpp`'s, ported (`sa-cli/src/words.rs`), so an event reads the same
in the window, a terminal and an assistant's answer.

**Built by cargo, beside the app.** `cargo build -p sa-cli --release`; the
CMake target `ni_sound_analysis_cli` runs that and copies the binary to
`build/out`. The app bundle does not depend on it.

## Consequences

- The workspace gains clap, ctrlc, rmcp and tokio, and with them their
  trees: all on the allowlist, all for this one program, none linked into a
  plugin, the app or a Move module.
- An assistant connected to the server can read every bus of the user's,
  read-only -- what any process of the user can already do (ADR 0009).
- The CLI is a host-architecture binary, not universal: a release that
  ships it needs either a universal build or one per architecture.

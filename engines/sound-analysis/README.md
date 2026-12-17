# sound-analysis

NI Sound Analysis's engine: any number of NI Listen-In buses, each **measured**
the way NI Loudness Meter measures, **drawn** the way NI Spectrogram draws, any
two **compared**, and all of them **watched for problems**. The app around it
is `apps/sound-analysis`; the decision is
[ADR 0009](../../docs/adr/0009-sound-analysis-app.md).

GPL-3.0-or-later, © 2026 Torben Gräber. The measurement is
[`ni-loudness`](../shared/crates/ni-loudness), the analyzer
[`ni-spectro`](../shared/crates/ni-spectro), the transport
[`audio-bus`](../audio-bus); between threads it uses
[rtrb](https://crates.io/crates/rtrb) and
[triple_buffer](https://crates.io/crates/triple_buffer)
([ADR 0003](../../docs/adr/0003-established-rust-crates.md)). The feature
blocks and the detectors are this engine's own. The command line adds
[clap](https://crates.io/crates/clap), [ctrlc](https://crates.io/crates/ctrlc),
the official MCP SDK [rmcp](https://crates.io/crates/rmcp) and
[tokio](https://crates.io/crates/tokio), for that one program only.

```
cargo test -p sa-core -p sa-capi -p sa-cli --release  # every rule, the engine over real buses, the C ABI, the CLI and MCP server
cargo llvm-cov -p sa-core -p sa-capi -p sa-cli --summary-only
cargo build -p sa-cli --release                # target/release/ni-sound-analysis
ctest --test-dir build-dev -R "^sa_core"       # the same, and the header from C
```

## Why it is an engine of its own

It depends on `bus-core`, `ni-loudness`, `ni-spectro` and crates.io, and on no
product: the house rule (docs/tech/structure.md). What it shares with NI
Loudness Meter and NI Spectrogram it shares through `engines/shared`, where
ADR 0009 moved their cores unchanged.

## The shape of it

| | |
|---|---|
| `sa-core/src/features.rs` | a stereo stream cut into 100 ms feature blocks: peaks, clip runs, the sums for DC, level and correlation, holes of digital zero |
| `sa-core/src/detect.rs` | every rule of the ADR's table as a pure state machine over blocks, each threshold a named constant; `Tracker` turns hits into events |
| `sa-core/src/analysis.rs` | one stereo signal: the stereo meter, the mono sum's meter, the analyzer, the blocks, the detectors. Knows no bus, so tests feed it synthetic signals |
| `sa-core/src/channel.rs` | one watched bus: its `Reader` (opened late, reattached, resynced) around an `Analysis` |
| `sa-core/src/engine.rs` | the worker's `Core` (every channel, pair and ring end it writes) and the message thread's `Engine` (the other ends, and the commands) |
| `sa-core/src/worker.rs` | the thread: one `Core::tick` every 10 ms |
| `crates/sa-capi` | the C ABI; the `sa_capi.h` its `build.rs` generates is the contract |
| `crates/sa-cli` | `ni-sound-analysis`: the command line and the MCP server, on `sa-core` directly ([ADR 0010](../../docs/adr/0010-sound-analysis-cli-mcp.md)) |
| `sa-cli/src/session.rs` | one engine and what it delivered: rings drained every 50 ms, problems by id, the last second of columns; "N seconds" counted in the stream's own seconds |
| `sa-cli/src/report.rs`, `words.rs` | the report and its exit code; the app's words for every problem (`Format.cpp`, ported) |
| `sa-cli/src/mcp.rs` | the MCP tools, on rmcp over stdio, around one long-lived session |
| `sa-cli/tests` | the built binary end to end over real buses: `analyse`, `watch --ndjson`, and the MCP protocol spoken over its stdin and stdout |
| `tests/test_core.c` | that header from C, linked to the real archive |

## The threads, and what each may call

```
message thread  sa_new, sa_start, sa_free          the engine's life
                sa_scan                            probes slots 1..16 (1 Hz)
                sa_set_*, sa_reset                 posted; applied within 10 ms
                sa_reading                         the latest reading (a triple buffer)
                sa_take_*                          drain a ring; each item once
any thread      sa_problem_kind_name, sa_target_*  tables
worker          everything that measures           owned, never shared
```

**The worker owns every `Reader`, `Meter`, `Analyzer` and detector.** It
publishes readings through one triple buffer per channel (a state: only the
newest matters) and columns, history, problems and the clash picture through
rtrb rings (streams: every item matters; a full ring drops the new item and
counts it). Settings come the other way through one command ring. No locks.
It allocates when the watch list or a bus's rate changes, and never in the
steady state: `sa-core/tests/no_alloc.rs` runs two live buses -- clipping,
masking, compared -- under the allocation guard.

**A reset cannot let the old measurement back in.** History and problems
carry the generation they were made in, and the message thread discards any
that is not its own; the clash picture carries the comparison it answers.

**Session time is the stream's own.** A block's time is counted in frames from
where its stream was anchored to the wall clock, and re-anchored only when
the two drift apart by more than 250 ms (a sender that stalled, a resync). A
worker that runs late -- a loaded machine, an unoptimised build -- reads the
backlog the bus kept and places each block where it was, and the pair rule
steps on the streams' time too, so it judges the same moments.

## Measuring

- **Blocks are the meter's hops.** A feature block closes at round(k * rate /
  10) frames, where ni-loudness's 100 ms gating hop ends, so its momentary,
  short-term and true peak describe the same samples.
- **Band levels are the spectrogram's columns,** averaged in power over the
  block, not a second transform: the rules judge exactly what the picture
  shows, the spectral cost is one 8192-point FFT per hop per channel, and a
  column byte's 0.38 dB step is far finer than any threshold. The analyzer's
  171 ms window makes band levels trail by about 85 ms, which no rule measured
  over a second or more notices. ni-spectro reduces a band by its peak bin, so
  a band level is a level per FFT bin; the low-end rule weighs it by the
  band's width to get energy.
- **The mono sum is (L + R) / sqrt 2** on both loudspeakers, the equal-power
  fold-down: uncorrelated stereo loses nothing in mono and identical channels
  gain 3 LU, so a 3 LU drop means real cancellation.
- `live` is "audio arrived within a second", `starved` "nothing for 200 ms"
  (spectro-recv's grace). `sa_scan`'s `live` is the other question -- does a
  sender hold the slot -- and needs no audio.
- A slot that does not exist yet is looked for once a second, and a bus quiet
  for a second is asked to `reattach` (a Listen-In removed and added again made
  a new segment). Both are system calls, and only for a bus that is not
  delivering.

## The rules

Each is a pure function of one channel's 100 ms blocks, or two channels' band
levels, in `detect.rs`; every number below is a `pub const` there. An event
opens where its condition began, is re-sent at most every 0.5 s
(`EXTEND_INTERVAL_S`) with the same id, and closes 1 s (`EVENT_HOLD_S`) after
its last hit, so thirty overs a second are one event. Ids are never reused,
not even across a reset.

| Kind | Rule | Severity | `value` |
|---|---|---|---|
| True-peak over | the block's true peak above the ceiling (`TRUE_PEAK_CEILING_DBTP` -1.0, settable) | warning; critical above `TRUE_PEAK_CRITICAL_DBTP` 0.0 | dBTP |
| Clipping | `CLIP_RUN` 3 consecutive samples at \|x\| >= 0.999 (`features::CLIP_LEVEL`) | critical | samples in the run |
| Loudness above / below | short-term outside the target's tolerance plus `SHORT_TERM_SLACK_LU` 2 (or over its short-term limit) for `LOUDNESS_SUSTAIN_S` 3 s, or the integrated value outside the tolerance once `INTEGRATED_AFTER_S` 10 s are measured; nothing under `LOUDNESS_GATE_LUFS` -70 | warning | LU from the target |
| Masking | both channels above `MASK_FLOOR_DB` -50 and within `MASK_WITHIN_DB` 6 of each other, per band, for `MASK_SUSTAIN_S` 1 s, over a run at least `MASK_MIN_OCTAVES` 1/3 wide; every watched pair | info | mean dB apart |
| Low-end excess | energy 20-120 Hz more than `LOW_END_EXCESS_DB` 6 above pink noise's share against 120 Hz-4 kHz, for 3 s; not under `BALANCE_FLOOR_DBFS` -60 | info | dB over pink |
| Resonance | a band `RESONANCE_DB` 12 over the median of its neighbours within 1/3 octave, above -60 dB, for 2 s | info | dB over the neighbours |
| Phase | correlation below `PHASE_WARNING` -0.3 for 1 s | warning; critical below `PHASE_CRITICAL` -0.7 | correlation |
| Mono compatibility | the mono sum `MONO_DROP_LU` 3 quieter than stereo short-term for 3 s, stereo above -50 LUFS | warning | LU lost (99 for total cancellation) |
| DC offset | \|mean\| of either side above `DC_LEVEL` 0.001 (-60 dBFS) over `DC_WINDOW_S` 1 s | warning | dBFS |
| Silence | a bus delivering audio whose peak stays below `SILENCE_DBFS` -70 for 2 s | info | dBFS (-200 for digital silence) |
| Dropout | a hole of digital zero from 5 ms (`DROPOUT_MIN_S`) to 1 s (`DROPOUT_MAX_S`) that began within 10 ms of signal above -40 dBFS, or frames the bus reports lost | warning | ms lost |

Two choices go past the ADR's table and are stated here so they are not
mistaken for it: the short-term slack (short-term loudness swings with the
music; held to a 0.5 LU tolerance it would fire on every chorus), and the
dropout's upper bound (a longer stretch of zeros is the music stopping, which
the silence rule reports).

## The comparison

`sa_set_compare(a, b)` names two channels; the pair is remembered by slot. The
clash picture is one column for each of A's columns, against B's newest, in
NI Spectrogram's two numbers (`CLASH_FLOOR_DB` -60, `CLASH_BALANCE_DB` 12) so
it reads as it does there. Masking, the rule, runs on every watched pair
whether or not it is compared.

## Band axis

256 bands from 10 Hz to 20 kHz, the same at every rate from 40 kHz to
176.4 kHz (`sa_band_hz` gives 48 kHz's). Below that Nyquist cuts the top, and
above it the bins are coarser than 10 Hz; the columns are still 256 bands.

---
title: NI Sound Analysis
tagline: A window of its own beside Live — spectrograms of any number of tracks, the full loudness meter for each, any two compared, and the places where something is wrong.
order: 1
platforms: [macOS]
engine: engines/sound-analysis
crates: [sa-core, sa-capi, sa-cli, ni-loudness, ni-spectro, bus-core]
tests: [ni_ui_tests_sound_analysis_unit, ni_ui_tests_sound_analysis_snapshots, sound_analysis_smoke, sound_analysis_smoke_demo]
---

# NI Sound Analysis

Put **NI Listen-In** on the tracks you want to look at, open **NI Sound
Analysis**, and tick them. Each gets a spectrogram, a loudness meter and a lane
in a timeline that marks every place where something is wrong: a peak over the
ceiling, two tracks fighting for the same band, a mix that falls apart in mono.

It is an **application**, not a plugin. It runs in its own window, as large as
your screen, beside Live; it has no audio device of its own and cannot glitch
Live's audio, and Live cannot stall it. It only ever listens.

## Three ideas first

**Buses.** NI Listen-In sends the audio of the track it sits on to one of
sixteen *buses*: a shared piece of memory on your Mac that any program of
yours may read. NI Spectrogram reads them inside Live; NI Sound Analysis reads
them from outside. A bus has a number (1 to 16) and the name you gave it in
Listen-In. See [NI Listen-In](../../plugins/listen-in/README.md).

**Watching.** The app sees every bus that exists, but analyses only the ones
you tick. Each ticked bus is a *channel*: it is measured, drawn and checked
for problems from the moment you tick it.

**The session clock.** Times in the app are seconds since the analysis
started (or since the last **Reset**), not Live's bars: the app does not know
where Live's playhead is.

## A walk-through

### 1. Send the tracks

In Live, put **NI Listen-In** on each track you want to see — say Kick, Bass
and Vocals — and give each its own bus and a name. Play the song.

### 2. Open the app and tick the buses

Open **NI Sound Analysis**. The list on the left shows all sixteen slots:

| What the row shows | What it means |
|---|---|
| a lit LED, the name in white, the sample rate | live: audio is arriving |
| a dark LED, the name, **idle** | a Listen-In owns the bus, but nothing is playing through it |
| **absent**, greyed, the switch disabled | no Listen-In uses that bus |

Flip the switch of **Kick**, **Bass** and **Vocals**. A Listen-In removed and
added again in Live is followed by itself; a bus that disappears stays ticked
until you let it go.

With no Listen-In anywhere, the middle of the window says *Put NI Listen-In on
a track in Live and pick a bus*; it finds the first one within a second.

### 3. Read the spectrograms

Each channel gets a tile. Time runs right to left, about sixteen seconds of
it, the newest at the right edge; frequency runs up, 20 Hz at the bottom to
20 kHz at the top, on a logarithmic scale marked at the left. Brighter is
louder, from the black of silence (−96 dB) to the violet-white of full scale.

Point at a picture and the line under it reads what is there: the
**frequency**, how long **ago** (−1.20 s), and the **level** (−32.0 dB). The
keyboard works too: Tab onto a picture, then the arrows move the crosshair.

The tile's header carries the channel's name and three small readings: **M**
(momentary loudness), **S** (short-term) and **TP** (the highest true peak).

**Grid** lays the tiles out in a square; **Stack** puts them one above the
other, full width, which is the better view for comparing their timing.

### 4. Compare two tracks

Under the tiles, choose **Compare** *Kick* **vs** *Bass*. Wherever the two are
both loud (above −60 dB) and within 12 dB of each other in the same band, the
Kick's picture lights that region in amber: that is where they *clash*, and
where one will hide the other. **Clash over A** switches the amber off and on;
the comparison itself stays.

The clash shows any pair you choose. The **masking** problem (below) is looked
for on every pair, chosen or not.

### 5. Read the loudness panel

Click a tile (or a problem) to select its channel. The panel on the right
reads it the way [NI Loudness Meter](../../plugins/loudness-meter/README.md)
does:

| Reading | What it is |
|---|---|
| **Integrated** | how loud the channel has been since the start, gated: *the* number a target asks for. uv on target, amber off it |
| **Momentary**, **Short-term** | the last 400 ms and the last 3 s |
| **Loudness range** | how much its passages differ (LU) |
| **True peak L**, **R** | the last 100 ms' highest peak *between* the samples, per side |
| **True peak max** | the highest since the start; red over the ceiling |
| **Sample peak** | the highest sample |
| **PLR**, **PSR** | true peak minus integrated, and minus short-term |
| **Correlation** | +1 the two sides are the same, 0 unrelated, −1 opposite; amber below −0.3 |
| **DC L**, **R** | the mean of each side, dBFS; amber above −60 dBFS |
| **Mono drop** | how much quieter the mono sum is than the stereo (LU); amber from 3 LU |

A reading that does not exist yet — before 400 ms, before 3 s, before there is
any signal — is a dash, not a number made up from part of a window.

Under the readings, the **target** and its verdict (*4.1 LU too loud for the
target.*). Beside them the bars: **M** and **S** on the loudness scale, the
part above the target amber, and a true-peak bar per side with the ceiling in
red. At the bottom, the last minute of **history**: short-term as the line,
momentary as the ghost under it, the target as a uv line in its tolerance
band and the integrated loudness dashed in amber. The scale is EBU +18 around
the target: 36 LU below it to 18 above.

### 6. Read the problems

The timeline along the bottom has a lane for each channel and the last minute
of the session clock. Every problem is a span from where it started to where
it ended (to *now*, while it is still going on):

- grey — **info**: worth a look (two tracks masking each other, a
  resonance, too much low end, a silent bus);
- amber — **warning**: likely to be heard (an over, a mix that cancels in
  mono, a dropout);
- red — **critical**: clipped, a true peak over 0 dBTP, or a correlation
  below −0.7.

The list beside the lanes has every event, newest first: when, what, which
channel or pair, which band, and the value that fired. Click an event — in
the list or in a lane — and its channel is selected, and the line below
explains what fired and why:

> True-peak over on Vocals, 0:07.5 to 0:07.9. True peak reached −0.3 dBTP,
> above the −1.0 dBTP ceiling: a lossy encoder may clip it (critical above
> 0.0 dBTP).

[What each problem means](docs/problems.md) has every rule and its default.

## The top bar

| Control | What it does |
|---|---|
| **Target** | the standard or service the music is delivered to: the integrated verdict, the history's band and the loudness problems follow it |
| **Ceiling** | the true peak above which an over is reported: −0.1 to −3.0 dBTP, −1.0 by default |
| **Reset** | every meter, history and problem starts over, and the session clock with them |
| **Pause** | freezes what is drawn — pictures, numbers, timeline — while measuring goes on behind it; resuming shows the present |
| **Grid** / **Stack** | the tiles' layout |

The clock at the right is the session clock.

## Examples

**Is the kick masking the bass?** Tick both, compare *Kick* vs *Bass*. Amber
around 50–100 Hz on every beat says yes; a **Masking** event in both lanes,
*Kick + Bass, 55–110 Hz*, says it has gone on for over a second. Cut one of
them there, or side-chain the bass to the kick, and watch the amber shrink.

**Will the vocal survive the encoder?** Select **Vocals** and set **Ceiling**
to −1.0 dBTP. An amber **True-peak over** span is a peak a lossy codec may clip (red
above 0 dBTP);
**True peak max** in the panel says how far over.

**Does the mix hold in mono?** Tick the Main track's Listen-In. A **Phase**
warning (correlation below −0.3 for a second) or a **Mono compatibility**
warning (the mono sum 3 LU quieter) points at the moment to listen to in mono.

## From the command line

The same engine without the window: `ni-sound-analysis`. It is for a quick
look from a terminal, and for scripts — a check that fails when a bounce
clips, a loop over takes. Build it once:

```sh
cargo build -p sa-cli --release          # target/release/ni-sound-analysis
cmake --build build --target ni_sound_analysis_cli   # or: a copy in build/out
```

**Name a bus by its number or its label.** `3`, `Vocals`, `vocals` and `voc`
all name the Listen-In called *Vocals* on bus 3: case does not matter, and a
unique beginning is enough. Two buses both starting with `voc` is an error
that names them both — the program never guesses.

### What is there

```text
$ ni-sound-analysis buses
slot  state      rate  label
   1  live   48.0 kHz  Kick
   2  live   48.0 kHz  Bass
   3  live   48.0 kHz  Vocals
```

`ni-sound-analysis targets` lists the loudness targets, numbered; `--target`
takes the number or the name (`--target spotify`).

### Measure, then report

`analyse` listens for a number of seconds *of audio* — play the song while it
runs — and then prints every reading, every problem with what fired and why,
and the pairs that mask each other:

```text
$ ni-sound-analysis analyse kick bass --seconds 4 --target spotify
NI Sound Analysis v2026.12.17.1 -- 4.0 s asked for, 0:04.1 on the session clock
Target Spotify (-14.0 LUFS, ±1.0 LU, -1.0 dBTP); ceiling -1.0 dBTP

slot  label               M      S      I   LRA  TPmax   PLR   PSR   corr     DC  mono  verdict
   1  Kick            -19.8  -19.0  -18.9   0.0   -4.9  14.1  14.1  +1.00    -50  -3.0  not yet
   2  Bass            -11.5  -11.5  -11.5   0.0   -8.1   3.4   3.4  +1.00   -336  -3.0  not yet

Problems (3):
  warning   DC offset on Kick, 0:00.0 (still open). The mean sits at -50.0 dBFS, above -60 dBFS over a second: a DC offset eats headroom.
  info      Resonance on Bass, 0:00.1 (still open). A band around 140–145 Hz stands 43.7 dB above its neighbours (limit 12 dB) for 2 s: a ringing resonance.
  info      Low-end excess on Bass, 0:00.1 (still open). Energy below 120 Hz is 12.9 dB over a pink balance (limit 6 dB) for 3 s.

0 critical, 1 warning, 2 info -> exit 1
```

The columns are the loudness panel's: **M**, **S**, **I** (LUFS), **LRA**
(LU), **TPmax** (dBTP), **PLR**, **PSR**, **corr**, **DC** (the larger side,
dBFS) and **mono** (the mono drop, LU). A dash is a reading that does not
exist yet; the integrated **verdict** comes after 10 s. `--json` prints the
same report as one JSON document, a missing reading as `null`.

**The exit code is for scripts:**

| Code | Means |
|---|---|
| 0 | measured, and nothing of **warning** severity or worse |
| 1 | at least one **warning** or **critical** problem (info never fails) |
| 2 | it could not measure as asked: a usage error, a bus that does not exist |

```sh
ni-sound-analysis analyse Main --seconds 30 --target spotify --json > report.json || echo "check report.json"
```

### Watch live

`watch` shows the readings while the music plays, and each problem as it
opens and closes. On a terminal the table redraws in place; piped into a file
it writes plain lines; `--ndjson` writes one JSON object per line (`reading`,
`problem`, and a `summary` last) for another program to follow. **Ctrl-C**
ends it with the same summary `analyse` prints; `--seconds` ends it by
itself.

```text
$ ni-sound-analysis watch kick vocals --seconds 2 --interval 1 | cat
0:00.3 opened warning  True-peak over on Vocals, 0:00.2 (still open). True peak reached -0.2 dBTP, above the -1.0 dBTP ceiling: a lossy encoder may clip it (critical above 0.0 dBTP).
0:00.4 opened critical Clipping on Vocals, 0:00.3 (still open). 3 or more samples in a row at full scale (|x| ≥ 0.999): the signal is clipped.
0:01.0  1 Kick           M -18.1 S — I -18.9 LRA — TPmax -4.9 corr +1.00 not yet
0:01.0  3 Vocals         M 0.9 S — I -0.1 LRA — TPmax 0.1 corr +1.00 not yet
```

`--ceiling` (−3.0 to −0.1 dBTP) and `--target` work for both commands.

## With an AI assistant (MCP)

`ni-sound-analysis mcp` speaks the [Model Context
Protocol](https://modelcontextprotocol.io) on its input and output, so an
assistant such as Claude can listen along: *"Is anything clipping?"*, *"Is
the kick masking the bass?"*, *"How far is the mix from Spotify's target?"*.
It reads the buses read-only, as the app does.

**Register it once.** In Claude Code:

```sh
claude mcp add ni-sound-analysis -- /path/to/ni-sound-analysis mcp
```

In Claude Desktop, add it to `claude_desktop_config.json` (Settings ›
Developer › Edit Config) and restart:

```json
{
  "mcpServers": {
    "ni-sound-analysis": {
      "command": "/path/to/ni-sound-analysis",
      "args": ["mcp"]
    }
  }
}
```

**What the assistant can do.** The server keeps one measurement for as long as
it runs:

| Tool | What it does |
|---|---|
| `list_buses` | every bus: slot, live or idle, rate, label |
| `list_targets` | the loudness targets |
| `watch` | listen to these buses from now on (by slot or label), optionally with a target and a ceiling; starts the measurement fresh |
| `readings` | every watched bus's latest readings, as in the loudness panel |
| `problems` | every problem so far, explained as in the app; `since_id` for only the new ones |
| `spectrum` | a bus's last second in 31 third-octave bands, the loudest, the centre of energy and the low end against a pink balance |
| `analyse` | a one-shot report over up to 120 s, like the command line's, on its own measurement |
| `reset` | start the watched measurement over |

A tool that cannot do what was asked — no such bus, nothing watched yet —
says so in a sentence the assistant can act on.

**What it looks like on the wire**, driven by hand (each request one line;
the replies shortened):

```text
→ {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"by-hand","version":"1"}}}
← {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"NI Sound Analysis","version":"v2026.12.17.1",…},"instructions":"NI Sound Analysis listens to the audio buses …"}}
→ {"jsonrpc":"2.0","method":"notifications/initialized"}
→ {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"watch","arguments":{"buses":["vocals","bass"],"target":"spotify"}}}
← … {"watching":[{"slot":3,"label":"Vocals","exists":true,"live":true},{"slot":2,"label":"Bass",…}],"target":{"name":"Spotify","loudness_lufs":-14.0,…},"ceiling_dbtp":-1.0}
→ {"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"problems","arguments":{}}}
← … {"counts":{"critical":3,"warning":0,"info":3},"last_id":6,"problems":[{"id":2,"kind":"clipping","severity":"critical","slot":3,"label":"Vocals","start_s":0.0,"end_s":0.9,"value_text":"32 smp","explanation":"Clipping on Vocals, 0:00.0 to 0:00.9. 3 or more samples in a row at full scale (|x| ≥ 0.999): the signal is clipped.",…},…]}
→ {"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"spectrum","arguments":{"bus":"bass"}}}
← … {"summary":"Slot 2 (Bass), last 1.0 s: loudest around 63 Hz (-14.5 dB), 80 Hz (-17.2 dB), 160 Hz (-28.3 dB); centre of energy 76 Hz; the low end is +12.9 dB over a pink balance, past the rule's +6.","thirds":[…],…}
→ {"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"watch","arguments":{"buses":["piano"]}}}
← {"jsonrpc":"2.0","id":7,"result":{"content":[{"type":"text","text":"no bus is labelled \"piano\"; the labels are \"Kick\", \"Bass\", \"Vocals\""}],"isError":true}}
```

The server ends when its input closes. Why it is built this way is
[ADR 0010](../../docs/adr/0010-sound-analysis-cli-mcp.md).

## How it is built

The engine is Rust: `sa-core` (`engines/sound-analysis`) runs one worker
thread that reads every watched bus every 10 ms, measures each channel with
`ni-loudness` (the same code as NI Loudness Meter), draws it with
`ni-spectro` (the same analyzer as NI Spectrogram) and runs the detectors on
100 ms blocks; `sa-capi` gives it a C ABI. The window is a JUCE 9 application
built from the native Ultraviolet kit, and reads the engine at 30 frames a
second on its own thread. Nothing is shared between the two but lock-free
rings. The design is [ADR 0009](../../docs/adr/0009-sound-analysis-app.md).

The app is not sandboxed: a sandboxed program cannot open the buses. It reads
them read-only, and only your own user's.

See [NI Sound Analysis with Ableton Live](docs/live.md) for setting it up, and
[the problems](docs/problems.md) for every rule.

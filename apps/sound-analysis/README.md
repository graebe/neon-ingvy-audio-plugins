---
title: NI Sound Analysis
tagline: A window of its own beside Live — spectrograms of any number of tracks, the full loudness meter for each, any two compared, and the places where something is wrong.
order: 1
platforms: [macOS]
engine: engines/sound-analysis
crates: [sa-core, sa-capi, ni-loudness, ni-spectro, bus-core]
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

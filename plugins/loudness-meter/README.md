---
title: NI Loudness Meter
tagline: Loudness as broadcasters and streaming services measure it — LUFS, loudness range, true peak, PLR and PSR, against eighteen delivery targets.
order: 19
hosts: [live]
formats: [VST3]
engine: engines/loudness-meter
crates: [ni-loudness, lm-capi]
tests: [lm_core_rs, lm_core, ni_ui_tests_loudness_meter_unit, juce_host_NILoudnessMeter, codesign_NILoudnessMeter]
notOnMove: >-
  Live-only: a loudness meter is a picture and a page of numbers, and the Move
  has no screen to show them on. The engine allocates nothing and would run
  there unchanged.
---

# NI Loudness Meter

Put it last on your Main track and play the song. It tells you how loud the
song is the way broadcasters and streaming services measure it, whether that
is right for where the song is going, and what the service will do to it.

It changes **nothing**: the audio leaves the plugin exactly as it came in.

## Loudness, in one paragraph

A peak meter tells you how close the signal came to 0 dBFS. It does not tell
you how loud the song *sounds*: a compressed track and an open one can peak at
the same level and differ by 10 dB in loudness. ITU-R BS.1770 measures what
an ear hears instead: it filters the signal the way a head and the ear's
sensitivity do (the **K-weighting**: a gentle boost above 2 kHz, a cut below
100 Hz), takes its mean power over a time window, and writes it in **LUFS**,
loudness units relative to full scale. One LU is one dB. EBU R128 and the
streaming services all measure this way; they only differ in the number they
ask for.

For the whole story, from the ear to the standards, read the
[paper](../../papers/loudness-measurement/README.md).

## What it measures

| Reading | Over | What it is for |
|---|---|---|
| **Momentary** (M) | the last 400 ms | how loud it is right now: follows the music |
| **Short-term** (S) | the last 3 s | how loud the passage is: the history's line |
| **Integrated** (I) | everything since the reset, gated | how loud the song is: *the* number a target asks for |
| **Max momentary**, **Max short-term** | since the reset | the loudest moment; some targets limit Max S |
| **Loudness range** (LRA) | everything, gated | how much the passages differ, 10th to 95th percentile of S (EBU Tech 3342) |
| **True peak max** | since the reset, every channel | the highest the signal reaches *between* the samples (dBTP) |
| **Sample peak max** | since the reset | the highest sample (dBFS) |
| **PLR** | — | peak to loudness ratio: true peak max minus integrated |
| **PSR** | the last 3 s | peak to short-term ratio: the last 3 s' true peak minus S, how much the music still moves |
| **Time** | — | how long it has measured |

**Gating.** Integrated loudness ignores silence and near-silence: 400 ms blocks
quieter than −70 LUFS never count, and then neither do blocks 10 LU below the
loudness of the rest. A song with a long fade or a pause measures as loud as
its music. The loudness range gates at 20 LU.

**True peak.** A converter or a codec rebuilds the wave between the samples,
and there it can go higher than any sample. The meter oversamples to at least
352.8 kHz (8× at 44.1 and 48 kHz, 4× at 88.2 and 96 kHz, 2× at 176.4 and
192 kHz) and refines each crest between the oversampled points, so a peak is
not under-read even at 20 kHz.

Before 400 ms of audio there is no momentary reading, and before 3 s no
short-term one: they show a dash rather than a number made from part of a
window. The loudness range is greyed during the first minute, when it is not
yet stable.

## Targets

**Target** chooses the standard or service the song is delivered to. Each has
a loudness, a tolerance and a true-peak ceiling:

| Target | Loudness | Tolerance | True peak | |
|---|---|---|---|---|
| EBU R128 | −23 LUFS | ±0.5 | −1 dBTP | European broadcast |
| EBU R128 s1 (short-form) | −23 LUFS | ±0.5 | −1 dBTP | adverts and trailers: Max S at most −18 (+0.2) |
| ATSC A/85 | −24 LKFS | ±2 | −2 dBTP | US broadcast |
| ARIB TR-B32 | −24 LKFS | ±1 | −1 dBTP | Japanese broadcast |
| OP-59 | −24 LKFS | ±1 | −2 dBTP | Australian broadcast |
| AGCOM | −24 LKFS | ±1 | −2 dBTP | Italian broadcast |
| ASWG-R001 Home | −24 LUFS | ±2 | −1 dBTP | games, console and PC |
| ASWG-R001 Portable | −18 LUFS | ±2 | −1 dBTP | games, handheld |
| AES TD1008 speech | −18 LUFS | ±1 | −1 dBTP | streamed speech |
| AES TD1008 music | −16 LUFS | ±1 | −1 dBTP | streamed music |
| Apple Podcasts | −16 LUFS | ±1 | −1 dBTP | |
| Spotify | −14 LUFS | ±1 | −1 dBTP | turns loud songs down, quiet ones up |
| Spotify Loud | −11 LUFS | ±1 | −2 dBTP | the listener's "Loud" setting: raises with a limiter |
| Apple Music | −16 LUFS | ±1 | −1 dBTP | Sound Check |
| YouTube | −14 LUFS | ±1 | −1 dBTP | turns loud songs down only |
| Amazon Music | −14 LUFS | ±1 | −2 dBTP | |
| Tidal | −14 LUFS | ±1 | −1 dBTP | |
| Deezer | −15 LUFS | ±1 | −1 dBTP | |

The integrated reading is **uv** inside the tolerance and **amber** outside it,
and the panel under the readings says by how much. A true peak over the
ceiling turns it **red**.

**What a service does.** For a streaming service the panel also says what it
will do to the song: *"Spotify plays it 4.2 dB quieter."* Every service turns
a loud song down to its target. Only some turn a quiet one up, and those only
as far as the true peak allows: a song at −20 LUFS that peaks at −1.5 dBTP is
raised 0.5 dB on Spotify, not 6. The panel says so. Spotify's **Loud** setting
is the exception: it raises every song to −11 LUFS and lets a limiter hold the
peaks.

R128's tolerance is ±0.5 LU; its ±1 LU is only for live programmes, where
the target cannot be hit exactly. s1's short-term limit allows the +0.2 LU it
grants for measurement error, so Max S turns red above −17.8 LUFS.

The services' numbers are what each publishes; they change from time to
time, and a service's normalisation also depends on the listener's settings.
Specifications that gate on dialogue (Netflix, for example) are not here:
they need a dialogue detector this meter does not have.

## The graph

**History** draws loudness over time, the newest at the right:

- the **line** is short-term loudness, the **ghost** under it momentary;
- the **uv line** is the target, the **band** around it its tolerance;
- the **dashed amber line** is the integrated loudness so far;
- a **red tick** along the top marks each 100 ms whose true peak passed the
  ceiling, so an over in an hour-long programme is found without scrolling.

**Span** chooses how much it shows: 10 s, 30 s, 1 min, 5 min, 15 min, 1 h, or
**All**. A long span draws the loudest moment in each pixel, never an average,
so a peak never disappears into a long view.

**Distribution** draws how much of the song sat at each loudness: short-term in
uv, momentary as the ghost behind it, in half-LU steps on the same scale as the
history. The loudness range is the width of the uv shape, between the two
dashed lines.

**Scale.** **EBU +9** runs from 18 LU below the target to 9 above it, **EBU
+18** from 36 below to 18 above (EBU Tech 3341's two scales), so the target sits
at the same height whatever it is. **Wide** is a fixed −60 to 0 LUFS.

**LUFS / LU.** Absolute loudness, or loudness relative to the target: on EBU
R128, −23 LUFS reads 0 LU and −20 LUFS +3 LU.

## The bars

At the right, **M** and **S** are momentary and short-term loudness on the same
scale as the graph; the part above the target's tolerance is amber, and a
hairline marks each one's maximum. Beside them is one **true-peak** bar per
channel, −60 to +3 dBTP, with the ceiling in red and the highest since the
reset as a hairline that turns red once it has been over.

## Measuring with the transport

**While playing** measures only while Live plays: stop, and the readings stay
where they are; play on, and it carries on from there. Off, it measures
whatever passes through, transport or not.

While it does not measure -- stopped, or the device switched off -- it still
follows the audio, so playing on joins the measurement without a seam: the
step between the last sample before a pause and the first after it is never
mistaken for a peak.

An **export or a freeze** starts a new measurement, so the meter on the Main
track reads exactly what was rendered.

**Reset on play** starts a new measurement each time Live starts playing. With
both on, pressing play is the whole workflow: every play is one measurement of
what you played.

**Reset** starts over by hand.

## Channels

It follows the track: mono, stereo, 5.0, 5.1, 7.0 or 7.1. The channels are
weighted as BS.1770 says: left, right and centre 1.0, surrounds and sides
1.41 (+1.5 dB), and the LFE not at all.

**Dual mono.** A mono track is measured as one speaker. If it will be played
from two (a mono podcast on a stereo player), turn **Dual mono** on: it counts
as both, 3 dB louder. In Live every track is stereo, so a mono recording
already arrives as two identical channels and is counted as both; the switch
matters in hosts that give a plugin a mono track.

## The window

**Zoom** makes it 75, 100, 125 or 150 percent of its size.

## Parameters

| Name | Choices | Automatable |
|---|---|---|
| Target | the eighteen above | no |
| Scale | EBU +9, EBU +18, Wide | no |
| Unit | LUFS, LU | no |
| Measure | Always, While playing | no |
| Reset on play | Off, On | no |
| Mono | One channel, Dual mono | no |
| Span | 10 s … 1 h, All | no |
| View | History, Distribution | no |
| Zoom | 75 %, 100 %, 125 %, 150 % | no |

All nine are saved with your set. None changes the sound, so Live is offered
none of them for automation. The measurement itself is not saved: a set
opened again starts measuring afresh.

## How exact it is

A sample that is not a number (NaN or infinity, which a broken plugin upstream
can send) is read as silence and counted, and the panel says how many there
were: one such sample would otherwise silence a meter for good.

**The true peak's range.** The interpolator passes everything up to 20 kHz.
Above it, at 44.1 and 48 kHz, a tone between 20 kHz and the Nyquist frequency
reads up to 0.6 dB low; at 192 kHz, content above 40 kHz up to 0.2 dB low.
Music has little there, and test tones are where it shows.

The engine passes the EBU's own conformance cases: EBU Tech 3341 (momentary,
short-term, integrated and true peak, at 44.1 to 192 kHz) and Tech 3342
(loudness range). The integrated loudness is computed from energies, not from
rounded loudness values, and the gates decide each block exactly for the
first hour of a programme; past it, a block within 0.005 LU of a gate is
decided by its bin, which moves the result by well under 0.01 LU on a
programme that long. Memory stays constant however long it runs.

## How it is built

The engine is Rust: `ni-loudness` (`engines/shared/crates/ni-loudness`)
measures, `lm-capi` (`engines/loudness-meter`) gives it a C ABI. The
K-weighting is designed afresh for each sample rate in double precision; the
true-peak interpolator is a polyphase Kaiser-windowed sinc. The plugin around it is a JUCE 9 VST3 for macOS (Linux and Windows
follow), its window built from the native Ultraviolet kit. Nothing on the
audio thread allocates or locks.

See [NI Loudness Meter in Ableton Live](docs/live.md) for setting it up.

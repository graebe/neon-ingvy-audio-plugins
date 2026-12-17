---
section: live
title: NI Loudness Meter in Ableton Live
---

## Where to put it

**Last on the Main track.** That is where the song is what the listener will
hear: after every effect and after the Main fader. Drag **NI Loudness Meter**
from **Plug-Ins › VST3** onto the Main track, to the right of everything else.

**On a track or a group** to measure a stem: a dialogue group, a music bus.
It measures what reaches it on that track, before the track's own fader.

It reports no latency and changes nothing, so it can stay in the set while
you work.

## Measuring a song

1. Leave **While playing** and **Reset on play** on (they are by default).
2. Choose your **Target**, for example **Spotify**.
3. Go to the start of the song and press **play**. Let it run to the end.
4. Read **Integrated**. Inside the target's tolerance it is uv; outside it,
   amber, and the panel says by how much, and what Spotify will do with it.
5. Read **True peak max**. Red means over the ceiling: a limiter with a true-
   peak mode on the Main track, set to the ceiling, fixes it.

Every play starts a new measurement, so you can play the chorus alone to
measure it, then the whole song again.

## Measuring while you mix

Turn **Reset on play** off and press **Reset** by hand. Now stopping and
starting does not lose what was measured, and you can play the song in pieces.

Watch **Short-term** and the history's line while you balance sections:
verses and choruses a few LU apart sound natural; a chorus 10 LU above its
verse will jump out on a normalised service.

## Loudness range and PSR

**Loudness range** says how much the song's passages differ. Pop masters often
sit at 4 to 8 LU, film and classical much wider. Use the **Distribution** view
to see where the song spends its time.

**PSR** (peak to short-term ratio) says how much the music still moves: under
about 8 dB, the last three seconds were compressed hard. It follows the song,
so you can see which passage the limiter is working on.

## Rendering

The meter measures in real time. To measure a whole set quickly, freeze or
export it, put the result on an audio track, and play that.

## Surround

Set the track's output to a surround layout and the meter follows, weighting
the surround channels as BS.1770 asks and leaving out the LFE.

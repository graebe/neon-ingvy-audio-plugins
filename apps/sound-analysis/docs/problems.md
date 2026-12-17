---
section: problems
title: What each problem means
---

Every problem is a rule over 100 ms blocks of one channel (or of two, for
masking), with conservative defaults. Each event has a kind, a severity, the
channel (and the other one of a pair), a start and an end on the session
clock, a frequency range where it has one, and the value that fired it. An
event opens, grows while the rule still holds, and closes.

A problem is advice, not a verdict: a distorted guitar *is* clipped on
purpose, and a wide pad may be meant to vanish in mono.

| Kind | Fires when (defaults) | Severity | Value |
|---|---|---|---|
| **True-peak over** | the true peak is above the **Ceiling** (−1.0 dBTP) | warning; critical above 0 dBTP | the true peak, dBTP |
| **Clipping** | 3 or more samples in a row at \|x\| ≥ 0.999 | critical | the longest run, samples |
| **Too loud** / **Too quiet** (loudness above / below the target) | short-term loudness more than 2 LU past the target's tolerance for 3 s; or the integrated loudness outside the tolerance once 10 s are measured | warning | how far from the target, LU |
| **Masking** | two channels within 6 dB of each other in the same bands, both above −50 dB, for 1 s, over at least a third of an octave | info | how far apart they are, dB |
| **Low-end excess** | the energy from 20 to 120 Hz more than 6 dB above where pink noise would put it against 120 Hz–4 kHz, for 3 s | info | the excess, dB |
| **Resonance** | a band 12 dB above the median of its neighbours within ⅓ octave either side, for 2 s | info | how far above, dB |
| **Phase** | correlation below −0.3 for 1 s | warning; critical below −0.7 | the correlation |
| **Mono compatibility** | the mono sum 3 LU or more quieter than the stereo short-term loudness, for 3 s | warning | the drop, LU |
| **DC offset** | the mean above −60 dBFS (0.001) over 1 s | warning | the offset, dBFS |
| **Silence** | a live bus whose peak stays below −70 dBFS for 2 s | info | the peak, dBFS |
| **Dropout** | a gap of digital zero from 5 ms to 1 s (longer is the music stopping: silence), or frames the bus dropped | warning | the gap, ms |

The balance rules (low end, resonance) keep quiet while the block is below
−60 dBFS, and the mono rule while the short-term loudness is below −50 LUFS:
nothing that quiet is worth judging. An event closes once its rule has not
held for a second.

## What to do about each

- **True-peak over, Clipping.** Lower the level before the peak, or put a
  limiter with a true-peak mode last on the track, set to the ceiling.
- **Too loud, Too quiet.** Change the gain: the verdict in the loudness panel
  says by how many LU.
- **Masking.** Make room in the band the event names: a cut on one of the
  two, a different octave for one part, or side-chain compression.
- **Low-end excess.** A high-pass or a low shelf on what does not need the
  sub; check on headphones too, a room can hide it.
- **Resonance.** A narrow cut at the frequency the event names.
- **Phase, Mono compatibility.** Listen in mono at that moment; a stereo widener or a
  flipped polarity on one side is the usual cause.
- **DC offset.** A high-pass at a few Hz, or the offset of the source fixed.
- **Silence.** The track muted, the Listen-In bypassed, or nothing routed.
- **Dropout.** Gaps in the audio itself, or the app falling behind: the
  loudness panel's state says how many frames the bus dropped.

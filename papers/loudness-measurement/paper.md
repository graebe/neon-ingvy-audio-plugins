# Loudness Measurement in Practice

### ITU-R BS.1770, EBU R 128 and true peak: the theory, the standards and a tested real-time implementation for NI Loudness Meter

**Torben Gräber** (Neon Ingvy) · version v2026.12.17.1 · December 2026

Text © 2026 Torben Gräber. Code (the `paper_figures` example and
[`figures/plot.py`](figures/plot.py)) GPL-3.0-or-later.

---

## 0. Abstract

Broadcasters and streaming services no longer deliver programmes at a peak
level; they deliver them at a *loudness*. A single measurement, defined in
Recommendation ITU-R BS.1770 and made operational by EBU R 128, decides how
loud a programme is, how much a streaming service will turn it down, and
whether a broadcaster accepts it. This paper documents that measurement from
first principles and describes the engine of NI Loudness Meter, a Rust
implementation that runs inside a digital audio workstation.

The paper covers:

- **Why and where from.** The loudness war, broadcast complaints, the CALM Act and R 128,
  streaming normalisation, and the meters that came before: VU, PPM, Leq, the K-System.
- **Psychoacoustics.** What loudness is (phon, sone, the Zwicker and Moore–Glasberg models),
  and why a two-biquad filter and an energy mean predict it as well as those models do for
  broadcast material.
- **The measurement, formally.** K-weighting and its derivation per sample rate, the
  −0.691 constant, channel weights, the momentary, short-term and integrated windows, the
  two-stage gate, loudness range, PLR and PSR.
- **True peak.** Inter-sample peaks, the oversampling bound, the Recommendation's example
  filter against a longer one, and parabolic crest refinement.
- **The implementation.** 64-bit filtering, a 10 ms sub-block grid, a constant-memory
  histogram for the gated measurements, and the real-time rules of a plug-in.
- **Delivery targets, verification, and a feature comparison** with the reference commercial meter.

Every number in Sections 4 to 8 was measured with the engine. The headline
results, all at 48 kHz unless stated:

- **Conformance.** All synthesisable EBU Tech 3341 cases (1–6, 9, 10, 12, 13, 15–23) and
  Tech 3342 cases (1–4) pass. Loudness readings are within 0.021 LU of the expected value;
  LRA within 0.001 LU; true peak within 0.09 dB.
- **K-weighting per rate.** Designing the filter at the host's rate keeps it within 0.006 dB
  of the 48 kHz curve at 44.1 kHz. Re-using the printed 48 kHz coefficients there is wrong by
  up to 1.1 dB at 20 Hz and reads a 1 kHz tone 0.21 LU loud; at 96 kHz the error on pink
  noise is −0.87 LU.
- **True peak.** 8× oversampling with crest refinement reads a steady tone's crests within
  0.004 dB up to 22 kHz. The Recommendation's 48-tap example under-reads by up to 0.64 dB
  below 20 kHz and over-reads by up to 0.22 dB.
- **Sliding maxima.** A 10 ms sub-block grid keeps Max M within 0.006 LU on Tech 3341
  case 13. A 100 ms grid under-reads it by 0.45 LU on the same signals (by 0.58 LU at worst).
- **Gating in constant memory.** The histogram matches the literal gating algorithm to
  3.5·10⁻⁴ LU on average over 2000 random programmes; the worst case was 0.016 LU.
- **Cost.** About 94× real time for a stereo 48 kHz stream on one core of an Apple M4.

The paper also reports seven small inaccuracies found in the engine and its
comments while it was being written (Section 10.1).

---

## 1. Introduction

### 1.1 Why measure loudness

A listener does not hear peak level. Two programmes peaking at the same
digital full scale can differ in perceived loudness by 10 dB or more. One may
be a dynamic orchestral recording whose crest factor is large. The other may be
a heavily limited advertisement whose average level sits a few dB under its
peaks. For as long as programmes were normalised by their peaks (the
broadcaster's rule of thumb was: *nothing may exceed the permitted maximum
level*), the loudness the audience heard was whatever the producer could
squeeze under that ceiling.

Peak normalisation therefore rewards compression. That reward has two
well-documented consequences: the *loudness war* in music production and the
*loud commercial* in broadcasting. Normalising to loudness inverts the
incentive. If every programme is played back at the same measured loudness,
compression no longer buys loudness. It only costs dynamics.

### 1.2 The loudness war

From the early 1990s, CD masters became steadily louder, by limiting and
clipping rather than by any change in what was recorded. Vickers [17] surveys
the history and its consequences:

- loss of transient detail and listening fatigue;
- distortion from clipped and inter-sample-overloading masters;
- no demonstrated benefit in sales or listener preference.

He also analyses the war as a game in which every participant's best response
is to be louder than the others, even though everyone would prefer a truce.
Section 5 returns to one technical consequence: a master that is limited to
0 dBFS *sample* peak routinely contains inter-sample peaks above full scale,
which clip in the listener's digital-to-analogue converter or in the decoder of
a lossy codec [16].

### 1.3 Broadcast complaints, the CALM Act and EBU R 128

In television, the symptom was the loud commercial. A switch from a programme
to an advertisement break could raise perceived loudness by several dB while
the broadcaster's peak meters showed full compliance.

The United States legislated. The Commercial Advertisement Loudness Mitigation
(CALM) Act, Public Law 111-311, was signed on 15 December 2010. The FCC adopted
its implementing rules on 13 December 2011, and they took effect on 13 December
2012 [28]. The rules require commercials to be produced and delivered according
to ATSC A/85 [9], which specifies loudness measurement by BS.1770.

Europe standardised. The EBU published Recommendation R 128 in February 2010
[2]. R 128 sets three things:

- a target programme loudness of −23.0 LUFS;
- a tolerance of ±0.5 LU (±1.0 LU for live programmes, where the target cannot be met in practice);
- a maximum true-peak level of −1 dBTP.

R 128 also recommends reporting *loudness range* as a descriptor [2, 4]. Its
history records the changes since: in August 2011 (V2) the relative gate moved
from −8 to −10 LU, and in June 2014 (V3) the tolerance was set to ±0.5 LU.
Supplements followed: s1 for short-form content [7] and s2 for streaming [8].

### 1.4 Streaming normalisation

Streaming services made the same move for music. Most now apply a playback
gain that brings every track (or album) to a reference loudness:

- **Spotify:** −14 LUFS by default, selectable as −11 or −19 [29];
- **Apple Podcasts:** −16 LUFS (per the research summary);
- **Others** (YouTube, Apple Music, Tidal, Amazon Music, Deezer): references between −14 and
  −16 LUFS. These figures are not officially published, and Section 7 marks them so.

A track mastered louder than the reference is turned down. Its extra loudness
is not heard, but its lost dynamics are. A track mastered quieter may be
turned up, but only as far as its true-peak headroom allows, so a dynamic
master is not penalised either.

A producer therefore needs to know three numbers before delivery:

- the integrated loudness;
- the true peak;
- what each target will do to the track.

A loudness meter supplies them.

### 1.5 Scope and contribution

This paper is the design document of the measurement NI Loudness Meter's
engine is built on, `engines/shared/crates/ni-loudness`. It aims to be complete enough that a
reader can audit every choice in the code against a standard or a
measurement. Its contributions are:

1. **A self-contained derivation.** Section 4 derives the BS.1770 / R 128 measurement chain
   with every constant traced to its primary source, including the analogue prototype of the
   K-weighting and a quantification of what goes wrong when the 48 kHz coefficients are
   re-used at other rates.
2. **A measured comparison of true-peak interpolators.** Section 5 compares the
   Recommendation's example with longer Kaiser-windowed designs at 4×, 8× and 16×, with and
   without parabolic crest refinement, and justifies the engine's choice of ≥ 352.8 kHz
   plus refinement.
3. **The implementation decisions behind real-time behaviour.** Section 6 covers the 10 ms
   sub-block grid, the energy-summing histogram, and the no-allocation audio thread, each
   with the error it does or does not introduce.
4. **A verification record.** Section 8 runs the EBU conformance signals through the engine
   and reports the measured values, not just pass or fail.

### 1.6 Notation

| Symbol | Meaning |
|---|---|
| $f_s$ | sample rate, Hz |
| $x_i[n]$ | sample $n$ of channel $i$, full scale $= 1$ |
| $y_i[n]$ | $x_i$ after K-weighting |
| $z_i$ | mean square of $y_i$ over an interval |
| $G_i$ | channel weight |
| $L_K$ | loudness, LUFS (= LKFS) |
| LU | loudness unit: a difference of loudness, 1 LU = 1 dB |
| $L$ | oversampling factor |
| dBTP | true-peak level, dB relative to full scale |

Code is cited by path relative to `engines/shared/crates/ni-loudness/`.

---

## 2. A history of level metering

### 2.1 The VU meter (1939)

The volume indicator was standardised in the United States in 1939–40 and
described by Chinn, Gannett and Morris [19]†. It is a rectifier-driven
moving-coil meter with defined ballistics: about 300 ms to reach 99 % of a
steady reading, with a similar fall. It therefore reads something like a
short-term average of the rectified signal.

That ballistic integration makes the VU a rough loudness indicator for speech,
and it is still used that way for line-up. It is useless for overload
protection: transients far above the reading pass unseen.

(† here and below: a reference whose details could not be checked against the
primary text; see [references.md](references.md).)

### 2.2 The peak programme meter (PPM)

European broadcasters chose the opposite trade-off. The quasi-peak programme
meter has a fast attack (an integration time of a few milliseconds) and a slow,
logarithmic fall-back, so that the operator can see the peaks that would
overload a transmitter. Its variants, among them the BBC PPM and the DIN and
Nordic scales, were standardised in IEC 60268-10 [20]†.

A PPM controls *peaks*. Programmes aligned to the same PPM maximum still differ
widely in loudness, and that was the root of the loud-commercial problem in
Europe.

### 2.3 Leq, Leq(A) and Leq(M)

Acoustics had long measured the *equivalent continuous level*, the energy mean
over an interval:

$$
L_{eq}(W) = 10\log_{10}\left(\frac{1}{T}\int_0^T \frac{x_W^2(t)}{x_{\mathrm{ref}}^2}\,dt\right)\ \mathrm{dB},
$$

where $x_W$ is the signal after a frequency weighting $W$. This is
BS.1770-5's Eq. (8), Annex 1, Attachment [1].

- **Leq(A)** uses the A-weighting of sound level meters, an inverted 40-phon contour.
- **Leq(M)** uses the M-weighting of ITU-R BS.468 [39]†, designed for noise. Dolby adopted it for
  cinema trailers and advertisements†.

Neither weighting was designed for programme loudness at realistic listening
levels. A-weighting in particular discounts low frequencies far more than a
listener at 60–80 dB SPL does.

### 2.4 The K-System (2000)

Bob Katz's K-System [18] coupled a meter to a calibrated monitoring gain. Its
three variants, K-20, K-14 and K-12, place 0 on the meter at −20, −14 and
−12 dBFS RMS, with pink noise at that reading producing 83 dB SPL per channel.
They are meant for wide-dynamic, broadcast and heavily compressed material
respectively. The meter shows an RMS bar and a peak indicator.

The K-System is a working practice rather than a measurement standard. It
anticipated R 128's central idea, though: a reference *average* level with
headroom above it. (Its "K" is unrelated to K-weighting.)

### 2.5 Soulodre's evaluation (2004) and BS.1770 (2006)

ITU-R Working Party 6P set out to choose a single algorithm. Attachment 1 to
Annex 1 of BS.1770-5 [1] records the process, and is the primary source for
what follows.

**The listening test.** Subjects at five sites (97 listeners) matched the
loudness of 96 monophonic broadcast sequences to a reference of English female
speech. The reference was reproduced at 60 dBA, a typical domestic television
listening level according to Benjamin [13].

**The candidates.** Seven proponents submitted ten commercial meters, some
based on detailed psychoacoustic models. Soulodre [12] added two baselines:

- **Leq:** an unweighted mean square;
- **Leq(RLB):** a mean square after a second-order high-pass, the "revised low-frequency
  B-curve".

**The result.** Leq(RLB) performed best of all the meters. Within statistical
significance, some psychoacoustic meters did as well. Plain Leq was almost as
good. The correlation with the subjective data was r = 0.982 (Fig. 5 of the
Attachment).

**The challenge round.** Some proponents suspected the material favoured the
simple measure. A second set of 96 sequences, partly contributed by them to be
*harder* for Leq(RLB), was tested with 20 subjects. Leq(RLB) held (r = 0.985).

**Multichannel.** A third data set had 144 items: 48 mono, half on the centre
speaker and half as dual mono; 48 stereo; and 48 multichannel. Here the
multichannel extension was tested: a head-shelf pre-filter per channel,
position weights, and a sum of channel energies. It reached r = 0.980, and
r = 0.977 over all 336 sequences.

The Attachment notes an inconsistency in its own record. These multichannel
results were computed with a surround weight of +4 dB (the original proposal),
not the +1.5 dB finally specified. The change was verified to make no
significant difference.

BS.1770 was first approved in 2006. Its revision history, as printed on BS.1770-5, is
2006–2007–2011–2012–2015–2023 [1]. The revisions relevant here:

- **Gating.** The second revision (BS.1770-2, 2011)† introduced the gated integration of
  Section 4.6. It used the EBU's work on R 128, whose own relative gate moved from −8 to
  −10 LU in the same year [2].
- **Advanced sound systems.** BS.1770-4 (2015)† added Annex 3: position-dependent weights for
  the loudspeaker layouts of ITU-R BS.2051.
- **Objects.** Annex 4 covers object-based audio. It is present in BS.1770-5 (2023); this
  paper does not establish which revision introduced it.

Readers needing the exact content of each revision should consult the
superseded texts, which were not read for this paper.

### 2.6 EBU R 128 (2010) and the EBU Mode

R 128 [2] adopted BS.1770 and added two companion documents:

- **EBU Tech 3341 [3]** defines the "EBU Mode" meter: momentary (400 ms) and short-term (3 s)
  sliding windows, the integrated measurement, two standard scales, units and display rules,
  and a set of minimum-requirement test signals.
- **EBU Tech 3342 [4]** defines loudness range, from Skovenborg and Lund's descriptor work
  [14, 15].

Production and distribution guidelines followed in Tech 3343 and 3344 [5, 6].
In the United States, ATSC A/85 [9] specified the same BS.1770 measurement with
a target of −24 LKFS. It anchors the measurement on dialogue for long-form
content where possible.

The result is a single algorithm, in use worldwide: different targets, one
measurement.

---

## 3. Psychoacoustic background

### 3.1 Loudness as a perception

Loudness is the perceived magnitude of a sound. It is not a physical quantity,
and it depends on more than level:

- **Frequency.** The *equal-loudness contours* (Fletcher and Munson [21]†, standardised as
  ISO 226 [23]†) show that the ear is least sensitive at low frequencies, and that this
  insensitivity flattens as level rises.
- **Bandwidth.** Energy spread over several critical bands is louder than the same energy in
  one (spectral loudness summation).
- **Duration.** Loudness grows with duration up to roughly 100–200 ms (temporal integration)†.
- **Direction and binaural presentation.** A sound arriving from the side is louder than the
  same sound from the front; two ears are louder than one.

Two scales are in use:

- **The phon** is the level in dB SPL of a 1 kHz tone judged equally loud. It ranks sounds
  but is not proportional to sensation.
- **The sone** (Stevens [22]†) is a ratio scale: 1 sone is a 1 kHz tone at 40 dB SPL, and a
  doubling in sones is a doubling of perceived loudness. Above about 40 phon, 10 phon
  correspond to a doubling†.

### 3.2 Computational loudness models

**Zwicker.** Zwicker's model (ISO 532-1 [24]; see also [26]†):

1. Computes an excitation pattern over the critical-band (Bark) scale.
2. Converts it to *specific loudness* with a compressive power law.
3. Integrates over the scale to give sones.

Its time-varying version adds forward masking and temporal integration.

**Moore–Glasberg.** Moore and Glasberg's model (ISO 532-2 [25]; [27]†) does the
same on the ERB scale, with a more detailed middle-ear transfer function and
binaural inhibition.

Both models are accurate for steady and many time-varying sounds, and both are
expensive: a filter bank, a nonlinearity per band, and temporal smoothing.

### 3.3 Why BS.1770 can be so simple

The ITU's evaluation (Section 2.5) found that, for broadcast programme
material at domestic listening levels, those models did not beat a weighted
energy mean. Three reasons are commonly given; this paper treats them as
interpretation, not established fact:

1. **Programme material is broadband.** Speech, music and effects spread energy across many
   critical bands. Their loudness *differences* are then dominated by level differences, and
   spectral loudness summation changes little between items.
2. **The task is matching, not absolute scaling.** Listeners matched items to a fixed
   reference at one listening level. A model need only rank and space items correctly near
   that level, not predict sones across the whole range.
3. **The integration time is long.** Programme loudness is judged over seconds to minutes,
   where an energy mean is a reasonable model of temporal integration.

The price of the simplification is that BS.1770 is a *programme* loudness
measure. It is not a model of loudness perception, and BS.1770-5 says so: the
measured value is "an estimation of subjective loudness and involves some
degree of uncertainty" [1, Note 1].

The known weak points are:

- narrow-band or tonal material;
- very low or very high playback levels, where the contours change shape;
- isolated short sounds.

### 3.4 Why K-weighting

The K-weighting is a cascade of two filters (Figure 1). Each stands in for a
part of the auditory pathway.

- **Stage 1, the head.** A high shelf of about +4 dB above roughly 1.5 kHz. Attachment 1
  calls it a pre-filter that "accounts for the acoustic effects of the head", with the head
  modelled as a rigid sphere [1]. A sphere diffracts sound so that the pressure at the ear
  rises at high frequencies, by a few dB in the 2–5 kHz region.
- **Stage 2, RLB.** A second-order high-pass at about 38 Hz. It is the "revised
  low-frequency B-curve": the low end of the B-weighting (an inverted 70-phon contour),
  revised so that it discounts the bass about as much as listeners do at programme levels.

Compared with A-weighting, K-weighting keeps far more bass. That fits the
mid-level contours better than A does, and it also fits the fact that
programme loudness at 60–80 dB SPL is strongly affected by the low end.

### 3.5 Why channel weights

Loudness is summed across channels as *energy*, after each channel has been
weighted. The weights are set by the direction of arrival.

**The rule.** BS.1770-5 Annex 3, Table 4 [1]: a loudspeaker at an azimuth of
60°–120° and an elevation below 30° is weighted 1.41 (+1.5 dB). Every other
loudspeaker is weighted 1.00. The LFE channel is excluded (see also [36]†).

**The reason.** A sound from the side is perceived as louder than the same
sound from the front. The weight models that.

**Consequences of summing energies.** Summing energies rather than signals
makes the measure independent of inter-channel phase and correlation [1]:

- A mono programme played as dual mono (the same signal in L and R) reads 3 dB louder than the
  same signal in one channel, because two loudspeakers deliver twice the energy.
- Anti-phase content does not cancel.

The attachment deliberately included both mono presentations to validate this
(Section 2.5).

### 3.6 Why gating

A programme's loudness, as a listener reports it, is the loudness of what is
*there*: the foreground. It is not the average over its pauses. An energy mean
over a whole film is pulled down by every silent stretch, and the amount
depends on how long the silences are, not on how loud the film sounds.

BS.1770's two gates (Section 4.6) remove those stretches:

- **The absolute gate at −70 LUFS** removes silence and noise floors.
- **The relative gate 10 LU below the absolutely gated level** removes quiet passages that do
  not contribute to the impression of loudness.

Because the relative gate is relative, it scales with the programme. A quiet
programme and a loud programme have their pauses removed alike.

The −8 → −10 LU change of 2011 [2] made the gate slightly less aggressive.
Section 4.6 shows that the gate makes the integrated loudness a discontinuous
function of the signal. Section 6.4 shows what that means for an
implementation.

---
## 4. The measurement, formally

The chain, per BS.1770-5 Annex 1 [1], is:

1. K-weight every channel.
2. Take the mean square over an interval.
3. Weight the channels and sum them.
4. Express the sum on a log scale.
5. For the integrated measurement, gate it.

### 4.1 K-weighting: the two biquads at 48 kHz

Both stages are second-order sections. With $a_0 = 1$, each is

$$
H(z) = \frac{b_0 + b_1 z^{-1} + b_2 z^{-2}}{1 + a_1 z^{-1} + a_2 z^{-2}}.
$$

The Recommendation prints the coefficients at 48 kHz only [1, Tables 1 and 2]:

| | $b_0$ | $b_1$ | $b_2$ | $a_1$ | $a_2$ |
|---|---|---|---|---|---|
| Stage 1 (shelf) | 1.53512485958697 | −2.69169618940638 | 1.19839281085285 | −1.69065929318241 | 0.73248077421585 |
| Stage 2 (RLB high pass) | 1.0 | −2.0 | 1.0 | −1.99004745483398 | 0.99007225036621 |

It adds that "implementations at other sampling rates will require different
coefficient values, which should be chosen to provide the same frequency
response that the specified filter provides at 48 kHz" [1, Annex 1]. It does
not say how. It gives no analogue prototype.

### 4.2 The analogue prototype, recovered by fitting

A second-order section designed by the bilinear transform is determined by an
analogue prototype and a pre-warping frequency. The prototype of each stage can
therefore be recovered from the printed coefficients by fitting its
parameters until the transform reproduces them. That has been done by the
authors of libebur128 and pyloudnorm [33, 34]†. The engine uses their parameters
(`src/kweight.rs`, constants `SHELF_*`, `HIGHPASS_*`):

| | $f_0$, Hz | $Q$ | gain |
|---|---|---|---|
| Shelf | 1681.974450955533 | 0.7071752369554196 | 3.999843853973347 dB |
| High pass | 38.13547087602444 | 0.5003270373238773 | — |

Write $\tilde s = s/\omega_0$ for the Laplace variable normalised to the corner.

**The shelf.** The prototype is a high shelf with DC gain 1 and high-frequency
gain $V_h = 10^{G/20}$:

$$
H_1(\tilde s) = \frac{V_h \tilde s^2 + (V_b/Q)\,\tilde s + 1}{\tilde s^2 + \tilde s/Q + 1},
\qquad V_b = V_h^{\,0.4996667741545416}.
$$

The exponent of $V_b$ is part of the fit: an exact half would give the
symmetric "cookbook" shelf [37]†.

**The high pass.** The prototype is the standard second-order high pass,
$H_2(\tilde s) = \tilde s^2 / (\tilde s^2 + \tilde s/Q + 1)$.

**The transform.** The bilinear transform pre-warped at $f_0$ substitutes

$$
\tilde s = \frac{1}{K}\,\frac{1 - z^{-1}}{1 + z^{-1}}, \qquad K = \tan\frac{\pi f_0}{f_s}.
$$

Multiplying through by $K^2(1+z^{-1})^2$ and normalising by
$a_0 = 1 + K/Q + K^2$ gives the shelf's coefficients, which are what
`Biquad::shelf` computes:

$$
b_0 = \frac{V_h + V_b K/Q + K^2}{a_0},\quad
b_1 = \frac{2(K^2 - V_h)}{a_0},\quad
b_2 = \frac{V_h - V_b K/Q + K^2}{a_0},
$$

$$
a_1 = \frac{2(K^2 - 1)}{a_0},\quad a_2 = \frac{1 - K/Q + K^2}{a_0}.
$$

For the high pass, `Biquad::highpass` keeps the printed numerator $1, -2, 1$
and does *not* divide it by $a_0$. Its pass-band gain is therefore
$a_0 = 1 + K/Q + K^2$ rather than 1. At 48 kHz that is +0.0433 dB, and it
is part of the curve the Recommendation specifies.

At 48 kHz the design reproduces Tables 1 and 2 to $8.9\times10^{-16}$, the
largest difference over the seven printed coefficients (results Table R1;
`kweight::tests::matches_the_recommendation_at_48k` asserts $10^{-8}$).

**Pre-warping** maps $f_0$ exactly and compresses frequencies above it towards
Nyquist. At 48 kHz this warping is *part of the specified response*. A design
at another rate that pre-warps at the same $f_0$ reproduces the 48 kHz curve
closely in the band that matters, but not exactly. Section 4.3 measures how
closely.

### 4.3 Why the filter must be designed per sample rate

A digital filter's response is a function of $f/f_s$. Running the 48 kHz
coefficients at 44.1 kHz scales every frequency of the response by
44.1/48 = 0.919:

- the shelf's corner moves from 1682 Hz to about 1545 Hz;
- the high pass's corner moves from 38.1 Hz to about 35.0 Hz.

Figure 1 (lower panel) and Tables R2–R3 give the consequences.

![Figure 1](figures/fig1-kweighting.svg)

| Error against the 48 kHz curve | 48 kHz coefficients re-used | designed for the rate (engine) |
|---|---|---|
| 44.1 kHz, response, 20 Hz–20 kHz | up to 1.12 dB (at 20 Hz); +0.33 dB peak near 1.4 kHz | ≤ 0.0015 dB |
| 44.1 kHz, 1 kHz sine | +0.21 LU | −0.001 LU |
| 44.1 kHz, pink noise 20 Hz–20 kHz | +0.094 LU | +0.000 LU |
| 44.1 kHz, white noise 20 Hz–20 kHz | +0.022 LU | +0.000 LU |
| 96 kHz, 100 Hz sine | −2.80 LU | −0.000 LU |
| 96 kHz, 1 kHz sine | −0.66 LU | +0.004 LU |
| 96 kHz, pink noise | −0.87 LU | −0.001 LU |

The calibration error at 1 kHz is the most damaging. At 44.1 kHz with the
48 kHz coefficients, the cascade gains 0.900 dB at 997 Hz instead of 0.691 dB
(section `kw_calibration` of [`figures/data.csv`](figures/data.csv)), so every tone-based line-up is 0.21 LU
off. That alone is more than twice Tech 3341's ±0.1 LU tolerance. At 96 kHz the re-used filter misses the tolerance on every signal
tested.

**The residual error of the per-rate design** comes from two sources:

- **Warping.** It is under 0.002 dB below 16 kHz at 44.1 kHz.
- **The unnormalised high pass.** The printed numerator $1, -2, 1$ leaves out the
  bilinear transform's $1/a_0$, and $a_0 = 1 + K/Q + K^2$ depends on the rate. Kept as
  printed at every rate, the pass band would be +0.0038 dB off at 44.1 kHz, −0.0217 dB at
  96 kHz and −0.0379 dB at 384 kHz.

The second source was the larger, and it is avoidable: the engine scales the
high pass's numerator by $a_0(48\,\mathrm{kHz})/a_0(f_s)$, which reproduces
the printed coefficients at 48 kHz and the 48 kHz pass band at every other
rate. That leaves warping alone, and the cascade within 0.0015 dB of the 48 kHz
curve at 44.1 kHz (Table R4).

It shows in the measurements: the 1 kHz −23 dBFS tone reads between −22.994 and
−22.988 LUFS at every rate from 44.1 to 192 kHz (Table R15). Before the
normalisation it read −22.991 at 44.1 kHz and −23.020 at 192 kHz; Section 10.1
records the finding as E1.

### 4.4 Mean square, channel sum and the −0.691 constant

For channel $i$ over an interval of $N$ samples, the mean square is

$$
z_i = \frac{1}{N}\sum_{n} y_i[n]^2,
$$

the discrete form of BS.1770-5 Eq. (1). The loudness over that interval is

$$
L_K = -0.691 + 10\log_{10}\sum_i G_i\, z_i \quad \text{LKFS}.
$$

This is Eq. (2) of [1]. EBU Tech 3341 names the unit LUFS for absolute values and
LU for differences [3, §2.5]; LKFS and LUFS are the same unit.

**The constant.** The constant cancels the K-weighting's gain at 997 Hz [1,
Note 1]. The engine's filter gains 0.69101 dB there (`kw_calibration` in `figures/data.csv`;
`kweight::tests::one_kilohertz_gains_what_the_constant_takes_back`).

**What it means for a sine.** A 997 Hz sine of peak amplitude $A$ in one
channel has $z = (A^2/2)\cdot10^{0.0691}$, so

$$
L_K = 20\log_{10}A - 3.01 \ \mathrm{LUFS}.
$$

- A mono full-scale sine reads −3.01 LUFS.
- The same sine in two channels reads 0.00 LUFS. That is why Tech 3341's calibration signal (a
  stereo 1 kHz sine with −18 dBFS peaks) reads −18.0 LUFS [3, §2.9].

**1 kHz versus 997 Hz.** At exactly 1 kHz the K-weighting gains 0.0067 dB
more than at 997 Hz, so the stereo 1 kHz −23 dBFS tone of Tech 3341 case 1
reads −22.993 LUFS (Table R12). Tech 3341 warns of exactly this: 1 kHz lies on a
filter slope [3, §2.9].

**Where the constant lives in the engine.** It is the `OFFSET` in
`src/histogram.rs`, and `lufs()` is the only conversion from energy to
loudness in the engine. Every reading passes through it.

### 4.5 Channel weights

The weights follow BS.1770-5 Annex 3, Table 4 [1], as described in Section 3.5.

**Weights by position.** `src/layout.rs` maps loudspeaker positions to weights:

| Position | Weight |
|---|---|
| Left, Right, Centre | 1.0 |
| 5.1 surrounds (about ±110°) and 7.1 side surrounds (±90°) | 1.41 |
| 7.1 rear surrounds (±135° to ±150°) | 1.0 |
| LFE | 0, not measured |
| Height and unknown channels | 1.0 |

The 1.0 for heights is correct: no height channel of the BS.2051 [41] layouts is weighted 1.41.

**Weights in the engine.** `Meter::set_weights` takes one weight per channel,
up to `MAX_CHANNELS` = 16. A channel weighted 0 is still filtered, but adds
nothing (`meter::tests::the_lfe_is_not_measured`).

**Measured.** Tech 3341 case 6, a 5.0 tone with L, R at −28, C at −24 and
Ls, Rs at −30 dBFS, measures −23.016 LUFS (Table R12).

### 4.6 Momentary, short-term and integrated loudness

EBU Tech 3341 [3, §2.2] defines three time scales:

- **Momentary (M).** A sliding rectangular window of 0.4 s, ungated.
- **Short-term (S).** A sliding rectangular window of 3 s, ungated. Live meters update it at
  ≥ 10 Hz.
- **Integrated (I).** Gated as in BS.1770, from the start of the measurement. Live meters
  update it at ≥ 1 Hz.

No further smoothing of attack or release is allowed in EBU Mode. Tech 3341
notes that BS.1771's [40] first-order IIR alternative for M is not EBU Mode.

The meter must also show Max M and Max S, which are reset with I.

**The gating blocks.** BS.1770 divides the interval into gating blocks of
$T_g$ = 400 ms "to the nearest sample", overlapping by 75 %, so a block starts
every 100 ms. Incomplete blocks at the end are not used [1].

Let $z_{ij}$ be the mean square of channel $i$ in block $j$, and
$l_j = -0.691 + 10\log_{10}\sum_i G_i z_{ij}$ the block's loudness.

**The two gates.** The absolute gate is $\Gamma_a = -70$ LKFS. With
$J_a = \{j : l_j > \Gamma_a\}$ (strictly greater, as [1] writes it), the
relative gate is

$$
\Gamma_r = -0.691 + 10\log_{10}\sum_i G_i\left(\frac{1}{|J_a|}\sum_{j\in J_a} z_{ij}\right) - 10.
$$

**The integrated loudness.** With $J_g = \{j : l_j > \Gamma_r \wedge l_j > \Gamma_a\}$,

$$
L_{KG} = -0.691 + 10\log_{10}\sum_i G_i\left(\frac{1}{|J_g|}\sum_{j\in J_g} z_{ij}\right).
$$

**Means of energies.** Both means are of energies, not of levels. Blocks at
−20 and −30 LUFS average to −22.6 LUFS, not −25
(`histogram::tests::the_mean_is_exact_and_of_energies`).

**One sum per block.** Because $\sum_i G_i$ is linear, a block can be
represented by the single number $\sum_i G_i z_{ij}$. The engine stores only
that.

**The gate makes I discontinuous.** Changing the signal can move a block across
$\Gamma_r$, and the result then jumps by that block's share. Figure 3 shows it
on Tech 3341 case 4. The running integrated loudness climbs smoothly while the
−36 dBFS blocks are inside the gate. At about 29 s, the accumulated −23 dBFS
material lifts $\Gamma_r$ above −36 LUFS. The whole earlier segment then drops
out, and I jumps to −23.0.

The final values:

| Quantity | Value |
|---|---|
| Ungated mean | −25.13 LUFS |
| Absolutely gated mean (803 of 997 blocks) | −24.19 LUFS |
| Relative gate | −34.19 LUFS |
| I | −23.014 LUFS |

The 0.014 LU below −23 comes from the blocks that straddle the level changes.
They are partly at −23 and above the gate, so they are included.

![Figure 3](figures/fig3-gating.svg)

### 4.7 Loudness range (EBU Tech 3342)

Loudness range measures the spread of loudness on a macroscopic scale [4].
The algorithm, per the Tech 3342 text and its MATLAB reference implementation:

1. **Input.** Compute the ungated short-term loudness (3 s window) at ≥ 10 Hz.
2. **Absolute gate.** Keep the values at or above −70 LUFS.
3. **Relative gate.** Compute their energy mean, and keep the values at or above that mean
   minus 20 LU.
4. **Percentiles.** Take the 10th and 95th percentiles of what remains, by nearest rank: with
   the $n$ values sorted, take the element at the 1-based index
   $\mathrm{round}((n-1)p/100 + 1)$.
5. **Result.** $\mathrm{LRA} = P_{95} - P_{10}$.

**Why those percentiles.** The low percentile stops a fade-out from
dominating the result. The high one stops a single gunshot from doing so [4].

**Where it differs from the integrated measurement:**

- the relative gate is at −20 LU, not −10;
- the blocks are 3 s, not 400 ms;
- the result is a width, not a mean.

**The comparison operators.** The MATLAB reference uses $\ge$ for both gates.
BS.1770's integrated gate uses $>$. The engine uses $>$ for both (`src/histogram.rs`,
`add` and `relative`). The difference matters only for values exactly on a
threshold.

**Stability.** Tech 3341 requires the meter to indicate that LRA is not yet
stable during the first 60 s [3, §2.4]. The engine exposes `Meter::duration()`
so the editor can do so.

Figure 4 shows Tech 3342 case 4:

- the −50 dBFS segments fall below the relative gate (−46.58 LUFS);
- $P_{10}$ lands on the −35 segment and $P_{95}$ on the −20 segment;
- LRA = 15.000 LU (Table R16).

![Figure 4](figures/fig4-lra.svg)

### 4.8 PLR and PSR

**PLR (Peak-to-Loudness Ratio).** PLR is defined in EBU R 128 s2 as the
difference between the programme loudness and the maximum true-peak level, a
measure of "micro-dynamics" [8; also 5]. The engine computes

$$
\mathrm{PLR} = \mathrm{TP}_{\max} - L_{KG},
$$

absent until both terms exist (`Meter::plr`).

**PSR (Peak-to-Short-term loudness Ratio).** PSR is the real-time analogue:
the true peak over a recent window minus the short-term loudness. **PSR is not
defined in any ITU or EBU document read for this paper.** It was popularised by
mastering tools (MeterPlugs' Dynameter and Ian Shepherd's work)†, and the
reference commercial meter shows it as "Dynamics". The engine defines it as

$$
\mathrm{PSR} = \max_{\text{last 3 s}} \mathrm{TP} - S,
$$

with the true peak taken over the same 300 sub-blocks as the short-term window
(`Meter::true_peak_short_term`, `Meter::psr`). Other meters may use another
peak window or the sample peak, so PSR values are not comparable between meters
unless their definitions are.

**Values for a 1 kHz sine at −10 dBFS** (Table R17):

| Presentation | PLR |
|---|---|
| Stereo | −0.006 LU |
| Dual mono | −0.006 LU |
| One channel | +3.004 LU |

The mono value is the sine's crest factor. The stereo PLR of zero is an
artefact of summing two channels' energies against one channel's peak.

---

## 5. True peak

### 5.1 The problem: peaks between samples

A band-limited signal is determined by its samples:
$x(t) = \sum_n x[n]\,\mathrm{sinc}(f_s t - n)$. The samples, however, are only
points on the curve. The curve's maximum usually lies between them.

**The quarter-rate example.** A sine at $f_s/4$ with a 45° phase offset has every
sample at $\pm0.707$ of its crest. Its sample peak under-reads its true peak by
3.01 dB [1, Annex 2, Attachment]. Tech 3341 case 16 is this signal: the engine
reads 0.5 FFS as −6.021 dBTP and its sample peak as −9.031 dBFS (Table R10).

**Above full scale.** A digital signal can contain peaks above full scale while
no sample exceeds it. Case 19 scales the same tone to 1.41 FFS: the samples
peak at −0.026 dBFS, and the true peak is +2.984 dBTP.

**Why it matters downstream:**

- **Converters.** A digital-to-analogue converter's reconstruction filter (and any
  oversampling filter before it) computes that curve. If its arithmetic has no headroom above
  full scale, it clips [1, Annex 2, Attachment].
- **Sample-rate converters** do the same.
- **Lossy codecs.** A codec's decoder reconstructs a band-limited approximation with added
  coding noise. That raises peaks further, which is why EBU Tech 3344 recommends limiting to
  −2 dBTP before a lossy encoder [6] and Spotify recommends −2 dBTP for loud masters [29].

**The standard limits.** R 128's −1 dBTP ceiling [2] and A/85's −2 dBTP [9] are
true-peak limits for these reasons.

### 5.2 How much a sampled reading can miss

Consider a sinusoid of frequency $f$ read at points spaced $1/(L f_s)$ apart:
the original samples interpolated by a factor $L$. In the worst case, two
points straddle the crest symmetrically, each $1/(2Lf_s)$ from it. They read
$\cos(2\pi f / (2 L f_s))$ of the crest, so the under-read is

$$
\Delta_L(f) = 20\log_{10}\cos\!\left(\frac{\pi f}{L f_s}\right)\ \mathrm{dB}.
$$

This is BS.1770-5's "graph-paper" bound [1, Annex 2, Attachment], tabulated
there for $f/f_s$ = 0.45 and 0.5:

| $L$ | at $f/f_s$ = 0.45 | at $f/f_s$ = 0.5 |
|---|---|---|
| 4 | 0.554 dB | 0.688 dB |
| 8 | 0.136 dB | 0.169 dB |
| 16 | 0.034 dB | 0.042 dB |

With $L = 1$ the bound is the sample peak's own under-read, which tends to
infinity at $f_s/2$.

The bound assumes a *perfect* interpolator. A real one adds its own pass-band
ripple and its transition-band droop. Tech 3341 requires that the total error,
ripple and under-read together, be within +0.2/−0.4 dB on its test signals
[3, §2.6].

### 5.3 The Recommendation's interpolator and a longer one

BS.1770-5 Annex 2 describes the measurement for 48 kHz:

1. 4× oversampling to 192 kHz;
2. a low-pass interpolation filter;
3. absolute value;
4. conversion to dBTP.

The 12.04 dB pre-attenuation it also describes is unnecessary in floating
point [1]. It gives an example interpolator of 48 taps in four phases, 12 per
phase. It says higher oversampling is "preferred" and that a 96 kHz input needs
only 2×.

**The example filter's per-phase gains.** The example is short, and its four
phases do not have the same DC gain:

| Phases | DC gain | dB |
|---|---|---|
| 0 and 3 | 1.00159 | +0.014 dB |
| 1 and 2 | 0.97302 | −0.238 dB |

So even a constant or a low-frequency tone reads differently depending on which
interpolated point lands on its crest.

**Measured on steady tones.** Through the replica described in Section 8.1, at
48 kHz (Figure 2, upper panel; Table R6), the example filter:

- under-reads by up to 0.30 dB below 10 kHz and up to 0.64 dB below 20 kHz;
- over-reads by up to 0.22 dB;
- under-reads by 4.3 dB at 22 kHz, where its transition band begins.

At 44.1 kHz its under-read at 20 kHz is 3.5 dB (Table R7). These numbers pass
Tech 3341's quarter-, sixth- and eighth-rate cases, whose tolerances were
evidently set with such a filter in mind. They are not a good reading of
high-frequency content.

**The engine's filter** (`src/truepeak.rs`) is a Kaiser-windowed [38] sinc
(β = 8, about 80 dB of image rejection) with 64 taps per phase, designed for
the rate's factor. Three properties matter:

1. **Each phase is normalised to unit DC gain.** A constant reads as itself at every
   interpolated point (`truepeak::tests::a_constant_reads_as_itself`).
2. **It is a Nyquist filter.** Every $L$-th tap is zero except the centre, so phase 0 *is* the
   original sample. A true-peak reading can therefore never be below the sample peak
   (`truepeak::tests::never_below_the_sample`).
3. **Its transition band is centred on the original Nyquist frequency.** It is about 3.4 kHz
   wide, per the module's design note. The pass band is flat within 0.001 dB to 22 kHz at
   48 kHz (Table R8).

At 44.1 kHz, 21 kHz lies in the transition band and reads 0.73 dB low at any
factor (Table R7). The meter is flat to 20 kHz, not to Nyquist.

### 5.4 The oversampling factor: ≥ 352.8 kHz

The engine chooses the smallest power of two that takes the rate to at least
352.8 kHz, at most 16× (`truepeak::factor`):

| Rate | Factor |
|---|---|
| below 44.1 kHz | 16× |
| 44.1 and 48 kHz | 8× |
| 88.2 and 96 kHz | 4× |
| 176.4 and 192 kHz | 2× |
| 352.8 kHz and above | none |

That is twice the Recommendation's 192 kHz. The reason is the under-read of
Section 5.2. Measured with the engine's filter at 48 kHz (points only, Table R6):

| Factor | Worst under-read below 20 kHz |
|---|---|
| 4× | 0.47 dB |
| 8× | 0.12 dB |
| 16× | 0.03 dB |

Each follows the bound $\Delta_L$ to within a thousandth of a dB (Figure 2,
dashed lines). At 4× a bright cymbal crash or a clipped master's
high-frequency content can read up to half a dB below its real peak. That is
large against a −1 dBTP ceiling.

### 5.5 Parabolic crest refinement

Raising $L$ further costs linearly. The engine instead refines the crest. When
an interpolated point $y_0$ is the largest in magnitude of three consecutive
points $y_{-1}, y_0, y_1$, all of the same sign, the parabola through them has
its vertex at

$$
\hat y = y_0 - \frac{(y_1 - y_{-1})^2}{8\,(y_1 - 2y_0 + y_{-1})},
$$

and $\max(|\hat y|, |y_0|)$ is taken as the reading (`truepeak::crest`).

**Why it works.** Near a smooth maximum the curve is locally a parabola plus a
quartic term, so the vertex error falls with the fourth power of the point
spacing. For a sinusoid at normalised frequency $\theta = 2\pi f/(Lf_s)$ the
points-only error is $O(\theta^2)$; the refined error is $O(\theta^4)$.

**The guards.** The refinement applies only at a local maximum of the
magnitude with consistent sign, and never lowers the reading. It cannot invent
a peak where the points have none, nor move a reading below the sample peak.

**Measured** (Figure 2, lower panel; Table R6), worst crest under-read at 48 kHz:

| Interpolator | to 20 kHz | to 22 kHz |
|---|---|---|
| 4× + crest | 0.036 dB | 0.052 dB |
| **8× + crest (the engine at 44.1/48 kHz)** | **0.002 dB** | **0.004 dB** |
| 16× + crest | < 0.001 dB | < 0.001 dB |

The worst over-read of every configuration is +0.001 dB, the f32 rounding of
the test signal. 8× with refinement is therefore indistinguishable from an
ideal reconstruction in the audible band. That is why the engine stops at 8×
rather than paying for 16×.

![Figure 2](figures/fig2-truepeak.svg)

**Cost.** 64 multiply-adds per interpolated point. At 8× that is 512 per
sample per channel, the dominant cost of the meter (Section 6.9).

### 5.6 Onsets genuinely overshoot

A tone switched on abruptly is not band-limited at its start. Its
reconstruction rings: the Gibbs phenomenon of the sinc interpolation, which a
DAC would reproduce. Table R11 starts a full-scale sine at a zero crossing at
48 kHz:

| Tone | True peak |
|---|---|
| 1 kHz | +0.001 dBTP |
| 10 kHz | +0.44 dBTP |
| 15 kHz | +0.66 dBTP |
| 20 kHz | +0.66 dBTP |

The sample peak is 0.000 dBFS throughout, and with a 10 ms raised-cosine fade
every case reads 0.000 dBTP.

This is not a meter error. The reconstructed waveform really does exceed full
scale at the switch, and a true-peak meter must report it. It is why Tech
3341's true-peak signals specify 10 ms fades [3, cases 15–19], and why the
conformance tests in `tests/ebu.rs` apply them
(`abrupt_onsets_overshoot`, `faded`).

### 5.7 Cases 20–23: a peak whose samples depend on the decimation phase

Tech 3341 cases 20–23 take a signal synthesised at 4× the rate:

- a sine at $f_s/6$ at 0.5 FFS;
- one period of $f_s/4$ at 1.0 FFS.

The signal is band-limited and decimated at each of the four possible offsets.
The true peak is 0 dBTP whichever samples survive; the sample peak is not.
Through the engine (Table R10):

| Case | Sample peak | True peak |
|---|---|---|
| 20 | +0.020 dBFS | +0.068 dBTP |
| 21 | −0.330 dBFS | +0.091 dBTP |
| 22 | −2.485 dBFS | +0.079 dBTP |
| 23 | −0.760 dBFS | +0.056 dBTP |

All four true peaks are within the +0.2/−0.4 dB tolerance. The small positive
readings come from the test's own band-limiting filter (a 1025-tap Hann-windowed
sinc), whose ripple adds overshoot to the burst. The
reference value of 0.0 assumes ideal band-limiting.

---

## 6. Implementation

### 6.1 Structure

The measurement is a single Rust crate, `ni-loudness`, with no dependencies.
It has six modules (`src/lib.rs`):

| Module | Contents |
|---|---|
| `kweight` | the per-rate K-weighting |
| `truepeak` | the polyphase interpolator and crest refinement |
| `histogram` | the gated measurements in constant memory |
| `meter` | sub-blocks, windows, readings and transport rules |
| `layout` | the channel weights |
| `targets` | the delivery targets |

A `Meter` belongs to the audio thread. The plug-in's C ABI shell (`lm-capi`)
declares its host parameters and carries the readings to the editor, and the
plug-in passes audio through untouched.

**The per-sample path** (`Meter::process`) runs, for every channel and every sample:

1. Convert to f64.
2. Run the two K-weighting biquads (direct form II transposed).
3. Square and accumulate.
4. Push the sample into the true-peak interpolator and keep the largest reading.
5. Track the sample peak.

Everything else happens once per 10 ms sub-block.

### 6.2 Why 64-bit arithmetic

The RLB high pass has its poles very close to the unit circle (Table R1):

| Rate | Pole radius |
|---|---|
| 48 kHz | 0.99502 |
| 192 kHz | 0.99875 |
| 384 kHz | about 0.99938 |

A recursive filter with poles this close amplifies the rounding noise of its
state. The coefficients themselves also lose relative precision in 32 bits as
$a_1 \to -2$ and $a_2 \to 1$.

Table R5 runs the same K-weighting in f32 (direct form II transposed, f32
coefficients) against f64:

| Rate | f32 error |
|---|---|
| 48 kHz | at most 0.002 LU, even for a 20 Hz tone at −80 dBFS |
| 192 kHz | up to 0.012 LU (25 Hz at −60 dBFS) |
| 384 kHz | 0.21 LU (25 Hz at −60 dBFS) and 0.25 LU (20 Hz at −80 dBFS) |

The f64 path is therefore a safety margin at 48 kHz and a necessity at the
highest rates a host may run. The cost is negligible next to the true-peak
filter. The engine also does the true-peak interpolation in f64, though the
input is f32.

### 6.3 Denormals

In silence a recursive filter's state decays geometrically into the subnormal
range. On CPUs without flush-to-zero, arithmetic there can be an order of
magnitude slower [43].

The host sets the floating-point mode, and the meter cannot rely on it. So
`KState::settle` flushes any state below $10^{-30}$ (−600 dB) to zero once per
block, not once per sample (`src/kweight.rs`). The test
`kweight::tests::silence_settles_to_zero` checks it after two million samples
of silence.

The true-peak interpolator is an FIR, so silence clears it exactly after 64
samples. It needs no flushing.

### 6.4 The 10 ms sub-block grid

The momentary window, the short-term window and the gating block are all whole
numbers of 10 ms. The meter therefore keeps a ring of the last 300 sub-blocks'
weighted energy *sums* and sample *counts* (`src/meter.rs`, `ring_energy`,
`ring_samples`):

- **Momentary** is the sum over the newest 40 sub-blocks divided by their samples.
- **Short-term** is the same over all 300.
- **Gating blocks.** Every tenth sub-block, the momentary window *is* the gating block that
  ends there, and it is fed to the integrated measurement's histogram.
- **LRA input.** Every tenth sub-block, the short-term value is fed to the LRA histogram at
  10 Hz.

Nothing is ever filtered or summed twice.

**Why 10 ms and not the 100 ms gating hop.** The gate needs blocks only every
100 ms. But M and S slide, and their maxima are readings in their own right
[3]. On a 100 ms grid, a 400 ms burst that starts $d$ ms after a grid point is
never wholly inside one window. Max M then under-reads it by

$$
10\log_{10}\frac{400 - \min(d, 100 - d)}{400}\ \mathrm{dB}:
$$

| Offset $d$ | Under-read |
|---|---|
| 20 ms | 0.22 dB |
| 40 or 60 ms | 0.46 dB |
| 50 ms (worst case) | 0.58 dB |

Tech 3341 case 13 allows 0.1 LU. On the 10 ms grid the worst offset is 5 ms,
a bound of 0.055 dB.

Table R13 measures both grids on the case 13 signals (the 100 ms grid read from
the engine's own 100 ms ticks):

| Reading | 10 ms grid | 100 ms grid |
|---|---|---|
| Max M (case 13) | 0.006 LU | 0.451 LU |
| Max S (case 10) | 0.007 LU | 0.066 LU |

**Cost and update rate.** A window sum is 40 + 300 additions per 10 ms, which
is negligible. M and S update every 10 ms, five times faster than Tech 3341
asks.

**Partial windows.** A window that is not yet full has no reading: M appears
400 ms after a reset, S after 3 s. A meter that showed a partial window would
read a 100 ms burst in a 400 ms window as if it filled it, 6 dB loud.

### 6.5 Gating in constant memory: the energy histogram

**The problem.** Both gates are relative to the programme, so the literal
algorithm stores every block. It re-scans them at every update, because the
gate moves with each new block (Tech 3341 notes this for live meters [3,
§2.3]). At ten blocks a second, a three-hour film is 108 000 blocks and
growing. On an audio thread that may not allocate, the store must be bounded.

**The histogram** (`src/histogram.rs`) keeps blocks by loudness in 9000 bins,
each 0.01 LU wide, from −70 to +20 LUFS. Louder blocks go in the last bin with
their true energy. Each bin stores two things:

- its block **count**;
- the **sum of its blocks' energies**, not a representative level.

**Consequences:**

1. **The mean over any set of whole bins is exact.** The integrated loudness is a ratio of
   exact sums, not a quantised value.
2. **The absolute gate is exact.** Blocks at or below −70 LUFS are never added.
3. **The relative gate is computed exactly,** from the running total of all absolutely gated
   blocks.
4. **The only approximation is where that gate cuts a bin.** The bin is taken whole if its
   centre is above the gate and left whole otherwise. This is equivalent to moving the gate
   by at most ±0.005 LU for the blocks in that one bin.

**How large is that approximation?** The integrated loudness is discontinuous
in the gate (Section 4.6), so no bound in LU on the *result* follows from the
±0.005 LU bound on the *gate*. Table R18 measures it:

- **Random programmes.** Over 2000 random programmes (10 to 5000 blocks, levels spread up to
  about ±30 LU around a random centre), the histogram's integrated loudness differs from the literal
  algorithm's by $3.5\times10^{-4}$ LU on average and by 0.016 LU at most.
- **A constructed worst case.** 88 blocks at −20 LUFS and 12 blocks placed 10⁻⁵ LU above the
  relative gate. The literal algorithm includes the 12 and reads −20.503 LUFS. The histogram
  excludes them and reads −20.000, a difference of 0.50 LU. But the literal algorithm itself
  reads −20.000 if those 12 blocks are made 0.01 dB quieter.

The histogram's error is therefore of the same kind and size as the
measurement's own sensitivity at the gate. Two conforming meters that order a
floating-point comparison differently disagree in the same way. (The module's
comment claims a bound of 0.005 LU on the result; see finding E2.)

**Cost and capacity:**

- **Memory.** Two histograms (integrated and LRA) of 9000 × (4 + 8) bytes, about 216 kB,
  allocated once in `Meter::new`.
- **Updates.** An update scans at most 9000 bins every 100 ms, whatever the programme's
  length.
- **Capacity.** Counts are `u32` and saturate after $4.3\times10^9$ blocks, about 13.6 years
  at 10 Hz.

**LRA from the same structure.** `Histogram::percentiles` reads the nearest-rank
percentiles of Section 4.7 from the counts, at bin centres. Each percentile is
within 0.005 LU of the exact value: Tech 3342 case 4 reads P10 = −34.995 and
P95 = −19.995, so LRA = 15.000 (Table R16).

### 6.6 Sample-rate and block-size independence

**Rates.** Sub-block $k$ ends at sample $\mathrm{round}(k f_s/100)$
(`Meter::boundary`). At rates that are not multiples of 100 Hz, such as
11 025 Hz, sub-blocks alternate in length by one sample. Energies are divided
by the true sample counts, so nothing is biased
(`meter::tests::a_rate_that_is_not_a_multiple_of_ten`).

**Block sizes.** A sub-block ends on the sample its boundary falls on, whatever
block that sample arrives in. A host's block size therefore cannot change a
reading. `meter::tests::block_size_does_not_matter` checks that blocks of 4410
and 37 samples give identical momentary values to $10^{-9}$.

**Rate changes.** A rate change redesigns both filters on the audio thread
(allocation-free) and resets the measurement, because its windows were counted
in the old rate's samples (`Meter::set_sample_rate`).

**Latency.** The true-peak interpolator has a delay of 32 input samples
(0.67 ms at 48 kHz). A peak is attributed to the sub-block in which it is
*computed*, up to 32 samples after it occurred. The plug-in adds no latency to
the audio, which it passes through.

### 6.7 Real-time constraints

The audio thread must never block. In particular it must never allocate, lock
or make a system call [42]. `Meter::new` allocates the two histograms; nothing
after it allocates.

`tests/no_alloc.rs` asserts this with a global allocator that counts
violations. Inside the guard, it runs:

- 400 blocks of sizes 1 to 4096 samples;
- every reading;
- a reset;
- two layout changes;
- a rate change, which designs both filters again;
- the transport rules.

The test passes with zero allocations. The interpolator's taps live in a fixed
`[[f64; 64]; 16]` array, and the history in a fixed `2 × 64` buffer per channel.

### 6.8 Following the transport

Tech 3341 requires that the user can start, pause, continue and reset the
integrated and LRA measurements together [3, §2.2]. In a DAW the natural
controls are the transport. `Meter::begin_block(Transport)` is called at the
top of each block:

- **Measure = While playing** skips blocks while the host is stopped. The measurement pauses.
- **Reset on play** starts over on every transition from stopped to playing.
- **Hosts without transport** report `Transport::Unknown`, and the meter always measures.

`meter::tests::transport_rules` checks each case.

All parameters are non-automatable choices
(`engines/loudness-meter/crates/lm-capi/src/params.rs`). A host lane that
moved the target mid-programme would make the measurement meaningless.

### 6.9 Mono

A mono input can be measured as one channel or as dual mono (Section 3.5;
the `Mono` parameter). The difference is exactly 3.01 LU: a −10 dBFS 1 kHz
sine reads −13.004 LUFS as one channel and −9.993 LUFS as dual mono
(Table R17).

Which is right depends on how the programme will be reproduced. BS.1770's
subjective data included both presentations [1].

### 6.10 Cost

On one core of an Apple M4 (release build, 512-sample blocks, Table R19):

| Input | Speed |
|---|---|
| Stereo at 44.1 kHz | 96× real time |
| Stereo at 48 kHz | 94× real time |
| Stereo at 96 kHz | 89× real time |
| 5.1 at 48 kHz | 32× real time |

Stereo at 48 kHz is therefore about 1 % of one core. The cost is nearly
independent of the rate because the oversampled rate is fixed at ≥ 352.8 kHz.
It is dominated by the true-peak interpolator, 512 multiply-adds per sample per
channel at 8×. That attribution follows from the operation count and was not
profiled separately.

---
## 7. Delivery targets

A target never changes a measurement. It decides four things in the display
(`src/targets.rs`):

- where the reference line is drawn;
- what "LU" is relative to;
- which readings turn red;
- what the normalisation preview reports.

The table lists every target in the engine's menu order, which is the order of
`TARGETS`. The order is append-only, because the index is what a saved set
stores.

**Status column:**

- **P** — checked against the primary text in this research.
- **S** — from a secondary source, such as ITU-R BS.2434's tables or the research summary of
  vendor pages.
- **U** — unofficial or unverified: the service publishes no figure, and the value is the
  measured consensus.

| Target | Loudness, LUFS | Tolerance, LU | TP max, dBTP | Normalisation | Source | Status |
|---|---|---|---|---|---|---|
| EBU R128 | −23 | ±0.5 | −1 | delivery standard | R 128 [2]: −23.0, ±0.5 (±1.0 live), −1 dBTP | P |
| EBU R128 s1 (short-form) | −23 (max S −18) | ±0.5 | −1 | delivery standard | R 128 s1 [7]: −23.0, max S −18.0 LUFS, −1 dBTP; QC tolerance ±0.2 LU | P (tolerance: see E6) |
| ATSC A/85 | −24 | ±2 | −2 | delivery standard | A/85:2013 [9]: −24 LKFS, variations of about ±2 dB anticipated, true peak below −2 dBTP | P |
| ARIB TR-B32 | −24 | ±1 | −1 | delivery standard | via BS.2434 Tables 1–2 [11] | S |
| OP-59 (Free TV Australia) | −24 | ±1 | −2 | delivery standard | via BS.2434 Tables 1–2 [11] | S |
| AGCOM 219/09/CSP | −24 | ±1 | −2 | delivery standard | research summary; tolerance and TP not confirmed | U |
| ASWG-R001 Home | −24 | ±2 | −1 | delivery standard | Sony ASWG-R001, cited by BS.2434 [11]; values from research summary | S |
| ASWG-R001 Portable | −18 | ±2 | −1 | delivery standard | as above | S |
| AES TD1008 speech | −18 | ±1 | −1 | delivery standard | AES TD1008 (2021) [31] | S |
| AES TD1008 music | −16 | ±1 | −1 | delivery standard | AES TD1008 (2021) [31] | S |
| Apple Podcasts | −16 | ±1 | −1 | delivery standard | Apple Podcasts requirements [30] | S |
| Spotify | −14 | (±1)* | −1 | down; up to −1 dBTP | Spotify for Artists [29] | P |
| Spotify Loud | −11 | (±1)* | −2 | down; up (see E7) | Spotify for Artists [29] | P (behaviour: see E7) |
| Apple Music | −16 | (±1)* | −1 | down only | Sound Check; no official LUFS figure | U |
| YouTube | −14 | (±1)* | −1 | down only | no official figure | U |
| Amazon Music | −14 | (±1)* | −2 | down only | no official figure | U |
| Tidal | −14 | (±1)* | −1 | down only | no official figure | U |
| Deezer | −15 | (±1)* | −1 | down only | no official figure | U |

\* Streaming services publish no tolerance. The engine's ±1 LU only colours
the display (`service()` in `src/targets.rs`).

### 7.1 The normalisation preview

For a playback service, `Target::normalise` computes the gain the service
would apply to a programme of integrated loudness $I$ and true peak $T$. With
$w = L_{\text{target}} - I$:

$$
g = \begin{cases}
w & w \le 0 \quad\text{(always turned down)}\\
0 & w > 0,\ \text{service does not raise}\\
\min\!\big(w,\ \max(0,\ T_{\max} - T)\big) & w > 0,\ \text{service raises to its TP limit}
\end{cases}
$$

It reports both $g$ and the uncapped $w$, so the editor can show that a quiet
master is "left 1 dB short" by its own peaks. For example
(`targets::tests::down_always_up_only_where_the_service_does`):

| Master | Spotify | Apple Music |
|---|---|---|
| −8 LUFS, −0.2 dBTP | −6 dB | −8 dB |
| −20 LUFS, −6 dBTP | +5 dB (wants +6; capped at −1 dBTP) | 0 dB |

### 7.2 Why dialogue-gated targets are absent

Several important specifications measure *dialogue*, not the full mix:

- **ATSC A/85** prefers the "anchor element" (normally dialogue) for long-form content
  [9; 11, Table 2].
- **Netflix** specifies −27 LKFS ±2 measured dialogue-gated, with −2 dBTP (research
  summary [35])†.
- **Other meters' "DIAL" presets** apply BS.1770 to speech-detected segments only.

These need a speech classifier, such as Dolby's Dialogue Intelligence, which
this engine does not have.

Showing a full-mix measurement against a dialogue-gated target would look
authoritative and be wrong. Full-mix and dialogue-gated loudness of a film can
differ by several LU in either direction. The engine therefore omits these
targets (`TARGETS`, doc comment). A/85 appears with its full-programme reading,
which the Recommended Practice conditionally permits when the anchor element
cannot be isolated [11, Table 2].

---

## 8. Verification

### 8.1 Method

**Engine tests.** `cargo test -p ni-loudness --release` runs 50 tests, all
passing on 2026-12-17:

- 27 unit tests in the modules;
- 22 EBU conformance tests in `tests/ebu.rs`;
- the no-allocation test.

**Measured values.** The conformance tests assert tolerances but print
nothing. So `examples/paper_figures.rs` regenerates the same signals, and many
more, and prints the measured values. [`figures/results.md`](figures/results.md)
holds every table it produces. The signals are synthesised from Tech 3341's and
Tech 3342's verbal definitions, as in `tests/ebu.rs`, not read from the EBU's
WAV files.

**The replica.** Figure 2 needs each interpolated point, and the engine
exposes only each sample's maximum. The example therefore rebuilds the
engine's interpolator (the same design code), and checks it against
`PeakState::tick` over a 17 kHz tone and 4000 samples of white noise at 4×,
8× and 16×. The largest difference is $2\times10^{-15}$ (Table R9). The 4× and
16× engine interpolators are obtained by designing for 96 kHz and 22.05 kHz.
The design depends only on the factor.

**Not run.** The cases that need recorded programmes were not run, because
their files are not in the repository:

- Tech 3341 cases 7 and 8;
- Tech 3342 cases 5 and 6;
- the ITU-R BS.2217 compliance set [10].

The "live meter" variants (Tech 3341 cases 11 and 14) were not run either.
Their file-based counterparts (10 and 13) exercise the same windows.

### 8.2 Results

At 48 kHz, stereo unless stated:

| Case | Signal | Expected | Measured |
|---|---|---|---|
| 3341 / 1 | 1 kHz, −23 dBFS, 20 s | M, S, I = −23.0 ±0.1 | −22.993 / −22.993 / −22.993 |
| 3341 / 2 | 1 kHz, −33 dBFS | −33.0 ±0.1 | −32.993 each |
| 3341 / 3 | −36 / −23 / −36 dBFS | I = −23.0 ±0.1 | −23.014 |
| 3341 / 4 | −72 / −36 / −23 / −36 / −72 | I = −23.0 ±0.1 | −23.014 |
| 3341 / 5 | −26 / −20 (20.1 s) / −26 | I = −23.0 ±0.1 | −22.979 |
| 3341 / 6 | 5.0 channels | I = −23.0 ±0.1 | −23.016 |
| 3341 / 9 | (1.34 s −20, 1.66 s −30) × 5 | S = −23.0 ±0.1 after 3 s | worst deviation 0.014 LU (polled every 10 ms) |
| 3341 / 10 | 3 s bursts, 20 offsets | Max S = −23.0 ±0.1 | worst deviation 0.007 LU |
| 3341 / 12 | (0.18 s −20, 0.22 s −30) × 25 | M = −23.0 ±0.1 after 1 s | worst deviation 0.040 LU |
| 3341 / 13 | 400 ms bursts, 20 offsets | Max M = −23.0 ±0.1 | worst deviation 0.006 LU |
| 3341 / 15–18 | fs/4, fs/6, fs/8 at 0.5 FFS | −6.0 +0.2/−0.4 dBTP | −6.021 … −6.020 |
| 3341 / 19 | fs/4, 1.41 FFS, 45° | +3.0 +0.2/−0.4 dBTP | +2.984 |
| 3341 / 20–23 | fs/6 + fs/4 burst, 4 offsets | 0.0 +0.2/−0.4 dBTP | +0.068, +0.091, +0.079, +0.056 |
| 3342 / 1 | −20 / −30 | LRA 10 ±1 | 10.000 |
| 3342 / 2 | −20 / −15 | LRA 5 ±1 | 5.000 |
| 3342 / 3 | −40 / −20 | LRA 20 ±1 | 20.000 |
| 3342 / 4 | −50 / −35 / −20 / −35 / −50 | LRA 15 ±1 | 15.000 |

**Across rates.** The 1 kHz −23 dBFS tone reads within 0.020 LU at 44.1, 48,
88.2, 96 and 192 kHz (Table R15). The true-peak cases 16–18 read −6.021 to
−6.020 dBTP at 44.1 kHz too (Table R10).

**Margins.** Every loudness result uses at most 40 % of its ±0.1 LU tolerance,
every LRA result a thousandth of its ±1 LU, and every true-peak result at most
half its +0.2 dB upper tolerance. The largest consumers are:

- **Case 12 (0.040 LU).** The momentary window is polled every 10 ms, so it sees every
  position of the 400 ms pattern. The generator (as in `tests/ebu.rs`) restarts each tone
  segment at phase 0, so every level step is also a phase discontinuity. The most likely cause
  is the broadband click this makes, and the K-weighting's response to it, landing in or out
  of the window. This was not isolated.
- **Every 1 kHz case (+0.007 LU).** The 1 kHz-versus-997 Hz offset of Section 4.4.
- **Cases 20–23 (up to +0.091 dB).** The test signal's own band-limiting ripple (Section 5.7).

---

## 9. Feature comparison

The reference commercial meter is Youlean Loudness Meter 2 (v2.5.15, September
2026), as documented in its manual v2.2.1 and its online documentation [32].
The table compares its feature set with NI Loudness Meter's:

- **implemented** — the engine computes it and the plug-in exposes it;
- **planned** — on the roadmap, not in this release;
- **out of scope** — deliberately not offered.

The plug-in's editor is being built alongside this paper, so user-interface
features are described at feature level only.

| Feature (reference meter) | NI Loudness Meter | Notes |
|---|---|---|
| Momentary, short-term, integrated loudness | implemented | §4.6; 10 ms update |
| Loudness range (LRA) | implemented | §4.7, §6.5 |
| True peak max | implemented | 8× + crest at 44.1/48 kHz, §5 |
| Sample peak | implemented | `Meter::sample_peak_max` |
| PLR | implemented | §4.8 |
| PSR ("Dynamics") | implemented | §4.8; not standardised |
| Max M, Max S | implemented | exact to 10 ms, §6.4 |
| Per-channel true peak | implemented | `channel_true_peak[_max]` |
| History graph | implemented | 100 ms ticks; spans 10 s to whole measurement |
| Distribution view | implemented | from the same block data |
| Target presets with normalisation preview | implemented | 18 targets, §7 |
| EBU +9 / EBU +18 scales | implemented | Tech 3341 §2.7; plus a wide scale |
| LUFS / LU (relative) display | implemented | relative to the selected target |
| Measure while playing / reset on play | implemented | §6.8 |
| Dual mono | implemented | §6.9 |
| Mono, stereo, 5.1, 7.1 layouts | implemented | weights per §4.5; up to 16 channels in the engine |
| File drag-and-drop analysis | planned | |
| Export reports (PDF/CSV etc.) | planned | |
| Recalculate a selection of the history | planned | needs stored per-hop blocks over the selection |
| Time-code history mode | planned | needs the host's timeline position |
| Dialogue-gated loudness and LRA | out of scope | needs a speech classifier, §7.2 |
| Standalone application | out of scope | plug-in only |
| Command-line tool | out of scope | |

---

## 10. Limitations and future work

### 10.1 Findings in the engine

The following were found while writing this paper. None made a conformance
case fail. Each is kept here as found, with how it was resolved; line numbers
refer to the engine as it was reviewed.

**E1 — The K-weighting's high-pass gain depends on the rate.**
`src/kweight.rs` keeps the printed numerator $1, -2, 1$ at every rate
(lines 57–64). The pass-band gain is then $a_0 = 1 + K/Q + K^2$, which varies
with the rate. Against the 48 kHz curve this gives (Table R4):

| Rate | Error |
|---|---|
| 44.1 kHz | +0.004 dB |
| 96 kHz | −0.022 dB |
| 192 kHz | −0.032 dB |
| 384 kHz | −0.038 dB |

It shows in Table R15 as a spread of 0.029 LU across rates. Scaling the
numerator by $a_0(48\,\mathrm{kHz})/a_0(f_s)$ would bring the cascade within
0.006 dB at every rate (Section 4.3). The module's own test allows 0.05 dB, so
it passes.

*Resolved:* the numerator is now scaled by $a_0(48\,\mathrm{kHz})/a_0(f_s)$,
which leaves the printed coefficients at 48 kHz unchanged; a test holds the
high pass's 1 kHz gain within 0.006 dB of 48 kHz from 22.05 to 384 kHz.

**E2 — The histogram's error bound is overstated.** `src/histogram.rs`, lines
21–23, says the gate-boundary approximation moves the result "never by more
than 0.005 LU". The bound holds for the *gate*, not for the result. The
measured difference against the literal algorithm reaches 0.016 LU on random
programmes, and 0.50 LU on a constructed case where the literal algorithm is
itself discontinuous (Section 6.5, Table R18).

*Resolved:* the comment now states the measured figure and the constructed
case.

**E3 — A comment says "100 ms sub-blocks".** `src/meter.rs`, line 6, describes
the sub-blocks as 100 ms; they are 10 ms (`SUBBLOCKS_PER_SECOND` = 100).
*Resolved.*

**E4 — The 100 ms-grid example in `src/meter.rs` understates the worst case.**
Lines 19–21 quote a Max M under-read of 0.22 LU for a 100 ms grid. That is
correct for a 20 ms offset, but the worst case is 0.58 LU (a 50 ms offset), and
0.45 LU occurs within Tech 3341 case 13's own offsets (Table R13). The design
decision is right; the justification is understated. *Resolved:* the comment
gives the 0.58 LU worst case.

**E5 — The f64 rationale in `src/kweight.rs` is imprecise.** Lines 17–19 say
the 48 kHz poles are "0.995 from the unit circle". They are *at radius* 0.995,
0.005 from it. They also say "a 32-bit state would add audible noise". The
measured f32 error is at most 0.002 LU at 48 kHz, 0.012 LU at 192 kHz and
0.25 LU at 384 kHz (Table R5). The choice is sound; the claim should be stated
as a measurement error at high rates. *Resolved:* the comment now says this.

**E6 — The R 128 s1 tolerance.** `src/targets.rs`, line 64, gives "EBU R128 s1
(short-form)" ±0.5 LU. R 128 s1 itself states a QC tolerance of ±0.2 LU for
the programme loudness, and +0.2 LU for the maximum short-term loudness [7,
§b and §d]. The ±0.5 LU of R 128 [2] is not restated in s1.

*Resolved:* R 128-2023 sets ±0.5 LU in its summary and grants ±0.2 LU on top
"to take account of measurement errors" in QC; s1 is its supplement and does
not replace the programme tolerance. Both targets therefore keep ±0.5 LU. What
was missing is s1's own +0.2 LU on its −18 LUFS short-term limit: the meter now
flags Max S only above −17.8 LUFS (`SHORT_TERM_TOLERANCE`).

**E7 — Spotify Loud's raise is modelled as peak-capped.** `src/targets.rs`,
line 76, marks "Spotify Loud" (−11 LUFS, −2 dBTP) as raising quiet tracks only
up to its true-peak limit. Spotify's own page states that the Loud level is set
"regardless of maximum True Peak", with a limiter (engaging at −1 dB sample
value, 5 ms attack, 100 ms release) protecting the output [29]. The preview
therefore under-states the gain Spotify Loud applies to a quiet, peaky master.
This was verified from the page as surfaced by a web search on 2026-12-17, not
from a full read.

*Resolved:* a target now says whether it raises with a limiter
(`Target::limiter`, set for Spotify Loud). Its preview applies the whole gain
and reports the true peak after it as held at the ceiling.

### 10.2 A senior engineering review

After the engine and the plugin were written, they were reviewed by a senior
DSP engineer against this question: *what concrete implementation issues could
there be, and do we need anti-aliasing, oversampling or any other method?* The
review measured rather than reasoned wherever it could, with throwaway programs
against `ni-loudness`. Every finding below was mitigated, and each mitigation is
held by a test that fails without it.

**Verdict.** The measurement itself was sound: per-rate K-weighting in double
precision, an 8× Kaiser interpolator with crest refinement, block-size
independence (blocks of 1 and of 8192 samples agree to 5e-15), no drift over
three hours (108 000 hops, 10 800.000000 s; −22.99999 LUFS for a −23 tone), and
every Tech 3341/3342 case. Its defects were in **state**: what happens around
the signal -- a bad sample, a reset, a pause, a bypass -- not to it.

| | Finding | Measured | Mitigation |
|---|---|---|---|
| C1 | One NaN or infinity broke the meter for good | M and S −∞ forever; I frozen at its last value; TP +∞ | A sample that is not a number is read as silence and counted; the count is shown; a filter state that is not a number restarts |
| M1 | A reset cleared the interpolator, so the next sample was a step from zero | −1 dBFS sine reset on its crest: TP max +0.13 dBTP, 1.1 dB false over | A reset clears the measurement, not the filters; only a new rate or layout starts them cold, and then the first 64 interpolated points are not trusted |
| M2 | A pause froze the filters, splicing the audio after it onto the audio before | stop on a crest, resume on a trough: TP max −6.02 → −3.87 dBTP | Unmeasured blocks still run through both filters; a bypass is a pause that is no transport change |
| M3 | The 64-tap dot product was one serial chain | 142 ns/sample/channel at 48 kHz, 98 % of the cost | Eight independent accumulators and the crest fitted only at local maxima: about twice as fast, identical to 1e-13 dB |
| m1 | The high pass's gain moved with the rate | −0.017 dB at 96 kHz at 997 Hz | Numerator normalised (E1 above) |
| m2 | The gate decided its boundary bin by the bin's centre | up to 0.091 LU (I) and 0.34 LU (LRA) on short programmes | The first hour's blocks are kept one by one and the cut bin is decided exactly; Tech 3342's gates count a block *at* the gate |
| m3 | The sample peak could exceed the true peak | the last 32 samples waited for the next block | The sample's own magnitude always counts |
| m4 | A late frame could wipe the first hops of a new measurement | race between the 100 Hz frame and the history ring | Epochs compared in serial arithmetic: only a newer one starts the history over |
| m5 | The window repainted and rescanned the history every frame | up to 864 000 hops a frame | A pyramid of maxima and running distribution counts; repaint only on change. A day of history draws in under 50 ms, its single over found |
| m6 | An export or a freeze was added onto what came before | -- | An offline render starting is a reset |

**Anti-aliasing, oversampling and the rest.** The review's answer, by
technique:

- **Oversampling, for true peak: needed, and done right.** BS.1770 Annex 2
  defines true peak by oversampling. 8× (to at least 352.8 kHz) with the
  parabolic crest reads in-band multitones within −0.003/+0.0014 dB, and the
  parabola never over-reads by more than 0.001 dB. 4× with the parabola would do
  (≤ 0.03 dB); 8× is kept because accuracy is this meter's point and M3 paid
  for it.
- **Oversampling, for loudness: not needed.** A mean square of a band-limited
  signal is exact at its own rate (Parseval); nothing nonlinear precedes it.
- **Anti-aliasing: not needed.** Nothing nonlinear writes audio: the plugin
  passes its input bit for bit. The interpolator's own anti-imaging (a Kaiser
  window, β = 8, about 80 dB) is all there is and enough: a 0 dBFS square reads
  +2.18 dBTP, a hard-clipped sine +1.14 dBTP -- real inter-sample overs.
- **Dither: not needed.** There is no requantised output.
- **DC blocking: must not be added.** A converter reproduces DC, so a true
  peak with DC removed would under-read; loudness already rejects DC in the
  38 Hz high pass.
- **Denormals: handled.** Flush-to-zero around every block (FPCR on arm64,
  MXCSR on x86, both covering double precision) and a flush of decayed filter
  states below 1e-30.
- **Precision: keep double.** See Section 4 and Table R5.
- **Smoothing or ballistics: none.** M and S are rectangular windows by
  definition (Tech 3341); a decay drawn on top would show a peak that is not
  in the signal.
- **Latency: zero, correctly.** The meter neither alters nor delays audio.
- **Input sanitisation and filter continuity: were missing** -- C1, M1, M2.

Two observations were left as they are, and documented. Above 20 kHz at 44.1
and 48 kHz the interpolator's transition band reads up to 0.6 dB low, and at
192 kHz content above 40 kHz up to 0.2 dB low (Section 10.3). And Live hands
every track to a plugin as stereo, so **Dual mono** only matters in hosts with
mono tracks.

### 10.3 Limitations of the measurement and the meter

- **BS.1770 is a programme-loudness estimator, not a perception model** (Section 3.3).
  Narrow-band material, extreme playback levels and isolated short events are where it is
  least reliable.
- **Object-based audio** (BS.1770-5 Annex 4) is not supported. Neither are height-weighted
  layouts beyond weight 1.0, which is correct for BS.2051's heights. The 60° (M±060)
  positions of layout 9+10+3 have no `Speaker` entry.
- **No dialogue gating** (Section 7.2).
- **The true-peak pass band ends at about 20.35 kHz at 44.1 kHz.** Content between that and
  Nyquist reads low (0.73 dB at 21 kHz). Mastered content rarely has significant energy
  there, but synthetic test signals can.
- **Inter-sample peaks arrive 32 samples late,** and a stream that stops dead never reports
  those of its last 32 samples (Section 6.6). The samples themselves are counted at once
  (review finding m3), so the true peak is never below the sample peak.
- **The verification used synthesised signals** (Section 8.1).

### 10.4 Future work

- Run the EBU and ITU-R BS.2217 file-based test sets in CI.
- Store per-hop block energies, bounded by span, to support "recalculate selection" and
  file export.
- Add BS.1770-5 Annex 4 object-based measurement.
- Evaluate a dialogue classifier for the excluded targets.
- The true-peak interpolator could halve its cost again: 4× with the crest refinement
  measures within 0.03 dB on in-band multitones (finding M3), or a half-band cascade.
- Live's transport during count-in and pre-roll is unverified (finding n3).

---

## 11. Conclusion

The BS.1770 / R 128 measurement is short to state: two biquads, a mean square,
a log, and two gates. Its correct implementation in a real-time plug-in turns
on details the standards leave open.

- **The K-weighting must be designed for the host's rate.** Re-using the printed 48 kHz
  coefficients costs 0.2 LU at 44.1 kHz and almost 1 LU at 96 kHz.
- **The sliding windows' maxima need a grid much finer than the 100 ms gating hop.**
- **Gating over an unbounded programme needs a bounded structure.** An energy-summing
  histogram gives exact means and an error no larger than the gate's own sensitivity.
- **True peak at the Recommendation's 4× minimum under-reads high-frequency content by
  half a dB.** 8× with parabolic crest refinement reads to within a few thousandths of a dB
  for little more cost.

NI Loudness Meter's engine implements each of these and passes every
synthesisable EBU conformance case with most of its tolerance unused. Section
10 states what it does not yet do, and seven inaccuracies its maintainers
should correct.

---

## Appendix A. Reproducing the measurements

From the repository root:

```sh
. scripts/rust-env.sh
cargo test -p ni-loudness --release                               # 50 tests
cargo run  -p ni-loudness --release --example paper_figures \
    > papers/loudness-measurement/figures/data.csv                # about 15 s
python3 papers/loudness-measurement/figures/plot.py              # figures + results.md
```

`plot.py` uses the Python standard library only. Table R19's timings depend on
the machine; every other number is deterministic.

## Appendix B. Code map

| Paper section | Code |
|---|---|
| 4.1–4.3 K-weighting | `src/kweight.rs`: `Biquad::shelf`, `Biquad::highpass`, `KState::tick` |
| 4.4 −0.691, `lufs` | `src/histogram.rs`: `OFFSET`, `lufs`, `energy` |
| 4.5 weights | `src/layout.rs`: `Speaker::weight`; `Meter::set_weights` |
| 4.6 M, S, I | `src/meter.rs`: `Meter::close`, `Meter::window`; `src/histogram.rs`: `Histogram::gated_mean` |
| 4.7 LRA | `src/histogram.rs`: `Histogram::percentiles`; `src/meter.rs`: `RANGE_*` |
| 4.8 PLR, PSR | `src/meter.rs`: `Meter::plr`, `Meter::psr`, `Meter::true_peak_short_term` |
| 5 true peak | `src/truepeak.rs`: `factor`, `Interpolator::new`, `crest`, `PeakState::tick` |
| 6.4 sub-blocks | `src/meter.rs`: `SUBBLOCKS_PER_SECOND`, `HOP`, `MOMENTARY`, `SHORT_TERM` |
| 6.7 real time | `tests/no_alloc.rs` |
| 6.8 transport | `src/meter.rs`: `Meter::begin_block`, `Transport` |
| 7 targets | `src/targets.rs`: `TARGETS`, `Target::normalise` |
| 8 conformance | `tests/ebu.rs`; `examples/paper_figures.rs` |

## Appendix C. Licence and sources

The text is © 2026 Torben Gräber. The example program and `plot.py` are
GPL-3.0-or-later, like the rest of the repository. They use only the Rust and
Python standard libraries and `ni-loudness`.

The standards were read from their published texts (Section References). No
code was taken from any other meter. The K-weighting prototype parameters are
the published values of libebur128 and pyloudnorm, cited as such. The
reference commercial meter was studied only through its manual and public
documentation.

---

## References

Numbers in brackets refer to this list. [references.md](references.md) says how
each entry was verified. † in the text marks a statement whose source was not
read in full.

1. ITU-R, Recommendation BS.1770-5, *Algorithms to measure audio programme loudness and true-peak audio level*, 11/2023.
2. EBU, Recommendation R 128, *Loudness normalisation and permitted maximum level of audio signals*, version 5, November 2023.
3. EBU, Tech 3341, *Loudness Metering: 'EBU Mode' metering to supplement loudness normalisation*, 2023.
4. EBU, Tech 3342, *Loudness Range: a measure to supplement loudness normalisation*, 2023.
5. EBU, Tech 3343, *Guidelines for production of programmes in accordance with EBU R 128*, November 2023.
6. EBU, Tech 3344, *Guidelines for distribution and reproduction in accordance with EBU R 128*, July 2016.
7. EBU, R 128 s1, *Loudness parameters for short-form content*, August 2020 (first published November 2014).
8. EBU, R 128 s2, *Loudness in streaming*, 2023.
9. ATSC, A/85:2013, *Techniques for establishing and maintaining audio loudness for digital television*, 12 March 2013, Corrigendum No. 1, 11 February 2021.
10. ITU-R, Report BS.2217, *Compliance material for Recommendation ITU-R BS.1770*.
11. ITU-R, Report BS.2434-0, *Loudness in Internet delivery of broadcast-originated soundtracks*, 10/2018.
12. G. A. Soulodre, "Evaluation of objective loudness meters," AES 116th Convention, Berlin, preprint 6161, 2004.
13. E. Benjamin, "Preferred listening levels and acceptance windows for dialog reproduction in the domestic environment," AES 117th Convention, preprint 6233, 2004.
14. E. Skovenborg, T. Lund, "Loudness descriptors to characterize wide loudness-range material," AES 127th Convention, paper 7948, 2009.
15. E. Skovenborg, "Loudness Range (LRA) – design and evaluation," AES 132nd Convention, paper 8616, 2012.
16. T. Lund, "Stop counting samples," AES 121st Convention, San Francisco, paper 6972, 2006.
17. E. Vickers, "The loudness war: background, speculation and recommendations," AES 129th Convention, San Francisco, paper 8175, 2010.
18. B. Katz, "Integrated approach to metering, monitoring, and leveling practices, Part 1," *J. Audio Eng. Soc.*, 2000.
19. H. A. Chinn, D. K. Gannett, R. M. Morris, "A new standard volume indicator and reference level," *Proc. IRE*, 1940.
20. IEC 60268-10, *Sound system equipment – Part 10: Peak programme level meters*.
21. H. Fletcher, W. A. Munson, "Loudness, its definition, measurement and calculation," *J. Acoust. Soc. Am.*, 1933.
22. S. S. Stevens, "A scale for the measurement of a psychological magnitude: loudness," *Psychological Review*, 1936.
23. ISO 226, *Acoustics – Normal equal-loudness-level contours*.
24. ISO 532-1:2017, *Acoustics – Methods for calculating loudness – Part 1: Zwicker method*.
25. ISO 532-2:2017, *Acoustics – Methods for calculating loudness – Part 2: Moore-Glasberg method*.
26. E. Zwicker, H. Fastl, *Psychoacoustics: Facts and Models*, Springer.
27. B. C. J. Moore, B. R. Glasberg, T. Baer, "A model for the prediction of thresholds, loudness, and partial loudness," *J. Audio Eng. Soc.*, 1997.
28. United States, Public Law 111-311, *Commercial Advertisement Loudness Mitigation (CALM) Act*, 15 December 2010; FCC, *Implementation of the CALM Act*, Report and Order FCC 11-182, 13 December 2011.
29. Spotify, "Loudness normalization," Spotify for Artists support article.
30. Apple, Apple Podcasts audio requirements.
31. AES, Technical Documents TD1004.1.15-10 (2015) and TD1008 (2021), loudness guidelines for streaming and network file playback.
32. Youlean, *Youlean Loudness Meter 2* user manual v2.2.1 and online documentation (product v2.5.15).
33. J. Holzmann et al., libebur128 (software library).
34. C. J. Steinmetz, J. D. Reiss, pyloudnorm (software library).
35. Netflix, *Netflix Sound Mix Specifications & Best Practices* (partner help centre).
36. S. G. Norcross, M. C. Lavoie, on the treatment of the LFE channel in loudness measurement, AES 127th Convention, paper 7829, 2009.
37. R. Bristow-Johnson, "Cookbook formulae for audio EQ biquad filter coefficients."
38. J. F. Kaiser, "Nonrecursive digital filter design using the I0-sinh window function," *Proc. IEEE ISCAS*, 1974.
39. ITU-R, Recommendation BS.468, *Measurement of audio-frequency noise voltage level in sound broadcasting*.
40. ITU-R, Recommendation BS.1771, *Requirements for loudness and true-peak indicating meters*.
41. ITU-R, Recommendation BS.2051, *Advanced sound system for programme production*.
42. R. Bencina, "Real-time audio programming 101: time waits for nothing," 2011.
43. L. de Soras, "Denormal numbers in floating point signal processing applications," 2002.

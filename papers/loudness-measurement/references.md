# References: annotated

The bibliography of [Loudness Measurement in Practice](paper.md), with the
numbers the paper cites them by.

The entries were checked on 2026-12-17. Each note says how much of the source
was read:

- **primary text:** the document itself was read (the full text of every standard below
  was extracted from the publisher's PDF), and every number the paper quotes from it was
  checked against that text.
- **metadata:** the title, venue, year and number were confirmed from the publisher's index
  or catalogue, but the paper itself was not read. The paper cites the entry only for what
  that record, or a primary text that cites it, states.
- **secondary:** what the paper says comes from another document that cites this one (named
  in the note).
- **unverified:** cited from general knowledge. Details such as volume, pages or exact
  wording were not checked. The paper marks statements resting on these entries with †.

---

## Standards and recommendations

**[1]** ITU-R, Recommendation BS.1770-5, *Algorithms to measure audio programme loudness and true-peak audio level*, 11/2023. Revision history 2006–2007–2011–2012–2015–2023.
- Primary text.
- Checked against it:
  - the K-weighting coefficients (Tables 1 and 2);
  - Eqs. (1), (2) and (7);
  - the −0.691 note;
  - the 400 ms / 75 % gating blocks and the −70 LKFS and −10 LU gates with strict ">";
  - the channel weights (Tables 4 and 5);
  - the true-peak Annex 2 (the 48-tap example filter and the under-read table);
  - Attachment 1 to Annex 1 (the subjective tests, the correlations r = 0.982, 0.979, 0.985,
    0.980 and 0.977, and the 4 dB → 1.5 dB surround-weight note).
- The text does not say which revision introduced which annex. The paper's statements on that
  are marked †.

**[2]** EBU, Recommendation R 128, *Loudness normalisation and permitted maximum level of audio signals*, version 5, November 2023.
- Primary text.
- Checked: −23.0 LUFS; ±0.5 LU (±1.0 LU for live); −1 dBTP.
- The document history: first published February 2010; V2 August 2011 (relative gate −8 → −10 LU); V3 June 2014 (tolerance ±0.5 LU); V4 2020; V5 2023.

**[3]** EBU, Tech 3341, *Loudness Metering: 'EBU Mode' metering to supplement loudness normalisation*, 2023.
- Primary text.
- Checked: the M (0.4 s), S (3 s) and I definitions and update rates; Max M and Max S; the
  60 s LRA-stability indication; the EBU +9 and +18 scales; LU/LUFS; the −18 dBFS calibration
  note and the 1 kHz warning.
- Checked: minimum-requirement cases 1–23 with their expected values and tolerances.

**[4]** EBU, Tech 3342, *Loudness Range: a measure to supplement loudness normalisation*, 2023.
- Primary text.
- Checked: the LRA definition (3 s short-term at ≥ 10 Hz, −70 LUFS absolute and −20 LU
  relative gates, 10th–95th percentiles); the MATLAB reference (with its ≥ comparisons and
  nearest-rank indices); cases 1–6.

**[5]** EBU, Tech 3343, *Guidelines for production of programmes in accordance with EBU R 128*, November 2023.
- Primary text, partly read: the passages on PLR as a measure of micro-dynamics.

**[6]** EBU, Tech 3344, *Guidelines for distribution and reproduction in accordance with EBU R 128*, July 2016.
- Primary text, partly read: the recommendation to limit to −2 dBTP before lossy encoders.

**[7]** EBU, R 128 s1, *Loudness parameters for short-form content*, August 2020 (first published November 2014).
- Primary text.
- Checked: −23.0 LUFS with a ±0.2 LU QC tolerance; maximum short-term loudness −18.0 LUFS
  (+0.2 LU QC tolerance); −1 dBTP.

**[8]** EBU, R 128 s2, *Loudness in streaming*, 2023.
- Primary text.
- Checked: the definition of PLR, and the −20 to −16 LUFS distribution range.

**[9]** ATSC, A/85:2013, *Techniques for establishing and maintaining audio loudness for digital television*, 12 March 2013, with Corrigendum No. 1 of 11 February 2021.
- Primary text.
- Checked: −24 LKFS target; "variations of up to approximately ±2 dB"; true peak below
  −2 dB TP; dialogue (anchor element) measurement.
- A 2026 edition PDF was also collected in the research pass but was not used for the
  paper's numbers.

**[10]** ITU-R, Report BS.2217, *Compliance material for Recommendation ITU-R BS.1770*.
- Primary text available, not used for measurements: the test files were not available.

**[11]** ITU-R, Report BS.2434-0, *Loudness in Internet delivery of broadcast-originated soundtracks*, 10/2018.
- Primary text.
- Source for the ARIB TR-B32 and OP-59 values (Tables 1 and 2), for A/85's anchor-element
  rules, and for the existence of ASWG-R001 v1.10.
- ARIB TR-B32 and OP-59 themselves were not read.

## Literature

**[12]** G. A. Soulodre, "Evaluation of objective loudness meters," AES 116th Convention, Berlin, preprint 6161, May 2004.
- Secondary: as described in BS.1770-5 Annex 1, Attachment 1 [1].

**[13]** E. Benjamin, "Preferred listening levels and acceptance windows for dialog reproduction in the domestic environment," AES 117th Convention, San Francisco, preprint 6233, October 2004.
- Secondary: cited by [1] for the 60 dBA reference level.

**[14]** E. Skovenborg, T. Lund, "Loudness descriptors to characterize wide loudness-range material," AES 127th Convention, paper 7948, 2009.
- Secondary: cited by Tech 3342 [4] as the origin of LRA.

**[15]** E. Skovenborg, "Loudness Range (LRA) – design and evaluation," AES 132nd Convention, paper 8616, 2012.
- Secondary: Tech 3342's further reading.

**[16]** T. Lund, "Stop counting samples," AES 121st Convention, San Francisco, 5–8 October 2006, Convention Paper 6972.
- Metadata (AES E-Library entry 13806 and the convention's session list, P20-5).
- Cited for the inter-sample-peak problem in mastered material.

**[17]** E. Vickers, "The loudness war: background, speculation and recommendations," AES 129th Convention, San Francisco, 4–7 November 2010, Convention Paper 8175.
- Metadata and abstract (AES E-Library entry 15598).
- Cited for the history, the listening-fatigue and sales arguments, and the game-theory
  framing, as its abstract states them.

**[18]** B. Katz, "Integrated approach to metering, monitoring, and leveling practices, Part 1: two-channel metering," *J. Audio Eng. Soc.*, 2000.
- Metadata in part: the AES E-Library record (elib 12049) and its abstract.
- The volume, issue (believed to be 48(9)) and pages were not confirmed.
- The K-20/14/12 and 83 dB SPL details are unverified.

**[19]** H. A. Chinn, D. K. Gannett, R. M. Morris, "A new standard volume indicator and reference level," *Proc. IRE*, vol. 28, no. 1, 1940.
- Unverified. The ballistics quoted are from general knowledge.

**[20]** IEC 60268-10, *Sound system equipment – Part 10: Peak programme level meters*.
- Unverified (edition and details not checked).

**[21]** H. Fletcher, W. A. Munson, "Loudness, its definition, measurement and calculation," *J. Acoust. Soc. Am.*, vol. 5, 1933.
- Unverified.

**[22]** S. S. Stevens, "A scale for the measurement of a psychological magnitude: loudness," *Psychological Review*, vol. 43, 1936.
- Unverified.

**[23]** ISO 226, *Acoustics – Normal equal-loudness-level contours* (2003; revised 2023).
- Unverified.

**[24]** ISO 532-1:2017, *Acoustics – Methods for calculating loudness – Part 1: Zwicker method*.
- Metadata (ISO catalogue page, standard 63077; confirmed current in 2022).

**[25]** ISO 532-2:2017, *Acoustics – Methods for calculating loudness – Part 2: Moore-Glasberg method*.
- Metadata (title from a listing of related standards). The method's description is
  secondary.

**[26]** E. Zwicker, H. Fastl, *Psychoacoustics: Facts and Models*, Springer (several editions).
- Unverified.

**[27]** B. C. J. Moore, B. R. Glasberg, T. Baer, "A model for the prediction of thresholds, loudness, and partial loudness," *J. Audio Eng. Soc.*, vol. 45, no. 4, 1997.
- Unverified.

## Law, services and products

**[28]** United States, Public Law 111-311, *Commercial Advertisement Loudness Mitigation (CALM) Act*, signed 15 December 2010 (47 U.S.C. § 621). FCC Report and Order FCC 11-182, adopted 13 December 2011, rules effective 13 December 2012.
- Metadata: govinfo.gov / congress.gov listing of the Public Law, and the Federal Register
  summary of the FCC rulemaking.

**[29]** Spotify, "Loudness normalization," Spotify for Artists support article. <https://support.spotify.com/artists/article/loudness-normalization/>
- Primary text, as surfaced by a web search on 2026-12-17 and in the research pass.
- Checked: −14 LUFS (ITU 1770); Loud −11, Quiet −19; Loud is set "regardless of maximum
  True Peak"; limiter at −1 dB sample value, 5 ms attack, 100 ms decay; keep loud masters
  below −2 dBTP. Regional copies of the page differ (one says −1 dBTP).

**[30]** Apple, Apple Podcasts audio requirements.
- Secondary: −16 LUFS ±1 dB and −1 dBTP, as recorded in the research summary. Not re-read for
  this paper.

**[31]** AES, TD1004.1.15-10 (2015), *Recommendation for loudness of audio streaming and network file playback*, and TD1008 (2021), its successor.
- Secondary: −16 to −20 LUFS (TD1004); speech −18, music −16 LUFS (TD1008), as recorded in
  the research summary. Not read.

**[32]** Youlean, *Youlean Loudness Meter 2* user manual v2.2.1, and the online documentation pages (product v2.5.15, September 2026).
- Primary text (vendor documentation), read in the research pass.
- The source of the feature inventory in Section 9.

**[33]** J. Holzmann et al., libebur128, software library.
- Secondary. The K-weighting prototype parameters are the published constants as used in
  `src/kweight.rs`; the library's source was not re-read for this paper.

**[34]** C. J. Steinmetz, J. D. Reiss, pyloudnorm, software library.
- Secondary, as [33].

**[35]** Netflix, *Netflix Sound Mix Specifications & Best Practices*, partner help centre.
- Secondary: −27 LKFS ±2 LU dialogue-gated, −2 dBTP, as recorded in the research summary.

**[36]** S. G. Norcross, M. C. Lavoie, AES 127th Convention, paper 7829, 2009, on the LFE channel in loudness measurement.
- Secondary (research summary). The title was not confirmed.

**[37]** R. Bristow-Johnson, "Cookbook formulae for audio EQ biquad filter coefficients."
- Grey literature, unverified. Cited only for the symmetric shelf form.

**[38]** J. F. Kaiser, "Nonrecursive digital filter design using the I0-sinh window function," *Proc. IEEE Int. Symp. Circuits and Systems*, 1974.
- Unverified (the companion paper cites Kaiser and Schafer 1980 for the same window).

**[39]** ITU-R, Recommendation BS.468, *Measurement of audio-frequency noise voltage level in sound broadcasting*.
- Unverified. Cited only as the origin of the M-weighting.

**[40]** ITU-R, Recommendation BS.1771, *Requirements for loudness and true-peak indicating meters*.
- Secondary: as cited by Tech 3341 [3].

**[41]** ITU-R, Recommendation BS.2051, *Advanced sound system for programme production*.
- Secondary: the loudspeaker labels and layouts as reproduced in BS.1770-5 Table 5 [1].

**[42]** R. Bencina, "Real-time audio programming 101: time waits for nothing," blog post, 5 July 2011. <http://www.rossbencina.com/code/real-time-audio-programming-101-time-waits-for-nothing>
- Grey literature. The same entry as in the companion paper.

**[43]** L. de Soras, "Denormal numbers in floating point signal processing applications," technical note, 2002. <http://ldesoras.free.fr/doc/articles/denormal-en.pdf>
- Grey literature. The same entry as in the companion paper.

---

## Unverified statements in the paper, collected

For a reviewer, every statement marked † in the paper rests on one of:

- **Instrument history:** the VU meter's date and ballistics [19]; the PPM's standardisation
  [20]; Leq(M) and its use by Dolby [39].
- **The K-System's figures** [18].
- **Psychoacoustics:** the equal-loudness contours, the sone and its 10-phon rule, and
  temporal-integration times [21–23, 26, 27].
- **BS.1770 revisions:** which revision introduced gating (believed to be BS.1770-2, 2011) and
  Annex 3 (believed to be BS.1770-4, 2015).
- **PSR's origin** in mastering tools.
- **Netflix's specification** [35].
- **The streaming references** marked "U" in Section 7.

// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * Every number and word NI Sound Analysis puts on screen, as plain functions:
 * the readouts, the crosshair, the problem list and what a problem means.
 * The things in the window that can be WRONG rather than merely ugly, so
 * tests/ui/sound-analysis_format.cpp holds them on their own.
 *
 * An absent reading (minus infinity, or not a number) is a dash, never a
 * stale number and never "-inf". Negative numbers carry the minus sign, not
 * a hyphen, where the spectrogram's readouts do (its crosshair); the
 * loudness readouts are the kit's (LoudnessScale.h), as NI Loudness Meter
 * writes them.
 */
#pragma once

#include "Model.h"

#include <juce_core/juce_core.h>

namespace ni::sound_analysis::format
{

/* THE DETECTORS' DEFAULTS, as the manual states them: the named constants of
 * engines/sound-analysis (sa-core's detect.rs). The engine owns the rules;
 * these are what an explanation tells the reader. */
namespace rule
{
inline constexpr double truePeakCriticalDbtp = 0.0;
inline constexpr double clipLevel = 0.999;
inline constexpr int clipRun = 3;
inline constexpr double loudnessHoldS = 3.0;
inline constexpr double shortTermSlackLu = 2.0;
inline constexpr double integratedAfterS = 10.0;
inline constexpr double maskingWithinDb = 6.0;
inline constexpr double maskingFloorDb = -50.0;
inline constexpr double maskingHoldS = 1.0;
inline constexpr double lowEndHz = 120.0;
inline constexpr double lowEndExcessDb = 6.0;
inline constexpr double lowEndHoldS = 3.0;
inline constexpr double resonanceDb = 12.0;
inline constexpr double resonanceHoldS = 2.0;
inline constexpr double phaseBelow = -0.3;
inline constexpr double phaseCritical = -0.7;
inline constexpr double phaseHoldS = 1.0;
inline constexpr double monoDropLu = 3.0;
inline constexpr double monoHoldS = 3.0;
inline constexpr double dcDbfs = -60.0;
inline constexpr double silenceDbfs = -70.0;
inline constexpr double silenceHoldS = 2.0;
inline constexpr double dropoutFromDbfs = -40.0;
inline constexpr double dropoutMs = 5.0;
} // namespace rule

/* "—". */
juce::String dash();

/* -12.3 LUFS, or a dash. */
juce::String lufs (double);
/* 6.1 LU, or a dash. */
juce::String lu (double);
/* -0.4 dBTP / dBFS, or a dash. */
juce::String peak (double db, const char* unit);
/* A level without its unit, one decimal ("-18.2"), or a dash: the tiles'
 * mini readouts, whose keys (M, S, TP) say what it is. */
juce::String compact (double);
/* "+0.82", "−0.31", or a dash. */
juce::String correlation (double);
/* "48 kHz", "44.1 kHz"; a dash for 0. */
juce::String sampleRate (std::uint32_t hz);

/* Seconds on the session clock as m:ss.s ("1:02.3"). */
juce::String clock (double seconds);

/* A level byte as dBFS: byte 0 is at or below the floor, -infinity. */
double dbForLevel (int level);
/* "−32.1 dB", "< −96 dB". */
juce::String readLevel (int level);
/* "now", "−1.23 s": how far left of the newest column. */
juce::String readAge (int columns);
/* The centre of band `band`, or a dash. */
juce::String readFrequency (const std::vector<float>& hz, int band);

/* "60–120 Hz", "1.2–2.4 kHz", "100 Hz"; empty when there is no range. */
juce::String frequencyRange (float lo, float hi);

/* "True-peak over", "Masking"... */
juce::String kindName (Kind);
juce::String severityName (Severity);
/* The value that fired, in the kind's unit. */
juce::String value (const Problem&);

/* What fired and why, in a sentence or two: the measured value, the rule
 * and its threshold. `who` names the channel(s), "Kick" or "Kick and Bass". */
juce::String explain (const Problem&, const juce::String& who, double ceiling, const Target&);

} // namespace ni::sound_analysis::format

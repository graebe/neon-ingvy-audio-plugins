// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * What NI Sound Analysis's window asks of its engine: the C ABI of
 * docs/adr/0009 (sa_capi.h), as plain C++.
 *
 * THE WINDOW AND EVERY VIEW DEPEND ON THIS AND ON NOTHING ELSE. Two models
 * stand behind it: EngineModel over the real engine (the application's, and
 * the smoke test's), and FakeModel, deterministic synthetic channels for the
 * tests, the snapshots and `--demo`. So no test needs a bus, a Live or the
 * Rust, and the app cannot tell which one it runs on.
 *
 * MESSAGE THREAD ONLY, as the ABI's take/set calls are. A `take` drains: what
 * it returns is gone from the model, so the window keeps what it needs (the
 * history, the problems) itself. Channels are the watched slots, in the order
 * they were last given to setWatched, counted from 0.
 *
 * Every level is a number in LUFS, LU, dBTP or dBFS; a reading that does not
 * exist yet is minus infinity, and a view shows it as a dash.
 */
#pragma once

#include "LoudnessScale.h"

#include <juce_core/juce_core.h>

#include <cstdint>
#include <vector>

namespace ni::sound_analysis
{

using ni::ui::loudness::none;

/* Listen-In's buses: slots 1..16. */
constexpr int maxSlots = 16;

/* A level byte, as the spectrogram columns carry it: linear in dB from
 * dbFloor (byte 0, "at or below") to dbCeil (255). */
constexpr double dbFloor = -96.0;
constexpr double dbCeil = 0.0;
/* About 47 columns a second, whatever the sample rate (ni-spectro). */
constexpr double columnsPerSecond = 47.0;
/* A history point every 100 ms. */
constexpr double historyPerSecond = 10.0;

/* One slot as the scan found it. */
struct SlotInfo
{
    int slot = 0;
    bool exists = false;
    bool live = false;
    std::uint32_t sampleRate = 0;
    juce::String label;
};

/* What a reading says about the chosen target. */
enum class Verdict
{
    below = -1,
    within = 0,
    above = 1,
    notYet = 2,
};

/* A watched channel's latest reading (SaReading). */
struct Reading
{
    int slot = 0;
    bool live = false;
    bool starved = false;
    std::uint64_t dropped = 0;
    std::uint32_t sampleRate = 0;
    double momentary = none, shortTerm = none, integrated = none, range = none;
    double truePeak[2] { none, none };
    double truePeakMax = none, samplePeak = none;
    double plr = none, psr = none;
    /* -1 .. +1; not a number before there is any signal. */
    double correlation = none;
    double dc[2] { none, none };
    double monoDrop = none;
    Verdict verdict = Verdict::notYet;
};

/* A point of a channel's loudness history (SaHistoryPoint). */
struct HistoryPoint
{
    double t = 0.0;
    float momentary = (float) none;
    float shortTerm = (float) none;
};

/* The detectors, in the ADR's table order. */
enum class Kind
{
    truePeakOver,
    clipping,
    loudnessAbove,
    loudnessBelow,
    masking,
    lowEndExcess,
    resonance,
    phase,
    monoCompatibility,
    dcOffset,
    silence,
    dropout,
    other,
};

enum class Severity
{
    info,
    warning,
    critical,
};

/* A problem event (SaProblem). It is delivered when it opens, while it grows
 * (same id) and when it closes; the last delivery is the truth. */
struct Problem
{
    std::uint32_t id = 0;
    Kind kind = Kind::other;
    Severity severity = Severity::info;
    int slot = 0;
    /* The other slot of a pair (masking), 0 for none. */
    int otherSlot = 0;
    /* Seconds on the session clock. */
    double start = 0.0, end = 0.0;
    /* 0 when the event has no frequency range. */
    float freqLo = 0.0f, freqHi = 0.0f;
    float value = 0.0f;
    bool open = false;
};

/* A delivery target. */
struct Target
{
    juce::String name;
    double loudness = -23.0;
    double tolerance = 0.5;
    double truePeak = -1.0;
    /* Minus infinity when the target sets no short-term limit. */
    double maxShortTerm = none;
};

class Model
{
public:
    virtual ~Model() = default;

    /* Every slot 1..16, exists or not (once a second is plenty). */
    virtual std::vector<SlotInfo> scan() = 0;
    /* The slots to analyse, in channel order. */
    virtual void setWatched (const std::vector<int>& slots) = 0;

    /* Channel `ch`'s latest reading; false for a channel out of range. */
    virtual bool reading (int ch, Reading& out) = 0;

    /* The spectrogram's band centres, lowest first; empty before any. */
    virtual std::vector<float> bandHz() = 0;
    /* Up to `maxColumns` columns of channel `ch`, oldest first, written to
     * `out` (resized to count x bands bytes). Returns the count. */
    virtual int takeColumns (int ch, std::vector<std::uint8_t>& out, int maxColumns) = 0;
    /* The clash picture of the compared pair, as takeColumns. */
    virtual int takeClash (std::vector<std::uint8_t>& out, int maxColumns) = 0;
    /* Channel `ch`'s new history points, appended to `out`. Returns how many. */
    virtual int takeHistory (int ch, std::vector<HistoryPoint>& out) = 0;
    /* New and updated problems, appended to `out`. Returns how many. */
    virtual int takeProblems (std::vector<Problem>& out) = 0;

    /* The pair to compare, as channels; -1 for none. */
    virtual void setCompare (int a, int b) = 0;

    virtual const std::vector<Target>& targets() = 0;
    virtual void setTarget (int index) = 0;
    virtual void setTruePeakCeiling (double dbtp) = 0;
    /* Meters, history and problems start over. */
    virtual void reset() = 0;
    /* The session clock: seconds since the analysis started. */
    virtual double now() = 0;
};

} // namespace ni::sound_analysis

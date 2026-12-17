// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * What NI Loudness Meter's editor asks of its plugin (EditorModel.h has the
 * contract every editor keeps).
 *
 * PLAIN C++, NOT THE ENGINE'S HEADER. The processor reads lm_capi.h's structs
 * and hands them over as these, so the editor needs nothing of the Rust.
 * Every level is a number in LUFS, LU, dBTP or dBFS; a reading that does not
 * exist yet is minus infinity, and the editor shows it as a dash.
 */
#pragma once

#include "EditorModel.h"

#include <array>
#include <cstdint>
#include <limits>
#include <vector>

namespace ni::loudness_meter
{

/* The host parameters, in the engine's table order (lm_param_*). */
enum Param : int
{
    target,
    scale,
    unit,
    measure,
    resetOnPlay,
    mono,
    span,
    view,
    zoom,
    paramCount
};

constexpr double none = -std::numeric_limits<double>::infinity();
constexpr int maxChannels = 16;

/* What the engine last published. */
struct Reading
{
    std::uint32_t epoch = 0;
    bool measuring = false;
    int channels = 0;
    double duration = 0.0;
    double momentary = none, shortTerm = none, integrated = none;
    double momentaryMax = none, shortTermMax = none;
    double range = none, rangeLow = none, rangeHigh = none;
    double integratedGate = none;
    double truePeakMax = none, samplePeakMax = none;
    double plr = none, psr = none;
    std::array<double, maxChannels> channelTruePeak {}, channelTruePeakMax {};
    /* Hops the history could not keep (the message thread was starved). */
    std::uint32_t dropped = 0;
    /* Samples that were not numbers, read as silence. */
    std::uint32_t invalid = 0;
};

/* One 100 ms hop of the history. Floats: a day of it is ten megabytes. */
struct Hop
{
    float momentary = (float) none;
    float shortTerm = (float) none;
    float truePeak = (float) none;
};

/* A delivery target, as lm_target_info describes it. */
struct Target
{
    juce::String name;
    double loudness = -23.0;
    double tolerance = 0.5;
    double truePeak = -1.0;
    /* Minus infinity when the target sets no short-term limit. */
    double maxShortTerm = none;
    bool up = false;
    bool service = false;
    /* Raises with a limiter, whatever the true peak (Spotify Loud). */
    bool limiter = false;
};

/* How far over a short-term limit still complies, LU (EBU R128 s1). */
constexpr double shortTermTolerance = 0.2;

/* What a playback normaliser would do to the programme. */
struct Normalisation
{
    bool valid = false;
    double gain = 0.0;
    double wanted = 0.0;
    double truePeakAfter = none;
};

class Model : public ni::ui::EditorModel
{
public:
    /* The latest reading. */
    virtual const Reading& reading() = 0;

    /* The history of the current measurement, a hop every 100 ms of measured
     * time, oldest first. It is kept by the processor, window open or not. */
    virtual const std::vector<Hop>& history() const = 0;

    /* The targets, in the Target parameter's order. */
    virtual const std::vector<Target>& targets() const = 0;

    /* What target `index` would do to a programme of `integrated` LUFS and
     * highest true peak `truePeak`. */
    virtual Normalisation normalise (int index, double integrated, double truePeak) const = 0;

    /* Start the measurement over. */
    virtual void reset() = 0;

    /* The channels' names, as the host's layout calls them ("L", "R"...). */
    virtual juce::StringArray channelNames() const = 0;
};

} // namespace ni::loudness_meter

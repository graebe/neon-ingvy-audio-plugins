// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The loudness history, or its distribution: the picture of the programme --
 * NI Loudness Meter's graph, and NI Sound Analysis's for the selected channel.
 *
 * HISTORY. Time runs left to right, the newest hop at the right edge once
 * the span is full. Short-term loudness is the line (ink, 1.5px); momentary
 * the ghost under it; the integrated loudness a dashed amber line across;
 * the target a uv line with its tolerance as a band. A hop whose true peak
 * passed the target's ceiling is a red tick along the top, so an over is
 * found in a programme an hour long without scrolling. Each pixel column
 * draws the loudest hop that falls in it: a long span is decimated by maxima,
 * never by averaging, which would hide exactly the peaks one looks for.
 *
 * DISTRIBUTION. How much of the programme sat at each loudness: short-term
 * in uv, momentary as a ghost behind it, half-LU bins on the same vertical
 * scale as the history -- so the loudness range is the visible width of the
 * uv shape, between two marks at its 10th and 95th percentiles.
 *
 * WHAT A FRAME COSTS. The history grows by ten hops a second and may be a
 * day long (864 000 hops); the window repaints at the display's rate. So the
 * graph keeps, as the history grows, a pyramid of maxima (each level the
 * maxima of pairs of the level below) and the distribution's counts, and
 * repaints only when something it draws has changed. A column then reads a
 * handful of pyramid entries, whatever the span, and the distribution never
 * rescans the history.
 *
 * Display only: no pointer, no keyboard.
 */
#pragma once

#include "LoudnessScale.h"

#include <juce_gui_basics/juce_gui_basics.h>

#include <array>
#include <vector>

namespace ni::ui
{

class LoudnessHistory final : public juce::Component
{
public:
    struct State
    {
        const std::vector<loudness::Hop>* hops = nullptr;
        /* The measurement the hops belong to: a new one starts over. */
        std::uint32_t epoch = 0;
        loudness::Range range;
        double target = -23.0;
        double tolerance = 0.5;
        double ceiling = -1.0;
        double maxShortTerm = loudness::none;
        double integrated = loudness::none;
        double rangeLow = loudness::none, rangeHigh = loudness::none;
        /* Seconds shown; 0 is the whole measurement. */
        int span = 60;
        bool distribution = false;
        bool relative = false;
    };

    LoudnessHistory();

    void setState (const State&);
    void paint (juce::Graphics&) override;

    /* For the tests: how many repaints setState has asked for. */
    int repaintsAsked() const noexcept { return asked; }

private:
    void follow();
    void paintGrid (juce::Graphics&, juce::Rectangle<float> plot) const;
    void paintHistory (juce::Graphics&, juce::Rectangle<float> plot) const;
    void paintDistribution (juce::Graphics&, juce::Rectangle<float> plot) const;
    float yOf (double lufs, juce::Rectangle<float> plot) const;
    /* The loudest of hops [a, b), from the pyramid. */
    loudness::Hop loudest (size_t a, size_t b) const;

    State state;
    int asked = 0;

    /* What has been taken from the history so far. */
    std::uint32_t followedEpoch = 0;
    size_t followed = 0;
    bool following = false;
    /* levels[l][i] is the loudest of hops [i 2^(l+1), (i+1) 2^(l+1)). */
    std::vector<std::vector<loudness::Hop>> levels;
    /* Half-LU bins from the absolute gate (-70) to +20 LUFS. */
    static constexpr double binLu = 0.5;
    static constexpr int bins = 180;
    std::array<int, bins> shortCounts {}, momentCounts {};

    JUCE_DECLARE_NON_COPYABLE (LoudnessHistory)
};

} // namespace ni::ui

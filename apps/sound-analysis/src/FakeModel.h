// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * A model with no engine behind it: four buses -- three live, one idle --
 * whose spectrograms, readings, histories and problems are pure functions of
 * the session clock. The tests and the snapshots set that clock by hand
 * (setTime), so a picture is the same on every run; `--demo` lets it follow
 * the wall clock, so the window can be looked at without Live.
 *
 *   slot 1  Kick     live, a pulse at 2 Hz under 100 Hz
 *   slot 2  Bass     live, a line at 55 Hz and its partials
 *   slot 3  Vocals   live, harmonics with vibrato, formants 300 Hz - 3 kHz
 *   slot 5  Pads     exists, idle (Listen-In there, its track not playing)
 *
 * THE PROBLEMS repeat every `cycleS` seconds, so a demo keeps finding them:
 * Kick and Bass mask each other around 55-110 Hz, Vocals goes over the
 * true-peak ceiling and rings at 2.5 kHz, Bass carries too much low end, Kick
 * is too loud for the target and clips once, and an idle Pads is silent --
 * each with a fresh id per cycle, delivered open, then closed, with the
 * severities the engine gives them.
 *
 * Deterministic: no randomness but a hash of (slot, column, band).
 */
#pragma once

#include "Model.h"

#include <functional>
#include <map>

namespace ni::sound_analysis
{

class FakeModel final : public Model
{
public:
    /* With buses, or the empty state (no Listen-In anywhere). */
    explicit FakeModel (bool withBuses = true);

    /* The clock: set by hand (the default, at 0), or the wall clock's. */
    void setTime (double seconds);
    void followWallClock();

    /* The problems' period. */
    static constexpr double cycleS = 20.0;

    /* What the window asked of it, for the tests. */
    const std::vector<int>& watched() const noexcept { return watching; }
    int compareA() const noexcept { return compareFirst; }
    int compareB() const noexcept { return compareSecond; }
    int targetIndex() const noexcept { return target; }
    double ceiling() const noexcept { return trueCeiling; }
    int resets() const noexcept { return resetCount; }

    /* ---- Model */
    std::vector<SlotInfo> scan() override;
    void setWatched (const std::vector<int>& slots) override;
    bool reading (int ch, Reading& out) override;
    std::vector<float> bandHz() override;
    int takeColumns (int ch, std::vector<std::uint8_t>& out, int maxColumns) override;
    int takeClash (std::vector<std::uint8_t>& out, int maxColumns) override;
    int takeHistory (int ch, std::vector<HistoryPoint>& out) override;
    int takeProblems (std::vector<Problem>& out) override;
    void setCompare (int a, int b) override;
    const std::vector<Target>& targets() override;
    void setTarget (int index) override;
    void setTruePeakCeiling (double dbtp) override;
    void reset() override;
    double now() override;

    /* The level byte of `slot`'s column `column` in band `band`: the
     * picture, as a function. */
    std::uint8_t level (int slot, long long column, int band) const;

private:
    struct Channel
    {
        int slot = 0;
        long long columnsTaken = 0;
        long long historyTaken = 0;
    };

    bool live (int slot) const;
    juce::String labelOf (int slot) const;
    void deliverProblems (double upTo);

    const bool buses;
    std::vector<float> hz;
    std::vector<Target> table;
    std::vector<int> watching;
    std::map<int, Channel> channels;
    int compareFirst = -1, compareSecond = -1;
    long long clashTaken = 0;
    int target = 0;
    double trueCeiling = -1.0;
    int resetCount = 0;

    double time = 0.0;
    double origin = 0.0;
    std::function<double()> wall;

    /* The problems delivered so far, by cycle and kind, and in what state. */
    std::map<std::pair<long long, int>, bool> delivered;
    std::vector<Problem> pending;

    JUCE_DECLARE_NON_COPYABLE (FakeModel)
};

} // namespace ni::sound_analysis

// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * What the window knows between frames, apart from any component: the slots
 * the last scan found, the ones being analysed, the selected channel and the
 * compared pair, each channel's latest reading and its whole loudness
 * history, and every problem so far. The window draws from it; the tests
 * hold its rules without drawing anything.
 *
 * KEYED BY SLOT, NOT BY CHANNEL. The engine counts channels in the order of
 * the last watch list, which changes whenever a bus is ticked; a slot is
 * what a person ticked and what stays put. The session translates both ways
 * and re-posts the compared pair whenever the channel numbers move. The
 * watch list is kept in slot order, so the tiles do not reshuffle.
 *
 * PULL drains the model once a frame: the columns go straight on to whoever
 * draws them (a sink, so the session keeps no picture), the history and the
 * problems are kept. A problem arrives again while it grows and when it
 * closes, with the same id; the last delivery replaces the earlier one.
 *
 * THE CLASH arrives on a ring of its own, beside channel A's columns. The
 * session pairs them in arrival order -- each of A's columns takes the next
 * clash column, or none -- so the clash layer is written with the columns it
 * describes. Message thread.
 */
#pragma once

#include "LoudnessScale.h"
#include "Model.h"

#include <deque>
#include <functional>
#include <map>

namespace ni::sound_analysis
{

class Session
{
public:
    /* The most columns taken from a channel in one frame: the picture's
     * width, sixteen seconds. */
    static constexpr int maxColumns = 754;

    explicit Session (Model&);

    Model& model() noexcept { return engine; }

    /* ---- the buses */
    void scan();
    const std::vector<SlotInfo>& slots() const noexcept { return found; }
    /* Whether any Listen-In exists at all. */
    bool anyBus() const;
    juce::String labelOf (int slot) const;

    /* ---- what is analysed */
    void setWatching (int slot, bool on);
    const std::vector<int>& watched() const noexcept { return watching; }
    bool isWatched (int slot) const;
    int channelOf (int slot) const;

    /* ---- selection and comparison, by slot (0 for none) */
    void select (int slot);
    int selected() const noexcept { return chosen; }
    void setCompare (int slotA, int slotB);
    int compareA() const noexcept { return pairA; }
    int compareB() const noexcept { return pairB; }

    /* ---- settings */
    void setTarget (int index);
    int target() const noexcept { return targetIndex; }
    const Target& targetInfo();
    void setCeiling (double dbtp);
    double ceiling() const noexcept { return trueCeiling; }
    /* Meters, histories and problems start over. */
    void reset();
    std::uint32_t epoch() const noexcept { return generation; }

    /* ---- what was measured */
    const std::vector<float>& bands() const noexcept { return hz; }
    const Reading& reading (int slot) const;
    const std::vector<ni::ui::loudness::Hop>& history (int slot) const;
    const std::vector<Problem>& problems() const noexcept { return events; }
    std::uint64_t problemsVersion() const noexcept { return eventsVersion; }
    const Problem* problem (std::uint32_t id) const;

    /* Where a frame's columns go: slot, columns, bands, the clash beside
     * them or null. */
    using Sink = std::function<void (int slot, const std::uint8_t* data, int count, int bands, const std::uint8_t* clash)>;
    /* Drain the model. Returns whether the band axis changed. */
    bool pull (const Sink&);

private:
    void post();
    void refreshBands();

    Model& engine;
    std::vector<SlotInfo> found;
    std::vector<int> watching;
    int chosen = 0, pairA = 0, pairB = 0;
    int targetIndex = 0;
    double trueCeiling = -1.0;
    std::uint32_t generation = 1;

    std::vector<float> hz;
    std::map<int, Reading> readings;
    std::map<int, std::vector<ni::ui::loudness::Hop>> histories;
    std::vector<Problem> events;
    std::map<std::uint32_t, size_t> eventAt;
    std::uint64_t eventsVersion = 0;

    std::vector<std::uint8_t> columns, clash, paired;
    std::deque<std::uint8_t> clashQueue;
    std::vector<HistoryPoint> points;
    std::vector<Problem> arrived;
};

} // namespace ni::sound_analysis

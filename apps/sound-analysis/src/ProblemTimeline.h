// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The problems, along the bottom of the window: where they happened, the
 * list of them, and what the selected one means.
 *
 *   lanes    one per watched channel, its name at the left; the last minute
 *            of the session clock to the right edge, a tick every ten
 *            seconds; each event a span from its start to its end (to now
 *            while it is open), coloured by severity -- ink-muted for info,
 *            amber for a warning, red for critical. A pair's event (masking)
 *            is drawn in both lanes.
 *   list     newest first: time, kind, channel(s), frequency, value -- the
 *            row's severity a square at its left. The wheel scrolls it.
 *   why      the selected event, explained: what fired and why.
 *
 * Clicking a span or a row selects the event, and onSelect tells the window,
 * which selects its channel. The selected event is outlined in ink, its row
 * lit in bg-300.
 */
#pragma once

#include "Model.h"

#include <juce_gui_basics/juce_gui_basics.h>

#include <functional>
#include <vector>

namespace ni::sound_analysis
{

class ProblemTimeline final : public juce::Component
{
public:
    static constexpr int titleH = 28;
    static constexpr int whyH = 40;
    static constexpr int labelW = 84;
    static constexpr int axisH = 14;
    static constexpr int listRowH = 18;
    /* The lanes' span, seconds. */
    static constexpr double window = 60.0;

    struct Lane
    {
        int slot = 0;
        juce::String label;
    };

    ProblemTimeline();

    void setLanes (std::vector<Lane>);
    /* Every event so far, ordered by start; `version` moves when it does. */
    void setProblems (const std::vector<Problem>* all, std::uint64_t version);
    void setNow (double seconds);
    void setSelected (std::uint32_t id);
    std::uint32_t getSelected() const noexcept { return selected; }
    void setExplanation (const juce::String&);
    const juce::String& getExplanation() const noexcept { return why; }
    /* The channel names a row shows, by slot. */
    std::function<juce::String (int slot)> labelOf;

    std::function<void (const Problem&)> onSelect;

    /* Where an event is drawn in a lane, and the list row it is on -- for the
     * tests and the clicks. Empty / -1 when it is not on screen. */
    juce::Rectangle<float> spanBounds (std::uint32_t id, int slot) const;
    juce::Rectangle<int> rowBounds (std::uint32_t id) const;

    static juce::Colour colourOf (Severity);

    void paint (juce::Graphics&) override;
    void mouseDown (const juce::MouseEvent&) override;
    void mouseWheelMove (const juce::MouseEvent&, const juce::MouseWheelDetails&) override;

private:
    juce::Rectangle<int> lanesArea() const;
    juce::Rectangle<int> listArea() const;
    juce::Rectangle<int> whyArea() const;
    double firstSecond() const;
    float xOf (double t, juce::Rectangle<float> plot) const;
    /* The events newest first, as the list shows them. */
    std::vector<const Problem*> newestFirst() const;
    int listRows() const;
    void choose (const Problem&);

    void paintLanes (juce::Graphics&) const;
    void paintList (juce::Graphics&) const;

    std::vector<Lane> lanes;
    const std::vector<Problem>* problems = nullptr;
    std::uint64_t seen = 0;
    double now = 0.0;
    std::uint32_t selected = 0;
    juce::String why;
    int scroll = 0;

    JUCE_DECLARE_NON_COPYABLE (ProblemTimeline)
};

} // namespace ni::sound_analysis

// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The selected channel's loudness, as NI Loudness Meter reads it: every
 * number that meter shows that the engine measures for a bus, the target's
 * verdict, the level bars and the short-term history -- the last two the
 * kit's own (LoudnessBars, LoudnessHistory), so the app and the meter draw
 * loudness the same way.
 *
 *   title      LOUDNESS, the channel's name, and its state at the right:
 *              live, idle, starved, frames dropped
 *   Integrated large, uv on target, amber off it, a dash before it exists
 *   readouts   Momentary, Short-term, Loudness range, True peak L and R,
 *              True peak max, Sample peak, PLR, PSR, Correlation, DC L and
 *              R, Mono drop; beside them the bars (M, S, true peak L and R)
 *   verdict    the target and what the engine says of it
 *   history    a minute of momentary and short-term, the target's band, the
 *              integrated line; EBU +18 around the target
 *
 * Red marks a true peak over the ceiling, amber a correlation below the
 * phase rule's -0.3 or a mono drop past its 3 LU: the same thresholds the
 * problem list fires on. Display only.
 */
#pragma once

#include "LoudnessBars.h"
#include "LoudnessHistory.h"
#include "Model.h"

#include <juce_gui_basics/juce_gui_basics.h>

namespace ni::sound_analysis
{

class LoudnessPanel final : public juce::Component
{
public:
    static constexpr int rowH = 20;
    /* Seconds of history shown. */
    static constexpr int span = 60;

    struct State
    {
        /* False with nothing selected: the panel says so. */
        bool selected = false;
        juce::String label;
        Reading reading;
        Target target;
        double ceiling = -1.0;
        const std::vector<ni::ui::loudness::Hop>* hops = nullptr;
        std::uint32_t epoch = 0;
    };

    LoudnessPanel();

    void setState (const State&);
    const State& getState() const noexcept { return state; }

    /* The readouts' texts as drawn, name -> value, for the tests. */
    juce::StringPairArray readouts() const;
    /* The verdict's line. */
    juce::String verdict() const;

    ni::ui::LoudnessHistory& history() noexcept { return graph; }
    ni::ui::LoudnessBars& bars() noexcept { return levels; }

    void paint (juce::Graphics&) override;
    void resized() override;

private:
    struct Row
    {
        juce::String name, value;
        juce::Colour colour;
    };
    std::vector<Row> rows() const;
    juce::Rectangle<int> readoutArea() const;

    State state;
    std::vector<juce::String> drawn;

    ni::ui::LoudnessHistory graph;
    ni::ui::LoudnessBars levels;

    JUCE_DECLARE_NON_COPYABLE (LoudnessPanel)
};

} // namespace ni::sound_analysis

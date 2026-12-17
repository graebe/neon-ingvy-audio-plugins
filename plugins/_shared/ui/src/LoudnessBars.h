// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The level bars: momentary and short-term loudness on the loudness scale,
 * and every channel's true peak on a dBTP scale beside them.
 *
 * LOUDNESS. Two bars, M and S, filled from the bottom in uv; the part above
 * the target's tolerance in amber, so "too loud" is a colour before it is a
 * number. Max M and Max S are a hairline across each.
 *
 * TRUE PEAK. One thin bar per channel, -60 to +3 dBTP: the last 100 ms in
 * uv, red above the target's ceiling, the highest since the reset a
 * hairline that turns red once it has been over. No ballistics: the engine
 * already reports a 100 ms maximum, and a decay invented here would show a
 * peak that is not in the signal.
 *
 * Display only.
 */
#pragma once

#include "LoudnessScale.h"

#include <juce_gui_basics/juce_gui_basics.h>

#include <array>

namespace ni::ui
{

class LoudnessBars final : public juce::Component
{
public:
    struct State
    {
        loudness::Range range;
        double target = -23.0;
        double tolerance = 0.5;
        double ceiling = -1.0;
        double momentary = loudness::none, shortTerm = loudness::none;
        double momentaryMax = loudness::none, shortTermMax = loudness::none;
        int channels = 2;
        juce::StringArray names;
        std::array<double, loudness::maxChannels> peak {}, peakMax {};
    };

    LoudnessBars();

    void setState (const State&);
    void paint (juce::Graphics&) override;

private:
    State state;

    JUCE_DECLARE_NON_COPYABLE (LoudnessBars)
};

} // namespace ni::ui

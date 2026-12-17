// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The level bars. LoudnessBars.h has the rules.
 */
#include "LoudnessBars.h"

#include "UvTokens.h"
#include "UvType.h"

#include <cmath>

namespace ni::ui
{

using loudness::maxChannels;
namespace ruler = loudness;

namespace
{
namespace c = uv::tok::colour;
constexpr float labelH = 16.0f;
constexpr float gap = 6.0f;
} // namespace

LoudnessBars::LoudnessBars()
{
    setInterceptsMouseClicks (false, false);
}

void LoudnessBars::setState (const State& s)
{
    /* Repainted only when a bar would move: at rest, never. */
    auto same = [] (double x, double y) { return juce::exactlyEqual (x, y) || (std::isnan (x) && std::isnan (y)); };
    bool changed = s.channels != state.channels || s.names != state.names
                   || ! same (s.range.low, state.range.low) || ! same (s.range.high, state.range.high)
                   || ! same (s.target, state.target) || ! same (s.tolerance, state.tolerance)
                   || ! same (s.ceiling, state.ceiling) || ! same (s.momentary, state.momentary)
                   || ! same (s.shortTerm, state.shortTerm) || ! same (s.momentaryMax, state.momentaryMax)
                   || ! same (s.shortTermMax, state.shortTermMax);
    for (size_t c = 0; c < s.peak.size() && ! changed; ++c)
        changed = ! same (s.peak[c], state.peak[c]) || ! same (s.peakMax[c], state.peakMax[c]);
    state = s;
    if (changed)
        repaint();
}

void LoudnessBars::paint (juce::Graphics& g)
{
    const auto bounds = getLocalBounds().toFloat();
    const auto font = uv::type::font (uv::tok::type::hint);
    const auto area = bounds.withTrimmedBottom (labelH + 2.0f);

    /* Where a value sits in a well, from its fraction of the scale. */
    auto top = [] (juce::Rectangle<float> well, double fraction) {
        return well.getBottom() - (float) juce::jlimit (0.0, 1.0, fraction) * well.getHeight();
    };
    auto well = [&] (juce::Rectangle<float> r) {
        g.setColour (c::bg100);
        g.fillRect (r);
        g.setColour (c::line100);
        g.drawRect (r, uv::tok::stroke::strokeHair);
    };
    auto label = [&] (juce::Rectangle<float> r, const juce::String& text) {
        uv::type::draw (g, text, { r.getX() - 4.0f, bounds.getBottom() - labelH, r.getWidth() + 8.0f, labelH }, font,
                        c::inkMuted, juce::Justification::centred);
    };

    /* M and S. */
    const float loudW = 18.0f;
    const auto& range = state.range;
    const double loudTop = state.target + state.tolerance;
    for (int i = 0; i < 2; ++i)
    {
        const auto r = juce::Rectangle<float> (area.getX() + (float) i * (loudW + gap), area.getY(), loudW, area.getHeight());
        well (r);
        const double v = i == 0 ? state.momentary : state.shortTerm;
        const double vMax = i == 0 ? state.momentaryMax : state.shortTermMax;
        if (ruler::present (v))
        {
            const float y = top (r, range.fraction (v));
            const float limit = top (r, range.fraction (loudTop));
            g.setColour (c::uv);
            g.fillRect (juce::Rectangle<float>::leftTopRightBottom (r.getX() + 2.0f, std::max (y, limit), r.getRight() - 2.0f, r.getBottom() - 1.0f));
            if (y < limit)
            {
                g.setColour (c::amber);
                g.fillRect (juce::Rectangle<float>::leftTopRightBottom (r.getX() + 2.0f, y, r.getRight() - 2.0f, limit));
            }
        }
        if (ruler::present (vMax))
        {
            g.setColour (c::ink);
            g.fillRect (r.getX() + 1.0f, top (r, range.fraction (vMax)) - 0.5f, r.getWidth() - 2.0f, 1.0f);
        }
        /* The target, across the well. */
        g.setColour (c::uv.brighter (0.4f));
        g.fillRect (r.getX(), top (r, range.fraction (state.target)) - 0.5f, r.getWidth(), 1.0f);
        label (r, i == 0 ? "M" : "S");
    }

    /* True peak, one per channel. */
    const float peaksX = area.getX() + 2.0f * (loudW + gap) + gap;
    const int n = juce::jlimit (1, maxChannels, state.channels);
    const float peakW = juce::jlimit (4.0f, 12.0f, (area.getRight() - peaksX - (float) (n - 1) * 3.0f) / (float) n);
    const auto fraction = [] (double db) { return (db - ruler::peakLow) / (ruler::peakHigh - ruler::peakLow); };
    for (int ch = 0; ch < n; ++ch)
    {
        const auto r = juce::Rectangle<float> (peaksX + (float) ch * (peakW + 3.0f), area.getY(), peakW, area.getHeight());
        well (r);
        const double v = state.peak[(size_t) ch];
        const double vMax = state.peakMax[(size_t) ch];
        const float ceiling = top (r, fraction (state.ceiling));
        if (ruler::present (v))
        {
            const float y = top (r, fraction (v));
            g.setColour (c::uv);
            g.fillRect (juce::Rectangle<float>::leftTopRightBottom (r.getX() + 1.0f, std::max (y, ceiling), r.getRight() - 1.0f, r.getBottom() - 1.0f));
            if (y < ceiling)
            {
                g.setColour (c::red);
                g.fillRect (juce::Rectangle<float>::leftTopRightBottom (r.getX() + 1.0f, y, r.getRight() - 1.0f, ceiling));
            }
        }
        if (ruler::present (vMax))
        {
            g.setColour (vMax > state.ceiling + 1e-6 ? c::red : c::ink);
            g.fillRect (r.getX(), top (r, fraction (vMax)) - 0.5f, r.getWidth(), 1.5f);
        }
        g.setColour (c::red.withAlpha (0.5f));
        g.fillRect (r.getX(), ceiling - 0.5f, r.getWidth(), 1.0f);
        label (r, ch < state.names.size() ? state.names[ch] : juce::String (ch + 1));
    }
}

} // namespace ni::ui

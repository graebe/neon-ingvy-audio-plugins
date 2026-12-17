// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The frequency scale. FrequencyAxis.h has the rules.
 */
#include "FrequencyAxis.h"

#include "UvTokens.h"
#include "UvType.h"

#include <algorithm>
#include <cmath>

namespace ni::ui
{

namespace
{
namespace c = uv::tok::colour;
} // namespace

std::vector<FrequencyAxis::Mark> FrequencyAxis::marks (const std::vector<float>& hz, float height)
{
    static constexpr struct { double f; const char* label; } decades[] {
        { 10, "10" }, { 20, "20" }, { 50, "50" }, { 100, "100" }, { 200, "200" }, { 500, "500" },
        { 1000, "1k" }, { 2000, "2k" }, { 5000, "5k" }, { 10000, "10k" }, { 20000, "20k" },
    };

    std::vector<Mark> out;
    if (hz.size() < 2 || height <= 0.0f)
        return out;

    double lo = std::log ((double) hz.front());
    double hi = std::log ((double) hz.back());
    if (hz.size() >= 3)
    {
        const double half = (hi - lo) / (double) (hz.size() - 1) / 2.0;
        lo -= half;
        hi += half;
    }

    /* A label needs a line of its own; a short picture drops the ones that
     * would touch, keeping the decades (1, 10, 100...) first. */
    const float line = uv::tok::type::label.lineHeight;
    for (int pass = 0; pass < 2; ++pass)
        for (const auto& d : decades)
        {
            const double t = (std::log (d.f) - lo) / (hi - lo);
            if (t < -1e-6 || t > 1.0 + 1e-6)
                continue;
            const bool decade = std::abs (std::log10 (d.f) - std::round (std::log10 (d.f))) < 1e-9;
            if (decade != (pass == 0))
                continue;
            const float y = (float) ((1.0 - juce::jlimit (0.0, 1.0, t)) * height);
            bool clear = true;
            for (const auto& m : out)
                clear = clear && std::abs (m.y - y) >= line;
            if (clear)
                out.push_back ({ d.label, y });
        }
    std::sort (out.begin(), out.end(), [] (const Mark& a, const Mark& b) { return a.y > b.y; });
    return out;
}

juce::String FrequencyAxis::asHz (double hz)
{
    if (hz < 1000.0)
        return juce::String ((int) std::floor (hz + 0.5)) + " Hz";
    return juce::String (hz / 1000.0, 1) + " kHz";
}

FrequencyAxis::FrequencyAxis()
{
    setInterceptsMouseClicks (false, false);
}

void FrequencyAxis::setBands (std::vector<float> hz)
{
    if (hz == bands)
        return;
    bands = std::move (hz);
    repaint();
}

void FrequencyAxis::setPicture (float top, float height)
{
    if (juce::exactlyEqual (top, pictureTop) && juce::exactlyEqual (height, pictureHeight))
        return;
    pictureTop = top;
    pictureHeight = height;
    repaint();
}

void FrequencyAxis::paint (juce::Graphics& g)
{
    const auto& style = uv::tok::type::label;
    const auto font = uv::type::font (style);
    const float tick = uv::tok::space::space1;
    const float hair = uv::tok::size::hairline;
    const float w = (float) getWidth();

    for (const auto& m : marks (bands, pictureHeight))
    {
        const float y = pictureTop + m.y;
        g.setColour (c::line200);
        g.fillRect (juce::Rectangle<float> (w - tick, std::floor (y - hair * 0.5f), tick, hair));
        uv::type::draw (g, uv::type::cased (style, m.label),
                        { 0.0f, y - style.lineHeight * 0.5f, w - tick - uv::tok::space::space1, style.lineHeight },
                        font, c::inkMuted, juce::Justification::centredRight);
    }
}

} // namespace ni::ui

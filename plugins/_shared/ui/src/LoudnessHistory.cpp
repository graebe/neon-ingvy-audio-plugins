// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The loudness history and distribution. LoudnessHistory.h has the rules.
 */
#include "LoudnessHistory.h"

#include "UvTokens.h"
#include "UvType.h"

#include <algorithm>
#include <cmath>

namespace ni::ui
{

using loudness::Hop;
using loudness::none;
namespace ruler = loudness;

namespace
{
namespace c = uv::tok::colour;

/* The space the scale's numbers take at the left. */
constexpr float axisW = 56.0f;
constexpr float pad = 8.0f;
/* Hops per second of measured time. */
constexpr double hopsPerSecond = 10.0;
/* The absolute gate: nothing quieter is part of the programme. */
constexpr double gate = -70.0;

Hop louder (const Hop& a, const Hop& b)
{
    return { std::max (a.momentary, b.momentary), std::max (a.shortTerm, b.shortTerm),
             std::max (a.truePeak, b.truePeak) };
}

const Hop silent { (float) none, (float) none, (float) none };

bool sameState (const LoudnessHistory::State& a, const LoudnessHistory::State& b)
{
    auto same = [] (double x, double y) { return juce::exactlyEqual (x, y) || (std::isnan (x) && std::isnan (y)); };
    return a.hops == b.hops && a.epoch == b.epoch && same (a.range.low, b.range.low) && same (a.range.high, b.range.high)
           && same (a.target, b.target) && same (a.tolerance, b.tolerance) && same (a.ceiling, b.ceiling)
           && same (a.maxShortTerm, b.maxShortTerm) && same (a.integrated, b.integrated)
           && same (a.rangeLow, b.rangeLow) && same (a.rangeHigh, b.rangeHigh) && a.span == b.span
           && a.distribution == b.distribution && a.relative == b.relative;
}
} // namespace

LoudnessHistory::LoudnessHistory()
{
    setOpaque (true);
    setInterceptsMouseClicks (false, false);
}

void LoudnessHistory::setState (const State& s)
{
    const size_t before = followed;
    const std::uint32_t epochBefore = followedEpoch;
    const bool changed = ! sameState (s, state);
    state = s;
    follow();
    if (changed || followed != before || followedEpoch != epochBefore)
    {
        ++asked;
        repaint();
    }
}

/* Take what the history has grown by: up the pyramid, and into the
 * distribution. A new measurement, or a history that shrank, starts over. */
void LoudnessHistory::follow()
{
    if (state.hops == nullptr)
        return;
    const auto& hops = *state.hops;
    if (! following || state.epoch != followedEpoch || hops.size() < followed)
    {
        levels.clear();
        shortCounts.fill (0);
        momentCounts.fill (0);
        followed = 0;
        followedEpoch = state.epoch;
        following = true;
    }

    auto put = [] (std::array<int, bins>& counts, float v) {
        if (! std::isfinite (v) || v <= gate)
            return;
        const int i = (int) std::floor ((v - gate) / binLu);
        ++counts[(size_t) juce::jlimit (0, bins - 1, i)];
    };
    for (size_t i = followed; i < hops.size(); ++i)
    {
        put (shortCounts, hops[i].shortTerm);
        put (momentCounts, hops[i].momentary);
    }

    /* Each level holds the maxima of the complete pairs below it. */
    /* By index: a new level may move the others, and a reference with them. */
    for (size_t l = 0;; ++l)
    {
        const auto& below = [&]() -> const std::vector<Hop>& { return l == 0 ? hops : levels[l - 1]; };
        const size_t pairs = below().size() / 2;
        if (pairs == 0)
            break;
        if (levels.size() <= l)
            levels.emplace_back();
        for (size_t i = levels[l].size(); i < pairs; ++i)
        {
            const Hop m = louder (below()[2 * i], below()[2 * i + 1]);
            levels[l].push_back (m);
        }
    }
    followed = hops.size();
}

Hop LoudnessHistory::loudest (size_t a, size_t b) const
{
    const auto& hops = *state.hops;
    Hop m = silent;
    /* The widest aligned piece that fits, each step: at most two a level. */
    while (a < b)
    {
        size_t l = 0;
        while (l < levels.size())
        {
            const size_t width = size_t { 2 } << l;
            if (a % width != 0 || a + width > b || (a / width) >= levels[l].size())
                break;
            ++l;
        }
        if (l == 0)
        {
            m = louder (m, hops[a]);
            ++a;
        }
        else
        {
            const size_t width = size_t { 1 } << l;
            m = louder (m, levels[l - 1][a / width]);
            a += width;
        }
    }
    return m;
}

float LoudnessHistory::yOf (double lufs, juce::Rectangle<float> plot) const
{
    const double f = juce::jlimit (0.0, 1.0, state.range.fraction (lufs));
    return plot.getBottom() - (float) f * plot.getHeight();
}

void LoudnessHistory::paint (juce::Graphics& g)
{
    const auto bounds = getLocalBounds().toFloat();
    g.fillAll (c::bg200);
    g.setColour (c::line100);
    g.drawRect (bounds, uv::tok::stroke::strokeHair);

    const auto plot = bounds.withTrimmedLeft (axisW).reduced (pad);
    paintGrid (g, plot);
    if (state.distribution)
        paintDistribution (g, plot);
    else
        paintHistory (g, plot);
}

void LoudnessHistory::paintGrid (juce::Graphics& g, juce::Rectangle<float> plot) const
{
    const auto& r = state.range;
    const auto font = uv::type::font (uv::tok::type::hint);

    /* The target's tolerance band, then the grid over it. */
    const float bandTop = yOf (state.target + state.tolerance, plot);
    const float bandBottom = yOf (state.target - state.tolerance, plot);
    g.setColour (c::uv.withAlpha (0.10f));
    g.fillRect (plot.getX(), bandTop, plot.getWidth(), std::max (1.0f, bandBottom - bandTop));

    /* Grid lines on whole steps of the scale, counted from the target so the
     * target is always on one. */
    const double first = state.target - std::floor ((state.target - r.low) / r.step) * r.step;
    for (double v = first; v <= r.high + 1e-9; v += r.step)
    {
        const float y = yOf (v, plot);
        g.setColour (c::line100);
        g.drawHorizontalLine ((int) std::round (y), plot.getX(), plot.getRight());
        const auto text = state.relative ? ((v - state.target) > 0.05 ? "+" : "") + juce::String (v - state.target, 0)
                                         : juce::String (v, 0);
        uv::type::draw (g, text, { 4.0f, y - 7.0f, axisW - 10.0f, 14.0f }, font, c::inkDim,
                        juce::Justification::centredRight);
    }

    /* The target. */
    g.setColour (c::uv);
    g.drawHorizontalLine ((int) std::round (yOf (state.target, plot)), plot.getX(), plot.getRight());

    /* A short-term limit (EBU R128 s1). */
    if (ruler::present (state.maxShortTerm))
    {
        g.setColour (c::red.withAlpha (0.6f));
        const float y = yOf (state.maxShortTerm, plot);
        const float dashes[] = { 2.0f, 4.0f };
        g.drawDashedLine ({ plot.getX(), y, plot.getRight(), y }, dashes, 2, 1.0f);
    }
}

void LoudnessHistory::paintHistory (juce::Graphics& g, juce::Rectangle<float> plot) const
{
    if (state.hops == nullptr)
        return;
    const auto count = (double) followed;

    /* The window: the last `span` seconds, or everything. Before the span is
     * full the history grows from the left. */
    const double spanHops = state.span > 0 ? state.span * hopsPerSecond : std::max (count, 10.0 * hopsPerSecond);
    const double first = std::max (0.0, count - spanHops);
    const int columns = std::max (1, (int) plot.getWidth());
    const double perColumn = spanHops / columns;

    juce::Path shortTerm, momentary;
    bool drawingShort = false;
    momentary.startNewSubPath (plot.getX(), plot.getBottom());
    for (int col = 0; col < columns; ++col)
    {
        const auto a = (size_t) (first + col * perColumn);
        const auto b = std::min (std::max ((size_t) (first + (col + 1) * perColumn), a + 1), followed);
        const float x = plot.getX() + (float) col;
        if (a >= followed)
            break;
        const Hop h = loudest (a, b);
        const bool sHere = std::isfinite (h.shortTerm) && h.shortTerm > gate;
        if (sHere)
        {
            const float y = yOf (h.shortTerm, plot);
            if (drawingShort)
                shortTerm.lineTo (x, y);
            else
                shortTerm.startNewSubPath (x, y);
        }
        drawingShort = sHere;
        const float my = std::isfinite (h.momentary) && h.momentary > gate ? yOf (h.momentary, plot) : plot.getBottom();
        momentary.lineTo (x, my);
        momentary.lineTo (x + 1.0f, my);
        if (std::isfinite (h.truePeak) && h.truePeak > state.ceiling + 1e-6)
        {
            g.setColour (c::red);
            g.fillRect (x, plot.getY(), 1.0f, 4.0f);
        }
    }
    const float right = plot.getX() + (float) std::min ((double) columns, (count - first) / perColumn);
    momentary.lineTo (right, plot.getBottom());
    momentary.closeSubPath();

    g.setColour (c::plotGhost);
    g.fillPath (momentary);
    g.setColour (c::ink);
    g.strokePath (shortTerm, juce::PathStrokeType (1.5f, juce::PathStrokeType::curved));

    if (ruler::present (state.integrated))
    {
        g.setColour (c::amber);
        const float y = yOf (state.integrated, plot);
        const float dashes[] = { 6.0f, 4.0f };
        g.drawDashedLine ({ plot.getX(), y, plot.getRight(), y }, dashes, 2, 1.0f);
    }
}

void LoudnessHistory::paintDistribution (juce::Graphics& g, juce::Rectangle<float> plot) const
{
    if (state.hops == nullptr)
        return;
    const auto& r = state.range;
    const int most = std::max ({ 1, *std::max_element (shortCounts.begin(), shortCounts.end()),
                                 *std::max_element (momentCounts.begin(), momentCounts.end()) });

    for (int i = 0; i < bins; ++i)
    {
        const double low = gate + i * binLu;
        if (low + binLu <= r.low || low >= r.high)
            continue;
        const float top = yOf (low + binLu, plot), bottom = yOf (low, plot);
        const float h = std::max (1.0f, bottom - top - 1.0f);
        const float m = plot.getWidth() * (float) momentCounts[(size_t) i] / (float) most;
        const float s = plot.getWidth() * (float) shortCounts[(size_t) i] / (float) most;
        g.setColour (c::plotGhost);
        g.fillRect (plot.getX(), top + 0.5f, m, h);
        g.setColour (c::uv);
        g.fillRect (plot.getX(), top + 0.5f, s, h);
    }

    /* The loudness range's two percentiles. */
    for (double v : { state.rangeLow, state.rangeHigh })
        if (ruler::present (v))
        {
            g.setColour (c::ink);
            const float y = yOf (v, plot);
            const float dashes[] = { 3.0f, 3.0f };
            g.drawDashedLine ({ plot.getX(), y, plot.getRight(), y }, dashes, 2, 1.0f);
        }
}

} // namespace ni::ui

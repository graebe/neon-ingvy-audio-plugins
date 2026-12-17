// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The selected channel's loudness. LoudnessPanel.h has the rules.
 */
#include "LoudnessPanel.h"

#include "Format.h"
#include "Luminous.h"
#include "UvTokens.h"
#include "UvType.h"

#include <cmath>

namespace ni::sound_analysis
{

namespace
{
namespace c = uv::tok::colour;
namespace kit = ni::ui::loudness;

constexpr int pad = 16;
constexpr int titleH = 32;
constexpr int integratedH = 52;
constexpr int barsW = 84;
constexpr int verdictH = 80;
constexpr int rowCount = 14;
} // namespace

LoudnessPanel::LoudnessPanel()
{
    setOpaque (true);
    addAndMakeVisible (graph);
    addAndMakeVisible (levels);
}

std::vector<LoudnessPanel::Row> LoudnessPanel::rows() const
{
    const auto& r = state.reading;
    const auto over = [this] (double tp) { return kit::present (tp) && tp > state.ceiling + 1e-9; };
    const bool phase = kit::present (r.correlation) && r.correlation < format::rule::phaseBelow;
    const bool mono = kit::present (r.monoDrop) && r.monoDrop >= format::rule::monoDropLu;
    const bool dcHigh = (kit::present (r.dc[0]) && r.dc[0] > format::rule::dcDbfs)
                        || (kit::present (r.dc[1]) && r.dc[1] > format::rule::dcDbfs);
    return {
        { "Momentary", format::lufs (r.momentary), c::ink },
        { "Short-term", format::lufs (r.shortTerm), c::ink },
        { "Loudness range", format::lu (r.range), c::ink },
        { "True peak L", format::peak (r.truePeak[0], "dBTP"), over (r.truePeak[0]) ? c::red : c::ink },
        { "True peak R", format::peak (r.truePeak[1], "dBTP"), over (r.truePeak[1]) ? c::red : c::ink },
        { "True peak max", format::peak (r.truePeakMax, "dBTP"), over (r.truePeakMax) ? c::red : c::ink },
        { "Sample peak", format::peak (r.samplePeak, "dBFS"), c::ink },
        { "PLR", format::lu (r.plr), c::ink },
        { "PSR", format::lu (r.psr), c::ink },
        { "Correlation", format::correlation (r.correlation), phase ? c::amber : c::ink },
        { "DC L", format::peak (r.dc[0], "dBFS"), dcHigh ? c::amber : c::ink },
        { "DC R", format::peak (r.dc[1], "dBFS"), dcHigh ? c::amber : c::ink },
        { "Mono drop", format::lu (r.monoDrop), mono ? c::amber : c::ink },
        { "Sample rate", format::sampleRate (r.sampleRate), c::inkMuted },
    };
}

juce::StringPairArray LoudnessPanel::readouts() const
{
    juce::StringPairArray out;
    out.set ("Integrated", format::lufs (state.reading.integrated));
    for (const auto& row : rows())
        out.set (row.name, row.value);
    return out;
}

juce::String LoudnessPanel::verdict() const
{
    const auto& r = state.reading;
    const auto& t = state.target;
    if (! state.selected)
        return "Select a channel to read its loudness.";
    switch (r.verdict)
    {
        case Verdict::within: return "Integrated loudness is on target.";
        case Verdict::above:
        case Verdict::below:
        {
            if (! kit::present (r.integrated))
                break;
            const double d = r.integrated - t.loudness;
            return juce::String (std::abs (d), 1) + " LU too " + (d > 0 ? "loud" : "quiet") + " for the target.";
        }
        case Verdict::notYet: break;
    }
    return "Waiting for enough audio to judge.";
}

juce::Rectangle<int> LoudnessPanel::readoutArea() const
{
    return { pad, titleH + integratedH, getWidth() - 2 * pad - barsW - 8, rowCount * rowH };
}

void LoudnessPanel::setState (const State& s)
{
    state = s;
    const auto& t = state.target;
    const auto range = kit::of (1, t.loudness);

    ni::ui::LoudnessHistory::State g;
    g.hops = state.hops;
    g.epoch = state.epoch;
    g.range = range;
    g.target = t.loudness;
    g.tolerance = t.tolerance;
    g.ceiling = state.ceiling;
    g.maxShortTerm = t.maxShortTerm;
    g.integrated = state.reading.integrated;
    g.span = span;
    graph.setState (g);

    ni::ui::LoudnessBars::State b;
    b.range = range;
    b.target = t.loudness;
    b.tolerance = t.tolerance;
    b.ceiling = state.ceiling;
    b.momentary = state.reading.momentary;
    b.shortTerm = state.reading.shortTerm;
    b.channels = 2;
    b.names = { "L", "R" };
    b.peak.fill (kit::none);
    b.peakMax.fill (kit::none);
    b.peak[0] = state.reading.truePeak[0];
    b.peak[1] = state.reading.truePeak[1];
    b.peakMax[0] = b.peakMax[1] = state.reading.truePeakMax;
    levels.setState (b);

    /* Repainted only when a word on it changes. */
    std::vector<juce::String> now { state.label, juce::String ((int) state.selected), verdict(),
                                    format::lufs (state.reading.integrated), t.name, juce::String (state.ceiling, 1),
                                    juce::String ((int) state.reading.live), juce::String ((int) state.reading.starved),
                                    juce::String ((juce::int64) state.reading.dropped) };
    for (const auto& row : rows())
        now.push_back (row.value + row.colour.toString());
    if (now != drawn)
    {
        drawn = std::move (now);
        repaint (0, 0, getWidth(), graph.getY());
    }
}

void LoudnessPanel::paint (juce::Graphics& g)
{
    const auto bounds = getLocalBounds().toFloat();
    g.fillAll (c::bg100);
    g.setColour (c::line100);
    g.drawRect (bounds, uv::tok::stroke::strokeHair);

    const auto inner = bounds.reduced ((float) pad, 0.0f);
    const auto& titleStyle = uv::tok::type::title;
    const auto hintFont = uv::type::font (uv::tok::type::hint);
    const auto& r = state.reading;

    uv::type::draw (g, uv::type::cased (titleStyle, "Loudness"), { inner.getX(), 8.0f, 96.0f, 16.0f },
                    uv::type::font (titleStyle), c::inkMuted);
    uv::type::draw (g, state.selected ? state.label : format::dash(), { inner.getX() + 96.0f, 8.0f, inner.getWidth() - 200.0f, 16.0f },
                    uv::type::font (uv::tok::type::value), state.selected ? c::uv : c::inkDim);
    juce::String status;
    juce::Colour statusColour = c::inkMuted;
    if (state.selected)
    {
        if (r.dropped > 0)
        {
            status = juce::String ((juce::int64) r.dropped) + " frames dropped";
            statusColour = c::red;
        }
        else if (r.starved)
        {
            status = "starved";
            statusColour = c::amber;
        }
        else
            status = r.live ? "live" : "idle";
    }
    uv::type::draw (g, status, { inner.getRight() - 104.0f, 8.0f, 104.0f, 16.0f }, hintFont, statusColour,
                    juce::Justification::centredRight);

    /* Integrated, large, coloured by the verdict. */
    const auto& label = uv::tok::type::label;
    const auto labelFont = uv::type::font (label);
    float y = (float) titleH;
    uv::type::draw (g, uv::type::cased (label, "Integrated"), { inner.getX(), y, inner.getWidth(), 14.0f }, labelFont, c::inkMuted);
    const bool hasI = kit::present (r.integrated);
    const auto iColour = ! hasI ? c::inkDim : (r.verdict == Verdict::within ? c::uv : (r.verdict == Verdict::notYet ? c::ink : c::amber));
    uv::type::draw (g, format::lufs (r.integrated), { inner.getX(), y + 16.0f, inner.getWidth(), 32.0f }, uv::type::readout(), iColour);

    /* The readouts. */
    const auto area = readoutArea().toFloat();
    const auto valueFont = uv::type::font (uv::tok::type::value);
    y = area.getY();
    for (const auto& row : rows())
    {
        uv::type::draw (g, uv::type::cased (label, row.name), { area.getX(), y, area.getWidth(), (float) rowH }, labelFont,
                        c::inkMuted);
        uv::type::draw (g, row.value, { area.getX(), y, area.getWidth(), (float) rowH }, valueFont, row.colour,
                        juce::Justification::centredRight);
        y += (float) rowH;
    }

    /* The verdict. */
    y = area.getBottom() + 8.0f;
    g.setColour (c::line100);
    g.drawHorizontalLine ((int) y, inner.getX(), inner.getRight());
    y += 8.0f;
    const auto& t = state.target;
    const auto spec = t.name + ":  " + juce::String (t.loudness, 1) + " LUFS " + juce::String::fromUTF8 ("\xc2\xb1")
                      + juce::String (t.tolerance, 1) + ",  TP " + juce::String::fromUTF8 ("\xe2\x89\xa4 ") + juce::String (state.ceiling, 1);
    uv::type::draw (g, spec, { inner.getX(), y, inner.getWidth(), 16.0f }, hintFont, c::inkMuted);
    y += 18.0f;
    const auto v = r.verdict;
    const auto vColour = ! state.selected || v == Verdict::notYet ? c::inkDim : (v == Verdict::within ? c::uv : c::amber);
    uv::type::draw (g, verdict(), { inner.getX(), y, inner.getWidth(), 16.0f }, hintFont, vColour);
    y += 18.0f;
    if (state.selected && kit::present (r.truePeakMax) && r.truePeakMax > state.ceiling + 1e-9)
        uv::type::draw (g, "True peak " + juce::String (r.truePeakMax - state.ceiling, 1) + " dB over the ceiling.",
                        { inner.getX(), y, inner.getWidth(), 16.0f }, hintFont, c::red);

    ni::ui::paintChildLights (g, *this);
}

void LoudnessPanel::resized()
{
    const auto area = readoutArea();
    levels.setBounds (getWidth() - pad - barsW, area.getY(), barsW, area.getHeight());
    const int graphTop = area.getBottom() + verdictH;
    graph.setBounds (pad, graphTop, getWidth() - 2 * pad, std::max (60, getHeight() - graphTop - pad));
}

} // namespace ni::sound_analysis

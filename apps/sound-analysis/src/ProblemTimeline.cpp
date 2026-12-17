// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The problem timeline. ProblemTimeline.h has the rules.
 */
#include "ProblemTimeline.h"

#include "Format.h"
#include "UvTokens.h"
#include "UvType.h"

#include <cmath>

namespace ni::sound_analysis
{

namespace
{
namespace c = uv::tok::colour;
constexpr int pad = 12;
constexpr int columnGap = 16;

/* The list's columns: time, kind, channels, band, value -- x and width. */
constexpr float colTime = 0.0f, colKind = 50.0f, colWho = 196.0f, colBand = 278.0f, colValue = 352.0f;
} // namespace

ProblemTimeline::ProblemTimeline()
{
    setOpaque (true);
}

juce::Colour ProblemTimeline::colourOf (Severity s)
{
    switch (s)
    {
        case Severity::critical: return c::red;
        case Severity::warning: return c::amber;
        case Severity::info: break;
    }
    return c::inkMuted;
}

juce::Rectangle<int> ProblemTimeline::lanesArea() const
{
    auto body = getLocalBounds().reduced (pad, 0).withTrimmedTop (titleH).withTrimmedBottom (whyH);
    return body.removeFromLeft ((body.getWidth() - columnGap) / 2);
}

juce::Rectangle<int> ProblemTimeline::listArea() const
{
    auto body = getLocalBounds().reduced (pad, 0).withTrimmedTop (titleH).withTrimmedBottom (whyH);
    return body.withTrimmedLeft (lanesArea().getWidth() + columnGap);
}

juce::Rectangle<int> ProblemTimeline::whyArea() const
{
    return getLocalBounds().reduced (pad, 0).removeFromBottom (whyH);
}

double ProblemTimeline::firstSecond() const
{
    return std::max (0.0, now - window);
}

float ProblemTimeline::xOf (double t, juce::Rectangle<float> plot) const
{
    const double f = (t - firstSecond()) / window;
    return plot.getX() + (float) juce::jlimit (0.0, 1.0, f) * plot.getWidth();
}

void ProblemTimeline::setLanes (std::vector<Lane> next)
{
    bool same = next.size() == lanes.size();
    for (size_t i = 0; same && i < next.size(); ++i)
        same = next[i].slot == lanes[i].slot && next[i].label == lanes[i].label;
    if (same)
        return;
    lanes = std::move (next);
    repaint();
}

void ProblemTimeline::setProblems (const std::vector<Problem>* all, std::uint64_t version)
{
    if (all == problems && version == seen)
        return;
    problems = all;
    seen = version;
    repaint();
}

void ProblemTimeline::setNow (double seconds)
{
    /* The lanes move a pixel at a time: repaint them only when they do. */
    const double perPixel = window / std::max (1, lanesArea().getWidth() - labelW);
    if (std::abs (seconds - now) < perPixel && seconds >= now)
        return;
    now = seconds;
    repaint (lanesArea());
}

void ProblemTimeline::setSelected (std::uint32_t id)
{
    if (id == selected)
        return;
    selected = id;
    repaint();
}

void ProblemTimeline::setExplanation (const juce::String& text)
{
    if (text == why)
        return;
    why = text;
    repaint (whyArea());
}

std::vector<const Problem*> ProblemTimeline::newestFirst() const
{
    std::vector<const Problem*> out;
    if (problems != nullptr)
        for (auto it = problems->rbegin(); it != problems->rend(); ++it)
            out.push_back (&*it);
    return out;
}

int ProblemTimeline::listRows() const
{
    return std::max (0, (listArea().getHeight() - listRowH) / listRowH);
}

juce::Rectangle<float> ProblemTimeline::spanBounds (std::uint32_t id, int slot) const
{
    if (problems == nullptr)
        return {};
    const auto area = lanesArea().toFloat();
    const auto plot = area.withTrimmedLeft ((float) labelW).withTrimmedBottom ((float) axisH);
    const int n = (int) lanes.size();
    if (n == 0)
        return {};
    const float laneH = std::min (24.0f, plot.getHeight() / (float) n);
    for (const auto& p : *problems)
    {
        if (p.id != id || (p.slot != slot && p.otherSlot != slot))
            continue;
        for (int i = 0; i < n; ++i)
        {
            if (lanes[(size_t) i].slot != slot)
                continue;
            const double end = p.open ? now : p.end;
            if (end < firstSecond())
                return {};
            const float x0 = xOf (p.start, plot), x1 = std::max (x0 + 3.0f, xOf (end, plot));
            return { x0, plot.getY() + (float) i * laneH + 4.0f, x1 - x0, laneH - 8.0f };
        }
    }
    return {};
}

juce::Rectangle<int> ProblemTimeline::rowBounds (std::uint32_t id) const
{
    const auto list = newestFirst();
    const auto area = listArea();
    for (int i = scroll; i < (int) list.size() && i - scroll < listRows(); ++i)
        if (list[(size_t) i]->id == id)
            return { area.getX(), area.getY() + listRowH * (1 + i - scroll), area.getWidth(), listRowH };
    return {};
}

void ProblemTimeline::choose (const Problem& p)
{
    setSelected (p.id);
    if (onSelect)
        onSelect (p);
}

void ProblemTimeline::mouseDown (const juce::MouseEvent& e)
{
    if (problems == nullptr)
        return;
    const auto pos = e.position;
    for (const auto* p : newestFirst())
    {
        if (rowBounds (p->id).toFloat().contains (pos))
            return choose (*p);
        for (const auto& lane : lanes)
            if (spanBounds (p->id, lane.slot).expanded (0.0f, 3.0f).contains (pos))
                return choose (*p);
    }
}

void ProblemTimeline::mouseWheelMove (const juce::MouseEvent& e, const juce::MouseWheelDetails& wheel)
{
    if (! listArea().contains (e.getPosition()))
        return;
    const int total = problems != nullptr ? (int) problems->size() : 0;
    const int most = std::max (0, total - listRows());
    const int next = juce::jlimit (0, most, scroll + (wheel.deltaY < 0 ? 1 : (wheel.deltaY > 0 ? -1 : 0)));
    if (next != scroll)
    {
        scroll = next;
        repaint (listArea());
    }
}

void ProblemTimeline::paint (juce::Graphics& g)
{
    const auto bounds = getLocalBounds().toFloat();
    g.fillAll (c::bg100);
    g.setColour (c::line100);
    g.drawRect (bounds, uv::tok::stroke::strokeHair);

    const auto& title = uv::tok::type::title;
    const int count = problems != nullptr ? (int) problems->size() : 0;
    uv::type::draw (g, uv::type::cased (title, "Problems"), { (float) pad, 6.0f, 120.0f, 16.0f }, uv::type::font (title),
                    c::inkMuted);
    uv::type::draw (g, count == 0 ? juce::String ("none so far") : juce::String (count) + (count == 1 ? " event" : " events"),
                    { (float) pad + 100.0f, 6.0f, 160.0f, 16.0f }, uv::type::font (uv::tok::type::hint), c::inkMuted);

    paintLanes (g);
    paintList (g);

    const auto w = whyArea().toFloat();
    g.setColour (c::line100);
    g.drawHorizontalLine ((int) w.getY(), w.getX(), w.getRight());
    const auto text = why.isNotEmpty() ? why : juce::String ("Click an event to see what fired and why.");
    g.setColour (why.isNotEmpty() ? c::ink : c::inkMuted);
    g.setFont (uv::type::font (uv::tok::type::hint));
    g.drawFittedText (text, w.reduced (0.0f, 6.0f).toNearestInt(), juce::Justification::topLeft, 2, 1.0f);
}

void ProblemTimeline::paintLanes (juce::Graphics& g) const
{
    const auto area = lanesArea().toFloat();
    const auto plot = area.withTrimmedLeft ((float) labelW).withTrimmedBottom ((float) axisH);
    g.setColour (c::bg000);
    g.fillRect (plot);
    g.setColour (c::line200);
    g.drawRect (plot, uv::tok::stroke::strokeHair);

    const auto hint = uv::type::font (uv::tok::type::hint);
    const auto value = uv::type::font (uv::tok::type::value);

    /* A tick every ten seconds of the session clock. */
    for (double t = std::ceil (firstSecond() / 10.0) * 10.0; t <= firstSecond() + window + 1e-9; t += 10.0)
    {
        const float x = xOf (t, plot);
        g.setColour (c::line100);
        g.drawVerticalLine ((int) std::round (x), plot.getY() + 1.0f, plot.getBottom() - 1.0f);
        uv::type::draw (g, format::clock (t).upToFirstOccurrenceOf (".", false, false),
                        { x - 24.0f, plot.getBottom() + 1.0f, 48.0f, (float) axisH - 1.0f }, hint, c::inkDim,
                        juce::Justification::centred);
    }

    const int n = (int) lanes.size();
    if (n == 0)
    {
        uv::type::draw (g, "No channel watched.", plot, hint, c::inkDim, juce::Justification::centred);
        return;
    }
    const float laneH = std::min (24.0f, plot.getHeight() / (float) n);
    for (int i = 0; i < n; ++i)
    {
        const float y = plot.getY() + (float) i * laneH;
        uv::type::draw (g, lanes[(size_t) i].label, { area.getX(), y, (float) labelW - 8.0f, laneH }, value, c::ink);
        if (i > 0)
        {
            g.setColour (c::line100);
            g.drawHorizontalLine ((int) y, plot.getX() + 1.0f, plot.getRight() - 1.0f);
        }
    }

    if (problems == nullptr)
        return;
    const Problem* chosen = nullptr;
    for (const auto& p : *problems)
    {
        if (p.id == selected)
            chosen = &p;
        for (const auto& lane : lanes)
        {
            const auto r = spanBounds (p.id, lane.slot);
            if (r.isEmpty())
                continue;
            g.setColour (colourOf (p.severity).withAlpha (0.85f));
            g.fillRect (r);
        }
    }
    if (chosen != nullptr)
        for (const auto& lane : lanes)
        {
            const auto r = spanBounds (chosen->id, lane.slot);
            if (! r.isEmpty())
            {
                g.setColour (c::ink);
                g.drawRect (r.expanded (2.0f), uv::tok::stroke::strokeHair);
            }
        }
}

void ProblemTimeline::paintList (juce::Graphics& g) const
{
    const auto area = listArea().toFloat();
    const auto& label = uv::tok::type::label;
    const auto labelFont = uv::type::font (label);
    const auto hint = uv::type::font (uv::tok::type::hint);
    const auto value = uv::type::font (uv::tok::type::value);

    const float x = area.getX() + 12.0f;
    const std::pair<float, const char*> heads[] { { colTime, "Time" }, { colKind, "Kind" }, { colWho, "Channel" },
                                                  { colBand, "Band" }, { colValue, "Value" } };
    for (const auto& [at, text] : heads)
        uv::type::draw (g, uv::type::cased (label, text), { x + at, area.getY(), 110.0f, (float) listRowH }, labelFont,
                        c::inkMuted);

    const auto list = newestFirst();
    if (list.empty())
    {
        uv::type::draw (g, "Nothing found yet.", area.withTrimmedTop ((float) listRowH).withHeight ((float) listRowH), hint,
                        c::inkDim);
        return;
    }
    auto name = [this] (int slot) { return labelOf ? labelOf (slot) : "Bus " + juce::String (slot); };
    for (int i = scroll; i < (int) list.size() && i - scroll < listRows(); ++i)
    {
        const auto& p = *list[(size_t) i];
        const auto row = rowBounds (p.id).toFloat();
        if (p.id == selected)
        {
            g.setColour (c::bg300);
            g.fillRect (row);
        }
        g.setColour (colourOf (p.severity));
        g.fillRect (row.getX() + 1.0f, row.getCentreY() - 3.0f, 6.0f, 6.0f);
        const auto who = name (p.slot) + (p.otherSlot != 0 ? " + " + name (p.otherSlot) : juce::String());
        const auto colour = p.open ? c::ink : c::inkMuted;
        uv::type::draw (g, format::clock (p.start), { x + colTime, row.getY(), colKind - colTime - 4.0f, row.getHeight() }, hint, colour);
        uv::type::draw (g, format::kindName (p.kind), { x + colKind, row.getY(), colWho - colKind - 4.0f, row.getHeight() }, value, colour);
        uv::type::draw (g, who, { x + colWho, row.getY(), colBand - colWho - 4.0f, row.getHeight() }, hint, colour);
        uv::type::draw (g, format::frequencyRange (p.freqLo, p.freqHi), { x + colBand, row.getY(), colValue - colBand - 4.0f, row.getHeight() },
                        hint, colour);
        uv::type::draw (g, format::value (p), { x + colValue, row.getY(), std::max (0.0f, row.getRight() - x - colValue), row.getHeight() },
                        hint, colour);
    }
}

} // namespace ni::sound_analysis

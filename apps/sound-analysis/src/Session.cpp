// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * What the window knows. Session.h has the rules.
 */
#include "Session.h"

#include <algorithm>

namespace ni::sound_analysis
{

namespace
{
const Reading nothing {};
const std::vector<ni::ui::loudness::Hop> noHistory {};
const Target fallbackTarget {};
} // namespace

Session::Session (Model& m) : engine (m)
{
    scan();
}

void Session::scan()
{
    found = engine.scan();
    refreshBands();
}

bool Session::anyBus() const
{
    return std::any_of (found.begin(), found.end(), [] (const SlotInfo& s) { return s.exists; });
}

juce::String Session::labelOf (int slot) const
{
    for (const auto& s : found)
        if (s.slot == slot && s.label.isNotEmpty())
            return s.label;
    return "Bus " + juce::String (slot);
}

bool Session::isWatched (int slot) const
{
    return channelOf (slot) >= 0;
}

int Session::channelOf (int slot) const
{
    const auto it = std::find (watching.begin(), watching.end(), slot);
    return it == watching.end() ? -1 : (int) (it - watching.begin());
}

void Session::setWatching (int slot, bool on)
{
    if (slot < 1 || slot > maxSlots || on == isWatched (slot))
        return;
    if (on)
    {
        watching.push_back (slot);
        std::sort (watching.begin(), watching.end());
    }
    else
    {
        watching.erase (std::find (watching.begin(), watching.end(), slot));
        readings.erase (slot);
        histories.erase (slot);
    }

    /* The selection follows what is there; a pair loses a member. */
    if (! isWatched (chosen))
        chosen = watching.empty() ? 0 : watching.front();
    if (! isWatched (pairA))
        pairA = 0;
    if (! isWatched (pairB))
        pairB = 0;
    post();
}

void Session::post()
{
    engine.setWatched (watching);
    engine.setCompare (pairA != 0 ? channelOf (pairA) : -1, pairB != 0 ? channelOf (pairB) : -1);
    clashQueue.clear();
    refreshBands();
}

void Session::refreshBands()
{
    hz = engine.bandHz();
}

void Session::select (int slot)
{
    if (slot == 0 || isWatched (slot))
        chosen = slot;
}

void Session::setCompare (int slotA, int slotB)
{
    pairA = isWatched (slotA) ? slotA : 0;
    pairB = isWatched (slotB) ? slotB : 0;
    engine.setCompare (pairA != 0 ? channelOf (pairA) : -1, pairB != 0 ? channelOf (pairB) : -1);
    clashQueue.clear();
}

void Session::setTarget (int index)
{
    const int n = (int) engine.targets().size();
    targetIndex = n > 0 ? juce::jlimit (0, n - 1, index) : 0;
    engine.setTarget (targetIndex);
}

const Target& Session::targetInfo()
{
    const auto& all = engine.targets();
    return targetIndex >= 0 && targetIndex < (int) all.size() ? all[(size_t) targetIndex] : fallbackTarget;
}

void Session::setCeiling (double dbtp)
{
    trueCeiling = dbtp;
    engine.setTruePeakCeiling (dbtp);
}

void Session::reset()
{
    engine.reset();
    ++generation;
    histories.clear();
    readings.clear();
    events.clear();
    eventAt.clear();
    ++eventsVersion;
    clashQueue.clear();
}

const Reading& Session::reading (int slot) const
{
    const auto it = readings.find (slot);
    return it == readings.end() ? nothing : it->second;
}

const std::vector<ni::ui::loudness::Hop>& Session::history (int slot) const
{
    const auto it = histories.find (slot);
    return it == histories.end() ? noHistory : it->second;
}

const Problem* Session::problem (std::uint32_t id) const
{
    const auto it = eventAt.find (id);
    return it == eventAt.end() ? nullptr : &events[it->second];
}

bool Session::pull (const Sink& sink)
{
    const auto before = hz;
    refreshBands();
    const bool axisChanged = before != hz;

    const int bandCount = (int) hz.size();
    const int a = pairA != 0 ? channelOf (pairA) : -1;
    if (a >= 0 && pairB != 0 && bandCount > 0)
    {
        const int n = engine.takeClash (clash, maxColumns);
        clashQueue.insert (clashQueue.end(), clash.begin(), clash.begin() + (std::ptrdiff_t) n * bandCount);
        /* Never more than a picture's worth behind. */
        const size_t most = (size_t) maxColumns * (size_t) bandCount;
        if (clashQueue.size() > most)
            clashQueue.erase (clashQueue.begin(), clashQueue.begin() + (std::ptrdiff_t) (clashQueue.size() - most));
    }

    for (int ch = 0; ch < (int) watching.size(); ++ch)
    {
        const int slot = watching[(size_t) ch];

        Reading r;
        if (engine.reading (ch, r))
            readings[slot] = r;

        const int n = engine.takeColumns (ch, columns, maxColumns);
        if (n > 0 && bandCount > 0 && sink)
        {
            const std::uint8_t* layer = nullptr;
            if (ch == a && ! clashQueue.empty())
            {
                paired.assign ((size_t) n * (size_t) bandCount, 0);
                const size_t take = std::min (paired.size(), clashQueue.size());
                std::copy (clashQueue.begin(), clashQueue.begin() + (std::ptrdiff_t) take, paired.begin());
                clashQueue.erase (clashQueue.begin(), clashQueue.begin() + (std::ptrdiff_t) take);
                layer = paired.data();
            }
            sink (slot, columns.data(), n, bandCount, layer);
        }

        points.clear();
        if (engine.takeHistory (ch, points) > 0)
        {
            auto& hops = histories[slot];
            for (const auto& p : points)
                hops.push_back ({ p.momentary, p.shortTerm, (float) none });
        }
    }

    arrived.clear();
    if (engine.takeProblems (arrived) > 0)
    {
        for (const auto& p : arrived)
        {
            const auto it = eventAt.find (p.id);
            if (it != eventAt.end())
                events[it->second] = p;
            else
            {
                eventAt[p.id] = events.size();
                events.push_back (p);
            }
        }
        /* Ordered by start, ids reindexed. */
        std::stable_sort (events.begin(), events.end(), [] (const Problem& x, const Problem& y) { return x.start < y.start; });
        eventAt.clear();
        for (size_t i = 0; i < events.size(); ++i)
            eventAt[events[i].id] = i;
        ++eventsVersion;
    }
    return axisChanged;
}

} // namespace ni::sound_analysis

// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The buses. SourceList.h has the rules.
 */
#include "SourceList.h"

#include "Format.h"
#include "Info.h"
#include "Luminous.h"
#include "UvTokens.h"
#include "UvType.h"

namespace ni::sound_analysis
{

namespace
{
namespace c = uv::tok::colour;
constexpr ni::ui::InfoText tickLine { "Analyse — measure this bus, draw its spectrogram, look for problems." };
} // namespace

SourceList::SourceList()
{
    for (int i = 0; i < maxSlots; ++i)
    {
        auto row = std::make_unique<Row>();
        row->info.slot = i + 1;
        const int slot = i + 1;
        row->tick.setTitle ("Analyse bus " + juce::String (slot));
        row->tick.onChange = [this, slot] (bool on) {
            if (onToggle)
                onToggle (slot, on);
        };
        ni::ui::setInfo (row->tick, tickLine);
        addAndMakeVisible (row->tick);
        addAndMakeVisible (row->lamp);
        rows[(size_t) i] = std::move (row);
        refresh (*rows[(size_t) i]);
    }
}

SourceList::~SourceList() = default;

ni::ui::Toggle& SourceList::toggle (int slot)
{
    return rows[(size_t) juce::jlimit (1, maxSlots, slot) - 1]->tick;
}

ni::ui::Led& SourceList::led (int slot)
{
    return rows[(size_t) juce::jlimit (1, maxSlots, slot) - 1]->lamp;
}

const SlotInfo& SourceList::slotInfo (int slot) const
{
    return rows[(size_t) juce::jlimit (1, maxSlots, slot) - 1]->info;
}

void SourceList::setSlots (const std::vector<SlotInfo>& slots)
{
    bool changed = false;
    for (const auto& s : slots)
    {
        if (s.slot < 1 || s.slot > maxSlots)
            continue;
        auto& row = *rows[(size_t) s.slot - 1];
        if (row.info.exists != s.exists || row.info.live != s.live || row.info.label != s.label
            || row.info.sampleRate != s.sampleRate)
        {
            row.info = s;
            refresh (row);
            changed = true;
        }
    }
    if (changed)
        repaint();
}

void SourceList::setWatched (const std::vector<int>& slots)
{
    for (auto& row : rows)
    {
        const bool on = std::find (slots.begin(), slots.end(), row->info.slot) != slots.end();
        if (on != row->watched)
        {
            row->watched = on;
            refresh (*row);
        }
    }
}

void SourceList::refresh (Row& row)
{
    row.tick.setOn (row.watched);
    row.tick.setEnabled (row.info.exists || row.watched);
    row.lamp.setStatus (row.info.live ? ni::ui::Led::Status::on : ni::ui::Led::Status::off);
    row.lamp.setVisible (row.info.exists);
    repaint();
}

void SourceList::paint (juce::Graphics& g)
{
    const auto bounds = getLocalBounds().toFloat();
    g.setColour (c::bg100);
    g.fillRect (bounds);
    g.setColour (c::line100);
    g.drawRect (bounds, uv::tok::stroke::strokeHair);

    const auto& title = uv::tok::type::title;
    uv::type::draw (g, uv::type::cased (title, "Buses"), { (float) inset + 4.0f, 6.0f, bounds.getWidth() - 24.0f, 16.0f },
                    uv::type::font (title), c::inkMuted);

    const auto value = uv::type::font (uv::tok::type::value);
    const auto hint = uv::type::font (uv::tok::type::hint);
    for (const auto& row : rows)
    {
        const auto r = row->tick.getBounds().toFloat().withX ((float) row->lamp.getRight() + 8.0f)
                           .withRight (bounds.getRight() - (float) inset - 4.0f);
        const auto& info = row->info;
        const auto number = juce::String::formatted ("%02d", info.slot);
        uv::type::draw (g, number, r.withWidth (22.0f), value, info.exists ? c::inkMuted : c::inkDim);
        const auto name = r.withTrimmedLeft (28.0f).withTrimmedRight (56.0f);
        if (info.exists)
            uv::type::draw (g, info.label.isNotEmpty() ? info.label : juce::String ("Bus ") + number, name, value,
                            info.live ? c::ink : c::inkMuted);
        else
            uv::type::draw (g, "absent", name, hint, c::inkDim);
        const auto state = ! info.exists ? juce::String() : (info.live ? format::sampleRate (info.sampleRate) : juce::String ("idle"));
        uv::type::draw (g, state, r, hint, c::inkMuted, juce::Justification::centredRight);
    }

    ni::ui::paintChildLights (g, *this);
}

void SourceList::resized()
{
    int y = titleH;
    for (auto& row : rows)
    {
        row->tick.setBounds (inset + 4, y, row->tick.idealWidth(), rowH);
        row->lamp.setBounds (row->tick.getRight() + 8, y, (int) ni::ui::Led::lensSize, rowH);
        y += rowH;
    }
}

} // namespace ni::sound_analysis

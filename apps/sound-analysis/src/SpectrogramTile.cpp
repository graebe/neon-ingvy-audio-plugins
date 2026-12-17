// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The spectrogram tiles and their area. SpectrogramTile.h has the rules.
 */
#include "SpectrogramTile.h"

#include "Format.h"
#include "Info.h"
#include "Luminous.h"
#include "UvTokens.h"
#include "UvType.h"

#include <cmath>

namespace ni::sound_analysis
{

namespace
{
namespace c = uv::tok::colour;
constexpr ni::ui::InfoText pictureLine { "Spectrogram — point to read frequency and level; click to select." };

juce::StringArray noReadout()
{
    return { format::dash(), format::dash(), format::dash() };
}
} // namespace

/* ---------------------------------------------------------------- tile */

SpectrogramTile::SpectrogramTile (int slot) : slotNumber (slot), readout (noReadout())
{
    setOpaque (true);
    addAndMakeVisible (axis);
    addAndMakeVisible (spectrogram);
    ni::ui::setInfo (spectrogram, pictureLine);
    spectrogram.setClashStyle (ni::ui::Spectrogram::ClashStyle::amber);
    spectrogram.onHover = [this] (const std::optional<ni::ui::Spectrogram::Sample>& s) { hover (s); };
    spectrogram.addMouseListener (&clicks, false);
}

SpectrogramTile::~SpectrogramTile()
{
    spectrogram.removeMouseListener (&clicks);
    spectrogram.onHover = nullptr;
}

void SpectrogramTile::Clicks::mouseDown (const juce::MouseEvent&)
{
    if (tile.onSelect)
        tile.onSelect();
}

void SpectrogramTile::mouseDown (const juce::MouseEvent&)
{
    if (onSelect)
        onSelect();
}

void SpectrogramTile::setLabel (const juce::String& text)
{
    if (text == label)
        return;
    label = text;
    spectrogram.setTitle (label + " spectrogram");
    repaint (0, 0, getWidth(), headerH);
}

void SpectrogramTile::setSelected (bool on)
{
    if (on == selected)
        return;
    selected = on;
    repaint();
}

void SpectrogramTile::setReading (const Reading& r)
{
    auto same = [] (double x, double y) { return juce::exactlyEqual (x, y) || (std::isnan (x) && std::isnan (y)); };
    const bool moved = r.live != shown.live || ! same (r.momentary, shown.momentary) || ! same (r.shortTerm, shown.shortTerm)
                       || ! same (r.truePeakMax, shown.truePeakMax);
    shown = r;
    if (moved)
        repaint (0, 0, getWidth(), headerH);
}

void SpectrogramTile::setBands (const std::vector<float>& bands)
{
    if (bands == hz)
        return;
    hz = bands;
    axis.setBands (hz);
    spectrogram.clear();
}

void SpectrogramTile::push (const std::uint8_t* data, int count, int bands, const std::uint8_t* clash)
{
    if (count <= 0 || bands <= 0)
        return;
    ni::ui::Spectrogram::Batch batch;
    batch.data = data;
    batch.count = count;
    batch.bands = bands;
    batch.clash = clash;
    spectrogram.push (batch);
}

void SpectrogramTile::setClashShown (bool on)
{
    spectrogram.setClash (on);
}

void SpectrogramTile::setPaused (bool on)
{
    spectrogram.setPaused (on);
}

void SpectrogramTile::hover (const std::optional<ni::ui::Spectrogram::Sample>& s)
{
    juce::StringArray next = noReadout();
    if (s.has_value())
        next = { format::readFrequency (hz, s->band), format::readAge (s->age), format::readLevel (s->level) };
    if (next == readout)
        return;
    readout = next;
    repaint (0, getHeight() - footerH, getWidth(), footerH);
}

juce::Rectangle<int> SpectrogramTile::well() const
{
    return getLocalBounds().withTrimmedTop (headerH).withTrimmedBottom (footerH).withTrimmedLeft (axisW).withTrimmedRight (4);
}

void SpectrogramTile::paint (juce::Graphics& g)
{
    const auto bounds = getLocalBounds().toFloat();
    g.fillAll (c::bg100);
    g.setColour (selected ? c::uv : c::line100);
    g.drawRect (bounds, uv::tok::stroke::strokeHair);

    /* The header: the name, and M / S / TP at the right. */
    const auto header = bounds.withHeight ((float) headerH).reduced (8.0f, 0.0f);
    const auto valueFont = uv::type::font (uv::tok::type::value);
    const auto hintFont = uv::type::font (uv::tok::type::hint);
    const auto& labelStyle = uv::tok::type::label;
    const auto labelFont = uv::type::font (labelStyle);

    float right = header.getRight();
    const std::pair<const char*, double> minis[] { { "TP", shown.truePeakMax }, { "S", shown.shortTerm }, { "M", shown.momentary } };
    for (const auto& [key, v] : minis)
    {
        const auto text = format::compact (v);
        const float w = std::max (36.0f, uv::type::width (valueFont, text));
        uv::type::draw (g, text, { right - w, header.getY(), w, header.getHeight() }, valueFont,
                        shown.live ? c::ink : c::inkDim, juce::Justification::centredRight);
        right -= w + 4.0f;
        const float kw = uv::type::width (labelFont, key);
        uv::type::draw (g, uv::type::cased (labelStyle, key), { right - kw, header.getY(), kw, header.getHeight() },
                        labelFont, c::inkMuted, juce::Justification::centredRight);
        right -= kw + 12.0f;
    }
    auto name = header.withRight (right);
    const auto nameText = label.isNotEmpty() ? label : "Bus " + juce::String (slotNumber);
    uv::type::draw (g, nameText, name, valueFont, selected ? c::uv : c::ink);
    if (! shown.live)
    {
        const float w = uv::type::width (valueFont, nameText);
        uv::type::draw (g, "idle", name.withTrimmedLeft (w + 8.0f), hintFont, c::inkDim);
    }

    /* The well round the picture. */
    g.setColour (c::bg000);
    g.fillRect (well());
    g.setColour (c::line200);
    g.drawRect (well().toFloat(), uv::tok::stroke::strokeHair);

    /* The crosshair's readout. */
    const auto footer = bounds.withTrimmedTop (bounds.getHeight() - (float) footerH).withTrimmedLeft ((float) axisW);
    const char* keys[] { "freq", "age", "level" };
    float x = footer.getX();
    for (int i = 0; i < 3; ++i)
    {
        const float kw = uv::type::width (labelFont, uv::type::cased (labelStyle, keys[i]));
        uv::type::draw (g, uv::type::cased (labelStyle, keys[i]), { x, footer.getY(), kw, footer.getHeight() }, labelFont,
                        c::inkMuted);
        x += kw + 6.0f;
        uv::type::draw (g, readout[i], { x, footer.getY(), 72.0f, footer.getHeight() }, hintFont, c::ink);
        x += 80.0f;
    }

    ni::ui::paintChildLights (g, *this);
}

void SpectrogramTile::resized()
{
    const auto w = well();
    spectrogram.setBounds (w.reduced (1));
    axis.setBounds (0, w.getY() - ni::ui::FrequencyAxis::overhang, axisW, w.getHeight() + 2 * ni::ui::FrequencyAxis::overhang);
    axis.setPicture ((float) ni::ui::FrequencyAxis::overhang + 1.0f, (float) w.getHeight() - 2.0f);
}

/* ---------------------------------------------------------------- area */

TileArea::TileArea()
{
    setInterceptsMouseClicks (false, true);
}

TileArea::~TileArea() = default;

void TileArea::setSlots (const std::vector<int>& slots)
{
    std::vector<std::unique_ptr<SpectrogramTile>> next;
    for (int s : slots)
    {
        auto it = std::find_if (tiles.begin(), tiles.end(), [s] (const auto& t) { return t != nullptr && t->slot() == s; });
        if (it != tiles.end())
            next.push_back (std::move (*it));
        else
        {
            auto t = std::make_unique<SpectrogramTile> (s);
            t->onSelect = [this, s] {
                if (onSelect)
                    onSelect (s);
            };
            addAndMakeVisible (*t);
            next.push_back (std::move (t));
        }
    }
    tiles = std::move (next);
    resized();
    repaint();
}

SpectrogramTile* TileArea::tile (int slot) const
{
    for (const auto& t : tiles)
        if (t->slot() == slot)
            return t.get();
    return nullptr;
}

void TileArea::setLayout (Layout l)
{
    if (l == layout)
        return;
    layout = l;
    resized();
}

juce::Point<int> TileArea::shape() const
{
    const int n = (int) tiles.size();
    if (n == 0)
        return { 0, 0 };
    if (layout == Layout::stack)
        return { 1, n };
    const int cols = (int) std::ceil (std::sqrt ((double) n));
    return { cols, (n + cols - 1) / cols };
}

void TileArea::setEmptyText (const juce::String& headline, const juce::String& detail)
{
    if (headline == emptyHeadline && detail == emptyDetail)
        return;
    emptyHeadline = headline;
    emptyDetail = detail;
    repaint();
}

void TileArea::paint (juce::Graphics& g)
{
    if (! tiles.empty())
        return;
    const auto bounds = getLocalBounds().toFloat();
    g.setColour (c::bg100);
    g.fillRect (bounds);
    g.setColour (c::line100);
    g.drawRect (bounds, uv::tok::stroke::strokeHair);
    const auto mid = bounds.getCentreY();
    uv::type::draw (g, emptyHeadline, { bounds.getX(), mid - 22.0f, bounds.getWidth(), 20.0f },
                    uv::type::font (uv::tok::type::value), c::ink, juce::Justification::centred);
    uv::type::draw (g, emptyDetail, { bounds.getX(), mid + 2.0f, bounds.getWidth(), 16.0f },
                    uv::type::font (uv::tok::type::hint), c::inkMuted, juce::Justification::centred);
}

void TileArea::resized()
{
    const auto s = shape();
    if (s.x == 0)
        return;
    const auto b = getLocalBounds();
    const int w = (b.getWidth() - (s.x - 1) * gap) / s.x;
    const int h = (b.getHeight() - (s.y - 1) * gap) / s.y;
    for (int i = 0; i < (int) tiles.size(); ++i)
    {
        const int col = i % s.x, row = i / s.x;
        tiles[(size_t) i]->setBounds (b.getX() + col * (w + gap), b.getY() + row * (h + gap), w, h);
    }
}

} // namespace ni::sound_analysis

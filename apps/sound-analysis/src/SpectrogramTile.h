// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * One watched channel's spectrogram, and the area that lays any number of
 * them out.
 *
 * A TILE, top to bottom:
 *
 *   header   the channel's name (uv when selected), "idle" when its bus is,
 *            and its mini readouts at the right: M, S and TP, one decimal
 *   picture  the kit's Spectrogram in its well (bg-000 on a line-200
 *            hairline), the kit's FrequencyAxis at its left
 *   footer   the crosshair's readout -- frequency, age, level -- or a dash
 *            for each while the pointer is away
 *
 * The picture holds the kit's 754 columns (about sixteen seconds) whatever
 * the tile's width, stretched to it; a window made larger shows the same
 * time in more pixels. The clash of the compared pair is the picture's own
 * clash layer, drawn over channel A only.
 *
 * A click anywhere on a tile selects its channel; the crosshair still
 * answers the pointer and the keys as the kit's Spectrogram does.
 *
 * THE AREA is a grid (columns = the square root of the count, rounded up)
 * or a stack (one column), with space-2 between tiles. With no tile it says
 * what to do instead: the empty state.
 */
#pragma once

#include "FrequencyAxis.h"
#include "Model.h"
#include "Spectrogram.h"

#include <juce_gui_basics/juce_gui_basics.h>

#include <functional>
#include <memory>
#include <vector>

namespace ni::sound_analysis
{

class SpectrogramTile final : public juce::Component
{
public:
    static constexpr int headerH = 24;
    static constexpr int footerH = 18;
    static constexpr int axisW = 36;

    explicit SpectrogramTile (int slot);
    ~SpectrogramTile() override;

    int slot() const noexcept { return slotNumber; }

    void setLabel (const juce::String&);
    const juce::String& getLabel() const noexcept { return label; }
    void setSelected (bool);
    bool isSelected() const noexcept { return selected; }
    /* The mini readouts and the live state. */
    void setReading (const Reading&);
    /* The analyzer's band centres: a new axis clears the picture. */
    void setBands (const std::vector<float>& hz);

    /* `count` columns of `bands` bytes, and the clash for the same columns
     * (or null). */
    void push (const std::uint8_t* data, int count, int bands, const std::uint8_t* clash);
    void setClashShown (bool);
    void setPaused (bool);

    ni::ui::Spectrogram& picture() noexcept { return spectrogram; }
    /* What the footer says: "1.2 kHz", "−0.42 s", "−32.1 dB". */
    const juce::StringArray& crosshair() const noexcept { return readout; }

    std::function<void()> onSelect;

    void paint (juce::Graphics&) override;
    void resized() override;
    void mouseDown (const juce::MouseEvent&) override;

private:
    struct Clicks final : public juce::MouseListener
    {
        explicit Clicks (SpectrogramTile& t) : tile (t) {}
        void mouseDown (const juce::MouseEvent&) override;
        SpectrogramTile& tile;
    };

    void hover (const std::optional<ni::ui::Spectrogram::Sample>&);
    juce::Rectangle<int> well() const;

    const int slotNumber;
    juce::String label;
    bool selected = false;
    Reading shown;
    std::vector<float> hz;
    juce::StringArray readout;

    ni::ui::FrequencyAxis axis;
    ni::ui::Spectrogram spectrogram;
    Clicks clicks { *this };

    JUCE_DECLARE_NON_COPYABLE (SpectrogramTile)
};

class TileArea final : public juce::Component
{
public:
    enum class Layout
    {
        grid,
        stack,
    };

    static constexpr int gap = 8;

    TileArea();
    ~TileArea() override;

    /* One tile per slot, in this order: tiles kept by slot, new ones made,
     * the rest dropped. */
    void setSlots (const std::vector<int>& slots);
    SpectrogramTile* tile (int slot) const;
    int count() const noexcept { return (int) tiles.size(); }

    void setLayout (Layout);
    Layout getLayout() const noexcept { return layout; }
    /* The (columns, rows) the current layout gives. */
    juce::Point<int> shape() const;

    /* What the area says with no tile. */
    void setEmptyText (const juce::String& headline, const juce::String& detail);
    const juce::String& getEmptyHeadline() const noexcept { return emptyHeadline; }

    /* A tile was clicked. */
    std::function<void (int slot)> onSelect;

    void paint (juce::Graphics&) override;
    void resized() override;

private:
    std::vector<std::unique_ptr<SpectrogramTile>> tiles;
    Layout layout = Layout::grid;
    juce::String emptyHeadline, emptyDetail;

    JUCE_DECLARE_NON_COPYABLE (TileArea)
};

} // namespace ni::sound_analysis

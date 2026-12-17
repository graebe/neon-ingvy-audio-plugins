// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * A spectrogram's frequency scale, for a picture of any height: the decades
 * and their halves (10 ... 20k) placed by the analyzer's own band centres,
 * each a label, right-aligned, and a 4 px tick pointing at the height it
 * names. NI Spectrogram's rule (its Scales.cpp, freqMarks) as a kit piece,
 * for NI Sound Analysis's tiles, whose pictures are as tall as the window
 * makes them.
 *
 * THE AXIS SPANS BAND EDGES, the list holds CENTRES: with three or more
 * centres the axis is widened by half a band each way, and the end marks
 * live in that half band. A mark within 1e-6 of an end is at that end. A
 * label the height of the picture cannot hold -- closer than a line to the
 * last one drawn -- is left out, so a short tile reads 100 / 1k / 10k rather
 * than a smear.
 *
 * Display only. The component's top and bottom are the picture's: a label at
 * an end hangs half a line past it, which the caller leaves room for
 * (`overhang`).
 */
#pragma once

#include <juce_gui_basics/juce_gui_basics.h>

#include <vector>

namespace ni::ui
{

class FrequencyAxis final : public juce::Component
{
public:
    /* How far a label at an end hangs past the picture. */
    static constexpr int overhang = 7;

    struct Mark
    {
        juce::String label;
        /* From the picture's top, in pixels of `height`. */
        float y = 0.0f;
    };

    /* The marks for a picture `height` tall, band 0 at the bottom. */
    static std::vector<Mark> marks (const std::vector<float>& hz, float height);

    /* "200 Hz", "1.2 kHz": the unit follows the number. */
    static juce::String asHz (double hz);

    FrequencyAxis();

    /* The band centres the picture is drawn against. */
    void setBands (std::vector<float> hz);
    const std::vector<float>& getBands() const noexcept { return bands; }

    /* The picture's top and height, in this component's pixels. */
    void setPicture (float top, float height);

    void paint (juce::Graphics&) override;

private:
    std::vector<float> bands;
    float pictureTop = 0.0f, pictureHeight = 0.0f;

    JUCE_DECLARE_NON_COPYABLE (FrequencyAxis)
};

} // namespace ni::ui

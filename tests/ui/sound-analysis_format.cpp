// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * NI Sound Analysis's numbers and words (apps/sound-analysis/src/Format.h):
 * the readouts' dashes, the clock, the crosshair, the problem list's
 * columns and what an event is explained as -- and the kit's FrequencyAxis,
 * whose marks the tiles draw.
 */
#include "Format.h"
#include "FrequencyAxis.h"
#include "UvTokens.h"

#include <doctest.h>

#include <cmath>
#include <limits>

using namespace ni::sound_analysis;

namespace
{
const double inf = std::numeric_limits<double>::infinity();
const double notANumber = std::numeric_limits<double>::quiet_NaN();
const juce::String dash = juce::String::fromUTF8 ("\xe2\x80\x94");
const juce::String minus = juce::String::fromUTF8 ("\xe2\x88\x92");

std::vector<float> logBands (int n, double lo, double hi)
{
    std::vector<float> out;
    for (int i = 0; i < n; ++i)
        out.push_back ((float) std::exp (std::log (lo) + (std::log (hi) - std::log (lo)) * i / (n - 1)));
    return out;
}
} // namespace

TEST_CASE ("sound-analysis: an absent reading is a dash, never -inf or nan")
{
    CHECK (format::lufs (-inf) == dash);
    CHECK (format::lufs (notANumber) == dash);
    CHECK (format::lu (-inf) == dash);
    CHECK (format::peak (-inf, "dBTP") == dash);
    CHECK (format::correlation (notANumber) == dash);
    CHECK (format::compact (-inf) == dash);
    CHECK (format::sampleRate (0) == dash);
}

TEST_CASE ("sound-analysis: readings are written as NI Loudness Meter writes them")
{
    CHECK (format::lufs (-23.04) == "-23.0 LUFS");
    CHECK (format::lu (6.13) == "6.1 LU");
    CHECK (format::peak (-0.42, "dBTP") == "-0.4 dBTP");
    CHECK (format::compact (-18.25) == "-18.2");
    CHECK (format::correlation (0.824) == "+0.82");
    CHECK (format::correlation (-0.31) == minus + "0.31");
    CHECK (format::correlation (0.0) == "0.00");
    CHECK (format::sampleRate (48000) == "48 kHz");
    CHECK (format::sampleRate (44100) == "44.1 kHz");
}

TEST_CASE ("sound-analysis: the session clock is m:ss.s")
{
    CHECK (format::clock (0.0) == "0:00.0");
    CHECK (format::clock (62.34) == "1:02.3");
    CHECK (format::clock (-1.0) == "0:00.0");
    CHECK (format::clock (3600.0) == "60:00.0");
}

TEST_CASE ("sound-analysis: the crosshair reads levels through the engine's mapping")
{
    CHECK (std::isinf (format::dbForLevel (0)));
    CHECK (format::dbForLevel (255) == doctest::Approx (0.0));
    CHECK (format::readLevel (0) == "< " + minus + "96 dB");
    CHECK (format::readLevel (255) == "0.0 dB");
    CHECK (format::readLevel (170) == minus + "32.0 dB");
    CHECK (format::readAge (0) == "now");
    CHECK (format::readAge (47) == minus + "1.00 s");
    const std::vector<float> hz { 50.0f, 1234.0f };
    CHECK (format::readFrequency (hz, 0) == "50 Hz");
    CHECK (format::readFrequency (hz, 1) == "1.2 kHz");
    CHECK (format::readFrequency (hz, 2) == dash);
}

TEST_CASE ("sound-analysis: a problem's band and value are in its kind's unit")
{
    const auto enDash = juce::String::fromUTF8 ("\xe2\x80\x93");
    CHECK (format::frequencyRange (0.0f, 0.0f).isEmpty());
    CHECK (format::frequencyRange (55.0f, 110.0f) == "55" + enDash + "110 Hz");
    CHECK (format::frequencyRange (800.0f, 2400.0f) == "0.8" + enDash + "2.4 kHz");
    CHECK (format::frequencyRange (100.0f, 100.0f) == "100 Hz");

    Problem p;
    p.kind = Kind::truePeakOver;
    p.value = -0.3f;
    CHECK (format::value (p) == minus + "0.3 dBTP");
    p.kind = Kind::phase;
    p.value = -0.45f;
    CHECK (format::value (p) == minus + "0.45");
    p.kind = Kind::masking;
    p.value = 3.2f;
    CHECK (format::value (p) == "3.2 dB");
    p.kind = Kind::dropout;
    p.value = 7.0f;
    CHECK (format::value (p) == "7.0 ms");
}

TEST_CASE ("sound-analysis: every kind has a name, and an explanation quotes its rule")
{
    for (int k = 0; k <= (int) Kind::other; ++k)
        CHECK (format::kindName ((Kind) k).isNotEmpty());

    Target t;
    t.name = "EBU R128";
    Problem p;
    p.kind = Kind::truePeakOver;
    p.severity = Severity::critical;
    p.start = 7.5;
    p.end = 7.9;
    p.value = -0.3f;
    const auto tp = format::explain (p, "Vocals", -1.0, t);
    CHECK (tp.startsWith ("True-peak over on Vocals, 0:07.5 to 0:07.9."));
    CHECK (tp.contains (minus + "1.0 dBTP ceiling"));

    p.kind = Kind::masking;
    p.open = true;
    p.freqLo = 55.0f;
    p.freqHi = 110.0f;
    const auto mask = format::explain (p, "Kick and Bass", -1.0, t);
    CHECK (mask.contains ("(still open)"));
    CHECK (mask.contains ("within 6 dB"));
    CHECK (mask.contains ("110 Hz"));

    p.kind = Kind::loudnessAbove;
    p.value = -19.0f;
    CHECK (format::explain (p, "Bass", -1.0, t).contains ("from EBU R128's"));
    CHECK (format::value (p) == minus + "19.0 LU");
}

TEST_CASE ("kit: the frequency axis places the decades by the band centres")
{
    const auto hz = logBands (256, 20.0, 20000.0);
    const auto marks = ni::ui::FrequencyAxis::marks (hz, 256.0f);
    REQUIRE (! marks.empty());
    /* Lowest at the bottom: the list runs bottom to top. */
    for (size_t i = 1; i < marks.size(); ++i)
        CHECK (marks[i].y < marks[i - 1].y);
    bool sawK = false;
    for (const auto& m : marks)
        sawK = sawK || m.label == "1k";
    CHECK (sawK);

    /* A short picture keeps the decades and drops what would touch. */
    const auto shortMarks = ni::ui::FrequencyAxis::marks (hz, 60.0f);
    CHECK (shortMarks.size() < marks.size());
    for (size_t i = 1; i < shortMarks.size(); ++i)
        CHECK (shortMarks[i - 1].y - shortMarks[i].y >= uv::tok::type::label.lineHeight - 1e-3f);

    CHECK (ni::ui::FrequencyAxis::marks ({ 100.0f }, 100.0f).empty());
    CHECK (ni::ui::FrequencyAxis::asHz (999.6) == "1000 Hz");
    CHECK (ni::ui::FrequencyAxis::asHz (1500.0) == "1.5 kHz");
}

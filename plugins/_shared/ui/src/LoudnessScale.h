// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The loudness scale and the numbers on it: what the history, the bars and a
 * readout share, so the three can never disagree about where -23 is or how
 * it is written. NI Loudness Meter's and NI Sound Analysis's alike (the
 * kit's rule for anything two products draw).
 *
 * THE EBU SCALES FOLLOW THE TARGET (EBU Tech 3341): EBU +9 runs from 18 LU
 * below the target to 9 above it, EBU +18 from 36 below to 18 above, so the
 * target sits at the same height whichever target is chosen. Wide is a
 * fixed -60 to 0 LUFS, for material nowhere near any target.
 *
 * TEXT. One decimal, as Tech 3341 asks; LU signed (+2.0 LU); an absent
 * reading -- minus infinity, or not a number -- a dash. The unit is always
 * written.
 */
#pragma once

#include <juce_core/juce_core.h>

#include <cmath>
#include <limits>

namespace ni::ui::loudness
{

/* A reading that does not exist yet. */
constexpr double none = -std::numeric_limits<double>::infinity();

/* The most channels a meter shows a true peak for. */
constexpr int maxChannels = 16;

/* One 100 ms hop of a loudness history. Floats: a day of it is ten
 * megabytes. A level that is not known is minus infinity. */
struct Hop
{
    float momentary = (float) none;
    float shortTerm = (float) none;
    float truePeak = (float) none;
};

struct Range
{
    double low = -41.0;
    double high = -14.0;
    /* The grid's step, LU. */
    double step = 3.0;

    double fraction (double lufs) const { return (lufs - low) / (high - low); }
};

/* The scale's choice (EBU +9, EBU +18, Wide), around `target` LUFS. */
inline Range of (int choice, double target)
{
    switch (choice)
    {
        case 0: return { target - 18.0, target + 9.0, 3.0 };
        case 1: return { target - 36.0, target + 18.0, 6.0 };
        default: return { -60.0, 0.0, 6.0 };
    }
}

/* The true-peak bars' range, dBTP. */
constexpr double peakLow = -60.0;
constexpr double peakHigh = 3.0;

inline bool present (double v) { return std::isfinite (v); }

/* What a readout says for a reading that is not there. */
inline juce::String dash() { return juce::String::fromUTF8 ("\xe2\x80\x94"); }

/* A loudness: LUFS, or LU relative to `target` when `relative`. */
inline juce::String loudness (double lufs, bool relative, double target)
{
    if (! present (lufs))
        return dash();
    if (relative)
    {
        const double lu = lufs - target;
        return (lu >= 0.05 ? "+" : "") + juce::String (lu, 1) + " LU";
    }
    return juce::String (lufs, 1) + " LUFS";
}

/* A ratio or a range in LU. */
inline juce::String lu (double v)
{
    return present (v) ? juce::String (v, 1) + " LU" : dash();
}

/* A peak, with its unit ("dBTP", "dBFS"). */
inline juce::String peak (double db, const char* unit)
{
    return present (db) ? juce::String (db, 1) + " " + unit : dash();
}

/* Seconds as h:mm:ss. */
inline juce::String duration (double seconds)
{
    const auto s = (int) std::floor (seconds);
    return juce::String::formatted ("%d:%02d:%02d", s / 3600, (s / 60) % 60, s % 60);
}

} // namespace ni::ui::loudness

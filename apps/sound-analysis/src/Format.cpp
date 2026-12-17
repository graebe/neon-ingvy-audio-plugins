// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The window's numbers and words. Format.h has the rules.
 */
#include "Format.h"

#include <cmath>
#include <limits>

namespace ni::sound_analysis::format
{

namespace
{
namespace kit = ni::ui::loudness;

const juce::String minus = juce::String::fromUTF8 ("\xe2\x88\x92");
const juce::String enDash = juce::String::fromUTF8 ("\xe2\x80\x93");

bool present (double v) { return std::isfinite (v); }

/* A number with the minus sign. */
juce::String signedNumber (double v, int decimals, bool plus)
{
    const juce::String digits (std::abs (v), decimals);
    const bool zero = digits.getDoubleValue() == 0.0;
    if (v < 0.0 && ! zero)
        return minus + digits;
    return (plus && ! zero ? "+" : "") + digits;
}

juce::String number (double v, int decimals)
{
    return signedNumber (v, decimals, false);
}
} // namespace

juce::String dash() { return kit::dash(); }

juce::String lufs (double v) { return kit::loudness (v, false, 0.0); }
juce::String lu (double v) { return kit::lu (v); }
juce::String peak (double db, const char* unit) { return kit::peak (db, unit); }

juce::String compact (double v)
{
    return present (v) ? juce::String (v, 1) : dash();
}

juce::String correlation (double v)
{
    return present (v) ? signedNumber (v, 2, true) : dash();
}

juce::String sampleRate (std::uint32_t hz)
{
    if (hz == 0)
        return dash();
    const double k = hz / 1000.0;
    return (std::abs (k - std::round (k)) < 1e-9 ? juce::String ((int) std::round (k)) : juce::String (k, 1)) + " kHz";
}

juce::String clock (double seconds)
{
    if (! present (seconds) || seconds < 0.0)
        seconds = 0.0;
    const auto tenths = (long long) std::floor (seconds * 10.0 + 1e-6);
    const auto s = tenths / 10;
    return juce::String::formatted ("%d:%02d.%d", (int) (s / 60), (int) (s % 60), (int) (tenths % 10));
}

double dbForLevel (int level)
{
    if (level <= 0)
        return -std::numeric_limits<double>::infinity();
    return dbFloor + (juce::jmin (255, level) / 255.0) * (dbCeil - dbFloor);
}

juce::String readLevel (int level)
{
    const double db = dbForLevel (level);
    if (! present (db))
        return "< " + minus + juce::String ((int) std::abs (dbFloor)) + " dB";
    return number (db, 1) + " dB";
}

juce::String readAge (int columns)
{
    const double t = columns >= 0 ? columns / columnsPerSecond : 0.0;
    if (t < 0.005)
        return "now";
    return minus + juce::String (t, 2) + " s";
}

juce::String readFrequency (const std::vector<float>& hz, int band)
{
    if (band < 0 || band >= (int) hz.size())
        return dash();
    const double f = hz[(size_t) band];
    return f < 1000.0 ? juce::String ((int) std::floor (f + 0.5)) + " Hz" : juce::String (f / 1000.0, 1) + " kHz";
}

juce::String frequencyRange (float lo, float hi)
{
    if (! (lo > 0.0f) && ! (hi > 0.0f))
        return {};
    if (! (hi > lo))
        hi = lo;
    const bool k = hi >= 1000.0f;
    auto num = [k] (float f) {
        return k ? juce::String (f / 1000.0, 1) : juce::String ((int) std::floor (f + 0.5f));
    };
    const juce::String unit = k ? " kHz" : " Hz";
    if (std::abs (hi - lo) < 0.5f)
        return num (lo) + unit;
    return num (lo) + enDash + num (hi) + unit;
}

juce::String kindName (Kind k)
{
    switch (k)
    {
        case Kind::truePeakOver: return "True-peak over";
        case Kind::clipping: return "Clipping";
        case Kind::loudnessAbove: return "Too loud";
        case Kind::loudnessBelow: return "Too quiet";
        case Kind::masking: return "Masking";
        case Kind::lowEndExcess: return "Low-end excess";
        case Kind::resonance: return "Resonance";
        case Kind::phase: return "Phase";
        case Kind::monoCompatibility: return "Mono compatibility";
        case Kind::dcOffset: return "DC offset";
        case Kind::silence: return "Silence";
        case Kind::dropout: return "Dropout";
        case Kind::other: break;
    }
    return "Problem";
}

juce::String severityName (Severity s)
{
    switch (s)
    {
        case Severity::info: return "info";
        case Severity::warning: return "warning";
        case Severity::critical: return "critical";
    }
    return {};
}

juce::String value (const Problem& p)
{
    const double v = p.value;
    if (! present (v))
        return dash();
    switch (p.kind)
    {
        case Kind::truePeakOver: return number (v, 1) + " dBTP";
        case Kind::clipping: return juce::String ((int) std::round (v)) + " smp";
        case Kind::loudnessAbove:
        case Kind::loudnessBelow: return signedNumber (v, 1, true) + " LU";
        case Kind::masking:
        case Kind::lowEndExcess:
        case Kind::resonance: return number (v, 1) + " dB";
        case Kind::phase: return signedNumber (v, 2, true);
        case Kind::monoCompatibility: return number (v, 1) + " LU";
        case Kind::dcOffset:
        case Kind::silence: return number (v, 1) + " dBFS";
        case Kind::dropout: return juce::String (v, 1) + " ms";
        case Kind::other: break;
    }
    return juce::String (v, 2);
}

juce::String explain (const Problem& p, const juce::String& who, double ceiling, const Target& target)
{
    const auto at = clock (p.start) + (p.open ? " (still open)" : " to " + clock (p.end));
    const auto band = frequencyRange (p.freqLo, p.freqHi);
    const auto in = band.isEmpty() ? juce::String() : " around " + band;
    const auto v = value (p);
    juce::String why;
    switch (p.kind)
    {
        case Kind::truePeakOver:
            why = "True peak reached " + v + ", above the " + number (ceiling, 1)
                  + " dBTP ceiling: a lossy encoder may clip it (critical above "
                  + number (rule::truePeakCriticalDbtp, 1) + " dBTP).";
            break;
        case Kind::clipping:
            why = juce::String (rule::clipRun) + " or more samples in a row at full scale (|x| " + juce::String::fromUTF8 ("\xe2\x89\xa5 ")
                  + juce::String (rule::clipLevel, 3) + "): the signal is clipped.";
            break;
        case Kind::loudnessAbove:
        case Kind::loudnessBelow:
            why = juce::String ("Loudness ") + v + " from " + target.name + "'s " + number (target.loudness, 1) + " LUFS: short-term "
                  + juce::String (rule::shortTermSlackLu, 0) + " LU past its " + juce::String::fromUTF8 ("\xc2\xb1")
                  + juce::String (target.tolerance, 1) + " LU for " + juce::String (rule::loudnessHoldS, 0)
                  + " s, or integrated outside it after " + juce::String (rule::integratedAfterS, 0) + " s.";
            break;
        case Kind::masking:
            why = "Both channels within " + juce::String (rule::maskingWithinDb, 0) + " dB of each other (" + v + " apart)" + in
                  + ", both above " + number (rule::maskingFloorDb, 0) + " dB for " + juce::String (rule::maskingHoldS, 0)
                  + " s: they fight for the same band.";
            break;
        case Kind::lowEndExcess:
            why = "Energy below " + juce::String ((int) rule::lowEndHz) + " Hz is " + v + " over a pink balance (limit "
                  + juce::String (rule::lowEndExcessDb, 0) + " dB) for " + juce::String (rule::lowEndHoldS, 0) + " s.";
            break;
        case Kind::resonance:
            why = "A band" + in + " stands " + v + " above its neighbours (limit " + juce::String (rule::resonanceDb, 0)
                  + " dB) for " + juce::String (rule::resonanceHoldS, 0) + " s: a ringing resonance.";
            break;
        case Kind::phase:
            why = "Correlation " + v + " stayed below " + number (rule::phaseBelow, 1) + " for "
                  + juce::String (rule::phaseHoldS, 0) + " s (critical below " + number (rule::phaseCritical, 1)
                  + "): left and right cancel in mono.";
            break;
        case Kind::monoCompatibility:
            why = "The mono sum is " + v + " quieter than the stereo (limit " + juce::String (rule::monoDropLu, 0)
                  + " LU) for " + juce::String (rule::monoHoldS, 0) + " s.";
            break;
        case Kind::dcOffset:
            why = "The mean sits at " + v + ", above " + number (rule::dcDbfs, 0)
                  + " dBFS over a second: a DC offset eats headroom.";
            break;
        case Kind::silence:
            why = "A live bus peaking at " + v + ", below " + number (rule::silenceDbfs, 0) + " dBFS for "
                  + juce::String (rule::silenceHoldS, 0) + " s: muted, or nothing routed.";
            break;
        case Kind::dropout:
            why = "A signal above " + number (rule::dropoutFromDbfs, 0) + " dBFS fell to digital zero for " + v
                  + " (at least " + juce::String (rule::dropoutMs, 0) + " ms), or the bus dropped frames.";
            break;
        case Kind::other:
            why = "Value " + v + ".";
            break;
    }
    return kindName (p.kind) + " on " + who + ", " + at + ". " + why;
}

} // namespace ni::sound_analysis::format

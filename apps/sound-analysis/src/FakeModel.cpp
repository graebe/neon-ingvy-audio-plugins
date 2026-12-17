// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * Synthetic channels for the tests and the demo. FakeModel.h has the cast.
 */
#include "FakeModel.h"

#include <algorithm>
#include <cmath>

namespace ni::sound_analysis
{

namespace
{
constexpr int bandCount = 256;
constexpr double twoPi = 6.283185307179586;

/* A smooth bump in octaves around `centre`. */
double bump (double f, double centre, double widthOct)
{
    const double d = std::log2 (f / centre) / widthOct;
    return std::exp (-0.5 * d * d);
}

std::uint8_t toByte (double db)
{
    const double t = (db - dbFloor) / (dbCeil - dbFloor);
    return (std::uint8_t) juce::jlimit (0, 255, (int) std::lround (t * 255.0));
}

/* A small, stable hash for the noise floor. */
std::uint32_t hash (long long a, int b, int c)
{
    auto x = (std::uint32_t) (a * 2654435761LL) ^ (std::uint32_t) (b * 40503) ^ (std::uint32_t) (c * 9973);
    x ^= x >> 13;
    x *= 0x5bd1e995u;
    x ^= x >> 15;
    return x;
}

/* Each live channel's loudness around its own level. */
double baseOf (int slot)
{
    switch (slot)
    {
        case 1: return -14.5;
        case 2: return -16.0;
        case 3: return -18.5;
        default: return -30.0;
    }
}

double momentaryAt (int slot, double t)
{
    return baseOf (slot) + 2.2 * std::sin (t * 1.7 + slot) + 0.9 * std::sin (t * 5.3 + 2.0 * slot);
}

double shortTermAt (int slot, double t)
{
    return baseOf (slot) + 0.8 * std::sin (t * 0.4 + slot);
}

/* The schedule of one cycle: kind, severity, slot, other, start, end, band,
 * value. */
struct Scheduled
{
    Kind kind;
    Severity severity;
    int slot, other;
    double start, end;
    float lo, hi, value;
};

constexpr Scheduled schedule[] {
    { Kind::masking, Severity::info, 1, 2, 1.0, 6.0, 55.0f, 110.0f, 3.2f },
    { Kind::truePeakOver, Severity::warning, 3, 0, 7.5, 7.9, 0.0f, 0.0f, -0.3f },
    { Kind::lowEndExcess, Severity::info, 2, 0, 9.0, 14.0, 20.0f, 120.0f, 7.4f },
    { Kind::resonance, Severity::info, 3, 0, 12.0, 15.0, 2400.0f, 2600.0f, 13.1f },
    { Kind::clipping, Severity::critical, 1, 0, 16.0, 16.4, 0.0f, 0.0f, 4.0f },
    { Kind::loudnessAbove, Severity::warning, 1, 0, 10.5, 19.5, 0.0f, 0.0f, 8.8f },
    { Kind::silence, Severity::info, 5, 0, 2.0, 18.0, 0.0f, 0.0f, -96.0f },
};
} // namespace

FakeModel::FakeModel (bool withBuses) : buses (withBuses)
{
    const double lo = std::log (20.0), hi = std::log (20000.0);
    for (int b = 0; b < bandCount; ++b)
        hz.push_back ((float) std::exp (lo + (hi - lo) * b / (bandCount - 1)));

    const double noLimit = none;
    table = {
        { "EBU R128", -23.0, 0.5, -1.0, noLimit },
        { "EBU R128 s1 (short-form)", -23.0, 0.5, -1.0, -18.0 },
        { "Spotify", -14.0, 1.0, -1.0, noLimit },
        { "Apple Music", -16.0, 1.0, -1.0, noLimit },
        { "YouTube", -14.0, 1.0, -1.0, noLimit },
    };
}

void FakeModel::setTime (double seconds)
{
    wall = nullptr;
    time = seconds;
}

void FakeModel::followWallClock()
{
    wall = [] { return juce::Time::getMillisecondCounterHiRes() / 1000.0; };
    origin = wall();
}

double FakeModel::now()
{
    return std::max (0.0, (wall ? wall() : time) - origin);
}

bool FakeModel::live (int slot) const
{
    return buses && slot >= 1 && slot <= 3;
}

juce::String FakeModel::labelOf (int slot) const
{
    switch (slot)
    {
        case 1: return "Kick";
        case 2: return "Bass";
        case 3: return "Vocals";
        case 5: return "Pads";
        default: return {};
    }
}

std::vector<SlotInfo> FakeModel::scan()
{
    std::vector<SlotInfo> out;
    for (int s = 1; s <= maxSlots; ++s)
    {
        SlotInfo info;
        info.slot = s;
        info.exists = buses && labelOf (s).isNotEmpty();
        info.live = info.exists && live (s);
        info.sampleRate = info.exists ? 48000u : 0u;
        info.label = info.exists ? labelOf (s) : juce::String();
        out.push_back (info);
    }
    return out;
}

void FakeModel::setWatched (const std::vector<int>& slots)
{
    std::map<int, Channel> kept;
    for (int s : slots)
    {
        auto it = channels.find (s);
        if (it != channels.end())
            kept[s] = it->second;
        else
        {
            /* A new reader starts at the present, as the engine's does. */
            Channel c;
            c.slot = s;
            c.columnsTaken = (long long) std::floor (now() * columnsPerSecond);
            c.historyTaken = (long long) std::floor (now() * historyPerSecond);
            kept[s] = c;
        }
    }
    channels = std::move (kept);
    watching = slots;
    compareFirst = compareSecond = -1;
}

std::uint8_t FakeModel::level (int slot, long long column, int band) const
{
    const double t = (double) column / columnsPerSecond;
    const double f = hz[(size_t) juce::jlimit (0, bandCount - 1, band)];
    /* The floor: about -88 dB, a little uneven. */
    double power = std::pow (10.0, (-90.0 + (double) (hash (column, band, slot) % 7)) / 10.0);
    auto add = [&power] (double db, double weight) {
        if (weight > 1e-4)
            power += std::pow (10.0, db / 10.0) * weight;
    };

    switch (slot)
    {
        case 1:
        {
            const double phase = std::fmod (t, 0.5);
            const double env = std::exp (-phase * 10.0);
            const double pitch = 50.0 + 70.0 * std::exp (-phase * 30.0);
            add (-8.0 + 20.0 * std::log10 (env + 1e-3), bump (f, pitch, 0.5));
            add (-30.0 + 40.0 * std::log10 (env + 1e-3), bump (f, 3500.0, 1.2));
            break;
        }
        case 2:
        {
            static constexpr double notes[] { 55.0, 65.41, 49.0, 55.0 };
            const double f0 = notes[(int) std::fmod (std::floor (t / 2.0), 4.0)];
            for (int k = 1; k <= 10; ++k)
                add (-9.0 - 4.5 * (k - 1), bump (f, f0 * k, 0.03));
            break;
        }
        case 3:
        {
            if (std::fmod (t, 4.0) > 3.2)
                break;
            const double f0 = 220.0 * (1.0 + 0.012 * std::sin (twoPi * 5.0 * t)) * (std::fmod (t, 8.0) < 4.0 ? 1.0 : 1.122);
            for (int k = 1; k <= 24; ++k)
            {
                const double h = f0 * k;
                const double formant = std::max ({ bump (h, 500.0, 0.6), 0.6 * bump (h, 1500.0, 0.5), 0.5 * bump (h, 2800.0, 0.4) });
                add (-14.0 - 2.0 * k + 20.0 * std::log10 (formant + 1e-3), bump (f, h, 0.025));
            }
            break;
        }
        default:
            break;
    }
    return toByte (10.0 * std::log10 (power));
}

bool FakeModel::reading (int ch, Reading& out)
{
    if (ch < 0 || ch >= (int) watching.size())
        return false;
    const int slot = watching[(size_t) ch];
    out = Reading();
    out.slot = slot;
    out.sampleRate = buses && labelOf (slot).isNotEmpty() ? 48000u : 0u;
    out.live = live (slot);
    if (! out.live)
        return true;

    const double t = now();
    const auto& tgt = table[(size_t) target];
    out.momentary = momentaryAt (slot, t);
    out.shortTerm = t >= 3.0 ? shortTermAt (slot, t) : none;
    out.integrated = t >= 3.0 ? baseOf (slot) + 0.3 : none;
    out.range = t >= 10.0 ? 4.4 + 0.6 * slot : none;
    const double crest = slot == 1 ? 13.0 : (slot == 2 ? 9.5 : 11.0);
    out.truePeak[0] = out.momentary + crest - 4.0 + std::sin (t * 3.1);
    out.truePeak[1] = out.momentary + crest - 4.6 + std::sin (t * 2.3);
    out.truePeakMax = slot == 3 ? -0.3 : baseOf (slot) + crest;
    out.samplePeak = out.truePeakMax - 0.4;
    out.plr = std::isfinite (out.integrated) ? out.truePeakMax - out.integrated : none;
    out.psr = std::isfinite (out.shortTerm) ? out.truePeakMax - out.shortTerm : none;
    out.correlation = slot == 1 ? 0.98 : (slot == 2 ? 0.94 : 0.61 + 0.05 * std::sin (t));
    out.dc[0] = -92.4;
    out.dc[1] = -93.1;
    out.monoDrop = slot == 3 ? 1.2 : 0.2;
    if (! std::isfinite (out.integrated))
        out.verdict = Verdict::notYet;
    else if (out.integrated > tgt.loudness + tgt.tolerance)
        out.verdict = Verdict::above;
    else if (out.integrated < tgt.loudness - tgt.tolerance)
        out.verdict = Verdict::below;
    else
        out.verdict = Verdict::within;
    return true;
}

std::vector<float> FakeModel::bandHz()
{
    return watching.empty() ? std::vector<float>() : hz;
}

int FakeModel::takeColumns (int ch, std::vector<std::uint8_t>& out, int maxColumns)
{
    out.clear();
    if (ch < 0 || ch >= (int) watching.size() || maxColumns <= 0)
        return 0;
    auto& c = channels[watching[(size_t) ch]];
    const auto newest = (long long) std::floor (now() * columnsPerSecond);
    if (! live (c.slot))
    {
        c.columnsTaken = newest;
        return 0;
    }
    /* A ring that overflowed keeps the newest. */
    const long long first = std::max (c.columnsTaken, newest - maxColumns);
    const int count = (int) std::max (0LL, newest - first);
    out.resize ((size_t) count * bandCount);
    for (int i = 0; i < count; ++i)
        for (int b = 0; b < bandCount; ++b)
            out[(size_t) i * bandCount + (size_t) b] = level (c.slot, first + i, b);
    c.columnsTaken = newest;
    return count;
}

void FakeModel::setCompare (int a, int b)
{
    const int n = (int) watching.size();
    compareFirst = a >= 0 && a < n ? a : -1;
    compareSecond = b >= 0 && b < n ? b : -1;
    clashTaken = (long long) std::floor (now() * columnsPerSecond);
}

int FakeModel::takeClash (std::vector<std::uint8_t>& out, int maxColumns)
{
    out.clear();
    const auto newest = (long long) std::floor (now() * columnsPerSecond);
    if (compareFirst < 0 || compareSecond < 0 || compareFirst == compareSecond || maxColumns <= 0)
    {
        clashTaken = newest;
        return 0;
    }
    const int a = watching[(size_t) compareFirst], b = watching[(size_t) compareSecond];
    const long long first = std::max (clashTaken, newest - maxColumns);
    const int count = (int) std::max (0LL, newest - first);
    out.assign ((size_t) count * bandCount, 0);
    /* Both above -60 dB and within 12 dB of each other, as ni-spectro's
     * clash reads them. */
    const int floorByte = toByte (-60.0), balance = toByte (-84.0);
    for (int i = 0; i < count; ++i)
        for (int k = 0; k < bandCount; ++k)
        {
            const int x = live (a) ? level (a, first + i, k) : 0;
            const int y = live (b) ? level (b, first + i, k) : 0;
            if (x >= floorByte && y >= floorByte && std::abs (x - y) <= balance)
                out[(size_t) i * bandCount + (size_t) k] = (std::uint8_t) std::min (x, y);
        }
    clashTaken = newest;
    return count;
}

int FakeModel::takeHistory (int ch, std::vector<HistoryPoint>& out)
{
    if (ch < 0 || ch >= (int) watching.size())
        return 0;
    auto& c = channels[watching[(size_t) ch]];
    const auto newest = (long long) std::floor (now() * historyPerSecond);
    int n = 0;
    for (long long i = c.historyTaken; i < newest; ++i, ++n)
    {
        const double t = (double) i / historyPerSecond;
        HistoryPoint p;
        p.t = t;
        if (live (c.slot))
        {
            p.momentary = (float) momentaryAt (c.slot, t);
            p.shortTerm = t >= 3.0 ? (float) shortTermAt (c.slot, t) : (float) none;
        }
        out.push_back (p);
    }
    c.historyTaken = newest;
    return n;
}

void FakeModel::deliverProblems (double upTo)
{
    auto watched = [this] (int slot) { return slot == 0 || channels.count (slot) > 0; };
    const auto cycles = (long long) std::floor (upTo / cycleS);
    for (long long k = 0; k <= cycles; ++k)
        for (int i = 0; i < (int) std::size (schedule); ++i)
        {
            const auto& s = schedule[i];
            if (! watched (s.slot) || ! watched (s.other))
                continue;
            const double start = (double) k * cycleS + s.start, end = (double) k * cycleS + s.end;
            if (upTo < start)
                continue;
            const auto key = std::make_pair (k, i);
            const bool closed = upTo >= end;
            auto it = delivered.find (key);
            if (it != delivered.end() && (it->second || ! closed))
                continue;
            delivered[key] = closed;
            Problem p;
            p.id = (std::uint32_t) (k * 8 + i + 1);
            p.kind = s.kind;
            p.severity = s.severity;
            p.slot = s.slot;
            p.otherSlot = s.other;
            p.start = start;
            p.end = closed ? end : upTo;
            p.freqLo = s.lo;
            p.freqHi = s.hi;
            p.value = s.value;
            p.open = ! closed;
            pending.push_back (p);
        }
}

int FakeModel::takeProblems (std::vector<Problem>& out)
{
    deliverProblems (now());
    const int n = (int) pending.size();
    out.insert (out.end(), pending.begin(), pending.end());
    pending.clear();
    return n;
}

const std::vector<Target>& FakeModel::targets()
{
    return table;
}

void FakeModel::setTarget (int index)
{
    target = juce::jlimit (0, (int) table.size() - 1, index);
}

void FakeModel::setTruePeakCeiling (double dbtp)
{
    trueCeiling = dbtp;
}

void FakeModel::reset()
{
    ++resetCount;
    origin = wall ? wall() : time;
    for (auto& [slot, c] : channels)
    {
        c.columnsTaken = 0;
        c.historyTaken = 0;
    }
    clashTaken = 0;
    delivered.clear();
    pending.clear();
}

} // namespace ni::sound_analysis

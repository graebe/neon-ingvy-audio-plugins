// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The Model over sa_capi.h. EngineModel.h has the rules.
 */
#include "EngineModel.h"

#include <sa_capi.h>

#include <array>
#include <memory>

namespace ni::sound_analysis
{

namespace
{
/* A take's batch: the ABI writes at most this many per call, and a call
 * that fills it is followed by another. */
constexpr std::uint32_t historyBatch = 256;
constexpr std::uint32_t problemBatch = 64;

Kind kindOf (std::uint32_t k)
{
    return k < (std::uint32_t) Kind::other ? (Kind) k : Kind::other;
}

Severity severityOf (std::uint32_t s)
{
    switch (s)
    {
        case 1: return Severity::warning;
        case 2: return Severity::critical;
        default: return Severity::info;
    }
}

Verdict verdictOf (std::int32_t v)
{
    switch (v)
    {
        case -1: return Verdict::below;
        case 0: return Verdict::within;
        case 1: return Verdict::above;
        default: return Verdict::notYet;
    }
}
} // namespace

/* The ABI's numbers are the Model's: held here, so a renumbering fails to
 * build rather than mislabelling a problem. */
static_assert ((int) SaProblemKind_Dropout == (int) Kind::dropout, "the problem kinds are the ABI's, in its order");
static_assert ((int) SaProblemKind_Masking == (int) Kind::masking, "the problem kinds are the ABI's, in its order");
static_assert ((int) SaSeverity_Critical == 2, "severity 2 is critical");

std::unique_ptr<EngineModel> EngineModel::create()
{
    auto* e = sa_new();
    if (e == nullptr)
        return nullptr;
    if (! sa_start (e))
    {
        sa_free (e);
        return nullptr;
    }
    return std::unique_ptr<EngineModel> (new EngineModel (e));
}

EngineModel::EngineModel (sa_engine* e) : engine (e)
{
    const auto n = sa_target_count();
    for (std::uint32_t i = 0; i < n; ++i)
    {
        std::array<char, 128> name {};
        sa_target_name (i, name.data(), (std::uint32_t) name.size());
        SaTarget info {};
        Target t;
        t.name = juce::String::fromUTF8 (name.data());
        if (sa_target_info (i, &info))
        {
            t.loudness = info.loudness;
            t.tolerance = info.tolerance;
            t.truePeak = info.true_peak;
            t.maxShortTerm = info.max_short_term;
        }
        table.push_back (t);
    }
}

EngineModel::~EngineModel()
{
    sa_free (engine);
}

std::vector<SlotInfo> EngineModel::scan()
{
    std::array<SaSlotInfo, SA_MAX_SLOTS> raw {};
    const auto n = sa_scan (engine, raw.data(), (std::uint32_t) raw.size());
    std::vector<SlotInfo> out;
    for (std::uint32_t i = 0; i < n && i < raw.size(); ++i)
    {
        const auto& r = raw[i];
        SlotInfo s;
        s.slot = (int) r.slot;
        s.exists = r.exists;
        s.live = r.live;
        s.sampleRate = r.sample_rate;
        s.label = juce::String::fromUTF8 (r.label, (int) strnlen (r.label, sizeof (r.label)));
        out.push_back (s);
    }
    return out;
}

void EngineModel::setWatched (const std::vector<int>& slots)
{
    std::vector<std::uint32_t> raw (slots.begin(), slots.end());
    sa_set_watched (engine, raw.data(), (std::uint32_t) raw.size());
}

bool EngineModel::reading (int ch, Reading& out)
{
    SaReading r {};
    if (ch < 0 || ! sa_reading (engine, (std::uint32_t) ch, &r))
        return false;
    out.slot = (int) r.slot;
    out.live = r.live;
    out.starved = r.starved;
    out.dropped = r.dropped;
    out.sampleRate = r.sample_rate;
    out.momentary = r.momentary;
    out.shortTerm = r.short_term;
    out.integrated = r.integrated;
    out.range = r.range;
    out.truePeak[0] = r.true_peak_db[0];
    out.truePeak[1] = r.true_peak_db[1];
    out.truePeakMax = r.true_peak_max_db;
    out.samplePeak = r.sample_peak_db;
    out.plr = r.plr;
    out.psr = r.psr;
    out.correlation = r.correlation;
    out.dc[0] = r.dc_db[0];
    out.dc[1] = r.dc_db[1];
    out.monoDrop = r.mono_drop_lu;
    out.verdict = verdictOf (r.target_verdict);
    return true;
}

std::vector<float> EngineModel::bandHz()
{
    const auto n = sa_bands (engine);
    hz.resize (n);
    if (n > 0)
        hz.resize (sa_band_hz (engine, hz.data(), n));
    return hz;
}

int EngineModel::takeColumns (int ch, std::vector<std::uint8_t>& out, int maxColumns)
{
    const auto bands = sa_bands (engine);
    if (ch < 0 || maxColumns <= 0 || bands == 0)
    {
        out.clear();
        return 0;
    }
    out.resize ((size_t) maxColumns * bands);
    const auto n = sa_take_columns (engine, (std::uint32_t) ch, out.data(), (std::uint32_t) maxColumns);
    out.resize ((size_t) n * bands);
    return (int) n;
}

int EngineModel::takeClash (std::vector<std::uint8_t>& out, int maxColumns)
{
    const auto bands = sa_bands (engine);
    if (maxColumns <= 0 || bands == 0)
    {
        out.clear();
        return 0;
    }
    out.resize ((size_t) maxColumns * bands);
    const auto n = sa_take_clash (engine, out.data(), (std::uint32_t) maxColumns);
    out.resize ((size_t) n * bands);
    return (int) n;
}

int EngineModel::takeHistory (int ch, std::vector<HistoryPoint>& out)
{
    if (ch < 0)
        return 0;
    std::array<SaHistoryPoint, historyBatch> raw {};
    int total = 0;
    for (;;)
    {
        const auto n = sa_take_history (engine, (std::uint32_t) ch, raw.data(), historyBatch);
        for (std::uint32_t i = 0; i < n; ++i)
            out.push_back ({ raw[i].t, raw[i].momentary, raw[i].short_term });
        total += (int) n;
        if (n < historyBatch)
            return total;
    }
}

int EngineModel::takeProblems (std::vector<Problem>& out)
{
    std::array<SaProblem, problemBatch> raw {};
    int total = 0;
    for (;;)
    {
        const auto n = sa_take_problems (engine, raw.data(), problemBatch);
        for (std::uint32_t i = 0; i < n; ++i)
        {
            const auto& r = raw[i];
            Problem p;
            p.id = r.id;
            p.kind = kindOf (r.kind);
            p.severity = severityOf (r.severity);
            p.slot = (int) r.slot;
            p.otherSlot = (int) r.other_slot;
            p.start = r.start_s;
            p.end = r.end_s;
            p.freqLo = r.freq_lo_hz;
            p.freqHi = r.freq_hi_hz;
            p.value = r.value;
            p.open = r.open;
            out.push_back (p);
        }
        total += (int) n;
        if (n < problemBatch)
            return total;
    }
}

void EngineModel::setCompare (int a, int b)
{
    sa_set_compare (engine, a, b);
}

const std::vector<Target>& EngineModel::targets()
{
    return table;
}

void EngineModel::setTarget (int index)
{
    if (index >= 0)
        sa_set_target (engine, (std::uint32_t) index);
}

void EngineModel::setTruePeakCeiling (double dbtp)
{
    sa_set_true_peak_ceiling (engine, dbtp);
}

void EngineModel::reset()
{
    sa_reset (engine);
}

double EngineModel::now()
{
    return sa_now_s (engine);
}

} // namespace ni::sound_analysis

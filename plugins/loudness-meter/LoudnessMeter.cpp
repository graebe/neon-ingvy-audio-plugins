// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * NI Loudness Meter's shell. LoudnessMeter.h says what it does.
 */
#include "LoudnessMeter.h"

#include "Editor.h"
#include "EngineParameter.h"
#include "PluginEditor.h"

namespace ni::loudness_meter
{

namespace
{
/* The engine's table, as the shared adapter reads it (EngineParameter.h). */
struct Table
{
    using Info = NiParamInfo;
    static bool info (int i, Info* out) { return lm_param_info (i, out); }
    static bool isChoice (const Info& i) { return i.kind == NiParamKind_Choice; }
    static int key (int i, char* b, int n) { return lm_param_key (i, b, n); }
    static int name (int i, char* b, int n) { return lm_param_name (i, b, n); }
    static int label (int i, int option, char* b, int n) { return lm_param_label (i, option, b, n); }
    static int text (int i, double v, char* b, int n) { return lm_param_text (i, v, b, n); }
    static bool parse (int i, const char* t, double* out) { return lm_param_parse (i, t, out); }
    static double normalise (int i, double v) { return lm_param_normalise (i, v); }
    static double denormalise (int i, double n) { return lm_param_denormalise (i, n); }
    static double snap (int i, double v) { return lm_param_snap (i, v); }
};

/* Where a host's channel stands, as BS.1770 weighs it (lm_capi.h's
 * LmSpeaker). A mono channel is a front channel. */
int32_t speakerOf (juce::AudioChannelSet::ChannelType t)
{
    using T = juce::AudioChannelSet::ChannelType;
    static const std::pair<T, int32_t> table[] = {
        { T::left, LmSpeaker_Left },
        { T::right, LmSpeaker_Right },
        { T::centre, LmSpeaker_Centre },
        { T::LFE, LmSpeaker_Lfe },
        { T::leftSurround, LmSpeaker_LeftSurround },
        { T::rightSurround, LmSpeaker_RightSurround },
        { T::leftSurroundSide, LmSpeaker_LeftSide },
        { T::rightSurroundSide, LmSpeaker_RightSide },
        { T::leftSurroundRear, LmSpeaker_LeftRear },
        { T::rightSurroundRear, LmSpeaker_RightRear },
    };
    for (const auto& [type, speaker] : table)
        if (type == t)
            return speaker;
    return LmSpeaker_Other;
}

/* The layouts it measures: the same in and out, from mono to 7.1. */
const juce::Array<juce::AudioChannelSet>& layouts()
{
    static const juce::Array<juce::AudioChannelSet> sets {
        juce::AudioChannelSet::mono(),         juce::AudioChannelSet::stereo(),
        juce::AudioChannelSet::create5point0(), juce::AudioChannelSet::create5point1(),
        juce::AudioChannelSet::create7point0(), juce::AudioChannelSet::create7point1(),
    };
    return sets;
}
} // namespace

LoudnessMeter::LoudnessMeter()
    : ni::Processor (BusesProperties()
                         .withInput ("Input", juce::AudioChannelSet::stereo(), true)
                         .withOutput ("Output", juce::AudioChannelSet::stereo(), true)),
      shell (lm_shell_create (44100.0))
{
    jassert (lm_param_count() == paramCount);
    for (int i = 0; i < paramCount; ++i)
    {
        auto p = ni::engineParameter<Table> (i);
        params[(size_t) i] = dynamic_cast<juce::AudioParameterChoice*> (p.get());
        jassert (params[(size_t) i] != nullptr);
        addParameter (p.release());
    }

    for (int i = 0; i < lm_target_count(); ++i)
    {
        LmTarget t {};
        if (! lm_target_info (i, &t))
            continue;
        targetTable.push_back ({ juce::String::fromUTF8 (t.name), t.loudness, t.tolerance, t.true_peak,
                                 t.max_short_term, t.up != 0, t.service != 0, t.limiter != 0 });
    }

    speakers[0] = LmSpeaker_Left;
    speakers[1] = LmSpeaker_Right;
    hops.reserve (36000); /* an hour before the first growth */
    startTimerHz (20);
}

LoudnessMeter::~LoudnessMeter()
{
    stopTimer();
}

const std::vector<float>& LoudnessMeter::zoomScales()
{
    static const std::vector<float> scales { 0.75f, 1.0f, 1.25f, 1.5f };
    return scales;
}

bool LoudnessMeter::isBusesLayoutSupported (const BusesLayout& layout) const
{
    const auto in = layout.getMainInputChannelSet();
    return in == layout.getMainOutputChannelSet() && layouts().contains (in);
}

void LoudnessMeter::prepare (double sampleRate, int)
{
    /* The layout, as BS.1770 weights: here, because the audio thread may
     * not ask JUCE for a channel set (it allocates). */
    const auto set = getChannelLayoutOfBus (true, 0);
    const auto types = set.getChannelTypes();
    speakerCount = juce::jlimit (1, maxChannels, types.size());
    for (int c = 0; c < speakerCount; ++c)
        speakers[(size_t) c] = set.size() == 1 ? (int32_t) LmSpeaker_Centre : speakerOf (types[c]);

    lm_shell_post_sample_rate (shell.get(), sampleRate);
}

int LoudnessMeter::choice (int index) const
{
    return params[(size_t) index]->getIndex();
}

void LoudnessMeter::process (juce::AudioBuffer<float>& buffer, juce::MidiBuffer&)
{
    const auto clock = ni::readClock (getPlayHead());
    meter (buffer, ! clock.known ? 0 : (clock.playing ? 1 : 2));
}

void LoudnessMeter::processBypassed (juce::AudioBuffer<float>& buffer, juce::MidiBuffer&)
{
    meter (buffer, 3);
}

void LoudnessMeter::meter (const juce::AudioBuffer<float>& buffer, int transport)
{
    const auto frames = buffer.getNumSamples();
    const int channels = juce::jmin (speakerCount, buffer.getNumChannels());

    LmCore* core = lm_shell_begin (shell.get());
    /* An export or a freeze measures what it renders, from its start: an
     * offline render beginning is a reset, whatever came before it. */
    const bool offline = isNonRealtime();
    if (offline && ! wasOffline)
        lm_core_reset (core);
    wasOffline = offline;

    lm_core_set_rules (core, choice (Param::measure) == 1, choice (Param::resetOnPlay) == 1);
    lm_core_set_layout (core, speakers.data(), (size_t) channels, choice (Param::mono) == 1);
    lm_core_begin_block (core, transport);
    lm_core_process (core, buffer.getArrayOfReadPointers(), (size_t) channels, (size_t) frames);
    lm_shell_end (shell.get(), (uint32_t) frames);
}

void LoudnessMeter::collect()
{
    for (size_t n; (n = lm_shell_drain (shell.get(), drained.data(), drained.size())) > 0;)
        for (size_t i = 0; i < n; ++i)
        {
            const auto& t = drained[i];
            /* A hop of a newer measurement starts the history over; one of
             * an older is dropped (serial arithmetic: the epoch wraps). */
            if (hopsStarted && (int32_t) (t.epoch - hopsEpoch) < 0)
                continue;
            if (! hopsStarted || t.epoch != hopsEpoch)
            {
                hops.clear();
                hopsEpoch = t.epoch;
                hopsStarted = true;
            }
            if (hops.size() < maxHops)
                hops.push_back ({ (float) t.momentary, (float) t.short_term, (float) t.true_peak });
        }

    /* A reset with nothing measured since sends no hop: the frame says so.
     * Only a NEWER epoch counts -- the frame is published at 100 Hz and may
     * be older than the hops just drained, whose epoch it would then undo. */
    LmReading r {};
    if (lm_shell_read (shell.get(), &r) && r.epoch != UINT32_MAX
        && (! hopsStarted || (int32_t) (r.epoch - hopsEpoch) > 0))
    {
        hops.clear();
        hopsEpoch = r.epoch;
        hopsStarted = true;
    }
}

const Reading& LoudnessMeter::reading()
{
    LmReading r {};
    if (! lm_shell_read (shell.get(), &r))
        return latest;
    latest.epoch = r.epoch;
    latest.measuring = r.measuring != 0;
    latest.channels = r.channels;
    latest.duration = r.duration;
    latest.momentary = r.momentary;
    latest.shortTerm = r.short_term;
    latest.integrated = r.integrated;
    latest.momentaryMax = r.momentary_max;
    latest.shortTermMax = r.short_term_max;
    latest.range = r.range;
    latest.rangeLow = r.range_low;
    latest.rangeHigh = r.range_high;
    latest.integratedGate = r.integrated_gate;
    latest.truePeakMax = r.true_peak_max;
    latest.samplePeakMax = r.sample_peak_max;
    latest.plr = r.plr;
    latest.psr = r.psr;
    latest.dropped = r.dropped;
    latest.invalid = r.invalid;
    for (size_t c = 0; c < (size_t) maxChannels; ++c)
    {
        latest.channelTruePeak[c] = r.channel_true_peak[c];
        latest.channelTruePeakMax[c] = r.channel_true_peak_max[c];
    }
    return latest;
}

Normalisation LoudnessMeter::normalise (int index, double integrated, double truePeak) const
{
    const auto n = lm_normalise (index, integrated, truePeak);
    return { n.valid != 0, n.gain, n.wanted, n.true_peak_after };
}

void LoudnessMeter::reset()
{
    lm_shell_post_reset (shell.get());
}

juce::StringArray LoudnessMeter::channelNames() const
{
    juce::StringArray names;
    const auto set = getChannelLayoutOfBus (true, 0);
    for (int c = 0; c < set.size() && c < maxChannels; ++c)
        names.add (set.size() == 1 ? juce::String ("M")
                                   : juce::AudioChannelSet::getAbbreviatedChannelTypeName (set.getTypeOfChannel (c)));
    return names;
}

juce::AudioProcessorEditor* LoudnessMeter::createEditor()
{
    return new ni::PluginEditor (*this, std::make_unique<Editor> (*this), Editor::width, Editor::height,
                                 params[Param::zoom], zoomScales());
}

} // namespace ni::loudness_meter

juce::AudioProcessor* JUCE_CALLTYPE createPluginFilter()
{
    return new ni::loudness_meter::LoudnessMeter();
}

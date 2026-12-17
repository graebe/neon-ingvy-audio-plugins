// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * NI Loudness Meter: loudness, loudness range and true peak as ITU-R BS.1770-5
 * and EBU R128 define them, measured in an audio effect's slot.
 *
 * IT LISTENS AND PASSES THE AUDIO ON UNTOUCHED, bit for bit: it is an effect
 * only because that is where Live lets a plugin hear a track. Its bypass
 * switches at the block (passesAudioThrough), since there is nothing to fade.
 *
 * THE ENGINE IS RUST (engines/loudness-meter): the K-weighting, the true
 * peak, the gates, the targets, the parameter table. This file is the shell
 * around it, and does what a shell does:
 *
 *   parameters    declared from the engine's table (lm_param_*): nine
 *                 choices, none automatable -- a meter's settings are not a
 *                 performance
 *   a block       the shell taken (lm_shell_begin), the transport rules, the
 *                 layout as BS.1770 weights, the transport, the audio, the
 *                 shell given back
 *   the history   drained from the engine's ring on the message thread by a
 *                 timer, WHETHER OR NOT THE WINDOW IS OPEN, so an editor
 *                 opened after an hour shows the hour
 *
 * The audio thread allocates nothing: the engine does not, and nothing here
 * does on its way there.
 */
#pragma once

#include "Model.h"
#include "Processor.h"
#include "lm_capi.h"

#include <array>
#include <memory>
#include <vector>

namespace ni::loudness_meter
{

class LoudnessMeter final : public ni::Processor,
                            public Model,
                            private juce::Timer
{
public:
    LoudnessMeter();
    ~LoudnessMeter() override;

    bool isBusesLayoutSupported (const BusesLayout&) const override;
    void prepare (double sampleRate, int maximumBlockSize) override;
    void releaseResources() override {}

    bool hasEditor() const override { return true; }
    juce::AudioProcessorEditor* createEditor() override;

    /* ---- the Model, for the editor: message thread */
    int numParameters() const override { return paramCount; }
    juce::RangedAudioParameter& parameter (int index) override { return *params[(size_t) index]; }
    const Reading& reading() override;
    const std::vector<Hop>& history() const override { return hops; }
    const std::vector<Target>& targets() const override { return targetTable; }
    Normalisation normalise (int index, double integrated, double truePeak) const override;
    void reset() override;
    juce::StringArray channelNames() const override;

    static const std::vector<float>& zoomScales();

    /* The longest history kept: 24 hours of hops. The measurement goes on
     * past it; the graph stops growing. */
    static constexpr size_t maxHops = 24 * 3600 * 10;

    /* Drain the engine's history now: what the timer does, and what a test
     * calls. */
    void collect();

protected:
    void process (juce::AudioBuffer<float>&, juce::MidiBuffer&) override;
    /* Bypassed, the meter measures nothing but its filters still follow the
     * audio, so switching it on again splices nothing (lm_core_begin_block). */
    void processBypassed (juce::AudioBuffer<float>&, juce::MidiBuffer&) override;
    bool passesAudioThrough() const noexcept override { return true; }

private:
    /* One block through the engine; `transport` as lm_core_begin_block
     * takes it. The audio is not touched. */
    void meter (const juce::AudioBuffer<float>&, int transport);
    void timerCallback() override { collect(); }
    int choice (int index) const;

    struct ShellDeleter
    {
        void operator() (LmShell* s) const { lm_shell_destroy (s); }
    };
    std::unique_ptr<LmShell, ShellDeleter> shell;
    std::array<juce::AudioParameterChoice*, paramCount> params {};

    /* The layout as the engine takes it, rebuilt in prepare() (never on the
     * audio thread) and read by every block. */
    std::array<int32_t, maxChannels> speakers {};
    int speakerCount = 2;

    std::vector<Target> targetTable;
    std::vector<Hop> hops;
    std::uint32_t hopsEpoch = 0;
    bool hopsStarted = false;
    /* Whether the last block was an offline render (audio thread only). */
    bool wasOffline = false;
    std::array<LmTick, 1024> drained {};
    Reading latest;

    JUCE_DECLARE_NON_COPYABLE_WITH_LEAK_DETECTOR (LoudnessMeter)
};

} // namespace ni::loudness_meter

// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The Model over the real engine: sa_capi.h (engines/sound-analysis,
 * docs/adr/0009), call for call. The engine's worker reads the buses; every
 * call here is the message thread's, as the ABI asks, and none blocks.
 *
 * It owns the engine (sa_new, sa_start; sa_free joins the worker) and the
 * buffers the take calls write into, sized once: a picture's worth of
 * columns, a second of history, a batch of problems.
 */
#pragma once

#include "Model.h"

#include <memory>

struct sa_engine;

namespace ni::sound_analysis
{

class EngineModel final : public Model
{
public:
    /* A started engine, or null when it could not be made or started. */
    static std::unique_ptr<EngineModel> create();
    ~EngineModel() override;

    std::vector<SlotInfo> scan() override;
    void setWatched (const std::vector<int>& slots) override;
    bool reading (int ch, Reading& out) override;
    std::vector<float> bandHz() override;
    int takeColumns (int ch, std::vector<std::uint8_t>& out, int maxColumns) override;
    int takeClash (std::vector<std::uint8_t>& out, int maxColumns) override;
    int takeHistory (int ch, std::vector<HistoryPoint>& out) override;
    int takeProblems (std::vector<Problem>& out) override;
    void setCompare (int a, int b) override;
    const std::vector<Target>& targets() override;
    void setTarget (int index) override;
    void setTruePeakCeiling (double dbtp) override;
    void reset() override;
    double now() override;

private:
    explicit EngineModel (sa_engine*);

    sa_engine* engine;
    std::vector<Target> table;
    std::vector<float> hz;
    std::vector<std::uint8_t> scratch;

    JUCE_DECLARE_NON_COPYABLE (EngineModel)
};

} // namespace ni::sound_analysis

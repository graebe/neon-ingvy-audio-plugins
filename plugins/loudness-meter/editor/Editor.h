// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * NI Loudness Meter's window, 1000 x 620 at its design size, built from the
 * kit.
 *
 *   (24, 24)    the controls: Target, Scale, LUFS / LU, History /
 *               Distribution, and Reset at the right
 *   (24, 72)    the readouts: Integrated large, then Momentary, Short-term,
 *               their maxima, the loudness range, true and sample peak, PLR,
 *               PSR and the measured time; under them the target's verdict
 *               and what a streaming service would do
 *   (312, 72)   the kit's LoudnessHistory: the history or the distribution
 *   (888, 72)   the kit's LoudnessBars: M and S, and a true peak per channel
 *   (24, 528)   how measuring follows the host: While playing, Reset on play,
 *               and Dual mono for a mono track; Span and Zoom at the right,
 *               then whether it is measuring
 *   (0, 564)    the Hint
 *
 * EVERYTHING SHOWN COMES FROM THE MODEL, once a frame. Every control is a
 * host parameter bound through ParamBinding, except Reset, which is an action;
 * the window keeps nothing a session would miss. It draws at its design size:
 * the host's window around it scales it by Zoom (ni::PluginEditor).
 */
#pragma once

#include "Button.h"
#include "FrameClock.h"
#include "Hint.h"
#include "Info.h"
#include "LoudnessBars.h"
#include "LoudnessHistory.h"
#include "Model.h"
#include "ParamBinding.h"
#include "Select.h"
#include "Toggle.h"

#include <juce_gui_basics/juce_gui_basics.h>

#include <array>
#include <memory>

namespace ni::loudness_meter
{

class Editor final : public juce::Component,
                     public ni::ui::InfoHost
{
public:
    static constexpr int width = 1000;
    static constexpr int height = 620;

    explicit Editor (Model&);
    ~Editor() override;

    /* One frame: what the clock calls, and what a test calls. */
    void tick();

    ni::ui::InfoState& infoState() override { return info; }

    void paint (juce::Graphics&) override;
    void resized() override;

    /* The parts, for the tests. */
    ni::ui::LoudnessHistory& graph() noexcept { return plot; }
    ni::ui::LoudnessBars& bars() noexcept { return levels; }
    ni::ui::Select& targetSelect() noexcept { return targetBox; }
    ni::ui::Button& resetButton() noexcept { return resetBtn; }

private:
    ni::ui::ParamBinding& binding (Param p) { return *bindings[(size_t) p]; }
    int choiceOf (Param) const;
    void commit (Param, int choice);
    void bind (ni::ui::Select&, Param);
    void showParameters();
    const Target& target() const;

    void paintReadouts (juce::Graphics&) const;

    Model& model;

    ni::ui::InfoState info;
    ni::ui::InfoTracker tracker { *this, info };
    ni::ui::FrameClock clock { *this };
    ni::ui::FrameClock::Subscription frame;

    std::array<std::unique_ptr<ni::ui::ParamBinding>, paramCount> bindings;

    ni::ui::Select targetBox, scaleBox, spanBox, zoomBox;
    std::array<ni::ui::Button, 2> units;
    ni::ui::ButtonGroup unitGroup;
    std::array<ni::ui::Button, 2> views;
    ni::ui::ButtonGroup viewGroup;
    ni::ui::Button resetBtn;
    ni::ui::Toggle whilePlaying { "While playing" };
    ni::ui::Toggle resetOnPlayToggle { "Reset on play" };
    ni::ui::Toggle dualMono { "Dual mono" };
    ni::ui::LoudnessHistory plot;
    ni::ui::LoudnessBars levels;
    ni::ui::Hint bar;

    Reading shown;
    /* What the readouts last drew, to repaint them only when it changes. */
    Reading drawn;
    bool drawnOnce = false;
    /* The channels' names, asked of the model only when their number
     * changes. */
    int namedChannels = -1;
    juce::StringArray names;

    JUCE_DECLARE_NON_COPYABLE (Editor)
};

} // namespace ni::loudness_meter

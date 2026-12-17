// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * NI Sound Analysis's window, built from the kit: 1280 x 800 to start, and
 * any size from 1100 x 720 up.
 *
 *   top        Target, Ceiling, Reset, Pause and Grid / Stack; the session
 *              clock at the right
 *   left       the buses (SourceList): tick one to analyse it
 *   middle     the spectrograms (TileArea), and under them the compare bar:
 *              A vs B, and whether the clash is drawn over A
 *   right      the selected channel's loudness (LoudnessPanel)
 *   bottom     the problems (ProblemTimeline), then the Hint
 *
 * THE MODEL IS THE ONLY SOURCE. A frame (tick) drains it through the
 * Session at 30 Hz, on the kit's FrameClock; the buses are scanned once a
 * second. Everything is repainted only where it moved. Pause freezes what
 * is drawn -- the pictures, the numbers, the timeline -- while the session
 * goes on draining, so nothing is lost and resuming shows the present.
 *
 * Every view depends on Model alone, never on the engine: the tests and
 * `--demo` run this window over FakeModel.
 */
#pragma once

#include "Button.h"
#include "FrameClock.h"
#include "Hint.h"
#include "Info.h"
#include "LoudnessPanel.h"
#include "Model.h"
#include "ProblemTimeline.h"
#include "Select.h"
#include "Session.h"
#include "SourceList.h"
#include "SpectrogramTile.h"
#include "Toggle.h"

#include <juce_gui_basics/juce_gui_basics.h>

#include <array>

namespace ni::sound_analysis
{

class MainView final : public juce::Component,
                       public ni::ui::InfoHost
{
public:
    static constexpr int startWidth = 1280;
    static constexpr int startHeight = 800;
    static constexpr int minWidth = 1100;
    static constexpr int minHeight = 720;

    /* The frames' rate, and the scan's period. */
    static constexpr double frameMs = 1000.0 / 30.0;
    static constexpr double scanMs = 1000.0;

    /* The Ceiling choices, dBTP. */
    static constexpr double ceilings[] { -0.1, -0.5, -1.0, -1.5, -2.0, -3.0 };

    /* `live`: run on the frame clock. A test leaves it off and calls tick(). */
    explicit MainView (Model&, bool live = true);
    ~MainView() override;

    /* One frame: drain the model and show what moved. */
    void tick();
    /* Scan the buses now. */
    void scan();

    ni::ui::InfoState& infoState() override { return info; }

    void paint (juce::Graphics&) override;
    void resized() override;

    /* ---- what the tests drive */
    Session& session() noexcept { return state; }
    SourceList& sources() noexcept { return sourceList; }
    TileArea& tiles() noexcept { return tileArea; }
    LoudnessPanel& loudness() noexcept { return panel; }
    ProblemTimeline& timeline() noexcept { return problems; }
    ni::ui::Select& targetSelect() noexcept { return targetBox; }
    ni::ui::Select& ceilingSelect() noexcept { return ceilingBox; }
    ni::ui::Select& compareASelect() noexcept { return compareA; }
    ni::ui::Select& compareBSelect() noexcept { return compareB; }
    ni::ui::Toggle& clashToggle() noexcept { return clashShown; }
    ni::ui::Button& resetButton() noexcept { return resetBtn; }
    ni::ui::Button& pauseButton() noexcept { return pauseBtn; }
    ni::ui::Button& gridButton() noexcept { return layouts[0]; }
    ni::ui::Button& stackButton() noexcept { return layouts[1]; }
    bool isPaused() const noexcept { return paused; }
    /* Frames run so far: what the smoke test asks of a live window. */
    int frames() const noexcept { return frameCount; }

    /* Select a slot's channel, as a click on its tile does. */
    void select (int slot);

private:
    void watch (int slot, bool on);
    void setLayout (TileArea::Layout);
    void setPaused (bool);
    void reset();
    void choose (const Problem&);
    void refreshCompare();
    void refreshTiles();
    void refreshEmpty();
    void show();

    Model& model;
    Session state;

    ni::ui::InfoState info;
    ni::ui::InfoTracker tracker { *this, info };
    ni::ui::FrameClock clock { *this };
    ni::ui::FrameClock::Subscription frame;
    double lastFrame = -1.0e9, lastScan = -1.0e9;

    ni::ui::Select targetBox, ceilingBox;
    ni::ui::Button resetBtn, pauseBtn;
    std::array<ni::ui::Button, 2> layouts;
    ni::ui::ButtonGroup layoutGroup;

    SourceList sourceList;
    TileArea tileArea;
    ni::ui::Select compareA, compareB;
    ni::ui::Toggle clashShown { "Clash over A" };
    LoudnessPanel panel;
    ProblemTimeline problems;
    ni::ui::Hint bar;

    bool paused = false;
    int frameCount = 0;
    juce::String clockText;
    /* The compare selects' slots, in option order after "none". */
    std::vector<int> compareSlots;

    JUCE_DECLARE_NON_COPYABLE (MainView)
};

} // namespace ni::sound_analysis

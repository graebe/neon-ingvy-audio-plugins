// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * NI Sound Analysis's window over FakeModel: the buses and the empty state,
 * ticking, selecting, the layouts, the comparison, an event clicked, Pause
 * and Reset -- and the window and its loudness panel as pictures.
 *
 * The fake's clock is set by hand, and the window is built without its frame
 * clock (MainView's `live` off): a test calls tick() for a frame, so every
 * picture is the same on every run.
 */
#include "FakeModel.h"
#include "MainView.h"
#include "checks.h"
#include "events.h"
#include "snapshot.h"

#include <doctest.h>

#include <cmath>

using namespace ni::sound_analysis;
using ni::ui::test::click;

namespace
{
/* A window watching Kick, Bass and Vocals, `seconds` into the session. */
struct Running
{
    explicit Running (double seconds = 0.0)
    {
        view.tick();
        for (int slot : { 1, 2, 3 })
            view.sources().toggle (slot).press();
        at (seconds);
    }

    void at (double seconds)
    {
        model.setTime (seconds);
        view.tick();
    }

    FakeModel model;
    MainView view { model, false };
};

const Problem* findKind (const Session& s, Kind k)
{
    for (const auto& p : s.problems())
        if (p.kind == k)
            return &p;
    return nullptr;
}
} // namespace

TEST_CASE ("sound-analysis: the window opens at its start size, and every line fits the bar")
{
    FakeModel model;
    MainView view (model, false);
    CHECK (view.getWidth() == MainView::startWidth);
    CHECK (view.getHeight() == MainView::startHeight);
    NI_CHECK_INFO_LIMIT (view);
}

TEST_CASE ("sound-analysis: with no Listen-In anywhere the window says how to get one")
{
    FakeModel model (false);
    MainView view (model, false);
    CHECK (view.tiles().count() == 0);
    CHECK (view.tiles().getEmptyHeadline().contains ("Put NI Listen-In on a track in Live"));
    for (int s = 1; s <= maxSlots; ++s)
        CHECK_FALSE (view.sources().toggle (s).isEnabled());
    CHECK (view.loudness().verdict().contains ("Select a channel"));
}

TEST_CASE ("sound-analysis: the scan shows every slot as live, idle or absent")
{
    FakeModel model;
    MainView view (model, false);
    CHECK (view.sources().slotInfo (1).live);
    CHECK (view.sources().slotInfo (1).label == "Kick");
    CHECK (view.sources().led (1).getStatus() == ni::ui::Led::Status::on);
    CHECK (view.sources().slotInfo (5).exists);
    CHECK_FALSE (view.sources().slotInfo (5).live);
    CHECK (view.sources().led (5).getStatus() == ni::ui::Led::Status::off);
    CHECK_FALSE (view.sources().slotInfo (4).exists);
    CHECK_FALSE (view.sources().toggle (4).isEnabled());
    CHECK (view.sources().toggle (5).isEnabled());
    CHECK (view.tiles().getEmptyHeadline().contains ("Tick a bus"));
}

TEST_CASE ("sound-analysis: a ticked bus is watched, gets a tile and is selected")
{
    FakeModel model;
    MainView view (model, false);
    view.sources().toggle (2).press();
    CHECK (model.watched() == std::vector<int> { 2 });
    REQUIRE (view.tiles().tile (2) != nullptr);
    CHECK (view.tiles().tile (2)->getLabel() == "Bass");
    CHECK (view.session().selected() == 2);

    /* Kept in slot order, whatever order they were ticked in. */
    view.sources().toggle (1).press();
    CHECK (model.watched() == std::vector<int> { 1, 2 });
    CHECK (view.session().selected() == 2);

    /* Let go: the selection moves to what is left. */
    view.sources().toggle (2).press();
    CHECK (model.watched() == std::vector<int> { 1 });
    CHECK (view.tiles().tile (2) == nullptr);
    CHECK (view.session().selected() == 1);
}

TEST_CASE ("sound-analysis: clicking a tile selects its channel for the loudness panel")
{
    Running r (12.0);
    CHECK (r.view.session().selected() == 1);
    auto* bass = r.view.tiles().tile (2);
    REQUIRE (bass != nullptr);
    click (*bass, { 20.0f, 8.0f });
    CHECK (r.view.session().selected() == 2);
    CHECK (bass->isSelected());
    CHECK_FALSE (r.view.tiles().tile (1)->isSelected());
    CHECK (r.view.loudness().getState().label == "Bass");
    CHECK (r.view.loudness().readouts()["Integrated"] == "-15.7 LUFS");
}

TEST_CASE ("sound-analysis: the tiles are a grid or a stack")
{
    Running r;
    CHECK (r.view.tiles().getLayout() == TileArea::Layout::grid);
    CHECK (r.view.tiles().shape() == juce::Point<int> (2, 2));
    CHECK (r.view.gridButton().isOn());

    r.view.stackButton().press();
    CHECK (r.view.tiles().getLayout() == TileArea::Layout::stack);
    CHECK (r.view.tiles().shape() == juce::Point<int> (1, 3));
    CHECK (r.view.stackButton().isOn());
    CHECK_FALSE (r.view.gridButton().isOn());
    for (int s : { 1, 2, 3 })
        CHECK (r.view.tiles().tile (s)->getWidth() == r.view.tiles().getWidth());

    r.view.gridButton().press();
    CHECK (r.view.tiles().shape() == juce::Point<int> (2, 2));
}

TEST_CASE ("sound-analysis: comparing two channels posts the pair and draws the clash over A")
{
    Running r (2.0);
    CHECK (r.view.compareASelect().getOptions() == juce::StringArray { "none", "Kick", "Bass", "Vocals" });
    r.view.compareASelect().onChange (1);
    r.view.compareBSelect().onChange (2);
    CHECK (r.model.compareA() == 0);
    CHECK (r.model.compareB() == 1);
    CHECK (r.view.tiles().tile (1)->picture().isClashShown());
    CHECK_FALSE (r.view.tiles().tile (2)->picture().isClashShown());

    /* Off, the layer goes; the pair stays posted. */
    r.view.clashToggle().press();
    CHECK_FALSE (r.view.tiles().tile (1)->picture().isClashShown());
    CHECK (r.model.compareB() == 1);

    /* A member let go ends the comparison. */
    r.view.sources().toggle (2).press();
    CHECK (r.view.session().compareB() == 0);
    CHECK (r.model.compareB() == -1);
}

TEST_CASE ("sound-analysis: the readouts follow the reading, and an absent one is a dash")
{
    Running r (1.0);
    /* Before three seconds the fake has no short-term or integrated value. */
    const auto early = r.view.loudness().readouts();
    CHECK (early["Integrated"] == juce::String::fromUTF8 ("\xe2\x80\x94"));
    CHECK (early["Short-term"] == juce::String::fromUTF8 ("\xe2\x80\x94"));
    CHECK (early["Momentary"].endsWith (" LUFS"));
    CHECK (r.view.loudness().verdict().contains ("Waiting"));

    r.at (12.0);
    const auto later = r.view.loudness().readouts();
    CHECK (later["Integrated"] == "-14.2 LUFS");
    CHECK (later["Correlation"] == "+0.98");
    CHECK (later["True peak max"] == "-1.5 dBTP");
    CHECK (later["Sample rate"] == "48 kHz");
    /* Kick at -14.2 against EBU R128's -23: too loud. */
    CHECK (r.view.loudness().verdict() == "8.8 LU too loud for the target.");

    /* Spotify, -14 +-1: on target. */
    r.view.targetSelect().onChange (2);
    CHECK (r.model.targetIndex() == 2);
    r.view.tick();
    CHECK (r.view.loudness().verdict() == "Integrated loudness is on target.");
}

TEST_CASE ("sound-analysis: the ceiling select posts the ceiling")
{
    Running r;
    CHECK (r.model.ceiling() == doctest::Approx (-1.0));
    r.view.ceilingSelect().onChange (0);
    CHECK (r.model.ceiling() == doctest::Approx (-0.1));
}

TEST_CASE ("sound-analysis: problems arrive in their lanes, and a click explains one and selects its channel")
{
    Running r (8.5);
    const auto* tp = findKind (r.view.session(), Kind::truePeakOver);
    const auto* mask = findKind (r.view.session(), Kind::masking);
    REQUIRE (tp != nullptr);
    REQUIRE (mask != nullptr);
    CHECK_FALSE (tp->open);
    CHECK (mask->otherSlot == 2);

    auto& timeline = r.view.timeline();
    /* A pair's event is in both lanes. */
    CHECK_FALSE (timeline.spanBounds (mask->id, 1).isEmpty());
    CHECK_FALSE (timeline.spanBounds (mask->id, 2).isEmpty());
    CHECK (timeline.spanBounds (mask->id, 3).isEmpty());

    CHECK (r.view.session().selected() == 1);
    const auto row = timeline.rowBounds (tp->id);
    REQUIRE_FALSE (row.isEmpty());
    click (timeline, row.toFloat().getCentre());
    CHECK (timeline.getSelected() == tp->id);
    CHECK (r.view.session().selected() == 3);
    CHECK (timeline.getExplanation().startsWith ("True-peak over on Vocals"));

    /* And a span in a lane does the same. */
    const auto span = timeline.spanBounds (mask->id, 2);
    click (timeline, span.getCentre());
    CHECK (timeline.getSelected() == mask->id);
    CHECK (r.view.session().selected() == 1);
    CHECK (timeline.getExplanation().contains ("Kick and Bass"));
}

TEST_CASE ("sound-analysis: an event grows and closes under one id")
{
    Running r (3.0);
    const auto* mask = findKind (r.view.session(), Kind::masking);
    REQUIRE (mask != nullptr);
    const auto id = mask->id;
    CHECK (mask->open);
    r.at (7.0);
    const auto* closed = r.view.session().problem (id);
    REQUIRE (closed != nullptr);
    CHECK_FALSE (closed->open);
    CHECK (closed->end == doctest::Approx (6.0));
    int copies = 0;
    for (const auto& p : r.view.session().problems())
        copies += p.id == id ? 1 : 0;
    CHECK (copies == 1);
}

TEST_CASE ("sound-analysis: Pause freezes what is drawn, and Reset starts everything over")
{
    Running r (4.0);
    r.view.pauseButton().press();
    CHECK (r.view.isPaused());
    CHECK (r.view.tiles().tile (1)->picture().isPaused());
    const auto frozen = r.view.loudness().readouts()["Momentary"];
    r.at (5.3);
    CHECK (r.view.loudness().readouts()["Momentary"] == frozen);
    r.view.pauseButton().press();
    CHECK_FALSE (r.view.isPaused());
    CHECK (r.view.loudness().readouts()["Momentary"] != frozen);

    CHECK_FALSE (r.view.session().problems().empty());
    r.view.resetButton().press();
    CHECK (r.model.resets() == 1);
    CHECK (r.view.session().problems().empty());
    CHECK (r.view.session().history (1).empty());
}

TEST_CASE ("sound-analysis: the history is kept per channel, ten points a second")
{
    Running r (6.0);
    CHECK (r.view.session().history (1).size() == 60);
    CHECK (r.view.loudness().getState().hops == &r.view.session().history (1));
}

TEST_CASE ("sound-analysis: the window keeps its parts inside it at the smallest size")
{
    Running r (2.0);
    r.view.setSize (MainView::minWidth, MainView::minHeight);
    const auto inside = r.view.getLocalBounds();
    for (auto* c : r.view.getChildren())
        if (c->isVisible())
            CHECK_MESSAGE (inside.contains (c->getBounds()), c->getTitle() << " " << c->getBounds().toString());
    CHECK (r.view.loudness().history().getHeight() >= 60);
}

NI_SNAPSHOT_TEST ("sound-analysis: the window, three channels, a comparison and a problem selected")
{
    Running r (16.0);
    r.view.compareASelect().onChange (1);
    r.view.compareBSelect().onChange (2);
    r.at (18.5);
    const auto* tp = findKind (r.view.session(), Kind::truePeakOver);
    REQUIRE (tp != nullptr);
    const auto row = r.view.timeline().rowBounds (tp->id);
    click (r.view.timeline(), row.toFloat().getCentre());
    NI_CHECK_SNAPSHOT (r.view, "sound-analysis-window");
}

NI_SNAPSHOT_TEST ("sound-analysis: the window with no Listen-In")
{
    FakeModel model (false);
    MainView view (model, false);
    NI_CHECK_SNAPSHOT (view, "sound-analysis-empty");
}

NI_SNAPSHOT_TEST ("sound-analysis: the loudness panel, a minute of Vocals")
{
    Running r (60.0);
    r.view.select (3);
    r.view.tick();
    NI_CHECK_SNAPSHOT (r.view.loudness(), "sound-analysis-loudness");
}

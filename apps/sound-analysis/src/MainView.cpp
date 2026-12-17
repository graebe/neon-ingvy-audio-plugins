// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * NI Sound Analysis's window. MainView.h has its layout and its rules.
 */
#include "MainView.h"

#include "ChildLights.h"
#include "Format.h"
#include "UvGround.h"
#include "UvTokens.h"
#include "UvType.h"

namespace ni::sound_analysis
{

namespace
{
namespace c = uv::tok::colour;
using ni::ui::InfoText;

constexpr InfoText targetLine { "Target — the standard or service the programme is delivered to." };
constexpr InfoText ceilingLine { "Ceiling — the true peak above which an over is reported." };
constexpr InfoText resetLine { "Reset — start every meter, history and problem list over." };
constexpr InfoText pauseLine { "Pause — freeze what is drawn; measuring goes on behind it." };
constexpr InfoText layoutLine { "Layout — the spectrograms in a grid, or stacked in one column." };
constexpr InfoText compareALine { "Compare — channel A, which the clash is drawn over." };
constexpr InfoText compareBLine { "Compare — channel B, which A is compared with." };
constexpr InfoText clashLine { "Clash over A — where A and B fight for the same band." };

constexpr int pad = 24;
constexpr int gap = 12;
constexpr int topY = 16;
constexpr int contentY = 60;
constexpr int rowH = (int) uv::tok::size::controlH;
constexpr int listW = 216;
constexpr int panelW = 340;
constexpr int timelineH = 196;
constexpr int hintGap = 8;
constexpr int clockW = 120;

juce::String ceilingText (double db)
{
    return juce::String (db, 1) + " dBTP";
}
} // namespace

MainView::MainView (Model& m, bool live) : model (m), state (m)
{
    setOpaque (true);
    setWantsKeyboardFocus (false);

    juce::StringArray names;
    for (const auto& t : model.targets())
        names.add (t.name);
    targetBox.setOptions (names);
    targetBox.setLabel ("Target", 52);
    targetBox.setFieldWidth (200);
    targetBox.onChange = [this] (int i) {
        state.setTarget (i);
        show();
    };
    ni::ui::setInfo (targetBox, targetLine);
    addAndMakeVisible (targetBox);

    juce::StringArray ceilingNames;
    int ceilingIndex = 0;
    for (int i = 0; i < (int) std::size (ceilings); ++i)
    {
        ceilingNames.add (ceilingText (ceilings[i]));
        if (juce::exactlyEqual (ceilings[i], -1.0))
            ceilingIndex = i;
    }
    ceilingBox.setOptions (ceilingNames);
    ceilingBox.setIndex (ceilingIndex);
    ceilingBox.setLabel ("Ceiling", 60);
    ceilingBox.setFieldWidth (124);
    ceilingBox.onChange = [this] (int i) {
        state.setCeiling (ceilings[(size_t) juce::jlimit (0, (int) std::size (ceilings) - 1, i)]);
        show();
    };
    ni::ui::setInfo (ceilingBox, ceilingLine);
    addAndMakeVisible (ceilingBox);
    state.setTarget (0);
    state.setCeiling (ceilings[(size_t) ceilingIndex]);

    resetBtn.setText ("Reset");
    resetBtn.setIcon ("reset");
    resetBtn.setSize (std::max (72, resetBtn.idealWidth()), rowH);
    resetBtn.onClick = [this] { reset(); };
    ni::ui::setInfo (resetBtn, resetLine);
    addAndMakeVisible (resetBtn);

    pauseBtn.setText ("Pause");
    pauseBtn.setIcon ("pause");
    pauseBtn.setSize (std::max (72, pauseBtn.idealWidth()), rowH);
    pauseBtn.setOn (false);
    pauseBtn.onClick = [this] { setPaused (! paused); };
    ni::ui::setInfo (pauseBtn, pauseLine);
    addAndMakeVisible (pauseBtn);

    const char* layoutNames[] { "Grid", "Stack" };
    for (int i = 0; i < 2; ++i)
    {
        auto& b = layouts[(size_t) i];
        b.setText (layoutNames[i]);
        b.setSize (std::max (56, b.idealWidth()), rowH);
        b.onClick = [this, i] { setLayout (i == 0 ? TileArea::Layout::grid : TileArea::Layout::stack); };
        ni::ui::setInfo (b, layoutLine);
        layoutGroup.add (b);
    }
    layoutGroup.setTitle ("Layout");
    addAndMakeVisible (layoutGroup);

    sourceList.onToggle = [this] (int slot, bool on) { watch (slot, on); };
    addAndMakeVisible (sourceList);

    tileArea.onSelect = [this] (int slot) { select (slot); };
    addAndMakeVisible (tileArea);

    compareA.setLabel ("Compare", 68);
    compareA.setFieldWidth (140);
    compareA.onChange = [this] (int i) {
        const int slot = i > 0 && i <= (int) compareSlots.size() ? compareSlots[(size_t) i - 1] : 0;
        state.setCompare (slot, state.compareB());
        refreshCompare();
        refreshTiles();
    };
    ni::ui::setInfo (compareA, compareALine);
    addAndMakeVisible (compareA);
    compareB.setLabel ("vs", 28);
    compareB.setFieldWidth (140);
    compareB.onChange = [this] (int i) {
        const int slot = i > 0 && i <= (int) compareSlots.size() ? compareSlots[(size_t) i - 1] : 0;
        state.setCompare (state.compareA(), slot);
        refreshCompare();
        refreshTiles();
    };
    ni::ui::setInfo (compareB, compareBLine);
    addAndMakeVisible (compareB);
    clashShown.setOn (true);
    clashShown.onChange = [this] (bool on) {
        clashShown.setOn (on);
        refreshTiles();
    };
    ni::ui::setInfo (clashShown, clashLine);
    addAndMakeVisible (clashShown);

    addAndMakeVisible (panel);

    problems.labelOf = [this] (int slot) { return state.labelOf (slot); };
    problems.onSelect = [this] (const Problem& p) { choose (p); };
    addAndMakeVisible (problems);

    bar.setConventions ({ { "tick", "a bus to analyse it" },
                          { "click", "a tile or an event to select it" },
                          { "point", "at a picture to read it" } });
    info.onChange = [this] { bar.setInfoLine (info.text()); };
    addAndMakeVisible (bar);

    setLayout (TileArea::Layout::grid);
    setSize (startWidth, startHeight);
    scan();
    tick();
    if (live)
        frame = clock.subscribe ([this] (double ms) {
            if (ms - lastFrame < frameMs - 1.0)
                return;
            lastFrame = ms;
            if (ms - lastScan >= scanMs)
            {
                lastScan = ms;
                scan();
            }
            tick();
        });
}

MainView::~MainView()
{
    frame.reset();
    info.onChange = nullptr;
}

void MainView::scan()
{
    state.scan();
    sourceList.setSlots (state.slots());
    sourceList.setWatched (state.watched());
    refreshTiles();
    refreshCompare();
    refreshEmpty();
}

void MainView::watch (int slot, bool on)
{
    state.setWatching (slot, on);
    sourceList.setWatched (state.watched());
    refreshTiles();
    refreshCompare();
    refreshEmpty();
    show();
}

void MainView::select (int slot)
{
    state.select (slot);
    show();
}

void MainView::setLayout (TileArea::Layout l)
{
    tileArea.setLayout (l);
    layouts[0].setOn (l == TileArea::Layout::grid);
    layouts[1].setOn (l == TileArea::Layout::stack);
}

void MainView::setPaused (bool on)
{
    paused = on;
    pauseBtn.setOn (on);
    refreshTiles();
    if (! on)
        show();
}

void MainView::reset()
{
    state.reset();
    for (int slot : state.watched())
        if (auto* t = tileArea.tile (slot))
            t->picture().clear();
    problems.setSelected (0);
    problems.setExplanation ({});
    show();
}

void MainView::choose (const Problem& p)
{
    if (state.isWatched (p.slot))
        state.select (p.slot);
    else if (state.isWatched (p.otherSlot))
        state.select (p.otherSlot);
    show();
}

void MainView::refreshCompare()
{
    compareSlots = state.watched();
    juce::StringArray names { "none" };
    for (int s : compareSlots)
        names.add (state.labelOf (s));
    auto indexOf = [this] (int slot) {
        const auto it = std::find (compareSlots.begin(), compareSlots.end(), slot);
        return it == compareSlots.end() ? 0 : 1 + (int) (it - compareSlots.begin());
    };
    for (auto* box : { &compareA, &compareB })
        if (box->getOptions() != names)
            box->setOptions (names);
    compareA.setIndex (indexOf (state.compareA()));
    compareB.setIndex (indexOf (state.compareB()));
    const bool two = compareSlots.size() >= 2;
    compareA.setEnabled (two);
    compareB.setEnabled (two);
    clashShown.setEnabled (two);
}

void MainView::refreshTiles()
{
    tileArea.setSlots (state.watched());
    const bool clash = clashShown.isOn() && state.compareA() != 0 && state.compareB() != 0;
    for (int slot : state.watched())
        if (auto* t = tileArea.tile (slot))
        {
            t->setLabel (state.labelOf (slot));
            t->setBands (state.bands());
            t->setClashShown (clash && slot == state.compareA());
            t->setPaused (paused);
            t->setSelected (slot == state.selected());
        }

    std::vector<ProblemTimeline::Lane> lanes;
    for (int slot : state.watched())
        lanes.push_back ({ slot, state.labelOf (slot) });
    problems.setLanes (std::move (lanes));
}

void MainView::refreshEmpty()
{
    if (! state.anyBus())
        tileArea.setEmptyText ("Put NI Listen-In on a track in Live and pick a bus.",
                               "Every bus it sends on shows up on the left within a second.");
    else
        tileArea.setEmptyText ("Tick a bus on the left to analyse it.",
                               "Any number at once; each gets a spectrogram, a meter and a problem lane.");
}

void MainView::tick()
{
    ++frameCount;
    const bool axis = state.pull ([this] (int slot, const std::uint8_t* data, int count, int bands, const std::uint8_t* clash) {
        if (auto* t = tileArea.tile (slot))
            t->push (data, count, bands, clash);
    });
    if (axis)
        for (int slot : state.watched())
            if (auto* t = tileArea.tile (slot))
                t->setBands (state.bands());
    show();
}

void MainView::show()
{
    if (paused)
        return;
    for (int slot : state.watched())
        if (auto* t = tileArea.tile (slot))
        {
            t->setReading (state.reading (slot));
            t->setSelected (slot == state.selected());
        }

    LoudnessPanel::State s;
    s.selected = state.selected() != 0;
    s.label = s.selected ? state.labelOf (state.selected()) : juce::String();
    s.reading = state.reading (state.selected());
    s.target = state.targetInfo();
    s.ceiling = state.ceiling();
    s.hops = &state.history (state.selected());
    s.epoch = state.epoch() * 64u + (std::uint32_t) state.selected();
    panel.setState (s);

    const double now = model.now();
    problems.setProblems (&state.problems(), state.problemsVersion());
    problems.setNow (now);
    if (const auto* p = state.problem (problems.getSelected()))
    {
        auto who = state.labelOf (p->slot);
        if (p->otherSlot != 0)
            who += " and " + state.labelOf (p->otherSlot);
        problems.setExplanation (format::explain (*p, who, state.ceiling(), state.targetInfo()));
    }

    const auto text = format::clock (now);
    if (text != clockText)
    {
        clockText = text;
        repaint (getWidth() - pad - clockW, topY, clockW, rowH);
    }
}

void MainView::paint (juce::Graphics& g)
{
    g.fillAll (c::bg000);
    uv::ground::paint (g, getLocalBounds().toFloat());

    const auto& label = uv::tok::type::label;
    const auto box = juce::Rectangle<float> ((float) (getWidth() - pad - clockW), (float) topY, (float) clockW, (float) rowH);
    const float valueW = uv::type::width (uv::type::font (uv::tok::type::value), clockText);
    uv::type::draw (g, clockText, box, uv::type::font (uv::tok::type::value), paused ? c::inkDim : c::ink,
                    juce::Justification::centredRight);
    uv::type::draw (g, uv::type::cased (label, paused ? "Paused" : "Session"), box.withTrimmedRight (valueW + 8.0f),
                    uv::type::font (label), paused ? c::amber : c::inkMuted, juce::Justification::centredRight);

    ni::ui::paintChildLights (g, *this);
}

void MainView::resized()
{
    const int w = getWidth(), h = getHeight();

    int x = pad;
    targetBox.setBounds (x, topY, targetBox.idealWidth(), rowH);
    x = targetBox.getRight() + gap;
    ceilingBox.setBounds (x, topY, ceilingBox.idealWidth(), rowH);
    x = ceilingBox.getRight() + 2 * gap;
    resetBtn.setBounds (x, topY, resetBtn.getWidth(), rowH);
    x = resetBtn.getRight() + gap;
    pauseBtn.setBounds (x, topY, pauseBtn.getWidth(), rowH);
    x = pauseBtn.getRight() + 2 * gap;
    layoutGroup.setBounds (layoutGroup.idealSize().withPosition (x, topY));

    const int hintY = h - hintGap - ni::ui::Hint::height;
    bar.setBounds (0, hintY, w, ni::ui::Hint::height);

    const int panelX = w - pad - panelW;
    const int bottom = hintY - hintGap;
    panel.setBounds (panelX, contentY, panelW, bottom - contentY);

    const int timelineY = bottom - timelineH;
    problems.setBounds (pad, timelineY, panelX - gap - pad, timelineH);

    sourceList.setBounds (pad, contentY, listW, std::min (SourceList::idealHeight(), timelineY - gap - contentY));

    const int middleX = pad + listW + gap;
    const int middleW = panelX - gap - middleX;
    const int compareY = timelineY - gap - rowH;
    tileArea.setBounds (middleX, contentY, middleW, compareY - 8 - contentY);

    x = middleX;
    compareA.setBounds (x, compareY, compareA.idealWidth(), rowH);
    x = compareA.getRight() + 8;
    compareB.setBounds (x, compareY, compareB.idealWidth(), rowH);
    x = compareB.getRight() + 2 * gap;
    clashShown.setBounds (x, compareY, clashShown.idealWidth(), rowH);
}

} // namespace ni::sound_analysis

// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * NI Loudness Meter's window. Editor.h has its layout and its rules.
 */
#include "Editor.h"

#include "ChildLights.h"
#include "UvGround.h"
#include "UvTokens.h"
#include "UvType.h"

#include <cmath>

namespace ni::loudness_meter
{

namespace
{
namespace c = uv::tok::colour;
using ni::ui::InfoText;

/* The window's lines: what each control does, at most 72 characters. */
constexpr InfoText targetLine { "Target — the standard or service the programme is delivered to." };
constexpr InfoText scaleLine { "Scale — EBU +9 or +18 around the target, or a wide -60 to 0." };
constexpr InfoText unitLine { "Unit — absolute LUFS, or LU relative to the target." };
constexpr InfoText viewLine { "View — loudness over time, or how much of it sat at each level." };
constexpr InfoText spanLine { "Span — how much history the graph shows." };
constexpr InfoText zoomLine { "Zoom — the window's size." };
constexpr InfoText resetLine { "Reset — start the measurement over." };
constexpr InfoText playingLine { "While playing — measure only while the host's transport runs." };
constexpr InfoText resetPlayLine { "Reset on play — start over whenever the host starts playing." };
constexpr InfoText monoLine { "Dual mono — a mono track counted as two speakers (+3 dB)." };

const juce::Rectangle<int> readoutArea { 24, 72, 272, 440 };
const juce::Rectangle<int> graphArea { 312, 72, 560, 440 };
const juce::Rectangle<int> barsArea { 888, 72, 88, 440 };
constexpr int controlsTop = 24;
constexpr int togglesTop = 528;
constexpr int right = 976;
constexpr int rowH = (int) uv::tok::size::controlH;
constexpr int gap6 = (int) uv::tok::space::space6;

int indexOf (float normalised, int count)
{
    return count > 1 ? juce::jlimit (0, count - 1, (int) std::lround (normalised * (float) (count - 1))) : 0;
}

/* The Span choices in seconds; 0 is everything (lm-capi's params::SPANS). */
constexpr int spans[] = { 10, 30, 60, 300, 900, 3600, 0 };
} // namespace

Editor::Editor (Model& m) : model (m)
{
    setOpaque (true);
    setWantsKeyboardFocus (false);

    for (int i = 0; i < paramCount; ++i)
        bindings[(size_t) i] = std::make_unique<ni::ui::ParamBinding> (model.parameter (i), [this] { showParameters(); });

    bind (targetBox, Param::target);
    targetBox.setLabel ("Target", 52);
    targetBox.setFieldWidth (200);
    ni::ui::setInfo (targetBox, targetLine);
    bind (scaleBox, Param::scale);
    scaleBox.setLabel ("Scale", 44);
    scaleBox.setFieldWidth (104);
    ni::ui::setInfo (scaleBox, scaleLine);
    bind (spanBox, Param::span);
    spanBox.setLabel ("Span", 40);
    spanBox.setFieldWidth (88);
    ni::ui::setInfo (spanBox, spanLine);
    bind (zoomBox, Param::zoom);
    zoomBox.setLabel ("Zoom", 40);
    zoomBox.setFieldWidth (76);
    ni::ui::setInfo (zoomBox, zoomLine);

    const char* unitLabels[] = { "LUFS", "LU" };
    for (int i = 0; i < 2; ++i)
    {
        auto& b = units[(size_t) i];
        b.setText (unitLabels[i]);
        b.setSize (std::max (48, b.idealWidth()), rowH);
        b.onClick = [this, i] { commit (Param::unit, i); };
        ni::ui::setInfo (b, unitLine);
        unitGroup.add (b);
    }
    unitGroup.setTitle ("Unit");
    addAndMakeVisible (unitGroup);

    const char* viewLabels[] = { "History", "Distribution" };
    for (int i = 0; i < 2; ++i)
    {
        auto& b = views[(size_t) i];
        b.setText (viewLabels[i]);
        b.setSize (std::max (64, b.idealWidth()), rowH);
        b.onClick = [this, i] { commit (Param::view, i); };
        ni::ui::setInfo (b, viewLine);
        viewGroup.add (b);
    }
    viewGroup.setTitle ("View");
    addAndMakeVisible (viewGroup);

    resetBtn.setText ("Reset");
    resetBtn.setSize (std::max (64, resetBtn.idealWidth()), rowH);
    resetBtn.onClick = [this] { model.reset(); };
    ni::ui::setInfo (resetBtn, resetLine);
    addAndMakeVisible (resetBtn);

    whilePlaying.onChange = [this] (bool on) { commit (Param::measure, on ? 1 : 0); };
    ni::ui::setInfo (whilePlaying, playingLine);
    addAndMakeVisible (whilePlaying);
    resetOnPlayToggle.onChange = [this] (bool on) { commit (Param::resetOnPlay, on ? 1 : 0); };
    ni::ui::setInfo (resetOnPlayToggle, resetPlayLine);
    addAndMakeVisible (resetOnPlayToggle);
    dualMono.onChange = [this] (bool on) { commit (Param::mono, on ? 1 : 0); };
    ni::ui::setInfo (dualMono, monoLine);
    addAndMakeVisible (dualMono);

    addAndMakeVisible (plot);
    addAndMakeVisible (levels);

    bar.setConventions ({ { "play", "audio through this track" },
                          { "reset", "starts a new measurement" },
                          { "LU", "is relative to the target" } });
    info.onChange = [this] { bar.setInfoLine (info.text()); };
    addAndMakeVisible (bar);

    setSize (width, height);
    showParameters();
    tick();
    frame = clock.subscribe ([this] (double) { tick(); });
}

Editor::~Editor()
{
    frame.reset();
    info.onChange = nullptr;
}

int Editor::choiceOf (Param p) const
{
    const auto& b = *bindings[(size_t) p];
    return indexOf (b.value(), b.steps());
}

void Editor::commit (Param p, int choice)
{
    auto& b = binding (p);
    const int steps = std::max (2, b.steps());
    b.commit ((float) choice / (float) (steps - 1));
}

void Editor::bind (ni::ui::Select& select, Param p)
{
    select.setOptions (binding (p).choices());
    select.onChange = [this, p] (int index) { commit (p, index); };
    addAndMakeVisible (select);
}

const Target& Editor::target() const
{
    const auto& all = model.targets();
    static const Target fallback;
    const int i = choiceOf (Param::target);
    return i >= 0 && i < (int) all.size() ? all[(size_t) i] : fallback;
}

void Editor::showParameters()
{
    /* A parameter changes the readouts' units and verdicts. */
    drawnOnce = false;
    targetBox.setIndex (choiceOf (Param::target));
    scaleBox.setIndex (choiceOf (Param::scale));
    spanBox.setIndex (choiceOf (Param::span));
    zoomBox.setIndex (choiceOf (Param::zoom));
    for (int i = 0; i < 2; ++i)
    {
        units[(size_t) i].setOn (choiceOf (Param::unit) == i);
        views[(size_t) i].setOn (choiceOf (Param::view) == i);
    }
    whilePlaying.setOn (choiceOf (Param::measure) == 1);
    resetOnPlayToggle.setOn (choiceOf (Param::resetOnPlay) == 1);
    dualMono.setOn (choiceOf (Param::mono) == 1);
    tick();
}

void Editor::tick()
{
    shown = model.reading();
    const auto& t = target();
    const auto range = ruler::of (choiceOf (Param::scale), t.loudness);

    ni::ui::LoudnessHistory::State g;
    g.hops = &model.history();
    g.epoch = shown.epoch;
    g.range = range;
    g.target = t.loudness;
    g.tolerance = t.tolerance;
    g.ceiling = t.truePeak;
    g.maxShortTerm = t.maxShortTerm;
    g.integrated = shown.integrated;
    g.rangeLow = shown.rangeLow;
    g.rangeHigh = shown.rangeHigh;
    g.span = spans[juce::jlimit (0, (int) std::size (spans) - 1, choiceOf (Param::span))];
    g.distribution = choiceOf (Param::view) == 1;
    g.relative = choiceOf (Param::unit) == 1;
    plot.setState (g);

    ni::ui::LoudnessBars::State b;
    b.range = range;
    b.target = t.loudness;
    b.tolerance = t.tolerance;
    b.ceiling = t.truePeak;
    b.momentary = shown.momentary;
    b.shortTerm = shown.shortTerm;
    b.momentaryMax = shown.momentaryMax;
    b.shortTermMax = shown.shortTermMax;
    b.channels = std::max (1, shown.channels);
    if (shown.channels != namedChannels)
    {
        names = model.channelNames();
        namedChannels = shown.channels;
    }
    b.names = names;
    b.peak = shown.channelTruePeak;
    b.peakMax = shown.channelTruePeakMax;
    levels.setState (b);

    /* The readouts and the status, only when what they show has moved:
     * 100 times a second while measuring, never at rest. */
    auto same = [] (double x, double y) { return juce::exactlyEqual (x, y) || (std::isnan (x) && std::isnan (y)); };
    const bool moved = ! drawnOnce || shown.epoch != drawn.epoch || shown.measuring != drawn.measuring
                       || shown.invalid != drawn.invalid || ! same (shown.duration, drawn.duration)
                       || ! same (shown.momentary, drawn.momentary) || ! same (shown.integrated, drawn.integrated)
                       || ! same (shown.truePeakMax, drawn.truePeakMax);
    if (moved)
    {
        drawn = shown;
        drawnOnce = true;
        repaint (readoutArea.expanded (4));
        repaint (right - 110, togglesTop, 110, rowH);
    }
}

void Editor::paint (juce::Graphics& g)
{
    g.fillAll (c::bg000);
    uv::ground::paint (g, getLocalBounds().toFloat());
    paintReadouts (g);

    /* Whether the meter is listening: the transport may have paused it. */
    const auto& hint = uv::tok::type::label;
    const auto status = shown.measuring ? juce::String ("Measuring") : juce::String ("Paused");
    uv::type::draw (g, uv::type::cased (hint, status),
                    { (float) right - 110.0f, (float) togglesTop, 110.0f, (float) rowH }, uv::type::font (hint),
                    shown.measuring ? c::uv : c::inkDim, juce::Justification::centredRight);

    ni::ui::paintChildLights (g, *this);
}

void Editor::paintReadouts (juce::Graphics& g) const
{
    const auto& t = target();
    const bool relative = choiceOf (Param::unit) == 1;
    const auto area = readoutArea.toFloat();
    const auto labelFont = uv::type::font (uv::tok::type::label);
    const auto valueFont = uv::type::font (uv::tok::type::value);
    const auto& label = uv::tok::type::label;

    g.setColour (c::bg100);
    g.fillRect (area);
    g.setColour (c::line100);
    g.drawRect (area, uv::tok::stroke::strokeHair);

    const auto inner = area.reduced (16.0f, 12.0f);
    float y = inner.getY();

    /* Integrated, large, coloured by the verdict. */
    uv::type::draw (g, uv::type::cased (label, "Integrated"), { inner.getX(), y, inner.getWidth(), 14.0f }, labelFont,
                    c::inkMuted);
    y += 18.0f;
    const bool hasI = ruler::present (shown.integrated);
    const bool inside = hasI && std::abs (shown.integrated - t.loudness) <= t.tolerance + 1e-9;
    uv::type::draw (g, ruler::loudness (shown.integrated, relative, t.loudness), { inner.getX(), y, inner.getWidth(), 32.0f },
                    uv::type::readout(), ! hasI ? c::inkDim : (inside ? c::uv : c::amber));
    y += 40.0f;

    auto row = [&] (const juce::String& name, const juce::String& value, juce::Colour colour) {
        uv::type::draw (g, uv::type::cased (label, name), { inner.getX(), y, inner.getWidth(), 20.0f }, labelFont,
                        c::inkMuted, juce::Justification::centredLeft);
        uv::type::draw (g, value, { inner.getX(), y, inner.getWidth(), 20.0f }, valueFont, colour,
                        juce::Justification::centredRight);
        y += 22.0f;
    };
    const auto over = [&] (double tp) { return ruler::present (tp) && tp > t.truePeak + 1e-9; };
    const bool shortOver = ruler::present (t.maxShortTerm) && ruler::present (shown.shortTermMax)
                           && shown.shortTermMax > t.maxShortTerm + shortTermTolerance + 1e-9;

    row ("Momentary", ruler::loudness (shown.momentary, relative, t.loudness), c::ink);
    row ("Short-term", ruler::loudness (shown.shortTerm, relative, t.loudness), c::ink);
    row ("Max momentary", ruler::loudness (shown.momentaryMax, relative, t.loudness), c::ink);
    row ("Max short-term", ruler::loudness (shown.shortTermMax, relative, t.loudness), shortOver ? c::red : c::ink);
    /* EBU Tech 3341: the loudness range is not yet stable in the first minute. */
    row ("Loudness range", ruler::lu (shown.range), shown.duration < 60.0 ? c::inkDim : c::ink);
    row ("True peak max", ruler::peak (shown.truePeakMax, "dBTP"), over (shown.truePeakMax) ? c::red : c::ink);
    row ("Sample peak max", ruler::peak (shown.samplePeakMax, "dBFS"), c::ink);
    row ("PLR", ruler::lu (shown.plr), c::ink);
    row ("PSR", ruler::lu (shown.psr), c::ink);
    row ("Time", ruler::duration (shown.duration), c::ink);

    /* The verdict against the target. */
    y += 10.0f;
    g.setColour (c::line100);
    g.drawHorizontalLine ((int) y, inner.getX(), inner.getRight());
    y += 10.0f;
    const auto& hint = uv::tok::type::hint;
    const auto hintFont = uv::type::font (hint);
    auto line = [&] (const juce::String& text, juce::Colour colour) {
        uv::type::draw (g, text, { inner.getX(), y, inner.getWidth(), 16.0f }, hintFont, colour);
        y += 18.0f;
    };
    line (t.name + ":  " + juce::String (t.loudness, 1) + " LUFS " + juce::String::fromUTF8 ("\xc2\xb1")
              + juce::String (t.tolerance, 1) + ",  TP " + juce::String::fromUTF8 ("\xe2\x89\xa4 ") + juce::String (t.truePeak, 1),
          c::inkMuted);
    if (! hasI)
        line ("Waiting for audio.", c::inkDim);
    else if (inside)
        line ("Integrated loudness is on target.", c::uv);
    else
    {
        const double d = shown.integrated - t.loudness;
        line (juce::String (std::abs (d), 1) + " LU too " + (d > 0 ? "loud" : "quiet") + " for the target.", c::amber);
    }
    if (over (shown.truePeakMax))
        line ("True peak " + juce::String (shown.truePeakMax - t.truePeak, 1) + " dB over the ceiling.", c::red);
    if (shown.invalid > 0)
        line (juce::String (shown.invalid) + " samples were not numbers (NaN), read as silence.", c::red);

    /* What a playback service would do. */
    if (t.service && hasI)
    {
        const auto n = model.normalise (choiceOf (Param::target), shown.integrated, shown.truePeakMax);
        if (n.valid)
        {
            juce::String text;
            if (std::abs (n.gain) < 0.05)
                text = t.name + " plays it as it is.";
            else
                text = t.name + " plays it " + juce::String (std::abs (n.gain), 1) + " dB " + (n.gain < 0 ? "quieter." : "louder.");
            line (text, c::ink);
            if (t.limiter && shown.truePeakMax + n.gain > t.truePeak + 0.05)
                line ("(its limiter holds the peaks at " + juce::String (t.truePeak, 1) + " dBTP)", c::inkMuted);
            else if (n.wanted > n.gain + 0.05)
                line (t.up ? "(limited by its true-peak headroom)" : "(it does not raise quiet tracks)", c::inkMuted);
        }
    }
}

void Editor::resized()
{
    int x = 24;
    targetBox.setBounds (x, controlsTop, targetBox.idealWidth(), rowH);
    x = targetBox.getRight() + gap6;
    scaleBox.setBounds (x, controlsTop, scaleBox.idealWidth(), rowH);
    x = scaleBox.getRight() + gap6;
    unitGroup.setBounds (unitGroup.idealSize().withPosition (x, controlsTop));
    x = unitGroup.getRight() + gap6;
    viewGroup.setBounds (viewGroup.idealSize().withPosition (x, controlsTop));

    resetBtn.setBounds (right - resetBtn.getWidth(), controlsTop, resetBtn.getWidth(), rowH);

    /* Span and Zoom, at the right of the bottom row, before the status. */
    zoomBox.setBounds (right - 120 - zoomBox.idealWidth(), togglesTop, zoomBox.idealWidth(), rowH);
    spanBox.setBounds (zoomBox.getX() - gap6 - spanBox.idealWidth(), togglesTop, spanBox.idealWidth(), rowH);

    plot.setBounds (graphArea);
    levels.setBounds (barsArea);

    x = 24;
    for (auto* t : { &whilePlaying, &resetOnPlayToggle, &dualMono })
    {
        t->setBounds (x, togglesTop, t->idealWidth(), rowH);
        x = t->getRight() + gap6;
    }
    bar.setBounds (0, height - 16 - ni::ui::Hint::height, width, ni::ui::Hint::height);
}

} // namespace ni::loudness_meter

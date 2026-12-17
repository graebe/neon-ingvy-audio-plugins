// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * NI Loudness Meter's editor against a model with nothing behind it: what a
 * reading puts on screen, what each control asks of the host, Reset, and the
 * window as a picture -- a programme's history, and its distribution.
 */
#include "Editor.h"
#include "checks.h"
#include "fakes.h"
#include "snapshot.h"

#include <doctest.h>

#include <cmath>

using namespace ni::loudness_meter;

namespace
{
struct FakeModel final : public Model
{
    FakeModel()
    {
        params.addChoice ("target", "Target", { "EBU R128", "EBU R128 s1 (short-form)", "Spotify" }, 0);
        params.addChoice ("scale", "Scale", { "EBU +9", "EBU +18", "Wide" }, 1);
        params.addChoice ("unit", "Unit", { "LUFS", "LU" }, 0);
        params.addChoice ("measure", "Measure", { "Always", "While playing" }, 1);
        params.addChoice ("reset_on_play", "Reset on play", { "Off", "On" }, 0);
        params.addChoice ("mono", "Mono", { "One channel", "Dual mono" }, 0);
        params.addChoice ("span", "Span", { "10 s", "30 s", "1 min", "5 min", "15 min", "1 h", "All" }, 3);
        params.addChoice ("view", "View", { "History", "Distribution" }, 0);
        params.addChoice ("zoom", "Zoom", { "75%", "100%", "125%", "150%" }, 1);
        table.push_back ({ "EBU R128", -23.0, 0.5, -1.0, none, false, false });
        table.push_back ({ "EBU R128 s1 (short-form)", -23.0, 0.5, -1.0, -18.0, false, false });
        table.push_back ({ "Spotify", -14.0, 1.0, -1.0, none, true, true });
    }

    int numParameters() const override { return params.size(); }
    juce::RangedAudioParameter& parameter (int i) override { return params[i]; }
    const Reading& reading() override { return now; }
    const std::vector<Hop>& history() const override { return hops; }
    const std::vector<Target>& targets() const override { return table; }
    Normalisation normalise (int index, double integrated, double tp) const override
    {
        const auto& t = table[(size_t) index];
        const double wanted = t.loudness - integrated;
        const double gain = wanted <= 0 ? wanted : (t.up ? std::min (wanted, std::max (0.0, t.truePeak - tp)) : 0.0);
        return { true, gain, wanted, tp + gain };
    }
    void reset() override { ++resets; }
    juce::StringArray channelNames() const override { return { "L", "R" }; }

    /* Four minutes of a programme: verses near -24, choruses near -19, a
     * quiet bridge, and a few overs. */
    void programme()
    {
        hops.clear();
        for (int i = 0; i < 2400; ++i)
        {
            const double t = i / 10.0;
            const bool chorus = std::fmod (t, 60.0) > 35.0;
            const bool bridge = t > 150.0 && t < 175.0;
            const double base = bridge ? -31.0 : (chorus ? -19.5 : -24.0);
            const double wobble = 1.6 * std::sin (t * 1.7) + 0.9 * std::sin (t * 5.3);
            const float s = (float) (base + 0.4 * std::sin (t * 0.4));
            const float m = (float) (base + wobble);
            const float tp = (float) (m + 9.0 + (i % 211 == 0 ? 6.0 : 0.0));
            hops.push_back ({ m, s, tp });
        }
        now.epoch = 1;
        now.measuring = true;
        now.channels = 2;
        now.duration = 240.0;
        now.momentary = -20.8;
        now.shortTerm = -19.6;
        now.integrated = -22.4;
        now.momentaryMax = -15.2;
        now.shortTermMax = -18.9;
        now.range = 6.1;
        now.rangeLow = -25.1;
        now.rangeHigh = -19.0;
        now.truePeakMax = -0.4;
        now.samplePeakMax = -0.9;
        now.plr = 22.0;
        now.psr = 11.3;
        now.channelTruePeak = {};
        now.channelTruePeakMax = {};
        now.channelTruePeak.fill (none);
        now.channelTruePeakMax.fill (none);
        now.channelTruePeak[0] = -9.5;
        now.channelTruePeak[1] = -11.2;
        now.channelTruePeakMax[0] = -0.4;
        now.channelTruePeakMax[1] = -1.6;
    }

    ni::ui::test::FakeParameters params;
    std::vector<Target> table;
    std::vector<Hop> hops;
    Reading now;
    int resets = 0;
};

int choice (FakeModel& m, Param p)
{
    auto& c = dynamic_cast<juce::AudioParameterChoice&> (m.parameter (p));
    return c.getIndex();
}
} // namespace

TEST_CASE ("loudness-meter: the window is its design's size, and every line fits the bar")
{
    FakeModel model;
    Editor editor (model);
    CHECK (editor.getWidth() == Editor::width);
    CHECK (editor.getHeight() == Editor::height);
    NI_CHECK_INFO_LIMIT (editor);
}

TEST_CASE ("loudness-meter: Reset asks the model, and nothing else")
{
    FakeModel model;
    Editor editor (model);
    editor.resetButton().onClick();
    CHECK (model.resets == 1);
}

TEST_CASE ("loudness-meter: the target select sets the host's parameter")
{
    FakeModel model;
    Editor editor (model);
    editor.targetSelect().onChange (2);
    CHECK (choice (model, Param::target) == 2);
}

TEST_CASE ("loudness-meter: nothing measured draws without a reading")
{
    FakeModel model;
    Editor editor (model);
    editor.tick();
    const auto image = editor.createComponentSnapshot (editor.getLocalBounds());
    CHECK (image.isValid());
}

TEST_CASE ("loudness-meter: at rest the graph is not repainted")
{
    FakeModel model;
    model.programme();
    Editor editor (model);
    editor.tick();
    const int asked = editor.graph().repaintsAsked();
    editor.tick();
    editor.tick();
    CHECK (editor.graph().repaintsAsked() == asked);
    model.hops.push_back ({ -20.0f, -20.0f, -10.0f });
    editor.tick();
    CHECK (editor.graph().repaintsAsked() == asked + 1);
}

TEST_CASE ("loudness-meter: a day of history draws in a frame, its one over included")
{
    FakeModel model;
    model.programme();
    model.hops.assign (24 * 3600 * 10, { -24.0f, -23.0f, -6.0f });
    model.hops[500000] = { -10.0f, -12.0f, 0.5f };
    model.params[Param::span].setValueNotifyingHost (1.0f); /* All */
    Editor editor (model);
    editor.tick();
    const auto started = juce::Time::getMillisecondCounterHiRes();
    const auto image = editor.graph().createComponentSnapshot (editor.graph().getLocalBounds());
    const auto took = juce::Time::getMillisecondCounterHiRes() - started;
    CHECK_MESSAGE (took < 50.0, "painting a day took " << took << " ms");
    /* The over is a red tick along the top, wherever its column is. */
    bool red = false;
    for (int x = 0; x < image.getWidth() && ! red; ++x)
        for (int y = 0; y < 24 && ! red; ++y)
        {
            const auto p = image.getPixelAt (x, y);
            red = p.getRed() > 180 && p.getGreen() < 120 && p.getBlue() < 120;
        }
    CHECK (red);
}

NI_SNAPSHOT_TEST ("loudness-meter: the window, a programme's history")
{
    FakeModel model;
    model.programme();
    Editor editor (model);
    editor.tick();
    NI_CHECK_SNAPSHOT (editor, "loudness-meter-history");
}

NI_SNAPSHOT_TEST ("loudness-meter: the window, the distribution, relative to Spotify")
{
    FakeModel model;
    model.programme();
    model.params[Param::target].setValueNotifyingHost (1.0f);
    model.params[Param::view].setValueNotifyingHost (1.0f);
    model.params[Param::unit].setValueNotifyingHost (1.0f);
    Editor editor (model);
    editor.tick();
    NI_CHECK_SNAPSHOT (editor, "loudness-meter-distribution");
}

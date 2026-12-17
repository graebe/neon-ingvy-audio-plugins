// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * NI Sound Analysis: one window over the Listen-In buses (docs/adr/0009).
 *
 *   "NI Sound Analysis"            the engine, on this user's buses
 *   "NI Sound Analysis" --demo     FakeModel on the wall clock: the window
 *                                  without Live, for a look or a screenshot
 *   "NI Sound Analysis" --smoke    build the window (hidden), run its frame
 *                                  clock for a second, draw it once, quit:
 *                                  0 when it ran, 1 when it did not. With
 *                                  --demo, the same over FakeModel. ctest's
 *                                  sound_analysis_smoke{,_demo}.
 *
 * No audio device and no audio thread: everything comes off the buses.
 */
#include "EngineModel.h"
#include "FakeModel.h"
#include "MainView.h"

#include "UvLookAndFeel.h"
#include "UvTokens.h"

#include <juce_gui_basics/juce_gui_basics.h>

#include <iostream>
#include <memory>

namespace
{

using ni::sound_analysis::MainView;

class Window final : public juce::DocumentWindow
{
public:
    Window (ni::sound_analysis::Model& model, bool visible)
        : juce::DocumentWindow ("NI Sound Analysis", uv::tok::colour::bg000, juce::DocumentWindow::allButtons)
    {
        setUsingNativeTitleBar (true);
        view = new MainView (model);
        setContentOwned (view, true);
        setResizable (true, false);
        setResizeLimits (MainView::minWidth, MainView::minHeight, 16384, 16384);
        centreWithSize (MainView::startWidth, MainView::startHeight);
        setVisible (visible);
    }

    MainView& content() noexcept { return *view; }

    void closeButtonPressed() override
    {
        juce::JUCEApplication::getInstance()->systemRequestedQuit();
    }

private:
    MainView* view = nullptr;
};

class App final : public juce::JUCEApplication
{
public:
    const juce::String getApplicationName() override { return "NI Sound Analysis"; }
    const juce::String getApplicationVersion() override { return NI_VERSION_STRING; }
    bool moreThanOneInstanceAllowed() override { return true; }

    void initialise (const juce::String&) override
    {
        look = std::make_unique<juce::SharedResourcePointer<uv::SharedLookAndFeel>>();

        const auto args = getCommandLineParameterArray();
        const bool demo = args.contains ("--demo");
        const bool smoke = args.contains ("--smoke");

        if (demo)
        {
            auto fake = std::make_unique<ni::sound_analysis::FakeModel>();
            fake->followWallClock();
            model = std::move (fake);
        }
        else
        {
            model = ni::sound_analysis::EngineModel::create();
            if (model == nullptr)
            {
                std::cerr << "NI Sound Analysis: the engine did not start" << std::endl;
                if (smoke)
                {
                    setApplicationReturnValue (1);
                    quit();
                    return;
                }
                juce::AlertWindow::showMessageBoxAsync (juce::MessageBoxIconType::WarningIcon, "NI Sound Analysis",
                                                        "The analysis engine did not start.");
            }
        }
        if (model == nullptr)
            return;

        window = std::make_unique<Window> (*model, ! smoke);
        if (smoke)
            juce::Timer::callAfterDelay (1000, [this] { finishSmoke(); });
    }

    void shutdown() override
    {
        window = nullptr;
        model = nullptr;
        look = nullptr;
    }

    void systemRequestedQuit() override { quit(); }

private:
    /* The frame clock ran, and the whole window draws. */
    void finishSmoke()
    {
        auto& view = window->content();
        const auto image = view.createComponentSnapshot (view.getLocalBounds(), true, 1.0f);
        const bool ok = view.frames() > 1 && image.isValid() && view.getWidth() == MainView::startWidth;
        std::cout << "NI Sound Analysis smoke: " << view.frames() << " frames, " << (ok ? "ok" : "FAILED") << std::endl;
        setApplicationReturnValue (ok ? 0 : 1);
        quit();
    }

    std::unique_ptr<juce::SharedResourcePointer<uv::SharedLookAndFeel>> look;
    std::unique_ptr<ni::sound_analysis::Model> model;
    std::unique_ptr<Window> window;
};

} // namespace

START_JUCE_APPLICATION (App)

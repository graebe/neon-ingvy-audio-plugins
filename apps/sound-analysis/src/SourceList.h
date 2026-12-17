// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The buses, all sixteen, one row each: a switch to analyse it, its LED and
 * its name, and what it is doing.
 *
 *   [switch] (led)  07  Kick               48 kHz
 *
 *   live     LED on, the name in ink, the rate in ink-muted
 *   idle     LED off: a Listen-In owns the slot but no audio is coming
 *   absent   no Listen-In on that slot: the number and "absent" in ink-dim,
 *            the switch disabled -- unless it is on, so a bus that went away
 *            can still be let go
 *
 * A slot stays where it is whatever happens to the others, so a row is found
 * by its number. The rows are 24 px, the panel's title above them, in a bg-100
 * panel on a line-100 hairline.
 */
#pragma once

#include "Led.h"
#include "Model.h"
#include "Toggle.h"

#include <juce_gui_basics/juce_gui_basics.h>

#include <array>
#include <functional>
#include <memory>

namespace ni::sound_analysis
{

class SourceList final : public juce::Component
{
public:
    static constexpr int rowH = 24;
    static constexpr int titleH = 28;
    static constexpr int inset = 8;

    SourceList();
    ~SourceList() override;

    /* The height that shows every slot. */
    static int idealHeight() { return titleH + maxSlots * rowH + inset; }

    void setSlots (const std::vector<SlotInfo>&);
    void setWatched (const std::vector<int>& slots);

    /* A switch flipped: analyse `slot`, or stop. */
    std::function<void (int slot, bool on)> onToggle;

    /* For the tests. */
    ni::ui::Toggle& toggle (int slot);
    ni::ui::Led& led (int slot);
    const SlotInfo& slotInfo (int slot) const;

    void paint (juce::Graphics&) override;
    void resized() override;

private:
    struct Row
    {
        SlotInfo info;
        ni::ui::Toggle tick;
        ni::ui::Led lamp;
        bool watched = false;
    };

    void refresh (Row&);

    std::array<std::unique_ptr<Row>, maxSlots> rows;

    JUCE_DECLARE_NON_COPYABLE (SourceList)
};

} // namespace ni::sound_analysis

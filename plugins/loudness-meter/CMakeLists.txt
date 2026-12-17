# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Torben Gräber
#
# NI Loudness Meter: an analyser in an audio effect's slot. It measures what
# passes through it -- BS.1770 / EBU R128 loudness, loudness range, true peak
# -- and leaves the audio as it came. The engine is engines/loudness-meter
# (lm_engine); the editor is editor/, built on the kit.
ni_add_juce_plugin(loudness-meter
    TARGET NILoudnessMeter
    NAME "NI Loudness Meter"
    CODE LdMt
    ENGINE lm_engine
    CATEGORIES Fx Analyzer
    EDITOR
    # editor/*.cpp are the editor's, compiled in by EDITOR.
    SOURCES LoudnessMeter.cpp)

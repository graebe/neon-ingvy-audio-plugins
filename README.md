# neon-ingvy-audio-plugins

Audio plugins for Ableton Live and Schwung modules for the Ableton Move, by
Neon Ingvy, built from shared Rust engines, a JUCE shell and one native UI kit.
Every plugin is a VST3 for macOS; Linux and Windows follow in a later release.
A monorepo: everything that ships from here is in here. Free software under the
GPL-3.0-or-later.

| product | ships as | engine |
|---|---|---|
| [NI Trance Gate](plugins/trance-gate/README.md) | VST3 · a Schwung module for the Move | `engines/trance-gate` |
| [NI Spectrogram](plugins/spectrogram/README.md) | VST3 | `engines/spectro` |
| [NI Listen-In](plugins/listen-in/README.md) | VST3 | `engines/audio-bus` |
| [NI Side-Chain](plugins/side-chain/README.md) | VST3 · a Schwung module for the Move | `engines/side-chain` |
| [NI Chord-Detector](plugins/chord-detector/README.md) | VST3 | `engines/chord-detector` |
| [NI Bit-Crusher](plugins/bit-crusher/README.md) | VST3 · a Schwung module for the Move | `engines/bit-crusher` |
| [NI Vocalize](plugins/vocalize/README.md) | VST3 · a Schwung module for the Move | `engines/vocalize` |
| [NI Filter Designer](plugins/filter-designer/README.md) | VST3 · a Schwung module for the Move | `engines/filter-designer` |
| [NI High Pass](plugins/high-pass/README.md) | VST3 · a Schwung module for the Move | `engines/single-filter` |
| [NI Low Pass](plugins/low-pass/README.md) | VST3 · a Schwung module for the Move | `engines/single-filter` |
| [NI Band Pass](plugins/band-pass/README.md) | VST3 · a Schwung module for the Move | `engines/single-filter` |
| [NI Notch](plugins/notch/README.md) | VST3 · a Schwung module for the Move | `engines/single-filter` |
| [NI Bell](plugins/bell/README.md) | VST3 · a Schwung module for the Move | `engines/single-filter` |
| [NI Low Shelf](plugins/low-shelf/README.md) | VST3 · a Schwung module for the Move | `engines/single-filter` |
| [NI High Shelf](plugins/high-shelf/README.md) | VST3 · a Schwung module for the Move | `engines/single-filter` |
| [NI Tilt](plugins/tilt/README.md) | VST3 · a Schwung module for the Move | `engines/single-filter` |
| [NI All Pass](plugins/all-pass/README.md) | VST3 · a Schwung module for the Move | `engines/single-filter` |
| [NI Loudness Meter](plugins/loudness-meter/README.md) | VST3 | `engines/loudness-meter` |
| [NI Sound Analysis](apps/sound-analysis/README.md) | a macOS app | `engines/sound-analysis` |

## How it is put together

```
Rust core        the DSP, on the shared ni-dsp and established crates
  ├── C ABI      extern "C" with cbindgen headers, for the plugin
  └── Schwung    the audio_fx vtable (ni-schwung), for the Move
C++ shell        JUCE 9: the VST3 and the host plumbing (ni::Processor)
Native editor    JUCE Components on the Ultraviolet kit
```

**One core per product, and the wrappers around it are the only thing that
differs.** The Trance Gate's DSP is a single Rust crate; `tg-capi` wraps it in
a C ABI for the plugin and `tg-move` wraps it in Schwung's audio_fx vtable for
the Move. Both are members of one Cargo workspace and both reach `tg-core` by
relative path, so they cannot drift apart — not by policy, by construction.
That claim is also *tested*: `tests/render_plugin.c` renders four seconds of
one patch through the plugin's own audio path and pins it to a golden hash,
and the Move module's reference render of the same patch is pinned to its own;
the two goldens are recorded together, so a sound that moves on one side and
not the other fails.

The product engines never depend on each other. A crate belongs to exactly
one product.

```
engines/<product>/crates     the core, and its wrappers
plugins/<product>/           the VST3 on the JUCE shell, and its native editor
plugins/_shared/juce/        the JUCE shell every product derives from (ni::Processor)
plugins/_shared/ui/          the native Ultraviolet kit every editor is made of
modules/<product>/           a Schwung module: module.json, module.env, its UI
modules/_shared/             the one Dockerfile, package.sh, test.sh and install.sh for all of them
site/                        the documentation site, from this repo's own Markdown
docs/tech/                   how it is built, in prose
tests/fixtures/iplug2/       what the earlier VST3 builds saved, which every build must open
tools/docker/, tools/cross/  the cross-build kit: Linux and Windows build images, the JUCE smoke plugin (not released)
design/scheme/               the Ultraviolet design system, vendored
design/designs/              the "NI Plugin Layouts" canvas, mirrored
versions.json                one version per product
```

## Build

**Local first.** Everything is built and tested on the developer's machine
before it is pushed; GitHub Actions only publish releases (and the site), and
the CI workflow runs by hand only. Three CMake presets
([CMakePresets.json](CMakePresets.json)) are the builds:

| preset | directory | what |
|---|---|---|
| `dev` | `build-dev/` | this machine's architecture, no LTO: the developer loop |
| `release` | `build/` | Release with LTO, universal on macOS: what ships |
| `coverage` | `build-coverage/` | instrumented, for `scripts/coverage.sh`; never shipped |

**macOS** (Xcode command-line tools, CMake 3.22+, Ninja, Rust with both Apple
targets):

```sh
git submodule update --init --recursive   # JUCE 9. The engines are subtrees.
cmake --preset release                    # universal, LTO: what ships (build/)
cmake --build build                       # every VST3, into build/out
scripts/test.sh quick                     # the developer loop (build-dev/): seconds, no bundles
scripts/test.sh full                      # everything: bundles, hosts, coverage, validators
```

**Developer and standard builds are macOS only**, and so are the releases.
Linux and Windows are not released: the cross-build kit that builds them from
the same Mac in Docker stays in the repository
([docs/tech/cross-build.md](docs/tech/cross-build.md)), and they rejoin later,
then only as part of the full build.

The Move modules are further targets, each a Linux cross-build in Docker:

```sh
cmake --build build --target schwung              # -> dist/trance-gate-module.tar.gz
cmake --build build --target schwung-side-chain   # -> dist/ni-side-chain-module.tar.gz
```

Artefacts land in `build/out/`, where every test and validator loads them by
path; `-DNI_DEPLOY_PLUGINS=ON` also copies them into the system's VST3 folder.
Each bundle carries `LICENSE`, `THIRD_PARTY_LICENSES.md` and the licence texts
of what it compiles in, in `Contents/Resources/`, and on macOS is signed as the
last step of its build. `npm ci` is needed only for the documentation site
(`site/`).

**Needs cargo.** If it is installed and not found, the error names where it
looked; `cmake/RustToolchain.cmake` searches every layout rustup.rs, Homebrew
and a bare toolchain use. Homebrew's keeps its shims in
`/opt/homebrew/opt/rustup/bin`, which is not `~/.cargo/bin`.

**Releasing** is a tag, `<product>-v<version>` (one product per tag):
`release-plugins.yml` builds, tests and validates that product's VST3 on macOS
and attaches the macOS zip, and for a product with a
Move module `release-schwung.yml` publishes the module from the same commit
([docs/tech/ci-live.md](docs/tech/ci-live.md)).

## What the tests are for

**Two tiers** ([docs/tech/testing.md](docs/tech/testing.md)). `scripts/test.sh
quick` builds only the test programs and runs `ctest -L quick`: every crate's
tests, the C tests and oracles against the engines' ABIs, the C++ units of the
processors, the kit and the editors, and the lint-like checks — a few seconds
warm, no bundle or host. `scripts/test.sh full` adds the render goldens, the
built VST3s hosted as a DAW hosts them, the snapshot goldens, the bus across
processes and architectures, coverage with its floor and the validators.
`scripts/test.sh product <product>` is one product's share of it, which is
what its release runs. Every test carries ctest labels saying which tier it is
in and which product it belongs to, or that it is shared (`cmake/NiTest.cmake`);
every stage is timed into a log outside the checkout
(`scripts/build-timings.py` summarises it). CI runs both, by hand only.

Most of them are not smoke tests, and the repository leans on them hard:

| | |
|---|---|
| `tg_render_ab` | four seconds through the plugin's audio path, hashed against the Move module's reference render. **The check that a refactor did not change the sound.** |
| `tg_curves`, `tg_envelope` | the engine's envelope pinned to its own *measured* output — the engine is run with a DC input at amount 1, where the gain it applies IS the envelope |
| `ui_tokens_native`, `site_tokens` | the native kit's generated tokens and the site's `tokens.css` agree with the vendored design system, and no colour is spelled anywhere else |
| `versions` | every spelling of a product's version agrees with `versions.json`: the build, the bundle's plist and moduleinfo.json, module.json and every crate |
| `release` | a release tag means what both release workflows think it means, and `release.json` is written in the shape Schwung Manager reads |
| `licenses`, `licenses_bundle_*` | everything that ships has a row in `THIRD_PARTY_LICENSES.md`, nothing listed has stopped shipping, and every built bundle carries the notices. The Rust crates' rows are generated by cargo-about and held to what `cargo metadata` says ships |
| `cargo_deny` | every crate in the Rust graph is under a licence on the allowlist in `deny.toml` and comes from crates.io |
| `spdx` | every source file this repository owns opens with its licence and its copyright |
| `tg_host` | NI Trance Gate's built VST3 as a DAW hosts it: every set an earlier build saved reopened and saved back byte for byte, the golden render, the host's Bypass, and the window under a running transport |
| `vz_processor`, `vz_host` | NI Vocalize on the real engine: the parameters declared from the engine's table, Mode not automatable, the latency each Mode reports and the host told of every change, a click exactly that late (bypassed too), Vocal 0 as the input bit for bit — in the processor, and in the built VST3 as a DAW hosts it, both engines' golden renders bit for bit |
| `fd_processor`, `fd_host` | NI Filter Designer on the real engine: the parameters declared from the engine's table, a new instance the input bit for bit, a Bell heard at its gain, a kill deep, the state exact, the picture the engine's design of the host's values — in the processor, and in the built VST3 as a DAW hosts it |
| `sf_processor`, `sf_rt`, `sf_host_<product>` | the nine single filters on the real engine: each product's parameters its table, each heard doing what it is named for, the bypass, the state and the v1 fixtures exact, the window with only the product's controls; no allocation on the audio path; each built VST3 as a DAW hosts it |
| `sc_processor`, `sc_host` | NI Side-Chain on the real engine: the sets earlier builds saved reopened and saved back byte for byte, a note ducking from its own sample, CC 120 and CC 123 opening a held duck, a key ducking the track, the shape drawn against the duck played — in the processor, and in the built VST3 as a DAW hosts it, the engine's golden render bit for bit |
| `bc_processor`, `bc_host` | NI Bit-Crusher on the real engine: the parameters declared from the engine's table, a saved set reopened with every value exactly, a reactivation letting go of what was held, the window at its size — in the processor, and in the built VST3 as a DAW hosts it, the patch typed in and the engine's golden render bit for bit |
| `ni_shared`, `spectro_core` | the FFT against a naive DFT, the band mapping, and `assert_no_alloc`'s guard proving the audio path allocates nothing — the analyzer's (ni-spectro) in `ni_shared`, the receiver's and the C ABI's in `spectro_core` |
| `sg_processor`, `sg_host` | NI Spectrogram on the real analyzer: the sets earlier builds saved reopened and saved back byte for byte, a tone drawn at its frequency straight into the editor's buffers, a Listen-In's bus from another process listed by its name and drawn, the audio through bit for bit — in the processor, and in the built VST3 as a DAW hosts it |
| `abus_ipc` | a bus written in one process and read in another. **The only test that would fail over a process-local ring, which is the whole reason the transport is shared memory.** `abus_ipc_rosetta` and `abus_ipc_rosetta_reader` do it between the x86_64 and arm64 slices, as Live under Rosetta and a native host would |
| `abus_core` | the ring's wrap and overrun, the claim protocol, and a writer running flat out against a slow reader with every delivered block checked for continuity — a spliced buffer looks exactly like audio |
| `li_processor`, `li_host` | NI Listen-In on the real bus: the sets earlier builds saved reopened and saved back byte for byte, a claim released before the next is made, a held bus refused out loud, the audio through bit for bit and on the bus as it came — in the processor, and in the built VST3 as a DAW hosts it |
| `ni_wire` | the pieces of plugin arithmetic where being wrong is silent — the scope quantiser, the message split, the editor height, the transport advance |
| `tg_fade` | the fade's per-step level factors in both directions, pinned to the engine's own *measured* gain — DC in with no envelope, so the gain during a step IS that factor |

### Coverage

```sh
./scripts/coverage.sh
```

One command, three languages. `build/coverage/` gets `coverage.json` for a
machine, `summary.txt` and `html/index.html` for a person, and `lcov.info` for
an editor's gutter. It builds into `build-coverage/` and never into `build/`:
the instrumented build is `-O0`, one architecture and has no `NDEBUG`, so
nothing from it can be shipped by mistake.

**One engine for all three languages.** Rust compiles through LLVM, so the same
`-fprofile-instr-generate` instrumentation and the same `llvm-cov` reader serve
the C, the C++ — the processors, the kit and the editors, inside the bundles
the host tests load too — and the cargo suites; JUCE is not counted. It needs
`cargo install cargo-llvm-cov` and
`rustup component add llvm-tools-preview` once — rustc carries its own LLVM, and
a profile it writes is refused by Xcode's reader with an error that names
neither. The script names both tools if they are missing rather than failing
somewhere inside `llvm-cov`.

**The figure is an upper bound, and says so.** `lcov` records only what was
loaded, so a file no test reaches is absent from the report rather than zero —
which means the total *rises* when untested code is added. That is a number
worth less than none, because it is trusted. So the report walks the source
tree, names every file no tracefile mentions, fails `coverage_floor` on them and
puts them in a box at the top of the HTML. The first honest run read 54.4% with
27 files invisible, including 1,315 lines of `ui_chain.js`.

**Lines are the coarse metric here, and the report prints all three.** This
code is dense with ternaries and one-line guards — `isfinite(v) ? clamp : 0.f`
is a whole rule on one line — so deleting the test that covers the NaN case
leaves line coverage at 100% and moves only regions and branches. That was
measured rather than assumed: `Wire.cpp` goes 20/20 regions and 12/12 branches
to 19/20 and 11/12, with lines unchanged at 20/20. Read the branch column when
judging whether a file is actually exercised.

`tests/coverage.floors.json` holds the floor — 80%, which is AGENTS.md's number
— and the exemptions. An exemption must name a unit or file that still exists
and carry a reason rather than a note, and a test enforces both: a stale excuse
is how a floor quietly stops meaning anything. Floors apply to units **derived
from paths**, so a plugin arriving in this repository is measured on arrival
rather than being silently absent from the denominator.

**It is enforcing**: every counted unit clears 80%, and `coverage_floor` (full
tier) fails when one does not. What is exempt is only what cannot be built into
anything a test runs: the Schwung module's `ui_chain.js`, which imports the
Move's own shared modules by their device paths, and the gallery's
application entry point. Every processor, model and editor compiles
into a test program and is counted.

## The products

Each product's manual lives with it, and this site renders those same files:

| | |
|---|---|
| [NI Trance Gate](plugins/trance-gate/README.md) | a tempo-locked step gate — [in Live](plugins/trance-gate/docs/live.md), [on the Move](plugins/trance-gate/docs/schwung.md) |
| [NI Spectrogram](plugins/spectrogram/README.md) | a rolling STFT analyzer — [in Live](plugins/spectrogram/docs/live.md) |
| [NI Listen-In](plugins/listen-in/README.md) | a tap that publishes a track on a numbered bus — [in Live](plugins/listen-in/docs/live.md) |
| [NI Side-Chain](plugins/side-chain/README.md) | a ducker on the transport, a MIDI note or a key input — [in Live](plugins/side-chain/docs/live.md), [on the Move](plugins/side-chain/docs/schwung.md) |
| [NI Chord-Detector](plugins/chord-detector/README.md) | names the note or chord a MIDI lane plays — [in Live](plugins/chord-detector/docs/live.md) |
| [NI Bit-Crusher](plugins/bit-crusher/README.md) | a bit crusher: fewer levels, taken less often — [in Live](plugins/bit-crusher/docs/live.md), [on the Move](plugins/bit-crusher/docs/schwung.md) |
| [NI Vocalize](plugins/vocalize/README.md) | any sound, more and more a voice singing A, E, I, O or U — [in Live](plugins/vocalize/docs/live.md), [on the Move](plugins/vocalize/docs/schwung.md) |
| [NI Filter Designer](plugins/filter-designer/README.md) | sixteen minimum-phase IIR filters on one response curve — [in Live](plugins/filter-designer/docs/live.md), [on the Move](plugins/filter-designer/docs/schwung.md) |
| [NI High Pass](plugins/high-pass/README.md) | one high-pass filter, NI Filter Designer's own — [in Live](plugins/high-pass/docs/live.md), [on the Move](plugins/high-pass/docs/schwung.md) |
| [NI Low Pass](plugins/low-pass/README.md) | one low-pass filter, NI Filter Designer's own — [in Live](plugins/low-pass/docs/live.md), [on the Move](plugins/low-pass/docs/schwung.md) |
| [NI Band Pass](plugins/band-pass/README.md) | one band-pass filter, NI Filter Designer's own — [in Live](plugins/band-pass/docs/live.md), [on the Move](plugins/band-pass/docs/schwung.md) |
| [NI Notch](plugins/notch/README.md) | one notch filter, NI Filter Designer's own — [in Live](plugins/notch/docs/live.md), [on the Move](plugins/notch/docs/schwung.md) |
| [NI Bell](plugins/bell/README.md) | one bell filter, NI Filter Designer's own — [in Live](plugins/bell/docs/live.md), [on the Move](plugins/bell/docs/schwung.md) |
| [NI Low Shelf](plugins/low-shelf/README.md) | one low shelf, NI Filter Designer's own — [in Live](plugins/low-shelf/docs/live.md), [on the Move](plugins/low-shelf/docs/schwung.md) |
| [NI High Shelf](plugins/high-shelf/README.md) | one high shelf, NI Filter Designer's own — [in Live](plugins/high-shelf/docs/live.md), [on the Move](plugins/high-shelf/docs/schwung.md) |
| [NI Tilt](plugins/tilt/README.md) | one tilt filter, NI Filter Designer's own — [in Live](plugins/tilt/docs/live.md), [on the Move](plugins/tilt/docs/schwung.md) |
| [NI All Pass](plugins/all-pass/README.md) | one all-pass filter, NI Filter Designer's own — [in Live](plugins/all-pass/docs/live.md), [on the Move](plugins/all-pass/docs/schwung.md) |
| [NI Loudness Meter](plugins/loudness-meter/README.md) | LUFS, loudness range and true peak against eighteen delivery targets — [in Live](plugins/loudness-meter/docs/live.md) |
| [NI Sound Analysis](apps/sound-analysis/README.md) | a standalone app that listens to NI Listen-In buses: spectrograms of every track, compare and clash, the full loudness meter, and the problems it finds — [with Live](apps/sound-analysis/docs/live.md), [the problems](apps/sound-analysis/docs/problems.md) |

What changed in each release, per product, is in [CHANGELOG.md](CHANGELOG.md).

Published at **https://graebe.github.io/neon-ingvy-audio-plugins/**, built from this
repository's own Markdown — see [site/README.md](site/README.md).

## Licence

**GPL-3.0-or-later.** Copyright (C) 2026 Torben Gräber.

This program is free software: you can redistribute it and/or modify it under
the terms of the GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version. It is distributed in the hope that it will be useful, but WITHOUT ANY
WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A
PARTICULAR PURPOSE. [LICENSE](LICENSE) is the licence's full text.

It was MIT until 2026-10-06, and the reasons for the change are in
[docs/adr/0001-gpl-3.0-or-later.md](docs/adr/0001-gpl-3.0-or-later.md).

### How the licences combine

Everything this repository builds on is under a licence GPLv3 can take in, and
every part keeps its own notice: a permissive licence's conditions travel with
the copy rather than being replaced by ours.
[THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) holds them all, and ships
inside every bundle and every module beside `LICENSE`.

| | licence | how it combines |
|---|---|---|
| this repository | **GPL-3.0-or-later** | |
| JUCE 9, the plugin shell | **AGPLv3** | GPLv3 section 13 allows a GPLv3 work to be combined with an AGPLv3 one and the result conveyed: our part stays under GPLv3, and AGPLv3's own section 13, on interaction through a network, applies to the combination as such |
| VST3 SDK, as JUCE bundles it | **MIT** since 3.8 | permissive; Steinberg withdrew the GPLv3-or-proprietary dual licence with 3.8.0 |
| what JUCE compiles in: zlib, libpng, the IJG JPEG library, HarfBuzz, SheenBidi, LunaSVG, PlutoVG | **Zlib**, **libpng-2.0**, **IJG**, **MIT-Modern-Variant**, **Apache-2.0**, **MIT** | permissive; the Apache 2.0 and AGPLv3 texts travel in every bundle |
| Rust crates from crates.io | each under a licence on the allowlist in [`deny.toml`](deny.toml): MIT, Apache-2.0 (also WITH LLVM-exception), BSD-1-Clause, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, MPL-2.0, Unicode-3.0, CC0-1.0, Unlicense, GPL-3.0-or-later or GPL-3.0-only (and libpng-2.0, IJG and MIT-Modern-Variant, the licences of what JUCE compiles in) | `cargo deny` refuses anything else, GPL-2.0-only included, which cannot be combined with GPLv3; cargo-about writes the crates' notices into THIRD_PARTY_LICENSES.md |
| JetBrains Mono, in every editor | **SIL OFL 1.1** | `OFL.txt` travels with the font |

### The source

GPLv3 gives everyone who receives a plugin or a module the right to the source
it was built from (section 6). **Every release links its tagged source**: the
release notes name the tag the build came from and link that tag's tree, whose
JUCE submodule is pinned and whose cargo builds from `Cargo.lock`. A build
made from anything but a tag is not a release.

# 0009. NI Sound Analysis: a standalone app on the Listen-In buses

- Status: accepted, 2026-12-17 (the owner asked for a standalone version of
  NI Loudness Meter and NI Spectrogram that channels in Live send to, with
  flexible spectrograms, the full loudness meter and detected problem areas)
- Decided by: Torben Gräber
- For: NI Sound Analysis; touches NI Loudness Meter and NI Spectrogram only by
  moving code they already share (no behaviour change, no version change)

## Context

NI Listen-In already publishes a track's stereo audio on one of sixteen
shared-memory buses (`engines/audio-bus`, `/nia.bus.NN`, mode 0600, one
writer, any number of read-only readers, in any process of the same user).
NI Spectrogram reads up to four of them inside Live. What the owner wants is
the same listening from *outside* the host: a window of its own, as large as
the screen, that watches any number of buses at once, measures each one the
way NI Loudness Meter does, draws each one's spectrogram, compares any two,
and points at the places where something is wrong.

Three house rules shape the answer:

1. A product engine never depends on another product's engine (Cargo.toml,
   docs/tech/structure.md). A piece moves to `engines/shared` once it is truly
   identical in two products. ADR 0008 did exactly that for the filter node.
2. Rust core, C ABI through cbindgen, JUCE shell, native kit UI (ADR 0002,
   AGENTS.md). No WebView.
3. One product, one version key, one manual (`versions.json`, README).

## Decision

**A JUCE GUI application, not a plugin.** `apps/sound-analysis/` builds
`NI Sound Analysis.app` with `juce_add_gui_app`, the way the kit's gallery is
built. It has no audio device and no audio thread: everything it hears comes
off the buses. That is the point of it — it cannot glitch Live, and Live
cannot stall it. `apps/` is new; it is to standalone applications what
`plugins/` is to bundles.

**Two cores move to `engines/shared`, unchanged.** NI Loudness Meter's
measurement (`lm-core`) becomes `ni-loudness`; NI Spectrogram's analyzer
(`spectro-core`) becomes `ni-spectro`. Each is now used by two products and
names neither. Their versions become their own keys in versions.json, the way
music-core's is; the products that ship them keep their versions, because not
one sample they produce changes.

**One engine of its own, `engines/sound-analysis`.** `sa-core` holds the
worker, the per-channel analysis and the detectors; `sa-capi` is its C ABI.
It depends on `bus-core` (the transport), `ni-loudness`, `ni-spectro` and
established crates — and on no product.

### Discovery and subscription

The app probes slots 1..=16 with `bus_core::probe` once a second, on the
message thread: `probe` opens nothing it does not close and never creates a
segment. The source list shows every slot that exists, live or idle, with its
label. The owner ticks the ones to analyse (any number, up to sixteen); the
list of watched slots is **posted** to the worker, which opens, keeps and
drops the `Reader`s itself. A reader that goes quiet for a second asks
`reattach`, exactly as spectro-recv does, so a Listen-In removed and re-added
in Live is followed without a click.

### Threading

```
message thread   probe (1 Hz), post the watch list and settings, take
                 snapshots, columns, history and problems, paint (30 Hz)
worker thread    every 10 ms: read each watched bus, feed its meter and
                 analyzer, cut 100 ms feature blocks, run the detectors,
                 publish
```

The worker owns every `Reader`, every `Meter`, every `Analyzer` and every
detector; nothing it owns is shared. It publishes through wait-free rings
(rtrb) — spectrogram columns, loudness history points, problem events — and
one triple buffer per channel for the latest reading. Settings travel the
other way through one rtrb command ring. There are no locks.

The worker is not an audio thread and is allowed to allocate when the watch
list or a sample rate changes; it does not allocate in the steady state, and
`tests/no_alloc.rs` holds that.

### Scaling to N channels

Per channel and second at 48 kHz: one meter (8x true peak on both channels,
about 50 M multiply-adds), ~47 FFTs of 8192 points and ten feature blocks.
Sixteen stereo channels fit one modern core with room to spare; the owner's
real case is two to six. One worker is therefore the design. If a profile
ever says otherwise the channels shard across workers by index, because no
per-channel state is shared — except the pair detectors, which read the
published 100 ms band spectra and run where the shard boundary says.

Comparison is between **any two** watched channels (A against B): the worker
computes the clash picture for that one pair. Masking *detection*, unlike the
picture, runs on every pair, because a problem nobody selected is still a
problem; it costs bands x pairs comparisons every 100 ms, which is nothing.

### What counts as a problem

Every rule is a pure function of a channel's 100 ms feature blocks (or two
channels' blocks), lives in `sa-core::detect`, and is tested against
synthetic signals with known answers. An event has a kind, a severity
(info, warning, critical), the slot (and the other slot for a pair), a start
and an end on the session clock, an optional frequency range and the value
that triggered it. Events open, extend and close; the timeline draws them as
spans.

| Kind | Rule (defaults; each threshold is a named constant) |
|---|---|
| True-peak over | true peak above the ceiling, −1.0 dBTP |
| Clipping | 3 or more consecutive samples at \|x\| ≥ 0.999 (critical) |
| Loudness above / below target | short-term loudness outside the chosen target's range for 3 s, and the integrated value outside its tolerance once 10 s are measured |
| Masking | two channels within 6 dB of each other in the same band, both above −50 dB, both sustained for 1 s, in a band group of at least a third of an octave |
| Low-end excess | energy below 120 Hz more than 6 dB above a pink-noise balance against 120 Hz–4 kHz, for 3 s |
| Resonance | a band 12 dB above the median of its neighbours within ±1/3 octave, for 2 s |
| Phase | correlation below −0.3 for 1 s (critical below −0.7) |
| Mono compatibility | the mono sum 3 LU or more quieter than the stereo short-term loudness, for 3 s |
| DC offset | \|mean\| above −60 dBFS (0.001) over 1 s |
| Silence | a live bus below −70 dBFS for 2 s |
| Dropout | a signal above −40 dBFS that falls to digital zero for 5 ms or more, or frames the bus reports dropped |

Severity says how sure the rule can be that something is wrong, not how
loud it is. **Critical**: clipping, a true peak above 0 dBTP, correlation
below −0.7. **Warning**: a true-peak over, loudness off target, phase below
−0.3, mono compatibility, DC offset, dropouts. **Info**: masking, low-end
excess, resonance and silence, which are often what the mix intends.

The session clock is seconds since analysis started. The bus timeline stamps
(ABI v3) could place events on Live's own timeline while its transport runs;
that is a later step, and the event struct leaves room for it.

### The C ABI (sa-capi), the contract between engine and app

```c
typedef struct sa_engine sa_engine_t;

sa_engine_t *sa_new(void);                 /* message thread */
bool         sa_start(sa_engine_t *);      /* starts the worker */
void         sa_free(sa_engine_t *);       /* stops and joins it */

#define SA_MAX_SLOTS 16
typedef struct { uint32_t slot; bool exists; bool live;
                 uint32_t sample_rate; char label[33]; } SaSlotInfo;
uint32_t sa_scan(sa_engine_t *, SaSlotInfo *out, uint32_t max);
void     sa_set_watched(sa_engine_t *, const uint32_t *slots, uint32_t n);
uint32_t sa_channels(const sa_engine_t *); /* = watched count, in that order */

typedef struct {
  uint32_t slot; bool live; bool starved; uint64_t dropped;
  uint32_t sample_rate;
  double momentary, short_term, integrated, range;      /* LUFS / LU; -inf none */
  double true_peak_db[2], true_peak_max_db, sample_peak_db;
  double plr, psr, correlation, dc_db[2], mono_drop_lu;
  int32_t target_verdict;   /* -1 below, 0 within, 1 above, 2 not yet */
} SaReading;
bool sa_reading(sa_engine_t *, uint32_t ch, SaReading *out);

uint32_t sa_bands(const sa_engine_t *);
uint32_t sa_band_hz(const sa_engine_t *, float *out, uint32_t max);
uint32_t sa_take_columns(sa_engine_t *, uint32_t ch, uint8_t *out, uint32_t max_cols);

typedef struct { double t; float momentary, short_term; } SaHistoryPoint;
uint32_t sa_take_history(sa_engine_t *, uint32_t ch, SaHistoryPoint *out, uint32_t max);

void     sa_set_compare(sa_engine_t *, int32_t a, int32_t b);  /* -1 = none */
uint32_t sa_take_clash(sa_engine_t *, uint8_t *out, uint32_t max_cols);

typedef struct {
  uint32_t id, kind, severity, slot, other_slot;  /* other_slot 0 = none */
  double start_s, end_s; float freq_lo_hz, freq_hi_hz, value; bool open;
} SaProblem;
/* kind: SaProblemKind_TruePeakOver 0, _Clipping, _LoudnessAbove,
   _LoudnessBelow, _Masking, _LowEndExcess, _Resonance, _Phase,
   _MonoCompatibility, _DcOffset, _Silence, _Dropout 11 (the table's order);
   severity: SaSeverity_Info 0, _Warning 1, _Critical 2 */
uint32_t sa_take_problems(sa_engine_t *, SaProblem *out, uint32_t max);
const char *sa_problem_kind_name(uint32_t kind);   /* "" if unknown */

uint32_t sa_target_count(void);
uint32_t sa_target_name(uint32_t i, char *out, uint32_t cap); /* full length */
typedef struct { double loudness, tolerance, true_peak, max_short_term; /* -inf = none */ } SaTarget;
bool     sa_target_info(uint32_t i, SaTarget *out);
void     sa_set_target(sa_engine_t *, uint32_t i);
void     sa_set_true_peak_ceiling(sa_engine_t *, double dbtp);
void     sa_reset(sa_engine_t *);           /* meters, history, problems */
double   sa_now_s(const sa_engine_t *);
```

Every `sa_take_*` is the message thread's and drains a ring; every `sa_set_*`
posts a command. `sa_set_compare` takes channel indices and remembers the
pair by slot, so a later watch list that keeps both keeps the comparison.
`SaTarget`, `sa_target_info` and the two enums were added while the engine
was built (additive; engines/sound-analysis/README.md has the details). A problem is delivered when it opens, while it grows (same
`id`, at most twice a second) and when it closes.

### The window

One window, resizable, 1280 x 800 to start: the source list on the left, the
spectrograms in the middle (a grid or a stack, any number, each tile the
kit's `Spectrogram` with its crosshair), the compare bar under them (A vs B,
the clash drawn over A), the selected channel's full loudness panel on the
right (every readout NI Loudness Meter shows, its history and the target),
and the problem timeline along the bottom: a lane per channel with each
event as a span coloured by severity, and the list of events beside it.
Clicking an event selects its channel and shows what fired and why.

NI Loudness Meter's history graph and distribution bars move into the kit
(`plugins/_shared/ui`) if they can be made product-free behind a small model
interface; that is the kit's own rule for anything two products draw.

## Consequences

- One more top-level directory, `apps/`, and a second kind of build product.
  The release workflow and the license scan learn about an `.app`.
- NI Loudness Meter and NI Spectrogram lose two crates to `engines/shared`.
  Their bundles are byte-for-byte the same code, and their tests move with
  the crates.
- A sandboxed build of the app could not open the buses (README of
  audio-bus). The app is therefore not sandboxed, and is not for the Mac App
  Store as it stands.
- Every process of the user can already read the buses; the app adds no new
  exposure, and reads read-only.
- Problem detection is advice, not a verdict. Each rule's thresholds are
  named, documented in the manual, and conservative by default.

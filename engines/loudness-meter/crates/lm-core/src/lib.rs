// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
NI Loudness Meter's engine: audio in, loudness out, as ITU-R BS.1770-5 and
EBU R128 (Tech 3341, 3342) define it.

  - `kweight`    the K-weighting, designed at the host's rate
  - `truepeak`   the inter-sample peak, by polyphase interpolation
  - `histogram`  the gated measurements in constant memory
  - `meter`      the sub-blocks, the windows and every reading
  - `layout`     the channel weights
  - `targets`    the standards and services a programme is aimed at
  - `params`     the host parameters

It passes audio through untouched; it only listens. ONE THREAD: a `Meter`
belongs to the audio thread, and the C ABI's shell carries its readings to the
editor. Nothing allocates after `Meter::new` (`tests/no_alloc.rs`). The
papers/loudness-measurement paper derives every choice made here.
*/

pub mod histogram;
pub mod kweight;
pub mod layout;
pub mod meter;
pub mod params;
pub mod targets;
pub mod truepeak;

pub use layout::Speaker;
pub use meter::{Meter, Tick, Transport, MAX_CHANNELS};
pub use params::{Param, PARAM_COUNT};
pub use targets::{Normalisation, Target, TARGETS};

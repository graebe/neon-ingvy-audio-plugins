// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The gated measurements -- integrated loudness (BS.1770 / EBU Tech 3341) and
loudness range (EBU Tech 3342) -- over a programme of any length, in constant
memory.

THE PROBLEM. Both gates are relative to the programme itself: a block counts
if it is louder than (the mean of every block above -70 LUFS) - 10 LU, and the
mean moves with every block that arrives. The literal algorithm keeps every
block and scans them all at every update: ten blocks a second, so a three-hour
film is 108 000 of them, growing without bound on an audio thread that may not
allocate.

THE HISTOGRAM. Blocks are kept by loudness, in bins 0.01 LU wide from -70 to
+20 LUFS (9000 bins). Each bin keeps its count and the SUM OF ITS BLOCKS'
ENERGIES, not a representative level, so a mean over whole bins is exact --
the integrated loudness is not quantised at all.

THE BIN THE GATE CUTS. Every block of the first hour (POOL of them) is also
kept by itself, its energy linked into its bin's list, so the one bin the
relative gate cuts through is decided block by block: exactly as the literal
algorithm decides it. Only past the first hour is that bin taken whole or left
whole by its centre. That matters for a short programme -- one block flipped
among a hundred moved the integrated loudness 0.09 LU and the range 0.34 LU,
through the rank, in the review's experiments -- and not for a long one, where
a block's share of the mean is a thirty-six-thousandth or less.

THE GATES' EDGES. BS.1770 counts a block strictly above each gate; EBU Tech
3342's loudness range counts it at or above (`Edge`).

The loudness range is a pair of percentiles of the gated short-term levels.
With the gate exact the ranks are exact; the levels are read at bin centres,
within 0.005 LU of each, against Tech 3342's tolerance of 1 LU.
*/

/// The absolute gate, in LUFS.
pub const ABSOLUTE_GATE: f64 = -70.0;
/// The top of the histogram; louder blocks are kept in its last bin (with
/// their true energy).
pub const CEILING: f64 = 20.0;
/// A bin's width in LU.
pub const RESOLUTION: f64 = 0.01;
/// How many bins.
pub const BINS: usize = ((CEILING - ABSOLUTE_GATE) / RESOLUTION) as usize;

/// The -0.691 of BS.1770: what the K-weighting gains at 1 kHz, taken back.
pub const OFFSET: f64 = -0.691;

/// Loudness in LUFS of a mean square.
#[inline]
pub fn lufs(energy: f64) -> f64 {
    if energy > 0.0 {
        OFFSET + 10.0 * energy.log10()
    } else {
        f64::NEG_INFINITY
    }
}

/// The mean square a loudness stands for: [`lufs`]'s inverse.
#[inline]
pub fn energy(lufs: f64) -> f64 {
    10f64.powf((lufs - OFFSET) / 10.0)
}

/// How many blocks are kept one by one: an hour of 100 ms hops.
pub const POOL: usize = 36_000;
const NONE: u32 = u32::MAX;

/// Whether a block exactly on a gate counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// Strictly above (BS.1770's integrated loudness).
    Above,
    /// At or above (EBU Tech 3342's loudness range).
    AtOrAbove,
}

impl Edge {
    #[inline]
    fn passes(self, level: f64, gate: f64) -> bool {
        match self {
            Edge::Above => level > gate,
            Edge::AtOrAbove => level >= gate,
        }
    }
}

/// The bin a gate cuts: its index, and the count and energy of its blocks
/// that pass.
type Cut = (usize, u64, f64);

/// Blocks by loudness.
pub struct Histogram {
    edge: Edge,
    counts: Box<[u32]>,
    energies: Box<[f64]>,
    /// Over every bin: the absolute gate's count and energy.
    count: u64,
    total: f64,
    /* The first POOL blocks, one by one: each bin's list, newest first. */
    head: Box<[u32]>,
    next: Box<[u32]>,
    pooled_energy: Box<[f64]>,
    pooled: usize,
}

impl Histogram {
    /// An empty histogram whose gates count blocks strictly above them.
    /// Allocates: construction only.
    pub fn new() -> Histogram {
        Histogram::with_edge(Edge::Above)
    }

    /// An empty histogram with the given gates' edge. Allocates.
    pub fn with_edge(edge: Edge) -> Histogram {
        Histogram {
            edge,
            counts: vec![0; BINS].into_boxed_slice(),
            energies: vec![0.0; BINS].into_boxed_slice(),
            count: 0,
            total: 0.0,
            head: vec![NONE; BINS].into_boxed_slice(),
            next: vec![NONE; POOL].into_boxed_slice(),
            pooled_energy: vec![0.0; POOL].into_boxed_slice(),
            pooled: 0,
        }
    }

    fn bin(lufs: f64) -> usize {
        let i = ((lufs - ABSOLUTE_GATE) / RESOLUTION).floor();
        if i <= 0.0 {
            0
        } else {
            (i as usize).min(BINS - 1)
        }
    }

    fn centre(bin: usize) -> f64 {
        ABSOLUTE_GATE + (bin as f64 + 0.5) * RESOLUTION
    }

    /// One block of mean square `z`. Below the absolute gate it is not kept.
    pub fn add(&mut self, z: f64) {
        let l = lufs(z);
        if !self.edge.passes(l, ABSOLUTE_GATE) {
            return;
        }
        let b = Self::bin(l);
        self.counts[b] = self.counts[b].saturating_add(1);
        self.energies[b] += z;
        self.count += 1;
        self.total += z;
        if self.pooled < POOL {
            self.pooled_energy[self.pooled] = z;
            self.next[self.pooled] = self.head[b];
            self.head[b] = self.pooled as u32;
            self.pooled += 1;
        }
    }

    /// Every block above the absolute gate.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// Whether every block is also kept one by one, so the gate is exact.
    pub fn exact(&self) -> bool {
        self.pooled as u64 == self.count
    }

    pub fn clear(&mut self) {
        self.counts.fill(0);
        self.energies.fill(0.0);
        self.count = 0;
        self.total = 0.0;
        self.head.fill(NONE);
        self.pooled = 0;
    }

    /// The relative gate `offset` LU below the mean of the absolutely gated
    /// blocks, and the bin it cuts (None when it is under the absolute gate,
    /// and every block passes).
    fn relative(&self, offset: f64) -> Option<(f64, Option<usize>)> {
        if self.count == 0 {
            return None;
        }
        let gate = lufs(self.total / self.count as f64) + offset;
        Some((gate, (gate >= ABSOLUTE_GATE).then(|| Self::bin(gate))))
    }

    /// The count and energy of bin `b`'s blocks that pass `gate`, when `b`
    /// is the bin the gate cuts.
    fn cut(&self, b: usize, gate: f64) -> (u64, f64) {
        if self.exact() {
            let (mut n, mut z) = (0u64, 0.0);
            let mut i = self.head[b];
            while i != NONE {
                let e = self.pooled_energy[i as usize];
                if self.edge.passes(lufs(e), gate) {
                    n += 1;
                    z += e;
                }
                i = self.next[i as usize];
            }
            (n, z)
        } else if self.edge.passes(Self::centre(b), gate) {
            (u64::from(self.counts[b]), self.energies[b])
        } else {
            (0, 0.0)
        }
    }

    /// The blocks that pass a relative gate `offset` LU down: the first whole
    /// bin above it, and the count and energy of the bin it cuts.
    fn passing(&self, offset: f64) -> Option<(usize, Option<Cut>)> {
        let (gate, cut) = self.relative(offset)?;
        Some(match cut {
            None => (0, None),
            Some(b) => {
                let (n, z) = self.cut(b, gate);
                (b + 1, Some((b, n, z)))
            }
        })
    }

    /// The gated mean, in LUFS: integrated loudness with a relative gate of
    /// `offset` LU (-10 for BS.1770). None before the first block counts.
    pub fn gated_mean(&self, offset: f64) -> Option<f64> {
        let (first, cut) = self.passing(offset)?;
        let (mut n, mut z) = cut.map_or((0, 0.0), |(_, n, z)| (n, z));
        for b in first..BINS {
            n += u64::from(self.counts[b]);
            z += self.energies[b];
        }
        (n > 0).then(|| lufs(z / n as f64))
    }

    /// The relative gate itself, in LUFS.
    pub fn gate(&self, offset: f64) -> Option<f64> {
        self.relative(offset).map(|(g, _)| g)
    }

    /// The `low` and `high` percentiles (0..1) of the blocks that pass a
    /// relative gate `offset` LU down, as EBU Tech 3342 reads them (nearest
    /// rank, rounded). None until a block passes.
    pub fn percentiles(&self, offset: f64, low: f64, high: f64) -> Option<(f64, f64)> {
        let (first, cut) = self.passing(offset)?;
        let cut_n = cut.map_or(0, |(_, n, _)| n);
        let n: u64 = cut_n
            + self.counts[first..]
                .iter()
                .map(|&c| u64::from(c))
                .sum::<u64>();
        if n == 0 {
            return None;
        }
        let rank = |p: f64| ((n - 1) as f64 * p).round() as u64;
        let (lo_rank, hi_rank) = (rank(low), rank(high));
        let (mut lo, mut hi) = (None, None);
        let mut seen = 0u64;
        let bins = cut
            .map(|(b, n, _)| (b, n))
            .into_iter()
            .chain((first..BINS).map(|b| (b, u64::from(self.counts[b]))));
        for (b, c) in bins {
            if c == 0 {
                continue;
            }
            if lo.is_none() && lo_rank < seen + c {
                lo = Some(Self::centre(b));
            }
            if hi_rank < seen + c {
                hi = Some(Self::centre(b));
                break;
            }
            seen += c;
        }
        Some((lo?, hi?))
    }
}

impl Default for Histogram {
    fn default() -> Self {
        Histogram::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lufs_and_energy_are_inverse() {
        for l in [-70.0, -23.0, -14.0, 0.0, 3.0] {
            assert!((lufs(energy(l)) - l).abs() < 1e-12);
        }
        assert_eq!(lufs(0.0), f64::NEG_INFINITY);
    }

    #[test]
    fn the_absolute_gate_keeps_nothing_below_it() {
        let mut h = Histogram::new();
        h.add(energy(-70.5));
        h.add(0.0);
        assert_eq!(h.count(), 0);
        assert_eq!(h.gated_mean(-10.0), None);
    }

    /// The mean is of energies, not of levels: -20 and -30 LUFS average to
    /// -22.6, not -25.
    #[test]
    fn the_mean_is_exact_and_of_energies() {
        let mut h = Histogram::new();
        h.add(energy(-20.0));
        h.add(energy(-30.0));
        let want = lufs((energy(-20.0) + energy(-30.0)) / 2.0);
        assert!((h.gated_mean(-10.0).unwrap() - want).abs() < 1e-12);
    }

    #[test]
    fn the_relative_gate_drops_the_quiet() {
        let mut h = Histogram::new();
        for _ in 0..100 {
            h.add(energy(-20.0));
        }
        for _ in 0..100 {
            h.add(energy(-40.0));
        }
        /* The ungated mean is -22.99; the gate at -32.99 removes the -40s. */
        assert!((h.gated_mean(-10.0).unwrap() + 20.0).abs() < 1e-9);
    }

    #[test]
    fn loud_blocks_keep_their_energy() {
        let mut h = Histogram::new();
        h.add(energy(25.0));
        assert!((h.gated_mean(-10.0).unwrap() - 25.0).abs() < 1e-9);
    }

    #[test]
    fn percentiles_by_nearest_rank() {
        let mut h = Histogram::new();
        for i in 0..=100 {
            h.add(energy(-40.0 + 0.2 * i as f64));
        }
        let (lo, hi) = h.percentiles(-20.0, 0.10, 0.95).unwrap();
        assert!((lo - (-38.0)).abs() < 0.011, "{lo}");
        assert!((hi - (-21.0)).abs() < 0.011, "{hi}");
    }

    /// The bin the gate cuts is decided block by block: of two blocks
    /// 0.002 LU apart in one bin, either side of the gate, only the louder
    /// passes -- as the literal algorithm decides.
    #[test]
    fn the_gate_is_exact_inside_its_bin() {
        /* Loud blocks put the gate near -30.005 LUFS: a bin's middle. */
        let mut h = Histogram::new();
        const N: usize = 10_000;
        for _ in 0..N {
            h.add(energy(-20.005));
        }
        let gate = h.gate(-10.0).unwrap();
        let (lo, hi) = (energy(gate - 0.002), energy(gate + 0.002));
        h.add(lo);
        h.add(hi);
        let gate = h.gate(-10.0).unwrap();
        assert_eq!(Histogram::bin(lufs(lo)), Histogram::bin(lufs(hi)));
        assert!(lufs(lo) < gate && lufs(hi) > gate);
        let want = lufs((N as f64 * energy(-20.005) + hi) / (N + 1) as f64);
        assert!((h.gated_mean(-10.0).unwrap() - want).abs() < 1e-12);
    }

    #[test]
    fn tech_3342_counts_a_block_on_the_absolute_gate() {
        let mut above = Histogram::new();
        let mut at = Histogram::with_edge(Edge::AtOrAbove);
        let z = energy(ABSOLUTE_GATE);
        /* The round trip may land a hair either side; force the level. */
        let z = if lufs(z) == ABSOLUTE_GATE {
            z
        } else {
            energy(ABSOLUTE_GATE + 1e-12)
        };
        above.add(z);
        at.add(z);
        assert!(at.count() == 1);
        assert!(above.count() <= at.count());
    }

    #[test]
    fn past_the_pool_it_carries_on() {
        let mut h = Histogram::new();
        for i in 0..POOL + 10 {
            h.add(energy(-20.0 - (i % 7) as f64));
        }
        assert!(!h.exact());
        assert_eq!(h.count(), (POOL + 10) as u64);
        assert!(h.gated_mean(-10.0).is_some());
    }
}

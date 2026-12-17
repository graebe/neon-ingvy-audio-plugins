// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The loudness targets a programme is delivered to: broadcast standards and the
streaming services' playback normalisation.

A TARGET IS DISPLAY, NOT MEASUREMENT. It decides where the meter draws its
reference line, what "LU" is relative to, which readings turn red, and what
the normalisation preview says a service would do; it never changes a number
the meter measures. The paper (papers/loudness-measurement, section 7) cites
the source for every row; the values are what each body published as of
2026-12, and where a service publishes nothing (YouTube, Tidal, Amazon,
Deezer) they are the measured consensus the paper names as such.

HOW A SERVICE NORMALISES. Every service here turns a louder track DOWN to its
reference. Some also turn a quieter one UP, but only as far as its true-peak
headroom allows (Spotify, to keep -1 dBTP; Tidal and Apple Music do not turn
up at all in their default modes). `up` says which; the preview applies it.
Spotify's Loud setting is the exception: it raises to -11 LUFS whatever the
true peak, and a limiter catches what would pass its ceiling (`limiter`).

TOLERANCES. EBU R 128-2023 sets +-0.5 LU around -23 LUFS (+-1.0 LU only for
live programmes), and s1, its supplement for short-form content, keeps it.
s1 sets one limit of its own, -18 LUFS short-term, and allows +0.2 LU over it
"in Quality Control environments ... to take account of measurement errors"
(SHORT_TERM_TOLERANCE).
*/

/// How far over a short-term limit still complies, LU (R128 s1, d).
pub const SHORT_TERM_TOLERANCE: f64 = 0.2;

/// One target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// The name the menu shows.
    pub name: &'static str,
    /// The integrated loudness aimed at, LUFS.
    pub loudness: f64,
    /// How far from it still complies, LU (either side).
    pub tolerance: f64,
    /// The highest true peak allowed, dBTP.
    pub true_peak: f64,
    /// The highest short-term loudness allowed, LUFS, where the target sets
    /// one (EBU R128 s1 for short-form content: -18).
    pub max_short_term: Option<f64>,
    /// Whether a playback service raises quieter programmes (to at most its
    /// true-peak limit), or only lowers louder ones. False for a delivery
    /// standard, which is a requirement, not a playback gain.
    pub up: bool,
    /// Whether it raises with a limiter, regardless of the true peak (Spotify
    /// Loud), rather than only as far as its true-peak headroom allows.
    pub limiter: bool,
    /// Whether it is a playback normaliser (the preview applies) rather than a
    /// delivery standard.
    pub service: bool,
}

const fn standard(name: &'static str, loudness: f64, tolerance: f64, true_peak: f64) -> Target {
    Target {
        name,
        loudness,
        tolerance,
        true_peak,
        max_short_term: None,
        up: false,
        limiter: false,
        service: false,
    }
}

const fn service(name: &'static str, loudness: f64, true_peak: f64, up: bool) -> Target {
    Target {
        name,
        loudness,
        tolerance: 1.0,
        true_peak,
        max_short_term: None,
        up,
        limiter: false,
        service: true,
    }
}

/// Every target, in the menu's order. APPEND ONLY once released: the index
/// is what a saved set stores.
///
/// Dialogue-gated specifications (Netflix, ATSC A/85's anchor element, the
/// BS.1770 DIAL presets of other meters) are deliberately absent: they need a
/// speech detector this meter does not have, and a full-mix reading shown
/// against a dialogue target would look authoritative and be wrong.
pub const TARGETS: [Target; 18] = [
    standard("EBU R128", -23.0, 0.5, -1.0),
    Target {
        max_short_term: Some(-18.0),
        ..standard("EBU R128 s1 (short-form)", -23.0, 0.5, -1.0)
    },
    standard("ATSC A/85", -24.0, 2.0, -2.0),
    standard("ARIB TR-B32", -24.0, 1.0, -1.0),
    standard("OP-59 (Free TV Australia)", -24.0, 1.0, -2.0),
    standard("AGCOM 219/09/CSP", -24.0, 1.0, -2.0),
    standard("ASWG-R001 Home", -24.0, 2.0, -1.0),
    standard("ASWG-R001 Portable", -18.0, 2.0, -1.0),
    standard("AES TD1008 speech", -18.0, 1.0, -1.0),
    standard("AES TD1008 music", -16.0, 1.0, -1.0),
    standard("Apple Podcasts", -16.0, 1.0, -1.0),
    service("Spotify", -14.0, -1.0, true),
    Target {
        limiter: true,
        ..service("Spotify Loud", -11.0, -2.0, true)
    },
    service("Apple Music", -16.0, -1.0, false),
    service("YouTube", -14.0, -1.0, false),
    service("Amazon Music", -14.0, -2.0, false),
    service("Tidal", -14.0, -1.0, false),
    service("Deezer", -15.0, -1.0, false),
];

/// What a playback normaliser would do to a programme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Normalisation {
    /// The gain it would apply, dB (negative: turned down).
    pub gain: f64,
    /// The gain it would like, if the true-peak limit had not capped a gain up.
    pub wanted: f64,
    /// The programme's true peak after the gain, dBTP.
    pub true_peak_after: f64,
}

impl Target {
    /// The playback gain for a programme of `integrated` LUFS and highest
    /// true peak `true_peak` dBTP. None until there is a measurement.
    pub fn normalise(&self, integrated: f64, true_peak: f64) -> Option<Normalisation> {
        if !integrated.is_finite() {
            return None;
        }
        let wanted = self.loudness - integrated;
        let gain = if wanted <= 0.0 {
            wanted
        } else if !self.up {
            0.0
        } else if self.limiter {
            wanted
        } else if true_peak.is_finite() {
            wanted.min((self.true_peak - true_peak).max(0.0))
        } else {
            wanted
        };
        Some(Normalisation {
            gain,
            wanted,
            /* A limiter holds the peaks at its ceiling. */
            true_peak_after: if self.limiter {
                (true_peak + gain).min(self.true_peak)
            } else {
                true_peak + gain
            },
        })
    }

    /// Whether `integrated` is inside the tolerance.
    pub fn loudness_ok(&self, integrated: f64) -> bool {
        integrated.is_finite() && (integrated - self.loudness).abs() <= self.tolerance + 1e-9
    }

    /// Whether `short_term_max` is at or under the target's short-term limit
    /// (always, for a target without one).
    pub fn short_term_ok(&self, short_term_max: f64) -> bool {
        self.max_short_term
            .is_none_or(|m| short_term_max <= m + SHORT_TERM_TOLERANCE + 1e-9)
    }

    /// Whether `true_peak` is at or under the ceiling.
    pub fn true_peak_ok(&self, true_peak: f64) -> bool {
        true_peak <= self.true_peak + 1e-9
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down_always_up_only_where_the_service_does() {
        let spotify = TARGETS[11];
        let apple = TARGETS[13];
        assert_eq!(spotify.name, "Spotify");
        assert_eq!(apple.name, "Apple Music");
        /* Loud master: both turn it down by the same amount. */
        assert_eq!(spotify.normalise(-8.0, -0.2).unwrap().gain, -6.0);
        assert_eq!(apple.normalise(-8.0, -0.2).unwrap().gain, -8.0);
        /* Quiet master: Apple leaves it, Spotify raises it to its peak limit. */
        assert_eq!(apple.normalise(-20.0, -6.0).unwrap().gain, 0.0);
        let n = spotify.normalise(-20.0, -6.0).unwrap();
        assert_eq!(n.wanted, 6.0);
        assert_eq!(n.gain, 5.0);
        assert_eq!(n.true_peak_after, -1.0);
        assert_eq!(spotify.normalise(f64::NEG_INFINITY, 0.0), None);
    }

    #[test]
    fn compliance() {
        let r128 = TARGETS[0];
        assert!(r128.loudness_ok(-23.4));
        assert!(!r128.loudness_ok(-23.6));
        assert!(r128.true_peak_ok(-1.0));
        assert!(!r128.true_peak_ok(-0.9));
        assert!(r128.short_term_ok(-10.0));
        let s1 = TARGETS[1];
        assert!(s1.short_term_ok(-17.8));
        assert!(!s1.short_term_ok(-17.7));
    }

    #[test]
    fn spotify_loud_limits_rather_than_holds_back() {
        let loud = TARGETS[12];
        assert_eq!(loud.name, "Spotify Loud");
        let n = loud.normalise(-16.0, -1.0).unwrap();
        assert_eq!(n.gain, 5.0);
        assert_eq!(n.true_peak_after, -2.0);
    }

    #[test]
    fn names_are_unique() {
        for (i, a) in TARGETS.iter().enumerate() {
            for b in &TARGETS[i + 1..] {
                assert_ne!(a.name, b.name);
            }
        }
    }
}

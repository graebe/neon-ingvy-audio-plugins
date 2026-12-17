// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The parameters, all of them choices: one table the shell declares from.

NONE IS AUTOMATABLE. A meter's settings say how to measure and how to show
it; a host lane that moved the target half way through a programme would make
the measurement mean nothing. They are saved with the set like any other, so
a set reopens as it was left.

TWO KINDS. Measure, Reset on play and Mono change what the engine measures;
the rest are the window's, kept here only so one table describes the whole
state.

APPEND ONLY. The index is what a host stores in a session.
*/

use crate::targets::TARGETS;

/// The parameters, in the order the shell declares them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Param {
    /// The standard or service the programme is aimed at.
    Target = 0,
    /// The loudness scale: EBU +9, EBU +18, or a wide one.
    Scale,
    /// Absolute (LUFS) or relative to the target (LU).
    Unit,
    /// Measure always, or only while the host plays.
    Measure,
    /// Start over whenever the host starts playing.
    ResetOnPlay,
    /// A mono input as one channel or as two identical ones.
    Mono,
    /// How much history the graph shows.
    Span,
    /// The graph or the loudness distribution.
    View,
    /// The window's size.
    Zoom,
}

/// How many parameters there are.
pub const PARAM_COUNT: usize = 9;

pub use ni_params::Kind;

/// What a shell needs to declare one parameter.
#[derive(Clone, Copy, Debug)]
pub struct Info {
    pub key: &'static str,
    pub name: &'static str,
    pub kind: Kind,
}

const fn choice(labels: &'static [&'static str], default: usize) -> Kind {
    Kind::Choice {
        labels,
        default,
        automatable: false,
    }
}

const TARGET_NAMES: [&str; TARGETS.len()] = {
    let mut names = [""; TARGETS.len()];
    let mut i = 0;
    while i < TARGETS.len() {
        names[i] = TARGETS[i].name;
        i += 1;
    }
    names
};

/// The Span choices, in seconds; 0 is the whole measurement.
pub const SPANS: [u32; 7] = [10, 30, 60, 300, 900, 3600, 0];

impl Param {
    pub const ALL: [Param; PARAM_COUNT] = [
        Param::Target,
        Param::Scale,
        Param::Unit,
        Param::Measure,
        Param::ResetOnPlay,
        Param::Mono,
        Param::Span,
        Param::View,
        Param::Zoom,
    ];

    pub fn from_i32(index: i32) -> Option<Param> {
        usize::try_from(index)
            .ok()
            .and_then(|i| Param::ALL.get(i))
            .copied()
    }

    pub fn from_key(key: &str) -> Option<Param> {
        Param::ALL.into_iter().find(|p| p.info().key == key)
    }

    pub const fn info(self) -> Info {
        match self {
            Param::Target => Info {
                key: "target",
                name: "Target",
                kind: choice(&TARGET_NAMES, 0),
            },
            Param::Scale => Info {
                key: "scale",
                name: "Scale",
                kind: choice(&["EBU +9", "EBU +18", "Wide"], 1),
            },
            Param::Unit => Info {
                key: "unit",
                name: "Unit",
                kind: choice(&["LUFS", "LU"], 0),
            },
            Param::Measure => Info {
                key: "measure",
                name: "Measure",
                kind: choice(&["Always", "While playing"], 1),
            },
            Param::ResetOnPlay => Info {
                key: "reset_on_play",
                name: "Reset on play",
                kind: choice(&["Off", "On"], 0),
            },
            Param::Mono => Info {
                key: "mono",
                name: "Mono",
                kind: choice(&["One channel", "Dual mono"], 0),
            },
            Param::Span => Info {
                key: "span",
                name: "Span",
                kind: choice(
                    &["10 s", "30 s", "1 min", "5 min", "15 min", "1 h", "All"],
                    2,
                ),
            },
            Param::View => Info {
                key: "view",
                name: "View",
                kind: choice(&["History", "Distribution"], 0),
            },
            Param::Zoom => Info {
                key: "zoom",
                name: "Zoom",
                kind: choice(&["75%", "100%", "125%", "150%"], 1),
            },
        }
    }

    pub const fn choices(self) -> u8 {
        match self.info().kind {
            Kind::Choice { labels, .. } => labels.len() as u8,
            Kind::Float { .. } => unreachable!(),
        }
    }

    pub const fn default(self) -> u8 {
        match self.info().kind {
            Kind::Choice { default, .. } => default as u8,
            Kind::Float { .. } => unreachable!(),
        }
    }

    pub const fn clamp(self, choice: i32) -> u8 {
        let last = self.choices() as i32 - 1;
        if choice < 0 {
            0
        } else if choice > last {
            last as u8
        } else {
            choice as u8
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_in_index_order() {
        for (i, p) in Param::ALL.iter().enumerate() {
            assert_eq!(*p as usize, i);
            assert_eq!(Param::from_i32(i as i32), Some(*p));
            assert_eq!(Param::from_key(p.info().key), Some(*p));
            assert!(p.default() < p.choices());
        }
        assert_eq!(Param::from_i32(PARAM_COUNT as i32), None);
        assert_eq!(Param::from_i32(-1), None);
    }

    #[test]
    fn clamps() {
        assert_eq!(Param::Unit.clamp(-3), 0);
        assert_eq!(Param::Unit.clamp(7), 1);
        assert_eq!(Param::Target.choices() as usize, TARGETS.len());
        assert_eq!(Param::Span.choices() as usize, SPANS.len());
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
Which channel counts how much: the channel weights of ITU-R BS.1770.

The Recommendation weights a channel by where its loudspeaker stands, not by
its name: a channel at an azimuth between 60 and 120 degrees (and below 30
degrees of elevation) is weighted 1.41 (+1.50 dB), because a sound from the
side is perceived as louder than the same sound from the front; every other
channel is weighted 1.0; the LFE channel is not measured at all. The caller
knows the host's layout and asks this table; the engine takes the numbers.
*/

/// A loudspeaker position, as a host's channel layout names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Speaker {
    Left = 0,
    Right,
    Centre,
    Lfe,
    /// The 5.1 surrounds (about 110 degrees).
    LeftSurround,
    RightSurround,
    /// 7.1's side surrounds (90 degrees).
    LeftSide,
    RightSide,
    /// 7.1's rear surrounds (135 to 150 degrees).
    LeftRear,
    RightRear,
    /// Height channels, and anything the table does not know.
    Other,
}

impl Speaker {
    /// Every position, in index order.
    pub const ALL: [Speaker; 11] = [
        Speaker::Left,
        Speaker::Right,
        Speaker::Centre,
        Speaker::Lfe,
        Speaker::LeftSurround,
        Speaker::RightSurround,
        Speaker::LeftSide,
        Speaker::RightSide,
        Speaker::LeftRear,
        Speaker::RightRear,
        Speaker::Other,
    ];

    pub fn from_i32(i: i32) -> Speaker {
        usize::try_from(i)
            .ok()
            .and_then(|i| Speaker::ALL.get(i))
            .copied()
            .unwrap_or(Speaker::Other)
    }

    /// Its weight G in BS.1770's sum.
    pub fn weight(self) -> f64 {
        match self {
            Speaker::Lfe => 0.0,
            Speaker::LeftSurround
            | Speaker::RightSurround
            | Speaker::LeftSide
            | Speaker::RightSide => 1.41,
            _ => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights() {
        assert_eq!(Speaker::Left.weight(), 1.0);
        assert_eq!(Speaker::Centre.weight(), 1.0);
        assert_eq!(Speaker::Lfe.weight(), 0.0);
        assert_eq!(Speaker::LeftSurround.weight(), 1.41);
        assert_eq!(Speaker::RightSide.weight(), 1.41);
        assert_eq!(Speaker::LeftRear.weight(), 1.0);
        assert_eq!(Speaker::from_i32(99), Speaker::Other);
        for (i, s) in Speaker::ALL.iter().enumerate() {
            assert_eq!(Speaker::from_i32(i as i32), *s);
        }
    }
}

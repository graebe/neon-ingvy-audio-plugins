// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
What a person or an assistant names, to what the engine takes: a bus by its
slot or its Listen-In label, a target by its index or its name.

A NAME RESOLVES EXACTLY FIRST, THEN BY A UNIQUE PREFIX, case-insensitively,
and never by a guess: two buses both called "Vox", or "dr" meeting "Drums"
and "Drone", is an error that names the candidates. A number from 1 to 16 is
a slot; anything else is a label.
*/

use sa_core::SlotInfo;

/// A slot's label, as text.
pub fn label_of(info: &SlotInfo) -> String {
    let len = info
        .label
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(info.label.len());
    String::from_utf8_lossy(&info.label[..len]).into_owned()
}

/// The one of `names` that `wanted` names: exact, then a unique prefix,
/// ignoring case. `Err` lists the candidates when there are several, and is
/// `None` when there are none.
fn pick<'a, T: Copy>(wanted: &str, names: &'a [(T, String)]) -> Result<T, Option<Vec<&'a str>>> {
    let w = wanted.trim().to_lowercase();
    if w.is_empty() {
        return Err(None);
    }
    let exact: Vec<&(T, String)> = names
        .iter()
        .filter(|(_, n)| n.to_lowercase() == w)
        .collect();
    let found = if exact.is_empty() {
        names
            .iter()
            .filter(|(_, n)| n.to_lowercase().starts_with(&w))
            .collect()
    } else {
        exact
    };
    match found.as_slice() {
        [one] => Ok(one.0),
        [] => Err(None),
        many => Err(Some(many.iter().map(|(_, n)| n.as_str()).collect())),
    }
}

/// The slots `specs` name, in order, without repeats.
///
/// `slots` is what a scan found. A slot number that has no bus is kept when
/// `must_exist` is false (the engine looks for it once a second: watch) and
/// refused when it is true (there is nothing to measure: analyse).
pub fn resolve_slots(
    specs: &[String],
    slots: &[SlotInfo],
    must_exist: bool,
) -> Result<Vec<u32>, String> {
    if specs.is_empty() {
        return Err("name at least one bus: a slot (1-16) or a Listen-In label".into());
    }
    let named: Vec<(u32, String)> = slots
        .iter()
        .filter(|s| s.exists)
        .map(|s| (s.slot, label_of(s)))
        .filter(|(_, l)| !l.is_empty())
        .collect();
    let mut out = Vec::new();
    for spec in specs {
        let slot = match spec.trim().parse::<u32>() {
            Ok(n) if (1..=sa_core::MAX_CHANNELS as u32).contains(&n) => {
                if must_exist && !slots.iter().any(|s| s.slot == n && s.exists) {
                    return Err(format!("slot {n} has no bus: no NI Listen-In sends on it"));
                }
                n
            }
            _ => pick(spec, &named).map_err(|e| match e {
                Some(many) => format!("\"{spec}\" is ambiguous: it could be {}", quoted(&many)),
                None if named.is_empty() => {
                    format!("no bus is labelled \"{spec}\": no bus has a label (is NI Listen-In running?)")
                }
                None => format!(
                    "no bus is labelled \"{spec}\"; the labels are {}",
                    quoted(&named.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>())
                ),
            })?,
        };
        if !out.contains(&slot) {
            out.push(slot);
        }
    }
    Ok(out)
}

/// The target `spec` names: its index in ni-loudness's TARGETS, or its
/// name (exact, then a unique prefix).
pub fn resolve_target(spec: &str) -> Result<usize, String> {
    let targets = &ni_loudness::TARGETS;
    if let Ok(i) = spec.trim().parse::<usize>() {
        return if i < targets.len() {
            Ok(i)
        } else {
            Err(format!(
                "there is no target {i}: they are 0 to {}",
                targets.len() - 1
            ))
        };
    }
    let names: Vec<(usize, String)> = targets
        .iter()
        .enumerate()
        .map(|(i, t)| (i, t.name.to_string()))
        .collect();
    pick(spec, &names).map_err(|e| match e {
        Some(many) => format!(
            "target \"{spec}\" is ambiguous: it could be {}",
            quoted(&many)
        ),
        None => format!("no target is called \"{spec}\" (`ni-sound-analysis targets` lists them)"),
    })
}

/// The lowest and highest true-peak ceiling, dBTP: the app's range.
pub const CEILING_RANGE: (f64, f64) = (-3.0, -0.1);

pub fn check_ceiling(dbtp: f64) -> Result<f64, String> {
    let (lo, hi) = CEILING_RANGE;
    if dbtp.is_finite() && (lo..=hi).contains(&dbtp) {
        Ok(dbtp)
    } else {
        Err(format!(
            "the ceiling must be from {lo:.1} to {hi:.1} dBTP, not {dbtp}"
        ))
    }
}

fn quoted(names: &[&str]) -> String {
    names
        .iter()
        .map(|n| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn slot(slot: u32, label: &str) -> SlotInfo {
        let mut info = SlotInfo {
            slot,
            exists: true,
            live: true,
            sample_rate: 48_000,
            label: [0; 33],
        };
        info.label[..label.len()].copy_from_slice(label.as_bytes());
        info
    }

    fn bus() -> Vec<SlotInfo> {
        let mut v: Vec<SlotInfo> = (1..=16)
            .map(|s| SlotInfo {
                exists: false,
                live: false,
                ..slot(s, "")
            })
            .collect();
        v[0] = slot(1, "Drums");
        v[1] = slot(2, "Drone");
        v[2] = slot(3, "Bass");
        v[3] = slot(4, "Vox");
        v[4] = slot(5, "vox");
        v[5] = slot(6, "Vocals Lead");
        v
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn labels_resolve_exactly_then_by_a_unique_prefix() {
        let b = bus();
        assert_eq!(resolve_slots(&s(&["bass"]), &b, true), Ok(vec![3]));
        assert_eq!(resolve_slots(&s(&["BA"]), &b, true), Ok(vec![3]));
        assert_eq!(resolve_slots(&s(&["drum"]), &b, true), Ok(vec![1]));
        assert_eq!(resolve_slots(&s(&["vocals"]), &b, true), Ok(vec![6]));
        assert_eq!(
            resolve_slots(&s(&["Bass", "3", "drums"]), &b, true),
            Ok(vec![3, 1]),
            "no repeats"
        );
    }

    #[test]
    fn ambiguity_and_absence_are_errors_that_name_the_candidates() {
        let b = bus();
        let e = resolve_slots(&s(&["dr"]), &b, true).unwrap_err();
        assert!(
            e.contains("ambiguous") && e.contains("\"Drums\"") && e.contains("\"Drone\""),
            "{e}"
        );
        let e = resolve_slots(&s(&["vox"]), &b, true).unwrap_err();
        assert!(
            e.contains("ambiguous"),
            "two exact matches, ignoring case: {e}"
        );
        let e = resolve_slots(&s(&["piano"]), &b, true).unwrap_err();
        assert!(
            e.contains("no bus is labelled \"piano\"") && e.contains("\"Bass\""),
            "{e}"
        );
        let e = resolve_slots(&s(&["piano"]), &[], true).unwrap_err();
        assert!(e.contains("no bus has a label"), "{e}");
        assert!(resolve_slots(&[], &b, true).is_err());
        assert!(resolve_slots(&s(&[" "]), &b, true).is_err());
    }

    #[test]
    fn numbers_are_slots_and_an_absent_one_only_for_watching() {
        let b = bus();
        assert_eq!(resolve_slots(&s(&["2", "16"]), &b, false), Ok(vec![2, 16]));
        let e = resolve_slots(&s(&["16"]), &b, true).unwrap_err();
        assert!(e.contains("slot 16 has no bus"), "{e}");
        /* Out of range, a number is a label -- and none is called that. */
        assert!(resolve_slots(&s(&["17"]), &b, false)
            .unwrap_err()
            .contains("\"17\""));
        assert!(resolve_slots(&s(&["0"]), &b, false).is_err());
    }

    #[test]
    fn targets_by_index_or_name() {
        assert_eq!(resolve_target("0"), Ok(0));
        assert_eq!(
            resolve_target("spotify"),
            Ok(11),
            "exact beats the prefix of Spotify Loud"
        );
        assert_eq!(resolve_target("spotify l"), Ok(12));
        assert_eq!(resolve_target("Apple M"), Ok(13));
        assert!(resolve_target("apple").unwrap_err().contains("ambiguous"));
        assert!(resolve_target("99").unwrap_err().contains("0 to 17"));
        assert!(resolve_target("netflix").unwrap_err().contains("no target"));
    }

    #[test]
    fn the_ceiling_is_the_app_s_range() {
        assert_eq!(check_ceiling(-1.0), Ok(-1.0));
        assert_eq!(check_ceiling(-0.1), Ok(-0.1));
        assert!(check_ceiling(0.0).is_err());
        assert!(check_ceiling(-3.5).is_err());
        assert!(check_ceiling(f64::NAN).is_err());
    }

    #[test]
    fn a_label_fills_its_bytes_or_stops_at_nul() {
        let mut full = slot(1, "");
        full.label[..33].copy_from_slice(&[b'a'; 33]);
        assert_eq!(label_of(&full).len(), 33);
        assert_eq!(label_of(&slot(1, "Kick")), "Kick");
    }
}

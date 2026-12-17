---
section: live
title: NI Sound Analysis with Ableton Live
---

## Setting up

1. In Live, drag **NI Listen-In** from **Plug-Ins › VST3** onto each track to
   analyse — last on the track, after its effects, so the app sees what you
   hear. Give each its own **bus** and a **name** ([NI
   Listen-In](../../../plugins/listen-in/README.md) has the details).
2. Open **NI Sound Analysis** from your Applications folder. It does not
   matter which is opened first.
3. Play. The buses' LEDs light; flip the switch of each one to analyse.

To look at the whole mix, put a Listen-In last on the **Main** track too.

## While you work

- The app keeps measuring whatever the buses carry, whether Live plays or
  not; a stopped transport is an **idle** bus, and the **Silence** problem
  notes a live bus that goes quiet.
- **Reset** before playing a passage you want measured on its own: the
  integrated loudness, the histories and the problem list then describe just
  that passage.
- Removing a Listen-In and adding it again (or reopening the set) is followed
  by itself within a second.

## Running it without Live

`NI Sound Analysis.app/Contents/MacOS/NI Sound Analysis --demo` opens the
window over synthetic tracks — a kick, a bass and a vocal that clash and peak
on a twenty-second loop — to try every control without a set.

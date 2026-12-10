# focusdot: minimal UI (phase 2)

Status: proposal only, waiting for Daniele's ok. No UI code is committed yet.
Mockup: `docs/ui-minimal-mockup/index.html` (current screenshot next to the proposal, one line per change on why),
phone-size PNGs (1080 px wide, one screen each) in `docs/ui-minimal-mockup/png/`.

## Design skills used (from GitHub)

- `pbakaus/impeccable` (`.agent/skills/impeccable/reference/distill.md`, `quieter.md`):
  remove cards that only wrap content ("use spacing and alignment instead", "never nest cards"),
  "remove redundant copy, say it once", one primary action, neutrals do most of the work and colour
  stays for meaning (the "10% rule"), keep semantic colours paired with a non colour cue, borders
  thinner or gone, no motion that is not answering an action.
- `anthropics/skills` (`skills/frontend-design/SKILL.md`): its list of AI generated tells includes
  "a near-black background with a single bright acid-green accent" and "a big number with a small
  label, supporting stats" as the default hero; structural devices (borders, dividers, labels) only
  where they encode information.

## Rules applied (Daniele)

Less is more, only text that informs; no timer in sight while working; no badges, dots or nudges;
quiet secondary buttons; 1 px at 16 px stroked icons (Fluent style); the window never maximizes.
Unchanged: tray icon (thin ring from f25bc1b), tray menu, startup registry entries, every function.

## Changes proposed

1. Timer card border and fill removed.
2. Progress rail removed (empty at rest, full in overtime, a timer while working).
3. Focus and overtime: no countdown, the phase name ("Focus", "Focus · 1 of 2", "Overtime") instead.
4. Break keeps its countdown (not working time).
5. Main button: neutral dark fill, no glyph; same for Save in the preset form.
6. Chips: no borders, no green; the quick start one gets a quiet fill.
7. Stats: no vertical dividers, centred, 16 px values.
8. Settings: one list with two thin dividers instead of three bordered boxes.
9. "Deletes every logged session." removed; "Reset" grey until armed (armed state unchanged).
10. "Presets" header styled as a normal row; chevron, gear, back, edit and delete as 1 px strokes.
11. Settings header countdown only during a break.
12. Footer "focusdot v0.1.11" removed.
13. Edited preset name no longer green; focused input border grey instead of green.

The in progress code for these changes is kept in git stash
`focusdot-ui-minimal-wip-code-before-mockup` (not compiled yet).

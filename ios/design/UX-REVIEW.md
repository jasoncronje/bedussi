# UX review of the build at 4c7465b

Written 2026-12-08 from a read-only review of the source (nobody saw it running). The owner's verdict on that build: icons cheesy and forced, hates the temperature layout, not premium. Nothing here is implemented yet. The temperature layout (A, B or C in `mockups/g-temperature.png`) is waiting on Alex.

## Why it reads as cheap

- An icon in its own colour on every row; nine theme colours that mean nothing.
- Rounded, thin numerals everywhere.
- Motion that never stops: the mesh background, the breathing glow, pulsing and bouncing symbols, bouncy springs.
- A snowflake and a flame as the minus and plus keys.
- Tinted tiles (phases, presets, weekdays) are the rejected cards coming back.
- Hand-made toggles, sliders, sheet headers and profile switcher instead of the system's glass ones; the navigation bar is hidden on Bed and Sleep.
- No spacing rhythm; heavy 1pt hairlines; no section labels on Bed.

## Temperature options

Shared: light condensed numerals, no gradient or glow; minus and plus change the active phase so the big number and that phase always agree; taps update at once and send after a 300 ms pause; hold to repeat; the number is not a power button (a switch in the section header is).

- A (reviewer's pick): 64pt glass minus, 104pt number, 64pt glass plus in one row; status line under it ("Cooling · bed at −3", only the verb coloured); then three plain phase columns (value, 2pt bar, name), white bar on the active one.
- B: the three phases are the control; the selected one is large; minus and plus sit under them.
- C: number and phases on top; minus and plus in a glass bar above the tab bar, on both tabs.

## Rules

- Icons only where the icon is the control (minus, plus, play, chevron, gear, tabs) or draws a state (the Base glyph). None beside a row label. None animate, except play/pause swapping.
- Colour: black ground, ink / dim / faint, blue for cooling and as the one accent, amber for warming. A still top wash on Bed in the temperature colour. Drop the per-feature colours.
- Motion: only in response to touch. `.snappy(0.25)` for values, `.smooth(0.35)` for selection bars. No bouncy springs.
- Type: Display 104 light condensed; Numeral 44 light condensed; Value 24 light condensed; Body 17; Secondary 15 dim; Caps 12 semibold tracked. No rounded design.
- Spacing: 20pt margins, 56pt rows, 40pt between Bed sections, 12pt from a label to its content, hairlines at one device pixel and only between rows.
- Glass: system tab bar, system navigation bar with a large title on Bed and Sleep (profile switcher as its title menu, gear as a toolbar item), system sheets with toolbar Cancel and Done, system Toggle and Slider. In content only the minus, plus and play keys are glass.

## Behaviour fixes

1. The big number toggles power: remove.
2. A nudge is lost at the next phase and disagrees with the phase shown: write the nudge into the active phase.
3. Fast taps are dropped: local pending value, debounced send.
4. First tap from off should only turn on.
5. Nap and Cool fast start from a tap anywhere on the row: only the trailing button.
6. Paused and away profiles can still drive the side: disable the controls and say why.
7. A snoozed alarm is invisible: show it on Bed with Stop.
8. Ringing shows the start time, not the time now.
9. Changing an alarm's time needs a hidden tap: always show the wheel.
10. Delete alarm and Leave this hub act at once: confirm.
11. Thermal wake is fixed at 30 min: add a menu.
12. Base and volume sliders send on every drag frame: send on release.
13. Empty profile name surfaces as a hub error: disable Done.
14. "Not built yet" rows look tappable: remove them.

## Order of work

1. Temperature section (after the owner picks), with fixes 1 to 4.
2. Strip the decorative icons and the palette.
3. Remove the constant motion; add the still wash.
4. System navigation bar on Bed and Sleep; delete the custom switcher and header.
5. System Toggle and Slider.
6. Type and spacing tokens.
7. Section headers on Bed; one column style for phases and presets.
8. Alarm ringing rebuild and the snoozed state.
9. Alarm editor.
10. The remaining safety fixes.

To check in the SDK before use: `tabBarMinimizeBehavior`, `tabViewBottomAccessory`, `ButtonRole.confirm`, `toolbarTitleMenu` with large titles.

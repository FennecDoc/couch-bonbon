# Phase 7 Fixes — Switch Pro A Confirms, Join Screen Flicker

Branch: `fix/pro-confirm-and-join-flicker`. From the owner's test of Phase 7 on the Windows laptop (December 2026):

1. Joining worked in Bonbon Rover. In Firefly Meadow one player's card never appeared, and every button that player
   pressed made the screen "glitch for one frame".
2. On the Switch Pro Controller, A and B seemed swapped or mislabelled. The owner decided: **A confirms on Pro
   Controllers, like a Switch** (D-036).

## Causes
- **Flicker.** Any press on the join screen redrew it, even one that changed nothing (Back, or a direction from a
  controller that hasn't joined). Firefly allows four players, so its join screen is wider than a 1080p screen and is
  scaled down to fit; a freshly drawn screen was shown for one frame at full size before it was measured and scaled.
  Bonbon Rover allows two players, its screen fits, so nothing showed there. Reproduced on a virtual screen with the
  old build (one frame spilling off both sides, `docs/screenshots/phase-7-fixes/`). The first open did the same.
- **Missing card (inferred, not confirmed).** Only Confirm adds a card. Confirm was the bottom button (B on a Switch
  Pro, by D-008), so a player pressing A, as on a Switch, sent Back: no card, and a flicker each time. This should
  be fixed by A = Confirm; the laptop check below confirms it.
- **The mapping direction.** On Windows, gilrs reads a Bluetooth Pro Controller as a raw controller through its
  bundled SDL mapping (`a:b0,b:b1`, vendor `057e`, product `2009`), which reports the bottom button (B) as South.
  So today the bottom button confirms, and the fix swaps it. Not seen on hardware: the first laptop check. If Windows
  reports no vendor id, the name decides the family and the mapping may differ: the `gamepad connected: … vendor=…`
  log line shows which.

## Changes
- **A confirms on a Switch Pro.** `CouchAction::gamepad_button(family)` binds Confirm to the right face button (A)
  and Back to the bottom one (B) on Nintendo-family controllers; everything else is unchanged (Y left, X top already
  match a Switch). Keyed on the controller's own detected family, never on the button-label setting. In games this
  also moves Bonbon Rover's boost and every "press Confirm" to A.
- **Prompts follow the binding.** A prompt names the button its action is bound to on that controller, in the chosen
  label style, so the two cannot drift apart (Switch Pro: "A Join", "B Back").
- **Detection is stricter.** By name, only "Nintendo", "Switch", "Joy-Con" or a bare "Pro Controller" (how Windows
  names a Switch Pro over Bluetooth) count as Switch layout; other brands' "… Pro Controller" pads stay generic, since
  a wrong guess now swaps their buttons. The vendor id (`057e`) still decides first.
- **Join screen redraws only when something changes**, and a redrawn screen starts at the scale (and visibility)
  already on screen. On first open it stays hidden until measured (`HideUntilFitted`), so it is never drawn at full
  size.
- **Log line:** the first time a controller that hasn't joined presses something else than Confirm on the join screen,
  the log says so with its family. Makes the next laptop log decisive.
- Not built: a visible "press A to join" hint on the join screen for such a controller (offered to the owner).

## Checks
- Tests: the Switch Pro confirms with A and goes back with B; prompts name the bound button (also with another label
  style); only a bare "Pro Controller" name counts as Switch layout; a press that changes nothing keeps the same join
  screen; a real change starts at the on-screen scale; first open is hidden, and a change before the first measurement
  keeps it hidden. Each of the three join assertions was seen failing against the old behaviour.
- Frames: Firefly Meadow, four-player join, recorded at 30 fps on a 1920×1080 virtual screen. Old build: one frame at
  full size, spilling off both sides, when the screen opens and on each Left or B press by an unjoined Switch Pro. New
  build: on opening, one frame of the darkened backdrop and then the scaled screen; after that no frame-to-frame jump at
  all, including the Switch Pro joining with A (`docs/screenshots/phase-7-fixes/`).

## Laptop checks (owner)
1. Pro Controller in the launcher: **A** plays a game and the prompt shows **A**; **B** goes back.
2. Firefly Meadow with two Pro Controllers: each presses **A** and a card appears; no flicker on any press.
3. Bonbon Rover: **A** boosts.

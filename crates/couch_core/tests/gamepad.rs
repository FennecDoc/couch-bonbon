//! Headless gamepad tests: simulated DualSense and Switch Pro controllers drive
//! `CouchInput` through Bevy's real gamepad pipeline (raw events → `Gamepad` components).

mod common;

use bevy::{
    input::gamepad::{GamepadConnection, GamepadConnectionEvent},
    math::CompassOctant,
    prelude::*,
};
use common::*;
use couch_core::{Comfort, ControllerFamily, CouchAction, GameplayGate, PadId, couch_contract::GlyphStyle};

#[test]
fn detects_families_and_switches_prompts_to_last_used_pad() {
    let mut app = app();
    let dualsense = connect(&mut app, "DualSense Wireless Controller", 0x054C, 0x0CE6);
    let switch_pro = connect(&mut app, "Pro Controller", 0x057E, 0x2009);
    assert_eq!(input(&app).pads.len(), 2);
    assert_eq!(input(&app).pads[0].family, ControllerFamily::PlayStation);
    assert_eq!(input(&app).pads[1].family, ControllerFamily::Nintendo);

    // Bottom face button on the DualSense: Confirm, PlayStation prompts.
    button(&mut app, dualsense, GamepadButton::South, 1.0);
    assert!(input(&app).just_pressed(CouchAction::Confirm));
    assert_eq!(input(&app).active_pad, Some(dualsense));
    assert_eq!(input(&app).glyph_family, ControllerFamily::PlayStation);
    button(&mut app, dualsense, GamepadButton::South, 0.0);
    assert!(!input(&app).pressed(CouchAction::Confirm));

    // The Switch Pro confirms with A (right face button), as on a Switch (D-036); prompts flip.
    button(&mut app, switch_pro, GamepadButton::East, 1.0);
    assert!(input(&app).just_pressed(CouchAction::Confirm));
    assert!(!input(&app).pressed(CouchAction::Back));
    assert_eq!(input(&app).active_pad, Some(switch_pro));
    assert_eq!(input(&app).glyph_family, ControllerFamily::Nintendo);
    button(&mut app, switch_pro, GamepadButton::East, 0.0);

    // Back: B (bottom) on the Switch Pro, Circle (right) on the DualSense.
    button(&mut app, switch_pro, GamepadButton::South, 1.0);
    assert!(input(&app).just_pressed(CouchAction::Back));
    assert!(!input(&app).pressed(CouchAction::Confirm));
    button(&mut app, switch_pro, GamepadButton::South, 0.0);
    button(&mut app, dualsense, GamepadButton::East, 1.0);
    assert!(input(&app).just_pressed(CouchAction::Back));
}

#[test]
fn only_a_bare_pro_controller_name_counts_as_switch_layout() {
    use couch_core::input::detect_family;
    assert_eq!(detect_family(None, "Pro Controller"), ControllerFamily::Nintendo);
    assert_eq!(detect_family(None, "Nintendo Switch Pro Controller"), ControllerFamily::Nintendo);
    assert_eq!(detect_family(None, "PowerA OPS Pro Controller"), ControllerFamily::Generic);
    assert_eq!(detect_family(None, "Revolution Pro Controller 2"), ControllerFamily::Generic);
}

#[test]
fn manual_prompt_style_overrides_detection() {
    let mut app = app();
    let pad = connect(&mut app, "Pro Controller", 0x057E, 0x2009);
    app.world_mut().resource_mut::<Comfort>().settings.input.glyph_style = GlyphStyle::PlayStation;
    button(&mut app, pad, GamepadButton::South, 1.0);
    assert_eq!(input(&app).detected_family, ControllerFamily::Nintendo);
    assert_eq!(input(&app).glyph_family, ControllerFamily::PlayStation);
}

#[test]
fn dpad_navigation_repeats_while_held() {
    let mut app = app();
    let pad = connect(&mut app, "DualSense Wireless Controller", 0x054C, 0x0CE6);
    button(&mut app, pad, GamepadButton::DPadDown, 1.0);
    assert_eq!(input(&app).nav(), Some(CompassOctant::South));
    // Held: no step until the initial delay passes, then repeats.
    let mut steps = 0;
    for _ in 0..20 {
        app.update(); // 1 s at 50 ms per frame
        steps += input(&app).nav().is_some() as u32;
    }
    assert!((4..=8).contains(&steps), "expected a few repeats in 1 s, got {steps}");
    button(&mut app, pad, GamepadButton::DPadDown, 0.0);
    app.update();
    assert_eq!(input(&app).nav(), None);
}

#[test]
fn stick_deadzone_and_navigation() {
    let mut app = app();
    let pad = connect(&mut app, "Pro Controller", 0x057E, 0x2009);
    button(&mut app, pad, GamepadButton::South, 1.0); // make it the active pad
    axis(&mut app, pad, GamepadAxis::LeftStickX, 0.08);
    assert_eq!(input(&app).move_stick, Vec2::ZERO, "inside the inner deadzone");
    axis(&mut app, pad, GamepadAxis::LeftStickX, 1.0);
    assert!((input(&app).move_stick.x - 1.0).abs() < 1e-3);
    assert_eq!(input(&app).nav(), Some(CompassOctant::East));
}

#[test]
fn disconnect_falls_back_to_remaining_pad() {
    let mut app = app();
    let a = connect(&mut app, "DualSense Wireless Controller", 0x054C, 0x0CE6);
    let b = connect(&mut app, "Pro Controller", 0x057E, 0x2009);
    button(&mut app, a, GamepadButton::South, 1.0);
    send_connection(&mut app, GamepadConnectionEvent::new(a, GamepadConnection::Disconnected));
    assert_eq!(input(&app).pads.len(), 1);
    assert_eq!(input(&app).active_pad, Some(b));
    assert_eq!(input(&app).glyph_family, ControllerFamily::Nintendo);
}

#[test]
fn each_pad_has_its_own_buttons_and_sticks() {
    let mut app = app();
    let ds = dualsense(&mut app);
    let sp = switch_pro(&mut app);
    axis(&mut app, ds, GamepadAxis::LeftStickX, 1.0);
    axis(&mut app, sp, GamepadAxis::LeftStickY, -1.0);
    button(&mut app, sp, GamepadButton::East, 1.0);

    let i = input(&app);
    let a = i.player(PadId::Gamepad(ds)).unwrap();
    let b = i.player(PadId::Gamepad(sp)).unwrap();
    assert!(a.move_stick.x > 0.99 && a.move_stick.y.abs() < 1e-6);
    assert!(b.move_stick.y < -0.99 && b.move_stick.x.abs() < 1e-6);
    assert!(b.just_pressed(CouchAction::Confirm) && !a.pressed(CouchAction::Confirm));
    assert_eq!(a.family, ControllerFamily::PlayStation);
    assert_eq!(b.family, ControllerFamily::Nintendo);
    // Keyboard counts as a device only in debug builds (D-002).
    assert_eq!(i.pad_ids().contains(&PadId::Keyboard), cfg!(debug_assertions));
}

#[test]
fn gate_blocks_gameplay_and_swallows_the_held_button() {
    let mut app = app();
    let ds = dualsense(&mut app);
    app.world_mut().resource_mut::<GameplayGate>().set("menu", true);
    // Confirm pressed on the menu (e.g. "Resume")...
    button(&mut app, ds, GamepadButton::South, 1.0);
    assert!(input(&app).player(PadId::Gamepad(ds)).is_none());
    assert!(input(&app).device(PadId::Gamepad(ds)).unwrap().just_pressed(CouchAction::Confirm));
    // ...closes the menu while the button is still held.
    app.world_mut().resource_mut::<GameplayGate>().set("menu", false);
    app.update();
    let p = input(&app).player(PadId::Gamepad(ds)).unwrap();
    assert!(!p.pressed(CouchAction::Confirm), "held Confirm must not leak into the game");
    button(&mut app, ds, GamepadButton::South, 0.0);
    button(&mut app, ds, GamepadButton::South, 1.0);
    assert!(input(&app).player(PadId::Gamepad(ds)).unwrap().just_pressed(CouchAction::Confirm));
}

#[test]
fn a_tap_inside_one_frame_still_counts() {
    use bevy::input::gamepad::{RawGamepadButtonChangedEvent, RawGamepadEvent};
    let mut app = app();
    let ds = dualsense(&mut app);
    for v in [1.0, 0.0] {
        app.world_mut().write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(
            ds,
            GamepadButton::South,
            v,
        )));
    }
    app.update();
    let dev = input(&app).device(PadId::Gamepad(ds)).unwrap();
    assert!(dev.just_pressed(CouchAction::Confirm), "Confirm tapped within one frame was lost");
    for v in [1.0, 0.0] {
        app.world_mut().write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(
            ds,
            GamepadButton::DPadLeft,
            v,
        )));
    }
    app.update();
    let dev = input(&app).device(PadId::Gamepad(ds)).unwrap();
    assert_eq!(dev.nav(), Some(CompassOctant::West), "D-pad tapped within one frame was lost");
}

/// A stick flicked out and back between two updates (the launcher idles at ~30 updates
/// per second, Phase 7) still moves one step.
#[test]
fn a_stick_flicked_within_one_frame_still_moves() {
    let mut app = app();
    let ds = dualsense(&mut app);
    flick_in_one_frame(&mut app, ds, GamepadAxis::LeftStickX, 0.9);
    assert_eq!(input(&app).nav(), Some(CompassOctant::East), "flick lost");
    assert_eq!(input(&app).device(PadId::Gamepad(ds)).unwrap().nav(), Some(CompassOctant::East));
    app.update();
    assert_eq!(input(&app).nav(), None, "one flick is one step");
    flick_in_one_frame(&mut app, ds, GamepadAxis::LeftStickY, -0.9);
    assert_eq!(input(&app).nav(), Some(CompassOctant::South));
    // A tiny wobble inside the deadzone is not a step.
    flick_in_one_frame(&mut app, ds, GamepadAxis::LeftStickX, 0.1);
    assert_eq!(input(&app).nav(), None);
}

/// Letting go of a held stick: a real stick springs back through middle values, which can
/// all arrive in one update. That is not a new flick.
#[test]
fn releasing_a_held_stick_is_not_another_step() {
    let mut app = app();
    let ds = dualsense(&mut app);
    axis(&mut app, ds, GamepadAxis::LeftStickX, 0.9);
    assert_eq!(input(&app).nav(), Some(CompassOctant::East), "holding moves once");
    flick_in_one_frame(&mut app, ds, GamepadAxis::LeftStickX, 0.6);
    assert_eq!(input(&app).nav(), None, "springing back moved again");
    assert_eq!(input(&app).device(PadId::Gamepad(ds)).unwrap().nav(), None);
    // Centred now: the next flick counts again.
    app.update();
    flick_in_one_frame(&mut app, ds, GamepadAxis::LeftStickX, 0.9);
    assert_eq!(input(&app).nav(), Some(CompassOctant::East));
}

/// A flick in the first update after a game ends doesn't reach the launcher: the
/// suspension's clean-frame wait covers sticks too.
#[test]
fn a_flick_right_after_a_game_ends_does_not_move() {
    let mut app = app();
    let ds = dualsense(&mut app);
    suspend(&mut app, true);
    app.update();
    suspend(&mut app, false);
    flick_in_one_frame(&mut app, ds, GamepadAxis::LeftStickX, 0.9);
    assert_eq!(input(&app).nav(), None);
    assert!(input(&app).suspended(), "a flick isn't a clean frame");
}

fn flick_in_one_frame(app: &mut App, pad: Entity, a: GamepadAxis, v: f32) {
    use bevy::input::gamepad::{RawGamepadAxisChangedEvent, RawGamepadEvent};
    for v in [v, 0.0] {
        app.world_mut().write_message(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(pad, a, v)));
    }
    app.update();
}

fn suspend(app: &mut App, on: bool) {
    app.world_mut().resource_mut::<couch_core::InputSuspension>().set("game running", on);
}

fn tap_in_one_frame(app: &mut App, pad: Entity, b: GamepadButton) {
    use bevy::input::gamepad::{RawGamepadButtonChangedEvent, RawGamepadEvent};
    for v in [1.0, 0.0] {
        app.world_mut().write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(pad, b, v)));
    }
    app.update();
}

#[test]
fn suspension_blanks_everything_including_the_menu_chord() {
    let mut app = app();
    let ds = dualsense(&mut app);
    suspend(&mut app, true);
    button(&mut app, ds, GamepadButton::Start, 1.0);
    let i = input(&app);
    assert!(i.suspended());
    assert!(!i.just_pressed(CouchAction::Pause) && !i.pressed(CouchAction::Pause));
    assert!(!i.device(PadId::Gamepad(ds)).unwrap().just_pressed(CouchAction::Pause));
    button(&mut app, ds, GamepadButton::Start, 0.0);
    tap_in_one_frame(&mut app, ds, GamepadButton::DPadRight);
    assert_eq!(input(&app).nav(), None);
    flick_in_one_frame(&mut app, ds, GamepadAxis::LeftStickX, 0.9);
    assert_eq!(input(&app).nav(), None);
    axis(&mut app, ds, GamepadAxis::LeftStickX, 1.0);
    assert_eq!(input(&app).move_stick, Vec2::ZERO);
    assert_eq!(input(&app).device(PadId::Gamepad(ds)).unwrap().move_stick, Vec2::ZERO);
}

#[test]
fn after_resuming_input_waits_for_a_clean_frame() {
    let mut app = app();
    let ds = dualsense(&mut app);
    suspend(&mut app, true);
    // Confirm held in the game while it quits.
    button(&mut app, ds, GamepadButton::South, 1.0);
    suspend(&mut app, false);
    app.update();
    assert!(input(&app).suspended(), "a held button keeps input off");
    // Released, pressed and released again inside one frame (a slow frame): still nothing.
    {
        use bevy::input::gamepad::{RawGamepadButtonChangedEvent, RawGamepadEvent};
        for v in [0.0, 1.0, 0.0] {
            app.world_mut().write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(
                ds,
                GamepadButton::South,
                v,
            )));
        }
        app.update();
    }
    assert!(!input(&app).just_pressed(CouchAction::Confirm));
    assert!(input(&app).suspended());
    // A frame with nothing held: still blank, but input is live after it.
    app.update();
    assert!(input(&app).suspended());
    app.update();
    assert!(!input(&app).suspended());
    button(&mut app, ds, GamepadButton::South, 1.0);
    assert!(input(&app).just_pressed(CouchAction::Confirm));
}

#[test]
fn a_held_stick_also_blocks_resume() {
    let mut app = app();
    let ds = dualsense(&mut app);
    suspend(&mut app, true);
    axis(&mut app, ds, GamepadAxis::LeftStickX, 1.0);
    suspend(&mut app, false);
    app.update();
    app.update();
    assert!(input(&app).suspended());
    axis(&mut app, ds, GamepadAxis::LeftStickX, 0.0);
    app.update();
    assert!(!input(&app).suspended());
}

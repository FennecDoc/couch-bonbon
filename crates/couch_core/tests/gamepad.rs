//! Headless gamepad tests: simulated DualSense and Switch Pro controllers drive
//! `CouchInput` through Bevy's real gamepad pipeline (raw events → `Gamepad` components).

use std::time::Duration;

use bevy::{
    input::{
        InputPlugin,
        gamepad::{
            GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent,
            RawGamepadEvent,
        },
    },
    math::CompassOctant,
    prelude::*,
    time::TimeUpdateStrategy,
};
use couch_core::{
    Comfort, ControllerFamily, CouchAction, CouchInput,
    couch_contract::{ComfortSettings, GlyphStyle},
    input::CouchInputPlugin,
};

const FRAME: Duration = Duration::from_millis(50);

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InputPlugin, CouchInputPlugin))
        .insert_resource(Comfort { settings: ComfortSettings::default() })
        .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME));
    app.update();
    app
}

/// Send a connection change the way `bevy_gilrs` does: as a raw event and as a
/// `GamepadConnectionEvent`.
fn send_connection(app: &mut App, ev: GamepadConnectionEvent) {
    app.world_mut().write_message(RawGamepadEvent::Connection(ev.clone()));
    app.world_mut().write_message(ev);
    app.update();
}

fn connect(app: &mut App, name: &str, vendor: u16, product: u16) -> Entity {
    let pad = app.world_mut().spawn_empty().id();
    send_connection(
        app,
        GamepadConnectionEvent::new(
            pad,
            GamepadConnection::Connected { name: name.into(), vendor_id: Some(vendor), product_id: Some(product) },
        ),
    );
    pad
}

fn button(app: &mut App, pad: Entity, button: GamepadButton, value: f32) {
    app.world_mut().write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(pad, button, value)));
    app.update();
}

fn axis(app: &mut App, pad: Entity, axis: GamepadAxis, value: f32) {
    app.world_mut().write_message(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(pad, axis, value)));
    app.update();
}

fn input(app: &App) -> &CouchInput {
    app.world().resource::<CouchInput>()
}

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

    // Bottom face button on the Switch Pro (labelled B): also Confirm, prompts flip.
    button(&mut app, switch_pro, GamepadButton::South, 1.0);
    assert!(input(&app).just_pressed(CouchAction::Confirm));
    assert_eq!(input(&app).active_pad, Some(switch_pro));
    assert_eq!(input(&app).glyph_family, ControllerFamily::Nintendo);

    // Right face button is Back on both.
    button(&mut app, switch_pro, GamepadButton::East, 1.0);
    assert!(input(&app).just_pressed(CouchAction::Back));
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

//! Simulated gamepads for headless tests: raw events go through Bevy's real gamepad
//! pipeline, exactly as `bevy_gilrs` delivers them.
#![allow(dead_code)]

use std::time::Duration;

use bevy::{
    input::{
        InputPlugin,
        gamepad::{
            GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent,
            RawGamepadEvent,
        },
    },
    prelude::*,
    time::TimeUpdateStrategy,
};
use couch_core::{Comfort, CouchInput, couch_contract::ComfortSettings, input::CouchInputPlugin};

pub const FRAME: Duration = Duration::from_millis(50);

pub fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InputPlugin, CouchInputPlugin))
        .insert_resource(Comfort { settings: ComfortSettings::default() })
        .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME));
    app.update();
    app
}

/// Send a connection change the way `bevy_gilrs` does: as a raw event and as a
/// `GamepadConnectionEvent`.
pub fn send_connection(app: &mut App, ev: GamepadConnectionEvent) {
    app.world_mut().write_message(RawGamepadEvent::Connection(ev.clone()));
    app.world_mut().write_message(ev);
    app.update();
}

pub fn connect(app: &mut App, name: &str, vendor: u16, product: u16) -> Entity {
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

pub fn button(app: &mut App, pad: Entity, button: GamepadButton, value: f32) {
    app.world_mut().write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(pad, button, value)));
    app.update();
}

pub fn axis(app: &mut App, pad: Entity, axis: GamepadAxis, value: f32) {
    app.world_mut().write_message(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(pad, axis, value)));
    app.update();
}

pub fn input(app: &App) -> &CouchInput {
    app.world().resource::<CouchInput>()
}


pub fn dualsense(app: &mut App) -> Entity {
    connect(app, "DualSense Wireless Controller", 0x054C, 0x0CE6)
}

pub fn switch_pro(app: &mut App) -> Entity {
    connect(app, "Pro Controller", 0x057E, 0x2009)
}

/// Press and release a button (two frames).
pub fn tap(app: &mut App, pad: Entity, b: GamepadButton) {
    button(app, pad, b, 1.0);
    button(app, pad, b, 0.0);
}

pub fn disconnect(app: &mut App, pad: Entity) {
    send_connection(app, GamepadConnectionEvent::new(pad, GamepadConnection::Disconnected));
}

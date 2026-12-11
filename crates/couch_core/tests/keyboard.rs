//! The keyboard backup (D-031): on by default in every build, off with `[input] keyboard = false`.

mod common;

use bevy::{
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    prelude::*,
};
use common::*;
use couch_core::{Comfort, CouchAction, input::PadId};

fn key(app: &mut App, code: KeyCode, logical: Key, down: bool) {
    app.world_mut().write_message(KeyboardInput {
        key_code: code,
        logical_key: logical,
        state: if down { ButtonState::Pressed } else { ButtonState::Released },
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    app.update();
}

fn keyboard_off(app: &mut App) {
    app.world_mut().resource_mut::<Comfort>().settings.input.keyboard = false;
    app.update();
}

fn suspend(app: &mut App, on: bool) {
    app.world_mut().resource_mut::<couch_core::InputSuspension>().set("game running", on);
}

#[test]
fn keyboard_confirms_moves_and_is_a_device() {
    let mut app = app();
    key(&mut app, KeyCode::Enter, Key::Enter, true);
    let i = input(&app);
    assert!(i.just_pressed(CouchAction::Confirm));
    assert!(i.pad_ids().contains(&PadId::Keyboard), "the keyboard can join as a player");
    assert!(i.device(PadId::Keyboard).unwrap().just_pressed(CouchAction::Confirm));
    key(&mut app, KeyCode::Enter, Key::Enter, false);
    key(&mut app, KeyCode::ArrowRight, Key::ArrowRight, true);
    assert_eq!(input(&app).nav(), Some(bevy::math::CompassOctant::East));
    assert_eq!(input(&app).device(PadId::Keyboard).unwrap().move_stick, Vec2::X);
    key(&mut app, KeyCode::ArrowRight, Key::ArrowRight, false);
    key(&mut app, KeyCode::Escape, Key::Escape, true);
    assert!(input(&app).just_pressed(CouchAction::Pause));
    key(&mut app, KeyCode::Escape, Key::Escape, false);
    key(&mut app, KeyCode::Backspace, Key::Backspace, true);
    assert!(input(&app).just_pressed(CouchAction::Back));
}

#[test]
fn a_key_tapped_within_one_frame_still_moves() {
    let mut app = app();
    for down in [true, false] {
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::ArrowRight,
            logical_key: Key::ArrowRight,
            state: if down { ButtonState::Pressed } else { ButtonState::Released },
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }
    app.update();
    assert_eq!(input(&app).nav(), Some(bevy::math::CompassOctant::East));
    assert_eq!(input(&app).device(PadId::Keyboard).unwrap().nav(), Some(bevy::math::CompassOctant::East));
}

#[test]
fn switched_off_the_keyboard_does_nothing() {
    let mut app = app();
    keyboard_off(&mut app);
    key(&mut app, KeyCode::Enter, Key::Enter, true);
    let i = input(&app);
    assert!(!i.just_pressed(CouchAction::Confirm) && !i.pressed(CouchAction::Confirm));
    assert!(!i.pad_ids().contains(&PadId::Keyboard));
    key(&mut app, KeyCode::ArrowLeft, Key::ArrowLeft, true);
    assert_eq!(input(&app).nav(), None);
}

#[test]
fn a_key_held_when_a_game_ends_keeps_the_launcher_waiting() {
    let mut app = app();
    suspend(&mut app, true);
    key(&mut app, KeyCode::Enter, Key::Enter, true);
    suspend(&mut app, false);
    app.update();
    app.update();
    assert!(input(&app).suspended(), "a held key keeps input off");
    assert!(!input(&app).just_pressed(CouchAction::Confirm));
    key(&mut app, KeyCode::Enter, Key::Enter, false);
    app.update();
    app.update();
    assert!(!input(&app).suspended());
}

#[test]
fn switched_off_a_held_key_does_not_block_resuming() {
    let mut app = app();
    keyboard_off(&mut app);
    suspend(&mut app, true);
    key(&mut app, KeyCode::Enter, Key::Enter, true);
    suspend(&mut app, false);
    app.update();
    app.update();
    assert!(!input(&app).suspended());
}

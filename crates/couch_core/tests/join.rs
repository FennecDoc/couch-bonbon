//! Headless join-screen and reconnect tests with simulated DualSense and Switch Pro pads.

mod common;

use bevy::prelude::*;
use common::*;
use couch_core::{
    CouchAction, GameplayGate, PadId,
    join::{JoinOutcome, JoinPlugin, JoinRequest, PlayerSlots, ReconnectNeeded},
};

fn join_app() -> App {
    let mut a = app();
    a.add_plugins(JoinPlugin);
    a.update();
    a
}

fn outcomes(app: &mut App) -> Vec<JoinOutcome> {
    app.world_mut().resource_mut::<Messages<JoinOutcome>>().drain().collect()
}

fn hold_dir(app: &mut App, pad: Entity, b: GamepadButton) {
    tap(app, pad, b);
}

#[test]
fn two_players_join_pick_sides_and_start() {
    let mut app = join_app();
    let ds = dualsense(&mut app);
    let sp = switch_pro(&mut app);
    app.insert_resource(JoinRequest::new(1, 2));
    app.update();
    assert!(app.world().resource::<GameplayGate>().is_blocked());

    tap(&mut app, ds, GamepadButton::South); // join
    tap(&mut app, sp, GamepadButton::South); // join
    hold_dir(&mut app, ds, GamepadButton::DPadRight); // DualSense → Player 2
    hold_dir(&mut app, sp, GamepadButton::DPadLeft); // Switch Pro → Player 1
    tap(&mut app, ds, GamepadButton::South); // ready
    assert!(outcomes(&mut app).is_empty());
    tap(&mut app, sp, GamepadButton::South); // ready → start

    assert_eq!(outcomes(&mut app), vec![JoinOutcome::Ready]);
    let slots = app.world().resource::<PlayerSlots>();
    assert_eq!(slots.slots, vec![Some(PadId::Gamepad(sp)), Some(PadId::Gamepad(ds))]);
    assert!(!app.world().contains_resource::<JoinRequest>());
    app.update();
    assert!(!app.world().resource::<GameplayGate>().is_blocked());
}

#[test]
fn single_player_first_confirm_wins_and_does_not_leak() {
    let mut app = join_app();
    let ds = dualsense(&mut app);
    let sp = switch_pro(&mut app);
    app.insert_resource(JoinRequest::new(1, 1));
    app.update();
    button(&mut app, sp, GamepadButton::South, 1.0);
    assert_eq!(outcomes(&mut app), vec![JoinOutcome::Ready]);
    assert_eq!(app.world().resource::<PlayerSlots>().slots, vec![Some(PadId::Gamepad(sp))]);
    // The Confirm that started the game is still held: gameplay must not see it.
    app.update();
    let p = input(&app).player(PadId::Gamepad(sp)).unwrap();
    assert!(!p.pressed(CouchAction::Confirm));
    let _ = ds;
}

#[test]
fn back_with_nobody_joined_cancels() {
    let mut app = join_app();
    let ds = dualsense(&mut app);
    app.insert_resource(JoinRequest::new(1, 2));
    app.update();
    tap(&mut app, ds, GamepadButton::East);
    assert_eq!(outcomes(&mut app), vec![JoinOutcome::Cancelled]);
    assert!(!app.world().contains_resource::<PlayerSlots>());
}

#[test]
fn disconnected_player_is_replaced_by_a_free_controller() {
    let mut app = join_app();
    let ds = dualsense(&mut app);
    let sp = switch_pro(&mut app);
    app.insert_resource(PlayerSlots { slots: vec![Some(PadId::Gamepad(ds)), Some(PadId::Gamepad(sp))] });
    app.update();

    disconnect(&mut app, sp);
    app.update();
    assert_eq!(app.world().resource::<ReconnectNeeded>().slots, vec![1]);
    assert!(app.world().resource::<GameplayGate>().is_blocked());

    // Player 1 pressing Confirm does not steal Player 2's slot.
    tap(&mut app, ds, GamepadButton::South);
    assert!(app.world().contains_resource::<ReconnectNeeded>());

    let new_pad = switch_pro(&mut app);
    tap(&mut app, new_pad, GamepadButton::South);
    app.update();
    assert!(!app.world().contains_resource::<ReconnectNeeded>());
    assert_eq!(app.world().resource::<PlayerSlots>().slots[1], Some(PadId::Gamepad(new_pad)));
    assert!(!app.world().resource::<GameplayGate>().is_blocked());
}

#[test]
fn title_confirm_counts_as_joining() {
    let mut app = join_app();
    let ds = dualsense(&mut app);
    app.insert_resource(JoinRequest { first: Some(PadId::Gamepad(ds)), ..JoinRequest::new(1, 2) });
    app.update();
    tap(&mut app, ds, GamepadButton::South); // take a side
    tap(&mut app, ds, GamepadButton::South); // ready → one-player game
    assert_eq!(outcomes(&mut app), vec![JoinOutcome::Ready]);
    assert_eq!(app.world().resource::<PlayerSlots>().count(), 1);
}

#[test]
fn confirm_that_closes_the_menu_does_not_join() {
    use couch_core::{CouchPaused, join::JoinSystems};
    let mut app = join_app();
    // Closes the menu earlier in the same frame, as the pause menu does on "Resume".
    app.add_systems(
        Update,
        (|mut p: ResMut<CouchPaused>, input: Res<couch_core::CouchInput>| {
            if p.0 && input.just_pressed(CouchAction::Confirm) {
                p.0 = false;
            }
        })
        .before(JoinSystems),
    );
    let ds = dualsense(&mut app);
    app.insert_resource(JoinRequest::new(1, 2));
    app.update();
    app.world_mut().resource_mut::<CouchPaused>().0 = true;
    app.update();
    tap(&mut app, ds, GamepadButton::South);
    assert!(!app.world().resource::<CouchPaused>().0, "menu closed");
    app.update();
    let state = app.world().get_resource::<couch_core::join::JoinState>().unwrap();
    assert!(state.entries.is_empty(), "the Resume press must not join the pad");
}

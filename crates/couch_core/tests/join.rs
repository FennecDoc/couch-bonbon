//! Headless join-screen and reconnect tests with simulated DualSense and Switch Pro pads
//! (a Switch Pro confirms with A, the right face button: D-036).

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
    tap(&mut app, sp, GamepadButton::East); // join
    hold_dir(&mut app, ds, GamepadButton::DPadRight); // DualSense → Player 2
    hold_dir(&mut app, sp, GamepadButton::DPadLeft); // Switch Pro → Player 1
    tap(&mut app, ds, GamepadButton::South); // ready
    assert!(outcomes(&mut app).is_empty());
    tap(&mut app, sp, GamepadButton::East); // ready → start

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
    button(&mut app, sp, GamepadButton::East, 1.0);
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
    tap(&mut app, new_pad, GamepadButton::East);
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

/// The visible join screen: (root entity, panel scale, panel visibility).
fn join_screen(app: &mut App) -> Option<(Entity, Vec2, Visibility)> {
    use couch_core::ui::FitToScreen;
    let world = app.world_mut();
    let root = world.query_filtered::<Entity, (With<Node>, With<GlobalZIndex>)>().iter(world).next()?;
    let (scale, vis) = world
        .query_filtered::<(&UiTransform, &Visibility), With<FitToScreen>>()
        .iter(world)
        .next()
        .map(|(t, v)| (t.scale, *v))?;
    Some((root, scale, vis))
}

/// The flicker the owner saw in Firefly Meadow (four players: the screen is scaled to fit):
/// presses that change nothing must not redraw the screen, and a real redraw must start at
/// the scale already on screen instead of full size for a frame.
#[test]
fn join_screen_redraws_only_on_change_and_never_at_full_size() {
    let mut app = join_app();
    app.insert_resource(couch_core::ui::CouchFonts { regular: default(), bold: default() });
    let ds = dualsense(&mut app);
    let sp = switch_pro(&mut app);
    app.insert_resource(JoinRequest { first: Some(PadId::Gamepad(ds)), ..JoinRequest::new(1, 4) });
    app.update();
    app.update();

    // First open: hidden until measured and scaled.
    let (_, _, vis) = join_screen(&mut app).expect("join screen shown");
    assert_eq!(vis, Visibility::Hidden);
    // A change before the first measurement (the Switch Pro joins) redraws it still hidden.
    tap(&mut app, sp, GamepadButton::East);
    let (_, _, vis) = join_screen(&mut app).unwrap();
    assert_eq!(vis, Visibility::Hidden, "a redraw before the first fit must not show the panel at full size");
    // As fit-to-screen would do once measured (four columns are wider than 1080p).
    {
        let world = app.world_mut();
        let mut q = world.query_filtered::<(&mut UiTransform, &mut Visibility), With<couch_core::ui::FitToScreen>>();
        let (mut t, mut v) = q.single_mut(world).unwrap();
        t.scale = Vec2::splat(0.8);
        *v = Visibility::Inherited;
    }

    // A second Switch Pro that hasn't joined: B (Back) and Left change nothing, so no redraw.
    let other = switch_pro(&mut app);
    let (root, ..) = join_screen(&mut app).unwrap();
    tap(&mut app, other, GamepadButton::South);
    tap(&mut app, other, GamepadButton::DPadLeft);
    let (same_root, ..) = join_screen(&mut app).unwrap();
    assert_eq!(same_root, root, "a press that changes nothing must not redraw the join screen");

    // A (Confirm) moves the joined Switch Pro to a side: redrawn, already at the scale on
    // screen and visible.
    tap(&mut app, sp, GamepadButton::East);
    let (new_root, scale, vis) = join_screen(&mut app).unwrap();
    assert_ne!(new_root, root);
    assert_eq!(scale, Vec2::splat(0.8));
    assert_eq!(vis, Visibility::Inherited);
    let state = app.world().resource::<couch_core::join::JoinState>();
    assert_eq!(state.entries.len(), 2);
}

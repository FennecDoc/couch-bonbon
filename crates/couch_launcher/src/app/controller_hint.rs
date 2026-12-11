//! A calm line in the launcher when no controller is connected, or when the connected
//! ones send nothing (Phase 6, item B). Common cause on Windows: a Switch Pro Controller
//! plugged in by USB needs a start-up signal that usually only Steam sends; over Bluetooth
//! it works. The line also says the keyboard works (D-031), so nobody is stuck.

use bevy::{input::gamepad::GamepadConnectionEvent, prelude::*};
use couch_core::{Comfort, CouchInput, prelude::*, ui::text};

/// How long connected controllers may stay silent before the hint shows.
pub const SILENT_SECS: f32 = 15.0;
/// With no controller at all, wait this long (controllers announce themselves at start-up).
pub const NONE_SECS: f32 = 2.0;
/// Stick movement that counts as "the controller answered".
const STICK_MOVED: f32 = 0.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    NoController,
    NotResponding,
}

/// Which hint to show, if any. `since_change` counts from start or from the last
/// controller connecting or disconnecting; `answered` is whether any controller sent input
/// since then.
pub fn hint_for(pads: usize, answered: bool, since_change: f32) -> Option<Hint> {
    if pads == 0 {
        (since_change >= NONE_SECS).then_some(Hint::NoController)
    } else if !answered && since_change >= SILENT_SECS {
        Some(Hint::NotResponding)
    } else {
        None
    }
}

pub fn hint_text(hint: Hint, keyboard: bool) -> String {
    let first = match hint {
        Hint::NoController => "No controller connected.",
        Hint::NotResponding => {
            "Controller not responding? A Switch Pro Controller may not work by USB cable on Windows — try Bluetooth."
        }
    };
    if keyboard { format!("{first} The keyboard works too: arrows and Enter.") } else { first.to_string() }
}

pub struct ControllerHintPlugin;

impl Plugin for ControllerHintPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HintState>().add_systems(Update, update_hint);
    }
}

#[derive(Resource, Default)]
struct HintState {
    since_change: f32,
    answered: bool,
    shown: Option<Hint>,
}

#[derive(Component)]
struct HintText;

/// The hint line, placed by the library screen above its "Library" row (rebuilt with it).
pub fn hint_node() -> impl Bundle {
    (
        Node {
            display: Display::None,
            margin: UiRect { left: px(96), right: px(96), bottom: px(6), ..default() },
            ..default()
        },
        Pickable::IGNORE,
        HintText,
        text("", theme::FONT_BODY, Color::srgb(1.0, 0.78, 0.45)),
    )
}

fn update_hint(
    time: Res<Time<Real>>,
    pads: Query<&Gamepad>,
    mut connections: MessageReader<GamepadConnectionEvent>,
    input: Res<CouchInput>,
    comfort: Res<Comfort>,
    mut state: ResMut<HintState>,
    mut shown: Query<(&mut Text, &mut Node), With<HintText>>,
    rebuilt: Query<(), Added<HintText>>,
) {
    // A reconnect during a game, or the game itself, restarts the wait: the hint must
    // not appear the moment the launcher comes back.
    let reconnected = connections.read().count() > 0;
    if reconnected {
        state.answered = false;
    }
    if reconnected || input.suspended() {
        state.since_change = 0.0;
    } else {
        state.since_change += time.delta_secs();
    }
    let active = pads.iter().any(|p| {
        p.get_pressed().next().is_some()
            || p.get_just_pressed().next().is_some()
            || p.left_stick().length() > STICK_MOVED
            || p.right_stick().length() > STICK_MOVED
    });
    if active {
        state.answered = true;
    }
    // Nothing to say while a game is in front.
    let hint = if input.suspended() { None } else { hint_for(pads.iter().count(), state.answered, state.since_change) };
    if hint == state.shown && rebuilt.is_empty() {
        return;
    }
    if let Some(h) = hint
        && hint != state.shown
    {
        info!("controller hint: {h:?} ({} controller(s) connected)", pads.iter().count());
    }
    state.shown = hint;
    for (mut t, mut node) in &mut shown {
        if let Some(h) = hint {
            t.0 = hint_text(h, comfort.settings.input.keyboard);
            node.display = Display::Flex;
        } else {
            node.display = Display::None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_controller_shows_after_a_short_grace() {
        assert_eq!(hint_for(0, false, 0.5), None, "controllers are still announcing themselves");
        assert_eq!(hint_for(0, false, NONE_SECS), Some(Hint::NoController));
    }

    #[test]
    fn a_silent_controller_shows_the_hint_and_any_input_hides_it() {
        assert_eq!(hint_for(1, false, SILENT_SECS - 1.0), None);
        assert_eq!(hint_for(2, false, SILENT_SECS), Some(Hint::NotResponding));
        assert_eq!(hint_for(2, true, 600.0), None, "a controller answered");
    }

    #[test]
    fn the_text_mentions_the_keyboard_only_when_it_is_on() {
        let on = hint_text(Hint::NotResponding, true);
        assert!(on.contains("Bluetooth") && on.contains("keyboard"));
        assert!(!on.contains("only works"), "USB works with Steam running, so don't say 'only'");
        assert!(!hint_text(Hint::NoController, false).contains("keyboard"));
    }
}

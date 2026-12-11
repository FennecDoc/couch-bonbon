//! Development-only scripted input for headless screenshots (debug builds only).
//!
//! - `COUCH_FAKE_PADS=playstation,nintendo` connects simulated controllers at startup
//!   (DualSense / Switch Pro / `generic`), indexed from 0 in that order.
//! - `COUCH_SCRIPT="1.0 0 tap South; 2.0 1 press DPadLeft; 2.2 1 release DPadLeft; 3 0 axis LeftStickX 0.8"`
//!   sends button and axis changes at the given seconds since startup. `tap` releases
//!   after 0.1 s. Names are Bevy's `GamepadButton` / `GamepadAxis` variants.
//!   `4.0 1 disconnect` unplugs controller 1 (to test reconnecting).
//!
//! Events go through Bevy's real gamepad pipeline, exactly like `bevy_gilrs` delivers them.

use bevy::{
    input::gamepad::{
        GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent,
        RawGamepadEvent,
    },
    prelude::*,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Button(GamepadButton, f32),
    Axis(GamepadAxis, f32),
    Disconnect,
}

#[derive(Resource, Default)]
struct Script {
    pads: Vec<Entity>,
    pending_pads: Vec<(String, u16, u16)>,
    steps: Vec<(f32, usize, Op)>,
    next: usize,
}

pub(crate) struct ScriptPlugin;

impl Plugin for ScriptPlugin {
    fn build(&self, app: &mut App) {
        let pads = std::env::var("COUCH_FAKE_PADS").unwrap_or_default();
        let script = std::env::var("COUCH_SCRIPT").unwrap_or_default();
        if pads.is_empty() && script.is_empty() {
            return;
        }
        let pending_pads = pads
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|kind| match kind {
                "playstation" | "dualsense" => ("DualSense Wireless Controller".to_string(), 0x054C, 0x0CE6),
                "nintendo" | "switch" => ("Pro Controller".to_string(), 0x057E, 0x2009),
                _ => ("Generic Gamepad".to_string(), 0x045E, 0x0B12),
            })
            .collect();
        let steps = match parse(&script) {
            Ok(s) => s,
            Err(e) => {
                error!("COUCH_SCRIPT: {e}");
                Vec::new()
            }
        };
        warn!("development input script active ({} fake pads, {} steps)", pads.split(',').count(), steps.len());
        app.insert_resource(Script { pending_pads, steps, ..default() }).add_systems(First, run_script);
    }
}

fn button_named(name: &str) -> Option<GamepadButton> {
    use GamepadButton::*;
    Some(match name {
        "South" => South,
        "East" => East,
        "North" => North,
        "West" => West,
        "Start" => Start,
        "Select" => Select,
        "LeftTrigger" => LeftTrigger,
        "RightTrigger" => RightTrigger,
        "LeftTrigger2" => LeftTrigger2,
        "RightTrigger2" => RightTrigger2,
        "DPadUp" => DPadUp,
        "DPadDown" => DPadDown,
        "DPadLeft" => DPadLeft,
        "DPadRight" => DPadRight,
        _ => return None,
    })
}

fn axis_named(name: &str) -> Option<GamepadAxis> {
    use GamepadAxis::*;
    Some(match name {
        "LeftStickX" => LeftStickX,
        "LeftStickY" => LeftStickY,
        "RightStickX" => RightStickX,
        "RightStickY" => RightStickY,
        _ => return None,
    })
}

fn parse(script: &str) -> Result<Vec<(f32, usize, Op)>, String> {
    let mut steps = Vec::new();
    for part in script.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let w: Vec<&str> = part.split_whitespace().collect();
        let bad = || format!("cannot parse `{part}`");
        let t: f32 = w.first().and_then(|v| v.parse().ok()).ok_or_else(bad)?;
        let pad: usize = w.get(1).and_then(|v| v.parse().ok()).ok_or_else(bad)?;
        match (w.get(2).copied(), w.get(3).copied()) {
            (Some("tap"), Some(b)) => {
                let b = button_named(b).ok_or_else(bad)?;
                steps.push((t, pad, Op::Button(b, 1.0)));
                steps.push((t + 0.1, pad, Op::Button(b, 0.0)));
            }
            (Some("press"), Some(b)) => steps.push((t, pad, Op::Button(button_named(b).ok_or_else(bad)?, 1.0))),
            (Some("release"), Some(b)) => steps.push((t, pad, Op::Button(button_named(b).ok_or_else(bad)?, 0.0))),
            (Some("disconnect"), None) => steps.push((t, pad, Op::Disconnect)),
            (Some("axis"), Some(a)) => {
                let v: f32 = w.get(4).and_then(|v| v.parse().ok()).ok_or_else(bad)?;
                steps.push((t, pad, Op::Axis(axis_named(a).ok_or_else(bad)?, v)));
            }
            _ => return Err(bad()),
        }
    }
    steps.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(steps)
}

fn run_script(
    mut commands: Commands,
    mut script: ResMut<Script>,
    time: Res<Time<Real>>,
    mut raw: MessageWriter<RawGamepadEvent>,
    mut conn: MessageWriter<GamepadConnectionEvent>,
) {
    let script = &mut *script;
    for (name, vendor, product) in script.pending_pads.drain(..) {
        let pad = commands.spawn_empty().id();
        let ev = GamepadConnectionEvent::new(
            pad,
            GamepadConnection::Connected { name, vendor_id: Some(vendor), product_id: Some(product) },
        );
        raw.write(RawGamepadEvent::Connection(ev.clone()));
        conn.write(ev);
        script.pads.push(pad);
    }
    let now = time.elapsed_secs();
    while let Some(&(t, pad, op)) = script.steps.get(script.next) {
        if t > now {
            break;
        }
        script.next += 1;
        let Some(&entity) = script.pads.get(pad) else { continue };
        raw.write(match op {
            Op::Button(b, v) => RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(entity, b, v)),
            Op::Axis(a, v) => RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(entity, a, v)),
            Op::Disconnect => {
                let ev = GamepadConnectionEvent::new(entity, GamepadConnection::Disconnected);
                conn.write(ev.clone());
                RawGamepadEvent::Connection(ev)
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_steps_in_time_order() {
        let s = parse("2 1 axis LeftStickX 0.5; 1.0 0 tap South").unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s[0], (1.0, 0, Op::Button(GamepadButton::South, 1.0)));
        assert_eq!(s[1].2, Op::Button(GamepadButton::South, 0.0));
        assert_eq!(s[2], (2.0, 1, Op::Axis(GamepadAxis::LeftStickX, 0.5)));
        assert_eq!(parse("3 1 disconnect").unwrap(), vec![(3.0, 1, Op::Disconnect)]);
        assert!(parse("1 0 tap Nope").is_err());
        assert!(parse("x 0 tap South").is_err());
    }
}

//! Controller normalisation: positional [`CouchAction`]s from any gamepad, controller
//! family detection for glyphs, radial deadzones, and navigation repeat.
//!
//! Buttons are positional (D-008) except on Switch Pro controllers (D-036): Confirm is the
//! bottom face button (Cross on DualSense, A on Xbox-style pads) and Back the right one,
//! but a Switch Pro confirms with A (right) and goes back with B (bottom), as on a Switch.

use bevy::{
    input::gamepad::{GamepadAxisChangedEvent, GamepadConnection, GamepadConnectionEvent},
    math::CompassOctant,
    platform::collections::{HashMap, HashSet},
    prelude::*,
};
use couch_contract::{GlyphStyle, ResponseCurve};

use crate::settings::Comfort;

/// Platform-wide logical actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CouchAction {
    /// Bottom face button (A, the right face button, on a Switch Pro).
    Confirm,
    /// Right face button (B, the bottom face button, on a Switch Pro).
    Back,
    /// Left face button.
    Alt,
    /// Top face button.
    Extra,
    /// Start / Options / +.
    Pause,
    /// Select / Create / −.
    Select,
    /// Left shoulder.
    TabLeft,
    /// Right shoulder.
    TabRight,
}

impl CouchAction {
    pub const ALL: [CouchAction; 8] = [
        CouchAction::Confirm,
        CouchAction::Back,
        CouchAction::Alt,
        CouchAction::Extra,
        CouchAction::Pause,
        CouchAction::Select,
        CouchAction::TabLeft,
        CouchAction::TabRight,
    ];

    /// The button bound to this action on a controller of `family` (the controller's own
    /// family, never the button-label setting).
    pub fn gamepad_button(self, family: ControllerFamily) -> GamepadButton {
        match self {
            CouchAction::Confirm if family == ControllerFamily::Nintendo => GamepadButton::East,
            CouchAction::Back if family == ControllerFamily::Nintendo => GamepadButton::South,
            CouchAction::Confirm => GamepadButton::South,
            CouchAction::Back => GamepadButton::East,
            CouchAction::Alt => GamepadButton::West,
            CouchAction::Extra => GamepadButton::North,
            CouchAction::Pause => GamepadButton::Start,
            CouchAction::Select => GamepadButton::Select,
            CouchAction::TabLeft => GamepadButton::LeftTrigger,
            CouchAction::TabRight => GamepadButton::RightTrigger,
        }
    }

    /// Keyboard backup keys (D-031; `[input] keyboard`).
    fn keys(self) -> &'static [KeyCode] {
        match self {
            CouchAction::Confirm => &[KeyCode::Enter, KeyCode::Space],
            CouchAction::Back => &[KeyCode::Backspace],
            CouchAction::Alt => &[KeyCode::KeyX],
            CouchAction::Extra => &[KeyCode::KeyY],
            CouchAction::Pause => &[KeyCode::Escape, KeyCode::KeyP],
            CouchAction::Select => &[KeyCode::Tab],
            CouchAction::TabLeft => &[KeyCode::KeyQ],
            CouchAction::TabRight => &[KeyCode::KeyE],
        }
    }
}

/// Which family of button labels to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ControllerFamily {
    PlayStation,
    Nintendo,
    #[default]
    Generic,
}

pub const SONY_VENDOR_ID: u16 = 0x054C;
pub const NINTENDO_VENDOR_ID: u16 = 0x057E;

/// Detect the controller family from USB vendor id, falling back to the device name
/// (some backends do not report ids).
pub fn detect_family(vendor_id: Option<u16>, name: &str) -> ControllerFamily {
    match vendor_id {
        Some(SONY_VENDOR_ID) => return ControllerFamily::PlayStation,
        Some(NINTENDO_VENDOR_ID) => return ControllerFamily::Nintendo,
        _ => {}
    }
    let n = name.to_ascii_lowercase();
    if ["dualsense", "dualshock", "playstation", "ps5", "ps4", "sony", "wireless controller"]
        .iter()
        .any(|k| n.contains(k))
    {
        ControllerFamily::PlayStation
    } else if ["nintendo", "switch", "joy-con"].iter().any(|k| n.contains(k)) || n.trim() == "pro controller" {
        // A bare "Pro Controller" is how Windows names a Switch Pro over Bluetooth; other
        // brands' "… Pro Controller" pads are not Nintendo layout.
        ControllerFamily::Nintendo
    } else {
        ControllerFamily::Generic
    }
}

/// Resolve the glyph family: a manual style setting wins over detection.
pub fn resolve_glyph_family(style: GlyphStyle, detected: ControllerFamily) -> ControllerFamily {
    match style {
        GlyphStyle::Auto => detected,
        GlyphStyle::PlayStation => ControllerFamily::PlayStation,
        GlyphStyle::Nintendo => ControllerFamily::Nintendo,
        GlyphStyle::Generic => ControllerFamily::Generic,
    }
}

/// Radial deadzone with response curve. Input magnitude <= `inner` maps to zero,
/// >= `outer` to one; direction is preserved.
pub fn apply_radial_deadzone(v: Vec2, inner: f32, outer: f32, curve: ResponseCurve) -> Vec2 {
    let m = v.length();
    if !m.is_finite() || m <= inner || outer <= inner {
        return Vec2::ZERO;
    }
    let t = ((m - inner) / (outer - inner)).clamp(0.0, 1.0);
    let t = match curve {
        ResponseCurve::Linear => t,
        ResponseCurve::Exponential => t * t,
    };
    v / m * t
}

/// Registers [`CouchInput`] and its update systems in [`crate::CouchSystems::Input`].
/// Added by `CouchCorePlugin`; usable on its own (with `InputPlugin` and a [`Comfort`]
/// resource) for headless tests.
pub struct CouchInputPlugin;

impl Plugin for CouchInputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CouchInput>()
            .init_resource::<GameplayGate>()
            .init_resource::<InputSuspension>()
            .configure_sets(PreUpdate, crate::CouchSystems::Input)
            .add_systems(
                PreUpdate,
                (track_pads, update_couch_input)
                    .chain()
                    .in_set(crate::CouchSystems::Input)
                    .after(bevy::input::InputSystems),
            );
    }
}

/// Information about a connected gamepad.
#[derive(Clone, Debug)]
pub struct PadInfo {
    pub entity: Entity,
    pub name: String,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
    pub family: ControllerFamily,
}

/// One input device a player can hold: a gamepad, or the keyboard (unless switched off).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PadId {
    Gamepad(Entity),
    /// The keyboard backup (D-031). Absent when `[input] keyboard = false`.
    Keyboard,
}

/// Per-device input for this frame, for games with several players.
#[derive(Clone, Debug, Default)]
pub struct PadState {
    just_pressed: HashSet<CouchAction>,
    pressed: HashSet<CouchAction>,
    /// Left stick (or D-pad / keys) after the comfort deadzone and curve.
    pub move_stick: Vec2,
    /// Right stick after the comfort deadzone and curve.
    pub look_stick: Vec2,
    pub family: ControllerFamily,
    nav: Option<CompassOctant>,
    nav_held: Option<CompassOctant>,
    nav_timer: f32,
    /// Actions held when gameplay input was gated; ignored until released.
    suppressed: HashSet<CouchAction>,
}

impl PadState {
    /// Any button pressed or stick pushed past the deadzone this frame.
    pub fn any_input(&self) -> bool {
        !self.pressed.is_empty()
            || !self.just_pressed.is_empty()
            || self.move_stick != Vec2::ZERO
            || self.look_stick != Vec2::ZERO
    }
    pub fn just_pressed(&self, action: CouchAction) -> bool {
        self.just_pressed.contains(&action)
    }
    pub fn pressed(&self, action: CouchAction) -> bool {
        self.pressed.contains(&action)
    }
    /// Navigation step from this device (initial press or hold-repeat).
    pub fn nav(&self) -> Option<CompassOctant> {
        self.nav
    }
    fn update_nav(&mut self, dir: Vec2, tap: Option<CompassOctant>, dt: f32) {
        self.nav = None;
        let held = to_octant(dir);
        if held.is_none()
            && let Some(t) = tap
        {
            // Pressed and released within one frame (slow frame): still one step.
            self.nav = Some(t);
            return;
        }
        if held != self.nav_held {
            self.nav_held = held;
            self.nav = held;
            self.nav_timer = NAV_INITIAL_DELAY;
        } else if held.is_some() {
            self.nav_timer -= dt;
            if self.nav_timer <= 0.0 {
                self.nav = held;
                self.nav_timer = NAV_REPEAT;
            }
        }
    }
}

/// Reasons gameplay input is blocked (menus, join and reconnect screens). While any is
/// set, [`CouchInput::player`] returns `None`, and buttons held at the time must be
/// released before they count again — so the Confirm that closes a menu never also
/// fires a game action.
#[derive(Resource, Default, Debug)]
pub struct GameplayGate(HashSet<&'static str>);

impl GameplayGate {
    pub fn set(&mut self, reason: &'static str, on: bool) {
        if on {
            self.0.insert(reason);
        } else {
            self.0.remove(reason);
        }
    }
    pub fn is_blocked(&self) -> bool {
        !self.0.is_empty()
    }
}

/// Reasons *all* input is switched off at the source: per-pad state, aggregate actions,
/// navigation, the menu chord and join screens all see nothing. The launcher sets this
/// while a game runs, because both processes read the same controllers.
///
/// When the last reason is cleared, input stays off until one frame in which nothing is
/// held, pressed or tapped (sticks centred too), so a button that was pressed in the game
/// — even pressed and released inside the frame of the return — never acts here.
#[derive(Resource, Default, Debug)]
pub struct InputSuspension {
    reasons: HashSet<&'static str>,
    awaiting_release: bool,
}

impl InputSuspension {
    pub fn set(&mut self, reason: &'static str, on: bool) {
        if on {
            self.reasons.insert(reason);
            self.awaiting_release = true;
        } else {
            self.reasons.remove(reason);
        }
    }
    /// Whether input is suspended, including the wait for a clean frame after resuming.
    pub fn is_suspended(&self) -> bool {
        !self.reasons.is_empty() || self.awaiting_release
    }
}

const NAV_THRESHOLD: f32 = 0.5;
const NAV_INITIAL_DELAY: f32 = 0.40;
const NAV_REPEAT: f32 = 0.11;

/// Normalised input for the current frame. Read this instead of raw gamepads for UI.
#[derive(Resource, Default, Debug)]
pub struct CouchInput {
    just_pressed: HashSet<CouchAction>,
    pressed: HashSet<CouchAction>,
    /// Navigation step fired this frame (initial press or hold-repeat).
    nav: Option<CompassOctant>,
    nav_held: Option<CompassOctant>,
    nav_timer: f32,
    /// Left stick of the active pad after deadzone/curve.
    pub move_stick: Vec2,
    /// Right stick of the active pad after deadzone/curve.
    pub look_stick: Vec2,
    /// Left stick of the active pad before the deadzone (for the deadzone visualiser).
    pub raw_move_stick: Vec2,
    /// Pad that most recently produced input.
    pub active_pad: Option<Entity>,
    pub detected_family: ControllerFamily,
    /// Family used for button prompts (manual override applied).
    pub glyph_family: ControllerFamily,
    pub pads: Vec<PadInfo>,
    /// Last raw button pressed, for diagnostics.
    pub last_raw: Option<String>,
    devices: HashMap<PadId, PadState>,
    /// For the log (Phase 6, D): connections seen this session, each button already
    /// logged per pad, and pads whose first stick movement has been logged.
    connections: u32,
    first_logged: HashSet<(Entity, GamepadButton)>,
    stick_logged: HashSet<Entity>,
    gated: bool,
    suspended: bool,
    menu_open_at_start: bool,
}

impl CouchInput {
    pub fn just_pressed(&self, action: CouchAction) -> bool {
        self.just_pressed.contains(&action)
    }
    pub fn pressed(&self, action: CouchAction) -> bool {
        self.pressed.contains(&action)
    }
    pub fn nav(&self) -> Option<CompassOctant> {
        self.nav
    }
    /// Consume an action so later systems this frame do not also react to it.
    pub fn consume(&mut self, action: CouchAction) {
        self.just_pressed.remove(&action);
    }
    pub fn consume_nav(&mut self) {
        self.nav = None;
    }
    /// Inject an action (tests, scripted demos).
    pub fn inject(&mut self, action: CouchAction) {
        self.just_pressed.insert(action);
    }
    pub fn inject_nav(&mut self, dir: CompassOctant) {
        self.nav = Some(dir);
    }

    /// Every connected device, in a stable order (gamepads, then the keyboard).
    pub fn pad_ids(&self) -> Vec<PadId> {
        let mut ids: Vec<PadId> = self.devices.keys().copied().collect();
        ids.sort();
        ids
    }

    /// Raw per-device input, ignoring the gameplay gate (for join/reconnect screens).
    pub fn device(&self, id: PadId) -> Option<&PadState> {
        self.devices.get(&id)
    }

    /// Per-device input for gameplay: `None` while menus, join or reconnect screens are up.
    pub fn player(&self, id: PadId) -> Option<&PadState> {
        if self.gated { None } else { self.devices.get(&id) }
    }

    /// Whether all input is suspended this frame ([`InputSuspension`]).
    pub fn suspended(&self) -> bool {
        self.suspended
    }

    /// Whether gameplay input is currently gated.
    pub fn gameplay_gated(&self) -> bool {
        self.gated
    }

    /// The pause menu was open when this frame's input was read. Screens outside the menu
    /// must ignore input on such frames: the button that closed the menu is still
    /// "just pressed" for the rest of the frame.
    pub fn menu_open_this_frame(&self) -> bool {
        self.menu_open_at_start
    }
}

/// A D-pad direction pressed this frame (even if already released again).
fn dpad_tap(pad: &Gamepad) -> Option<CompassOctant> {
    [
        (GamepadButton::DPadUp, CompassOctant::North),
        (GamepadButton::DPadDown, CompassOctant::South),
        (GamepadButton::DPadLeft, CompassOctant::West),
        (GamepadButton::DPadRight, CompassOctant::East),
    ]
    .into_iter()
    .find(|(b, _)| pad.just_pressed(*b))
    .map(|(_, d)| d)
}

/// An arrow (or WASD) key pressed this frame, even if already released again (a quick tap,
/// or a slow frame), as for the D-pad.
fn key_tap(keys: &ButtonInput<KeyCode>) -> Option<CompassOctant> {
    [
        (KeyCode::ArrowUp, KeyCode::KeyW, CompassOctant::North),
        (KeyCode::ArrowDown, KeyCode::KeyS, CompassOctant::South),
        (KeyCode::ArrowLeft, KeyCode::KeyA, CompassOctant::West),
        (KeyCode::ArrowRight, KeyCode::KeyD, CompassOctant::East),
    ]
    .into_iter()
    .find(|(a, b, _)| keys.just_pressed(*a) || keys.just_pressed(*b))
    .map(|(_, _, d)| d)
}

/// The furthest each pad's left stick went this frame, from its change events: a flick
/// out and back between two updates (a slow frame, or the launcher idling at ~30 updates
/// per second) leaves the stick centred, but still counts as one step, like a D-pad tap.
fn stick_peaks(events: &mut MessageReader<GamepadAxisChangedEvent>) -> HashMap<Entity, Vec2> {
    let mut peaks: HashMap<Entity, Vec2> = HashMap::default();
    for ev in events.read() {
        let peak = peaks.entry(ev.entity).or_default();
        match ev.axis {
            GamepadAxis::LeftStickX if ev.value.abs() > peak.x.abs() => peak.x = ev.value,
            GamepadAxis::LeftStickY if ev.value.abs() > peak.y.abs() => peak.y = ev.value,
            _ => {}
        }
    }
    peaks
}

fn to_octant(v: Vec2) -> Option<CompassOctant> {
    if v.length() < NAV_THRESHOLD {
        return None;
    }
    // 4-way navigation: pick the dominant axis.
    Some(if v.x.abs() > v.y.abs() {
        if v.x > 0.0 { CompassOctant::East } else { CompassOctant::West }
    } else if v.y > 0.0 {
        CompassOctant::North
    } else {
        CompassOctant::South
    })
}

pub(crate) fn track_pads(mut events: MessageReader<GamepadConnectionEvent>, mut input: ResMut<CouchInput>) {
    for ev in events.read() {
        match &ev.connection {
            GamepadConnection::Connected { name, vendor_id, product_id } => {
                let family = detect_family(*vendor_id, name);
                input.connections += 1;
                info!(
                    "gamepad connected: {name:?} vendor={:?} product={:?} family={family:?} (pad {}, connection #{} this session)",
                    vendor_id.map(|v| format!("{v:04x}")),
                    product_id.map(|v| format!("{v:04x}")),
                    ev.gamepad,
                    input.connections
                );
                input.pads.retain(|p| p.entity != ev.gamepad);
                input.pads.push(PadInfo {
                    entity: ev.gamepad,
                    name: name.clone(),
                    vendor_id: *vendor_id,
                    product_id: *product_id,
                    family,
                });
                if input.active_pad.is_none() {
                    input.active_pad = Some(ev.gamepad);
                    input.detected_family = family;
                }
            }
            GamepadConnection::Disconnected => {
                input.first_logged.retain(|(e, _)| *e != ev.gamepad);
                input.stick_logged.remove(&ev.gamepad);
                info!("gamepad disconnected: {}", ev.gamepad);
                input.pads.retain(|p| p.entity != ev.gamepad);
                if input.active_pad == Some(ev.gamepad) {
                    input.active_pad = input.pads.first().map(|p| p.entity);
                    input.detected_family = input.pads.first().map(|p| p.family).unwrap_or_default();
                }
            }
        }
    }
}

pub(crate) fn update_couch_input(
    mut input: ResMut<CouchInput>,
    gamepads: Query<(Entity, &Gamepad)>,
    keys: Res<ButtonInput<KeyCode>>,
    mut axis_events: MessageReader<GamepadAxisChangedEvent>,
    comfort: Res<Comfort>,
    time: Res<Time<Real>>,
    gate: Option<Res<GameplayGate>>,
    paused: Option<Res<crate::menu::CouchPaused>>,
    suspension: Option<ResMut<InputSuspension>>,
) {
    let input = &mut *input;
    input.just_pressed.clear();
    input.pressed.clear();
    input.nav = None;
    let dt = time.delta_secs();
    let menu_open = paused.is_some_and(|p| p.0);
    let gated = gate.is_some_and(|g| g.is_blocked()) || menu_open;
    input.gated = gated;
    input.menu_open_at_start = menu_open;

    let dz = &comfort.settings.input;
    let keyboard = dz.keyboard;
    let deadzone = |v: Vec2| apply_radial_deadzone(v, dz.inner_deadzone, dz.outer_deadzone, dz.response_curve);

    let peaks = stick_peaks(&mut axis_events);
    let stick_tap = |entity: Entity| peaks.get(&entity).and_then(|p| to_octant(deadzone(*p)));

    // Per-device state.
    let mut seen: HashSet<PadId> = HashSet::default();
    for (entity, pad) in &gamepads {
        let id = PadId::Gamepad(entity);
        seen.insert(id);
        let family = input.pads.iter().find(|p| p.entity == entity).map(|p| p.family).unwrap_or_default();
        let state = input.devices.entry(id).or_default();
        state.family = family;
        state.just_pressed.clear();
        state.pressed.clear();
        for action in CouchAction::ALL {
            let b = action.gamepad_button(family);
            if pad.just_pressed(b) {
                state.just_pressed.insert(action);
            }
            if pad.pressed(b) {
                state.pressed.insert(action);
            }
        }
        let stick = |x, y| Vec2::new(pad.get_unclamped(x).unwrap_or(0.0), pad.get_unclamped(y).unwrap_or(0.0));
        state.move_stick = deadzone(stick(GamepadAxis::LeftStickX, GamepadAxis::LeftStickY));
        state.look_stick = deadzone(stick(GamepadAxis::RightStickX, GamepadAxis::RightStickY));
        let dpad = pad.dpad();
        if dpad != Vec2::ZERO {
            state.move_stick = dpad.normalize_or_zero();
        }
        // A flick counts only from a centred stick: letting go of a held stick springs
        // back through middle values, which is not a new step.
        let flick = stick_tap(entity).filter(|_| state.nav_held.is_none());
        let tap = dpad_tap(pad).or(flick);
        state.update_nav(state.move_stick, tap, dt);
    }
    if keyboard {
        let state = input.devices.entry(PadId::Keyboard).or_default();
        seen.insert(PadId::Keyboard);
        state.family = ControllerFamily::Generic;
        state.just_pressed.clear();
        state.pressed.clear();
        for action in CouchAction::ALL {
            if action.keys().iter().any(|k| keys.just_pressed(*k)) {
                state.just_pressed.insert(action);
            }
            if action.keys().iter().any(|k| keys.pressed(*k)) {
                state.pressed.insert(action);
            }
        }
        let k = |a: KeyCode, b: KeyCode| (keys.pressed(a) || keys.pressed(b)) as i32 as f32;
        state.move_stick = Vec2::new(
            k(KeyCode::ArrowRight, KeyCode::KeyD) - k(KeyCode::ArrowLeft, KeyCode::KeyA),
            k(KeyCode::ArrowUp, KeyCode::KeyW) - k(KeyCode::ArrowDown, KeyCode::KeyS),
        )
        .normalize_or_zero();
        state.look_stick = Vec2::ZERO;
        state.update_nav(state.move_stick, key_tap(&keys), dt);
    }
    input.devices.retain(|id, _| seen.contains(id));
    for state in input.devices.values_mut() {
        if gated {
            // Remember what is held so it does not fire when the gate opens.
            state.suppressed.extend(state.pressed.iter().copied());
        } else {
            let pressed = state.pressed.clone();
            state.suppressed.retain(|a| pressed.contains(a));
            for a in state.suppressed.clone() {
                state.just_pressed.remove(&a);
                state.pressed.remove(&a);
            }
        }
    }

    // The pad that pressed anything this frame becomes active.
    for (entity, pad) in &gamepads {
        for button in pad.get_just_pressed() {
            if input.first_logged.insert((entity, *button)) {
                info!("first {button:?} from pad {entity}");
            }
        }
        if !input.stick_logged.contains(&entity) {
            let (l, r) = (pad.left_stick(), pad.right_stick());
            if l.length() > 0.5 || r.length() > 0.5 {
                input.stick_logged.insert(entity);
                info!(
                    "first stick movement from pad {entity}: left ({:.2}, {:.2}) right ({:.2}, {:.2})",
                    l.x, l.y, r.x, r.y
                );
            }
        }
        if let Some(button) = pad.get_just_pressed().next() {
            input.last_raw = Some(format!("{button:?}"));
            if input.active_pad != Some(entity) {
                input.active_pad = Some(entity);
                if let Some(info) = input.pads.iter().find(|p| p.entity == entity) {
                    input.detected_family = info.family;
                }
            }
        }
    }

    let mut dir_vec = Vec2::ZERO;
    let mut tap = None;
    let mut flick = None;
    for (entity, pad) in &gamepads {
        tap = tap.or(dpad_tap(pad));
        flick = flick.or_else(|| stick_tap(entity));
        let family = input.pads.iter().find(|p| p.entity == entity).map(|p| p.family).unwrap_or_default();
        for action in CouchAction::ALL {
            let b = action.gamepad_button(family);
            if pad.just_pressed(b) {
                input.just_pressed.insert(action);
            }
            if pad.pressed(b) {
                input.pressed.insert(action);
            }
        }
        let stick = apply_radial_deadzone(
            Vec2::new(
                pad.get_unclamped(GamepadAxis::LeftStickX).unwrap_or(0.0),
                pad.get_unclamped(GamepadAxis::LeftStickY).unwrap_or(0.0),
            ),
            dz.inner_deadzone,
            dz.outer_deadzone,
            dz.response_curve,
        );
        let dpad = pad.dpad();
        let combined = if dpad != Vec2::ZERO { dpad } else { stick };
        if combined.length() > dir_vec.length() {
            dir_vec = combined;
        }
        if Some(entity) == input.active_pad {
            input.raw_move_stick = Vec2::new(
                pad.get_unclamped(GamepadAxis::LeftStickX).unwrap_or(0.0),
                pad.get_unclamped(GamepadAxis::LeftStickY).unwrap_or(0.0),
            );
            input.move_stick = stick;
            input.look_stick = apply_radial_deadzone(
                Vec2::new(
                    pad.get_unclamped(GamepadAxis::RightStickX).unwrap_or(0.0),
                    pad.get_unclamped(GamepadAxis::RightStickY).unwrap_or(0.0),
                ),
                dz.inner_deadzone,
                dz.outer_deadzone,
                dz.response_curve,
            );
        }
    }
    if input.active_pad.is_none() {
        input.raw_move_stick = Vec2::ZERO;
        input.move_stick = Vec2::ZERO;
        input.look_stick = Vec2::ZERO;
    }

    // Keyboard backup (D-031).
    if keyboard {
        for action in CouchAction::ALL {
            if action.keys().iter().any(|k| keys.just_pressed(*k)) {
                input.just_pressed.insert(action);
                input.last_raw = Some(format!("keyboard {action:?}"));
            }
            if action.keys().iter().any(|k| keys.pressed(*k)) {
                input.pressed.insert(action);
            }
        }
        let k = |a: KeyCode, b: KeyCode| (keys.pressed(a) || keys.pressed(b)) as i32 as f32;
        let kv = Vec2::new(
            k(KeyCode::ArrowRight, KeyCode::KeyD) - k(KeyCode::ArrowLeft, KeyCode::KeyA),
            k(KeyCode::ArrowUp, KeyCode::KeyW) - k(KeyCode::ArrowDown, KeyCode::KeyS),
        );
        if kv != Vec2::ZERO {
            dir_vec = kv;
        }
        tap = tap.or(key_tap(&keys));
    }

    // A flick counts only from a centred stick (see the per-pad state).
    if input.nav_held.is_none() {
        tap = tap.or(flick);
    }

    // Navigation with hold-to-repeat.
    let held = to_octant(dir_vec);
    if held.is_none() && tap.is_some() {
        input.nav = tap;
    } else if held != input.nav_held {
        input.nav_held = held;
        input.nav = held;
        input.nav_timer = NAV_INITIAL_DELAY;
    } else if held.is_some() {
        input.nav_timer -= dt;
        if input.nav_timer <= 0.0 {
            input.nav = held;
            input.nav_timer = NAV_REPEAT;
        }
    }

    input.glyph_family = resolve_glyph_family(dz.glyph_style, input.detected_family);

    // Suspension (launcher waiting for a game): blank everything this frame.
    input.suspended = false;
    if let Some(mut suspension) = suspension
        && suspension.is_suspended()
    {
        if suspension.reasons.is_empty() {
            let anything_down = !input.just_pressed.is_empty()
                || !input.pressed.is_empty()
                || tap.is_some()
                || held.is_some()
                || gamepads
                    .iter()
                    .any(|(_, p)| p.get_pressed().next().is_some() || p.get_just_pressed().next().is_some());
            let anything_down = anything_down
                || (keyboard && (keys.get_pressed().next().is_some() || keys.get_just_pressed().next().is_some()));
            if !anything_down {
                // This clean frame still reports nothing; input is live from the next one.
                suspension.awaiting_release = false;
            }
        }
        input.suspended = true;
        input.just_pressed.clear();
        input.pressed.clear();
        input.nav = None;
        input.move_stick = Vec2::ZERO;
        input.look_stick = Vec2::ZERO;
        input.raw_move_stick = Vec2::ZERO;
        for state in input.devices.values_mut() {
            state.just_pressed.clear();
            state.pressed.clear();
            state.suppressed.clear();
            state.nav = None;
            state.move_stick = Vec2::ZERO;
            state.look_stick = Vec2::ZERO;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_from_vendor_and_name() {
        assert_eq!(detect_family(Some(0x054C), ""), ControllerFamily::PlayStation);
        assert_eq!(detect_family(Some(0x057E), ""), ControllerFamily::Nintendo);
        assert_eq!(detect_family(None, "DualSense Wireless Controller"), ControllerFamily::PlayStation);
        assert_eq!(detect_family(None, "Nintendo Switch Pro Controller"), ControllerFamily::Nintendo);
        assert_eq!(detect_family(Some(0x045E), "Xbox Controller"), ControllerFamily::Generic);
        assert_eq!(detect_family(None, ""), ControllerFamily::Generic);
    }

    #[test]
    fn manual_glyph_style_overrides_detection() {
        assert_eq!(resolve_glyph_family(GlyphStyle::Auto, ControllerFamily::Nintendo), ControllerFamily::Nintendo);
        assert_eq!(
            resolve_glyph_family(GlyphStyle::PlayStation, ControllerFamily::Nintendo),
            ControllerFamily::PlayStation
        );
    }

    #[test]
    fn radial_deadzone() {
        let lin = ResponseCurve::Linear;
        assert_eq!(apply_radial_deadzone(Vec2::new(0.1, 0.0), 0.15, 0.95, lin), Vec2::ZERO);
        let full = apply_radial_deadzone(Vec2::new(0.0, 1.0), 0.15, 0.95, lin);
        assert!((full.length() - 1.0).abs() < 1e-6);
        let mid = apply_radial_deadzone(Vec2::new(0.55, 0.0), 0.15, 0.95, lin);
        assert!((mid.x - 0.5).abs() < 1e-5);
        let exp = apply_radial_deadzone(Vec2::new(0.55, 0.0), 0.15, 0.95, ResponseCurve::Exponential);
        assert!((exp.x - 0.25).abs() < 1e-5);
        // Direction preserved for diagonals.
        let d = apply_radial_deadzone(Vec2::new(0.6, 0.6), 0.1, 0.9, lin);
        assert!((d.x - d.y).abs() < 1e-6);
        assert_eq!(apply_radial_deadzone(Vec2::NAN, 0.1, 0.9, lin), Vec2::ZERO);
    }

    #[test]
    fn octant_is_four_way() {
        assert_eq!(to_octant(Vec2::new(0.9, 0.3)), Some(CompassOctant::East));
        assert_eq!(to_octant(Vec2::new(-0.2, -0.8)), Some(CompassOctant::South));
        assert_eq!(to_octant(Vec2::new(0.1, 0.1)), None);
    }
}

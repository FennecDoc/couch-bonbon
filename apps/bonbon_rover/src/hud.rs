//! Title screen, in-game HUD (scores, timer, countdown) and results — 10-foot sizes.

use bevy::prelude::*;
use couch_core::{
    join::{PlayerSlots, device_label, player_color},
    prelude::*,
    ui::{FitToScreen, bold_text, hint_bar, text},
};

use crate::game::{AppState, Round, SavedRecords};
use crate::sim;

const BIG: f32 = 120.0;

// ---------------------------------------------------------------------------------------
// Title

pub fn spawn_title(mut commands: Commands, fonts: Res<CouchFonts>, records: Res<SavedRecords>) {
    let best = records.0.best_solo;
    commands.spawn((
        DespawnOnExit(AppState::Title),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            row_gap: px(26),
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.02, 0.06, 0.35)),
        Children::spawn((
            Spawn(bold_text("Bonbon Rover", BIG, Color::srgb(1.0, 0.78, 0.42), &fonts)),
            Spawn(text("Scoop up glowing bonbons — solo or with a friend.", theme::FONT_BODY + 4.0, theme::TEXT)),
            Spawn((Node { height: px(30), ..default() },)),
            Spawn(hint_bar(&[(CouchAction::Confirm, "Play"), (CouchAction::Pause, "Settings")])),
            SpawnIter(
                (best > 0)
                    .then(|| text(format!("Best solo score: {best}"), theme::FONT_BODY, theme::TEXT_DIM))
                    .into_iter(),
            ),
        )),
    ));
}

// ---------------------------------------------------------------------------------------
// HUD

#[derive(Component)]
pub struct HudRoot;

#[derive(Component)]
pub struct ScoreText(pub usize);

#[derive(Component)]
pub struct TimerText;

#[derive(Component)]
pub struct CountdownText;

/// The in-game "Boost / Pause" prompts. The HUD is hidden on the results screen, which
/// repeats the scores.
#[derive(Component)]
pub struct GameplayHints;

pub fn show_gameplay_hints(
    state: Res<State<AppState>>,
    mut q: Query<&mut Visibility, Or<(With<GameplayHints>, With<HudRoot>)>>,
) {
    // Development only: `BONBON_PHOTO=1` hides the HUD for package artwork.
    let photo = cfg!(debug_assertions) && std::env::var("BONBON_PHOTO").is_ok_and(|v| v == "1");
    for mut vis in &mut q {
        let hide = photo || *state.get() == AppState::Results;
        vis.set_if_neq(if hide { Visibility::Hidden } else { Visibility::Inherited });
    }
}

pub fn spawn_hud(
    mut commands: Commands,
    fonts: Res<CouchFonts>,
    slots: Res<PlayerSlots>,
    input: Res<CouchInput>,
    old: Query<Entity, With<HudRoot>>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    let chips: Vec<_> = slots
        .players()
        .map(|(slot, pad)| {
            let family = input.device(pad).map(|d| d.family).unwrap_or_default();
            let color = player_color(slot);
            (
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(px(26), px(14)),
                    border: UiRect::all(px(4)),
                    border_radius: BorderRadius::all(px(20)),
                    min_width: px(240),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.06, 0.09, 0.82)),
                BorderColor::all(color),
                Children::spawn((
                    Spawn((
                        Node { column_gap: px(10), align_items: AlignItems::Center, ..default() },
                        Children::spawn((
                            Spawn(bold_text(format!("P{}", slot + 1), theme::FONT_BODY, color, &fonts)),
                            Spawn(text(device_label(pad, family), theme::FONT_MIN, theme::TEXT_DIM)),
                        )),
                    )),
                    Spawn((ScoreText(slot), bold_text("0", 72.0, theme::TEXT, &fonts))),
                )),
            )
        })
        .collect();
    let mut chips = chips.into_iter();
    let left = chips.next();
    let right = chips.next();

    commands.spawn((
        HudRoot,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            padding: UiRect::all(px(36)),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn((
                Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::FlexStart, ..default() },
                Children::spawn((
                    SpawnIter(left.into_iter()),
                    Spawn((
                        Node {
                            padding: UiRect::axes(px(30), px(10)),
                            border_radius: BorderRadius::all(px(18)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.05, 0.06, 0.09, 0.82)),
                        Children::spawn(Spawn((TimerText, bold_text("1:30", 64.0, theme::TEXT, &fonts)))),
                    )),
                    // Keep the timer centred in single-player.
                    Spawn((
                        Node { min_width: px(240), justify_content: JustifyContent::FlexEnd, ..default() },
                        Children::spawn(SpawnIter(right.into_iter())),
                    )),
                )),
            )),
            Spawn((
                Node {
                    flex_grow: 1.0,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                Children::spawn(Spawn((CountdownText, bold_text("", 200.0, theme::ACCENT, &fonts)))),
            )),
            Spawn((
                GameplayHints,
                Node { justify_content: JustifyContent::Center, ..default() },
                Children::spawn(Spawn(hint_bar(&[(CouchAction::Confirm, "Boost"), (CouchAction::Pause, "Pause")]))),
            )),
        )),
    ));
}

pub fn despawn_hud(mut commands: Commands, hud: Query<Entity, With<HudRoot>>) {
    for e in &hud {
        commands.entity(e).despawn();
    }
}

pub fn update_hud(
    round: Option<Res<Round>>,
    state: Res<State<AppState>>,
    time: Res<Time>,
    mut scores: Query<(&ScoreText, &mut Text), (Without<TimerText>, Without<CountdownText>)>,
    mut timer: Query<(&mut Text, &mut TextColor), (With<TimerText>, Without<ScoreText>, Without<CountdownText>)>,
    mut countdown: Query<&mut Text, (With<CountdownText>, Without<ScoreText>, Without<TimerText>)>,
) {
    let Some(round) = round else { return };
    for (s, mut t) in &mut scores {
        let v = round.scores.get(s.0).copied().unwrap_or(0).to_string();
        if t.0 != v {
            t.0 = v;
        }
    }
    if let Ok((mut t, mut c)) = timer.single_mut() {
        let secs = round.time_left.ceil() as u32;
        let v = format!("{}:{:02}", secs / 60, secs % 60);
        if t.0 != v {
            t.0 = v;
        }
        // Last ten seconds: gently pulse the timer colour (no flashing).
        c.0 = if round.time_left <= 10.0 && *state.get() == AppState::Playing {
            let p = (time.elapsed_secs() * 3.0).sin() * 0.5 + 0.5;
            theme::TEXT.mix(&theme::ACCENT, p)
        } else {
            theme::TEXT
        };
    }
    if let Ok(mut t) = countdown.single_mut() {
        let v = match state.get() {
            AppState::Countdown => (round.countdown.ceil() as u32).max(1).to_string(),
            AppState::Playing if round.time_left > round.round_secs - 0.8 => "GO!".to_string(),
            _ => String::new(),
        };
        if t.0 != v {
            t.0 = v;
        }
    }
}

// ---------------------------------------------------------------------------------------
// Results

pub fn spawn_results(
    mut commands: Commands,
    fonts: Res<CouchFonts>,
    round: Res<Round>,
    slots: Res<PlayerSlots>,
    records: Res<SavedRecords>,
) {
    let players: Vec<(usize, PadId)> = slots.players().collect();
    let scores: Vec<u32> = players.iter().map(|(s, _)| round.scores[*s]).collect();
    let (headline, color) = if players.len() == 1 {
        if round.new_best {
            ("New best score!".to_string(), theme::ACCENT)
        } else {
            ("Time's up!".to_string(), theme::TEXT)
        }
    } else {
        match sim::winner(&scores) {
            Some(i) => (format!("Player {} wins!", players[i].0 + 1), player_color(players[i].0)),
            None => ("It's a draw!".to_string(), theme::TEXT),
        }
    };
    let rows: Vec<_> = players
        .iter()
        .zip(&scores)
        .map(|((slot, _), score)| {
            (
                Node { column_gap: px(30), align_items: AlignItems::Center, ..default() },
                Children::spawn((
                    Spawn(bold_text(
                        format!("Player {}", slot + 1),
                        theme::FONT_BODY + 6.0,
                        player_color(*slot),
                        &fonts,
                    )),
                    Spawn(bold_text(format!("{score}"), 64.0, theme::TEXT, &fonts)),
                )),
            )
        })
        .collect();
    let best_line =
        (players.len() == 1).then(|| text(format!("Best: {}", records.0.best_solo), theme::FONT_BODY, theme::TEXT_DIM));

    commands.spawn((
        DespawnOnExit(AppState::Results),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.02, 0.05, 0.55)),
        GlobalZIndex(20),
        Children::spawn(Spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(22),
                padding: UiRect::axes(px(70), px(44)),
                border: UiRect::all(px(4)),
                border_radius: BorderRadius::all(px(28)),
                flex_shrink: 0.0,
                ..default()
            },
            FitToScreen::default(),
            BackgroundColor(Color::srgb(0.06, 0.07, 0.10)),
            BorderColor::all(color),
            Children::spawn((
                Spawn(bold_text(headline, 84.0, color, &fonts)),
                SpawnIter(rows.into_iter()),
                SpawnIter(best_line.into_iter()),
                Spawn((Node { height: px(10), ..default() },)),
                Spawn(hint_bar(&[(CouchAction::Confirm, "Play again"), (CouchAction::Back, "Change players")])),
            )),
        ))),
    ));
}

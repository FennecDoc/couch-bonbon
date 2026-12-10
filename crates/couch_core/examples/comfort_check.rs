//! Static test card for verifying the comfort pass on non-HDR cameras.
//! `COMPOSITING=linear` uses linear compositing (Rgba8UnormSrgb main texture);
//! the default is Bevy's sRGB compositing (Rgba8Unorm, sRGB-encoded values).

use bevy::{camera::CompositingSpace, prelude::*};
use couch_core::prelude::*;

fn main() {
    couch_app(CouchAppConfig::new("Comfort Check", "comfort_check")).add_systems(Startup, setup).run();
}

fn setup(mut commands: Commands) {
    let space = if std::env::var("COMPOSITING").is_ok_and(|v| v == "linear") {
        CompositingSpace::Linear
    } else {
        CompositingSpace::Srgb
    };
    commands.spawn((Camera2d, space));
    let swatches = [0.0, 0.1, 0.25, 0.5, 0.75, 1.0]
        .map(|v| (Node { width: px(200), height: px(200), ..default() }, BackgroundColor(Color::srgb(v, v, v))));
    let colors = [
        Color::srgb(1.0, 0.0, 0.0),
        Color::srgb(0.0, 1.0, 0.0),
        Color::srgb(0.0, 0.0, 1.0),
        Color::srgb(1.0, 0.8, 0.3),
    ]
    .map(|c| (Node { width: px(300), height: px(200), ..default() }, BackgroundColor(c)));
    commands.spawn((
        Node { flex_direction: FlexDirection::Column, row_gap: px(40), padding: UiRect::all(px(60)), ..default() },
        children![
            ui_text(),
            (Node { column_gap: px(20), ..default() }, Children::spawn(SpawnIter(swatches.into_iter()))),
            (Node { column_gap: px(20), ..default() }, Children::spawn(SpawnIter(colors.into_iter()))),
        ],
    ));
}

fn ui_text() -> impl Bundle {
    couch_core::ui::text("Comfort pass test card", 64.0, Color::WHITE)
}

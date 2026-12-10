//! Sound effects (synthesised by `tools/gen_audio.py`, stored in `assets/audio/`).

use bevy::prelude::*;

pub const SOUNDS: &[&str] = &[
    "audio/pickup.wav",
    "audio/golden.wav",
    "audio/bump.wav",
    "audio/drop.wav",
    "audio/boost.wav",
    "audio/beep.wav",
    "audio/go.wav",
    "audio/round_end.wav",
    "audio/select.wav",
];

#[derive(Resource)]
pub struct Sfx {
    pub pickup: Handle<AudioSource>,
    pub golden: Handle<AudioSource>,
    pub bump: Handle<AudioSource>,
    pub drop: Handle<AudioSource>,
    pub boost: Handle<AudioSource>,
    pub beep: Handle<AudioSource>,
    pub go: Handle<AudioSource>,
    pub round_end: Handle<AudioSource>,
    pub select: Handle<AudioSource>,
}

pub fn load_sfx(mut commands: Commands, server: Res<AssetServer>) {
    let l = |name: &str| server.load(format!("audio/{name}.wav"));
    commands.insert_resource(Sfx {
        pickup: l("pickup"),
        golden: l("golden"),
        bump: l("bump"),
        drop: l("drop"),
        boost: l("boost"),
        beep: l("beep"),
        go: l("go"),
        round_end: l("round_end"),
        select: l("select"),
    });
}

pub fn play(commands: &mut Commands, sound: &Handle<AudioSource>) {
    commands.spawn((AudioPlayer::new(sound.clone()), PlaybackSettings::DESPAWN));
}

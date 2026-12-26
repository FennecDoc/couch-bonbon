//! "A Bonbon Game": the opening a game can show while it loads (D-043).
//!
//! Switch it on with [`crate::CouchAppConfig::with_splash`]. It covers the screen for about
//! four seconds, any button skips it, and the game starts loading underneath straight away.
//! Until it is over the game sees no input ([`InputSuspension`]), so a press meant for the
//! splash never starts a game. Use [`splash_over`] to hold back title music.
//!
//! It is drawn live from artwork made for 4K, not played as a video. It is part of the UI,
//! so the comfort filters (night dimming, blue light) apply, and the sound follows the
//! volume setting. `COUCH_NO_SPLASH=1` leaves it out (scripted tests).

use std::time::Duration;

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    audio::{AudioPlayer, AudioSink, AudioSource, GlobalVolume, PlaybackSettings, Volume},
    image::{CompressedImageFormats, ImageFilterMode, ImageSampler, ImageSamplerDescriptor, ImageType},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
    ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialPlugin},
    window::PrimaryWindow,
};

use crate::input::InputSuspension;

mod atlas;
mod motion;

use motion::{DENT_POINTS, Frame, Kind};

const ATLAS_PNG: &[u8] = include_bytes!("../assets/splash/atlas.png");
const SOUND_OGG: &[u8] = include_bytes!("../assets/splash/a_bonbon_game.ogg");
/// Atlas pixels per 1080p pixel: the artwork is drawn for a 4K screen.
const MIP_LEVELS: u32 = 3;
const MAX_LAYERS: usize = 20;
/// Start after this many smooth frames in a row, or after this long on a slow computer.
const STEADY_FRAMES: u32 = 8;
const LONGEST_WAIT_SECS: f32 = 1.5;
/// Skipping fades out this fast; then, either way, the game fades in.
const SKIP_SECS: f32 = 0.2;
const REVEAL_SECS: f32 = 0.35;
const SUSPEND: &str = "splash";

/// Where the splash is. Present only in games that show it.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub enum Splash {
    /// Black, until frames come steadily (the first ones are slow while the game loads).
    Waiting {
        shown: Option<Duration>,
        steady: u32,
    },
    /// Playing since this moment; `skipped` is how far in a button was pressed.
    Playing {
        since: Duration,
        skipped: Option<f32>,
    },
    /// Fading to the game since this moment.
    Revealing {
        since: Duration,
    },
    Over,
}

/// Run condition: the splash has finished, was skipped, or was never there.
pub fn splash_over(splash: Option<Res<Splash>>) -> bool {
    splash.is_none_or(|s| *s == Splash::Over)
}

#[derive(Component)]
struct SplashRoot;

#[derive(Component)]
struct SplashSound;

#[derive(Clone, Copy, Debug, Default, ShaderType)]
struct LayerUniform {
    m: Vec4,
    t: Vec4,
    rect: Vec4,
    uv: Vec4,
    extra: Vec4,
}

#[derive(Clone, Copy, Debug, Default, ShaderType)]
struct SplashUniform {
    screen: Vec4,
    fade: Vec4,
    dent: [Vec4; DENT_POINTS / 4],
    layers: [LayerUniform; MAX_LAYERS],
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct SplashMaterial {
    #[uniform(0)]
    uniform: SplashUniform,
    #[texture(1)]
    #[sampler(2)]
    atlas: Handle<Image>,
}

impl UiMaterial for SplashMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://couch_core/shaders/splash.wgsl".into()
    }
}

pub(crate) struct SplashPlugin;

impl Plugin for SplashPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/splash.wgsl");
        app.add_plugins(UiMaterialPlugin::<SplashMaterial>::default())
            .insert_resource(Splash::Waiting { shown: None, steady: 0 })
            .add_systems(Startup, setup)
            .add_systems(PreUpdate, skip_on_any_button.before(crate::CouchSystems::Input))
            .add_systems(Update, play.run_if(not(splash_over)));
        app.world_mut().resource_mut::<InputSuspension>().set(SUSPEND, true);
    }
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SplashMaterial>>,
    mut splash: ResMut<Splash>,
    mut suspension: ResMut<InputSuspension>,
) {
    let atlas = match atlas_image() {
        Ok(image) => images.add(image),
        Err(e) => {
            // Never let the opening stop a game.
            error!("splash left out: {e}");
            *splash = Splash::Over;
            suspension.set(SUSPEND, false);
            return;
        }
    };
    commands.spawn((
        SplashRoot,
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        // Above the game's own screens, below the diagnostics overlay.
        GlobalZIndex(900),
        // Hides the game until the shader is ready, and if it never is.
        BackgroundColor(Color::BLACK),
        children![(
            Node { width: percent(100), height: percent(100), ..default() },
            MaterialNode(materials.add(SplashMaterial { uniform: SplashUniform::default(), atlas })),
        )],
    ));
}

/// The artwork with its half and quarter sizes, for 1080p and 720p screens.
fn atlas_image() -> Result<Image, String> {
    let mut image = Image::from_buffer(
        ATLAS_PNG,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        // Kept as display values: the shader mixes colours the way the drawing does.
        false,
        ImageSampler::Descriptor(ImageSamplerDescriptor {
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            mipmap_filter: ImageFilterMode::Linear,
            ..default()
        }),
        RenderAssetUsages::RENDER_WORLD,
    )
    .map_err(|e| e.to_string())?;
    let (mut w, mut h) = (image.width() as usize, image.height() as usize);
    let data = image.data.as_mut().ok_or("the artwork has no pixels")?;
    if data.len() != w * h * 4 {
        return Err("the artwork is not 8-bit RGBA".into());
    }
    let mut from = 0;
    for _ in 1..MIP_LEVELS {
        let (nw, nh) = (w / 2, h / 2);
        let mut level = Vec::with_capacity(nw * nh * 4);
        for y in 0..nh {
            for x in 0..nw {
                let i = from + (y * 2 * w + x * 2) * 4;
                for k in i..i + 4 {
                    let sum = data[k] as u32 + data[k + 4] as u32 + data[k + w * 4] as u32 + data[k + w * 4 + 4] as u32;
                    level.push(((sum + 2) / 4) as u8);
                }
            }
        }
        from = data.len();
        data.extend(level);
        (w, h) = (nw, nh);
    }
    image.texture_descriptor.mip_level_count = MIP_LEVELS;
    Ok(image)
}

/// Read the controllers directly: [`crate::CouchInput`] is switched off during the splash.
fn skip_on_any_button(
    mut splash: ResMut<Splash>,
    pads: Query<&Gamepad>,
    keys: Res<ButtonInput<KeyCode>>,
    comfort: Res<crate::Comfort>,
    time: Res<Time<Real>>,
) {
    let Splash::Playing { since, skipped: None } = *splash else { return };
    let pad = pads.iter().any(|p| p.get_just_pressed().next().is_some());
    // F3 is the diagnostics overlay.
    let key = comfort.settings.input.keyboard && keys.get_just_pressed().any(|k| *k != KeyCode::F3);
    if pad || key {
        *splash = Splash::Playing { since, skipped: Some((time.elapsed() - since).as_secs_f32()) };
    }
}

fn play(
    mut commands: Commands,
    time: Res<Time<Real>>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut splash: ResMut<Splash>,
    mut suspension: ResMut<InputSuspension>,
    mut sounds: Option<ResMut<Assets<AudioSource>>>,
    global: Res<GlobalVolume>,
    mut materials: ResMut<Assets<SplashMaterial>>,
    mut root: Query<(Entity, &Children, &ComputedNode, &mut BackgroundColor), With<SplashRoot>>,
    nodes: Query<&MaterialNode<SplashMaterial>>,
    mut sound: Query<(Entity, &mut AudioSink), With<SplashSound>>,
) {
    let (Ok((entity, children, computed, mut background)), Ok(window)) = (root.single_mut(), window.single()) else {
        return;
    };
    let now = time.elapsed();
    let size = Vec2::new(window.physical_width() as f32, window.physical_height() as f32).max(Vec2::ONE);
    // Development: hold one moment, to compare it with the drawing.
    let held = if cfg!(debug_assertions) {
        std::env::var("COUCH_SPLASH_AT").ok().and_then(|v| v.parse::<f32>().ok())
    } else {
        None
    };

    let (at, light, cover) = match *splash {
        Splash::Waiting { shown, steady } => {
            // A camera has to exist and the first slow frames have to pass, so the picture
            // and the sound start together.
            let shown = shown.or((computed.size.x > 0.0).then_some(now));
            let steady = if shown.is_some() && time.delta_secs() < 0.05 { steady + 1 } else { 0 };
            *splash = Splash::Waiting { shown, steady };
            let waited = shown.map_or(0.0, |s| (now - s).as_secs_f32());
            if held.is_some() || steady >= STEADY_FRAMES || waited > LONGEST_WAIT_SECS {
                if let Some(sounds) = sounds.as_mut().filter(|_| held.is_none()) {
                    let source = sounds.add(AudioSource { bytes: SOUND_OGG.into() });
                    commands.spawn((SplashSound, AudioPlayer(source), PlaybackSettings::ONCE));
                }
                *splash = Splash::Playing { since: now, skipped: None };
                info!("splash: playing");
            }
            (0.0, 0.0, 1.0)
        }
        Splash::Playing { since, skipped } => {
            let t = (now - since).as_secs_f32();
            let out = skipped.map_or(1.0, |s| 1.0 - motion::smooth(s, s + SKIP_SECS, t));
            for (_, mut sink) in &mut sound {
                if skipped.is_some() {
                    // A sink's volume is absolute, so keep the player's own setting in it.
                    sink.set_volume(global.volume * Volume::Linear(out));
                }
            }
            if held.is_none() && t >= skipped.map_or(motion::FADE.1, |s| (s + SKIP_SECS).min(motion::FADE.1)) {
                info!("splash: {}", if skipped.is_some() { "skipped" } else { "finished" });
                *splash = Splash::Revealing { since: now };
            }
            (held.unwrap_or(t), out, 1.0)
        }
        Splash::Revealing { since } => {
            background.0 = Color::NONE;
            let t = (now - since).as_secs_f32();
            if t >= REVEAL_SECS {
                commands.entity(entity).despawn();
                for (sound, _) in &sound {
                    commands.entity(sound).despawn();
                }
                suspension.set(SUSPEND, false);
                *splash = Splash::Over;
                return;
            }
            (motion::FADE.1, 0.0, 1.0 - t / REVEAL_SECS)
        }
        Splash::Over => return,
    };

    for child in children {
        if let Ok(node) = nodes.get(*child)
            && let Some(mut material) = materials.get_mut(&node.0)
        {
            material.uniform = uniform(&motion::frame(at), size, light, cover);
        }
    }
}

fn uniform(frame: &Frame, size: Vec2, light: f32, cover: f32) -> SplashUniform {
    let scale = (size.x / 1920.0).min(size.y / 1080.0);
    let mut u = SplashUniform {
        screen: Vec4::new(size.x, size.y, scale, frame.layers.len().min(MAX_LAYERS) as f32),
        fade: Vec4::new(frame.light * light, cover, frame.glint.0, frame.glint.1),
        ..default()
    };
    for (i, d) in frame.dent.iter().enumerate() {
        u.dent[i / 4][i % 4] = *d;
    }
    for (slot, layer) in u.layers.iter_mut().zip(&frame.layers) {
        let back = layer.place.inverse();
        let (m, t) = (back.matrix2, back.translation);
        let (kind, turn, mint) = match layer.kind {
            Kind::Picture => (0.0, 0.0, false),
            Kind::Cushion => (1.0, 0.0, false),
            Kind::Body { turn, mint } => (2.0, turn, mint),
            Kind::End { turn, mint, left } => (if left { 4.0 } else { 3.0 }, turn, mint),
            Kind::Shadow => (5.0, 0.0, false),
        };
        let [ax, ay, aw, ah] = layer.part.at;
        // Atlas pixels per screen pixel picks the mip level.
        let unit = layer.place.matrix2.determinant().abs().sqrt() * scale;
        let level = (aw / layer.part.rect[2] / unit.max(1e-3)).log2().clamp(0.0, (MIP_LEVELS - 1) as f32);
        *slot = LayerUniform {
            m: Vec4::new(m.x_axis.x, m.x_axis.y, m.y_axis.x, m.y_axis.y),
            t: Vec4::new(t.x, t.y, layer.opacity, kind),
            rect: Vec4::from_array(layer.part.rect),
            uv: Vec4::new(ax / atlas::SIZE[0], ay / atlas::SIZE[1], aw / atlas::SIZE[0], ah / atlas::SIZE[1]),
            extra: Vec4::new(level, turn.cos(), turn.sin(), f32::from(mint)),
        };
    }
    u
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::audio::Decodable;

    #[test]
    fn the_artwork_loads_with_its_smaller_sizes() {
        let image = atlas_image().unwrap();
        assert_eq!([image.width() as f32, image.height() as f32], atlas::SIZE);
        let full = (image.width() * image.height() * 4) as usize;
        assert_eq!(image.data.unwrap().len(), full + full / 4 + full / 16);
    }

    #[test]
    fn the_sound_decodes_and_fits_the_picture() {
        use bevy::audio::Source;
        let sound = AudioSource { bytes: SOUND_OGG.into() };
        let decoder = sound.decoder();
        let per_sec = decoder.sample_rate().get() as f32 * decoder.channels().get() as f32;
        let secs = decoder.count() as f32 / per_sec;
        assert!((motion::FADE.1..4.5).contains(&secs), "{secs} s");
    }

    #[test]
    fn every_layer_maps_its_part_onto_the_atlas() {
        for size in [Vec2::new(1920.0, 1080.0), Vec2::new(3840.0, 2160.0), Vec2::new(1280.0, 800.0)] {
            let f = motion::frame(3.0);
            let u = uniform(&f, size, 1.0, 1.0);
            assert_eq!(u.screen.w as usize, f.layers.len());
            for l in &u.layers[..f.layers.len()] {
                assert!(l.uv.x >= 0.0 && l.uv.x + l.uv.z <= 1.0 && l.uv.y + l.uv.w <= 1.0);
                assert!((0.0..=2.0).contains(&l.extra.x));
            }
        }
        // sharp on a 4K screen: the sofa needs no more pixels than the artwork has
        let u = uniform(&motion::frame(3.0), Vec2::new(3840.0, 2160.0), 1.0, 1.0);
        assert!(u.layers[0].extra.x < 0.01);
    }
}

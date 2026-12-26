//! Couch Bonbon's own icon on the launcher window (taskbar, Alt+Tab). On Windows the exe
//! also carries it as a resource (`build.rs`); this covers the window itself and Linux.

use bevy::{
    asset::RenderAssetUsages,
    ecs::system::NonSendMarker,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    prelude::*,
    window::PrimaryWindow,
    winit::WINIT_WINDOWS,
};

/// The logo (D-043, D-044), drawn by `docs/brand/source/build.js` (256 px).
const ICON_PNG: &[u8] = include_bytes!("../../assets/icon/couch_bonbon.png");

pub struct WindowIconPlugin;

impl Plugin for WindowIconPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, set_window_icon);
    }
}

/// The icon as RGBA pixels, with its width and height.
pub fn icon_rgba() -> Result<(Vec<u8>, u32, u32), String> {
    let img = Image::from_buffer(
        ICON_PNG,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Default,
        RenderAssetUsages::default(),
    )
    .map_err(|e| e.to_string())?;
    let (w, h) = (img.width(), img.height());
    let rgba = img.try_into_dynamic().map_err(|e| e.to_string())?.into_rgba8().into_raw();
    Ok((rgba, w, h))
}

/// Sets the icon once the primary window exists (it may not at `Startup`), then stops.
fn set_window_icon(window: Query<Entity, With<PrimaryWindow>>, mut done: Local<bool>, _main_thread: NonSendMarker) {
    if *done {
        return;
    }
    let Ok(entity) = window.single() else { return };
    WINIT_WINDOWS.with_borrow(|windows| {
        let Some(win) = windows.get_window(entity) else { return };
        *done = true;
        match icon_rgba().and_then(|(rgba, w, h)| winit::window::Icon::from_rgba(rgba, w, h).map_err(|e| e.to_string()))
        {
            Ok(icon) => win.set_window_icon(Some(icon)),
            Err(e) => warn!("couldn't set the window icon: {e}"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_decodes_to_square_rgba() {
        let (rgba, w, h) = icon_rgba().unwrap();
        assert_eq!((w, h), (256, 256));
        assert_eq!(rgba.len(), 256 * 256 * 4);
        // the corners are see-through and the middle (the sofa) isn't
        assert_eq!(rgba[3], 0);
        let mid = ((128 * 256 + 128) * 4) as usize;
        assert_eq!(rgba[mid + 3], 255);
        assert!(winit::window::Icon::from_rgba(rgba, w, h).is_ok());
    }
}

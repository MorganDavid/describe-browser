//! A picture of the window as it was last drawn, for someone who can't see it.
//! Web pages are left blank, because they can be private, and because WebKit
//! draws them, not us. It needs no permission to record the screen, and works
//! while the window is covered.

use anyhow::Result;
use gpui::Window;

/// Returns a PNG file.
#[cfg(feature = "window-pictures")]
pub fn take_picture_of_window(window: &Window) -> Result<Vec<u8>> {
    let mut file = std::io::Cursor::new(Vec::new());
    let picture = window.render_to_image()?;
    picture.write_to(&mut file, image::ImageFormat::Png)?;
    Ok(file.into_inner())
}

/// GPUI can only do it with its options for tests, which are kept out of the app
/// that people use.
#[cfg(not(feature = "window-pictures"))]
pub fn take_picture_of_window(_: &Window) -> Result<Vec<u8>> {
    anyhow::bail!("only a browser started with `./run.sh`, without `--release`, can do this")
}

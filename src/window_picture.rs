//! A picture of the window as it was last drawn, for someone who can't see it.
//! Web pages are left blank, because they can be private, and because WebKit
//! draws them, not us. It needs no permission to record the screen, and works
//! while the window is covered.

use anyhow::Result;
use gpui::Window;

/// Returns a PNG file.
pub fn take_picture_of_window(window: &Window) -> Result<Vec<u8>> {
    let mut file = std::io::Cursor::new(Vec::new());
    let picture = window.render_to_image()?;
    picture.write_to(&mut file, image::ImageFormat::Png)?;
    Ok(file.into_inner())
}

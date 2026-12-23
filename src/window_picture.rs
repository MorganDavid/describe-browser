//! A picture of the window as it was last drawn, for someone who can't see it.
//! Web pages are left blank, because they can be private, and because WebKit
//! draws them, not us. It needs no permission to record the screen, and works
//! while the window is covered.

use anyhow::Result;
use gpui::{Bounds, Pixels, Window};
use image::{Rgba, RgbaImage};

/// Red, yellow and green.
const COLORS_OF_BUTTONS: [[u8; 4]; 3] = [
    [0xff, 0x5f, 0x57, 0xff],
    [0xfe, 0xbc, 0x2e, 0xff],
    [0x28, 0xc8, 0x40, 0xff],
];

/// Returns a PNG file. macOS draws the buttons of the window, not us, so they are added: an
/// agent should see when something is under them.
pub fn take_picture_of_window(
    window: &Window,
    window_buttons: &[Bounds<Pixels>],
) -> Result<Vec<u8>> {
    let mut file = std::io::Cursor::new(Vec::new());
    let mut picture = window.render_to_image()?;
    for (button, color) in window_buttons.iter().zip(COLORS_OF_BUTTONS) {
        draw_disc(&mut picture, *button, window.scale_factor(), Rgba(color));
    }
    picture.write_to(&mut file, image::ImageFormat::Png)?;
    Ok(file.into_inner())
}

fn draw_disc(picture: &mut RgbaImage, bounds: Bounds<Pixels>, scale: f32, color: Rgba<u8>) {
    let center = bounds.center();
    let (x, y) = (f32::from(center.x) * scale, f32::from(center.y) * scale);
    let radius = f32::from(bounds.size.width) * scale / 2.;
    for row in (y - radius) as u32..=(y + radius) as u32 {
        for column in (x - radius) as u32..=(x + radius) as u32 {
            let from_center = (column as f32 + 0.5 - x).hypot(row as f32 + 0.5 - y);
            if from_center <= radius
                && let Some(pixel) = picture.get_pixel_mut_checked(column, row)
            {
                *pixel = color;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    #[test]
    fn a_button_is_a_disc_and_one_outside_the_picture_is_left_out() {
        let mut picture = RgbaImage::new(40, 40);
        let red = Rgba(COLORS_OF_BUTTONS[0]);
        let button = Bounds::new(point(px(5.), px(5.)), size(px(10.), px(10.)));
        draw_disc(&mut picture, button, 2., red);
        assert_eq!(*picture.get_pixel(20, 20), red);
        assert_eq!(*picture.get_pixel(11, 20), red);
        for (x, y) in [(10, 10), (29, 29), (9, 20), (30, 20)] {
            assert_eq!(*picture.get_pixel(x, y), Rgba([0; 4]), "{x}, {y}");
        }
        let outside = Bounds::new(point(px(100.), px(5.)), button.size);
        draw_disc(&mut picture, outside, 2., red);
    }
}

//! Makes a picture exactly as large as it is drawn, because GPUI blurs a picture that it has to
//! enlarge, and leaves out pixels of one that it makes much smaller. Only calculates: it reads no
//! files, and keeps nothing.

use gpui::{Pixels, RenderImage, Size};
use image::{Frame, Rgba, Rgba32FImage, RgbaImage, imageops};
use std::sync::Arc;

const LARGEST_SIDE_ON_SCREEN: u32 = 4096;

/// How many pixels of the screen the image has when it fits in `space`.
pub fn count_pixels(image: Size<Pixels>, space: Size<Pixels>, scale_factor: f32) -> Size<u32> {
    let scale = (space.width / image.width).min(space.height / image.height) * scale_factor;
    image.map(|side| {
        let side = (f32::from(side) * scale).round() as u32;
        side.clamp(1, LARGEST_SIDE_ON_SCREEN)
    })
}

/// Call this away from the UI thread if the picture may be large.
pub fn resize(picture: &RgbaImage, to: Size<u32>) -> RgbaImage {
    let (width, height) = picture.dimensions();
    if (width, height) == (to.width, to.height) {
        return picture.clone();
    }
    if to.width >= width && to.height >= height {
        // Old icons have so few pixels that each one matters, so they stay sharp squares.
        return imageops::resize(picture, to.width, to.height, imageops::Nearest);
    }
    // Otherwise the colours of pixels that can't be seen would show at the edges.
    let premultiplied = Rgba32FImage::from_fn(width, height, |x, y| {
        // `resize` wants everything between 0 and 1.
        let [red, green, blue, alpha] =
            picture.get_pixel(x, y).0.map(|part| f32::from(part) / 255.);
        Rgba([red * alpha, green * alpha, blue * alpha, alpha])
    });
    let smaller = imageops::resize(&premultiplied, to.width, to.height, imageops::CatmullRom);
    RgbaImage::from_fn(to.width, to.height, |x, y| {
        let [red, green, blue, alpha] = smaller.get_pixel(x, y).0;
        let seen = alpha.max(1. / 255.);
        // Rust keeps these between 0 and 255.
        Rgba([red / seen, green / seen, blue / seen, alpha].map(|part| (part * 255.).round() as u8))
    })
}

pub fn prepare_to_draw(mut picture: RgbaImage) -> Arc<RenderImage> {
    // GPUI wants blue first.
    for pixel in picture.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(picture)]))
}

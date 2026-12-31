//! Reads pictures of websites. Only Rust code reads the file, and it can't make that code open
//! another one. Whatever a website calls its icon becomes a small PNG that we made ourselves.

use anyhow::{Context as _, Result, bail, ensure};
use gpui::RenderImage;
use image::{
    DynamicImage, Frame, ImageFormat, ImageReader, Limits, Rgba, RgbaImage, imageops::FilterType,
};
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{ImageHrefResolver, ImageKind, Options, Tree, fontdb::Database},
};
use std::{
    io::Cursor,
    sync::{Arc, LazyLock},
    thread,
};

/// Pixels along the longest side. Enough for an icon of 32 points on a sharp screen.
const SIZE: u32 = 64;
const LARGEST_SIDE: u32 = 2048;
const MOST_MEMORY: u64 = 64 * 1024 * 1024;
/// Reading a deeply nested SVG needs more than a background thread has. Without that, a
/// website could stop the whole browser.
const ROOM_FOR_NESTING: usize = 32 * 1024 * 1024;

/// Returns a PNG. Call this away from the UI thread, because it can take a while.
pub fn make_small_png(file: Vec<u8>) -> Result<Vec<u8>> {
    read_on_a_thread_of_its_own(move || {
        let mut png = Vec::new();
        read_any(&file)?.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)?;
        Ok(png)
    })
}

/// Reads a PNG, JPEG, WebP, BMP, ICO or the first frame of a GIF, of at most 2048 pixels along
/// each side. Nothing else, and so no SVG. Call this away from the UI thread.
pub fn read_pixels_of_picture_from_website(file: Arc<[u8]>) -> Result<RgbaImage> {
    read_on_a_thread_of_its_own(move || {
        let format = image::guess_format(&file).ok();
        let is_allowed = matches!(
            format,
            Some(
                ImageFormat::Png
                    | ImageFormat::Jpeg
                    | ImageFormat::Gif
                    | ImageFormat::WebP
                    | ImageFormat::Bmp
                    | ImageFormat::Ico
            )
        );
        if !is_allowed && String::from_utf8_lossy(&file).contains("<svg") {
            bail!("it is an SVG, which can't be shown from a website. Use a PNG, JPEG or WebP");
        }
        ensure!(
            is_allowed,
            "it isn't a PNG, JPEG, GIF, WebP, BMP or ICO file"
        );
        let picture = read_pixels(&file)?;
        ensure!(picture.width() > 0 && picture.height() > 0, "it is empty");
        Ok(picture)
    })
}

/// So that a panic there is only an error, and a nested file has enough room.
fn read_on_a_thread_of_its_own<Output: Send + 'static>(
    read: impl FnOnce() -> Result<Output> + Send + 'static,
) -> Result<Output> {
    let reader = thread::Builder::new()
        .name("picture of a website".into())
        .stack_size(ROOM_FOR_NESTING)
        .spawn(read)?;
    let Ok(read) = reader.join() else {
        bail!("the code that reads pictures failed");
    };
    read
}

/// Reads a PNG from [`make_small_png`].
pub fn prepare_to_draw(png: &[u8]) -> Result<Arc<RenderImage>> {
    let mut picture = image::load_from_memory_with_format(png, ImageFormat::Png)?.into_rgba8();
    // GPUI wants blue first.
    for pixel in picture.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new(vec![Frame::new(picture)])))
}

fn read_any(file: &[u8]) -> Result<RgbaImage> {
    match image::guess_format(file) {
        Ok(_) => Ok(make_smaller(read_pixels(file)?)),
        Err(_) => draw_svg(file),
    }
}

fn read_pixels(file: &[u8]) -> Result<RgbaImage> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST_SIDE);
    limits.max_image_height = Some(LARGEST_SIDE);
    limits.max_alloc = Some(MOST_MEMORY);
    let mut reader = ImageReader::new(Cursor::new(file)).with_guessed_format()?;
    reader.limits(limits);
    Ok(reader.decode()?.into_rgba8())
}

/// Never makes one larger, because that would only blur it.
fn make_smaller(picture: RgbaImage) -> RgbaImage {
    if picture.width() <= SIZE && picture.height() <= SIZE {
        return picture;
    }
    // Otherwise the colours of pixels that can't be seen would show at the edges.
    let premultiplied = change_colors(picture, |color, alpha| color * alpha / 255.);
    let smaller =
        DynamicImage::ImageRgba8(premultiplied).resize(SIZE, SIZE, FilterType::CatmullRom);
    undo_premultiplying(smaller.into_rgba8())
}

fn undo_premultiplying(picture: RgbaImage) -> RgbaImage {
    change_colors(picture, |color, alpha| color * 255. / alpha.max(1.))
}

fn change_colors(mut picture: RgbaImage, change: impl Fn(f32, f32) -> f32) -> RgbaImage {
    for Rgba([red, green, blue, alpha]) in picture.pixels_mut() {
        for color in [red, green, blue] {
            // Rust keeps this between 0 and 255.
            *color = change(f32::from(*color), f32::from(*alpha)).round() as u8;
        }
    }
    picture
}

fn draw_svg(file: &[u8]) -> Result<RgbaImage> {
    let text = std::str::from_utf8(file).context("this isn't a picture")?;
    ensure!(text.contains("<svg"), "this isn't a picture");
    let mut options = Options {
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(|_, data, _| find_harmless_picture(data)),
            // The address of a file or a website.
            resolve_string: Box::new(|_, _| None),
        },
        ..Options::default()
    };
    if text.contains("<text") {
        // Such as an emoji, which many small websites use.
        static FONTS: LazyLock<Arc<Database>> = LazyLock::new(|| {
            let mut fonts = Database::new();
            fonts.load_system_fonts();
            Arc::new(fonts)
        });
        options.fontdb = FONTS.clone();
    }
    let drawing = Tree::from_str(text, &options)?;
    let (width, height) = (drawing.size().width(), drawing.size().height());
    let scale = SIZE as f32 / width.max(height);
    let side = |length: f32| (length * scale).round().max(1.) as u32;
    let mut pixels = Pixmap::new(side(width), side(height)).context("it has no size")?;
    let transform = Transform::from_scale(scale, scale);
    resvg::render(&drawing, transform, &mut pixels.as_mut());
    let (width, height) = (pixels.width(), pixels.height());
    let picture = RgbaImage::from_raw(width, height, pixels.take()).context("it has no size")?;
    Ok(undo_premultiplying(picture))
}

/// A picture inside an SVG. It is read again later, so this only checks its size.
fn find_harmless_picture(file: Arc<Vec<u8>>) -> Option<ImageKind> {
    let reader = ImageReader::new(Cursor::new(&**file)).with_guessed_format();
    let reader = reader.ok()?;
    let format = reader.format()?;
    let (width, height) = reader.into_dimensions().ok()?;
    if width > LARGEST_SIDE || height > LARGEST_SIDE {
        return None;
    }
    match format {
        ImageFormat::Png => Some(ImageKind::PNG(file)),
        ImageFormat::Jpeg => Some(ImageKind::JPEG(file)),
        ImageFormat::Gif => Some(ImageKind::GIF(file)),
        ImageFormat::WebP => Some(ImageKind::WEBP(file)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);

    fn write(picture: RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut file = Vec::new();
        let picture = DynamicImage::ImageRgba8(picture);
        let picture = match format {
            ImageFormat::Jpeg => picture.into_rgb8().into(),
            _ => picture,
        };
        picture
            .write_to(&mut Cursor::new(&mut file), format)
            .unwrap();
        file
    }

    fn read_small(file: impl Into<Vec<u8>>) -> Result<RgbaImage> {
        let png = make_small_png(file.into())?;
        Ok(image::load_from_memory_with_format(&png, ImageFormat::Png)?.into_rgba8())
    }

    #[test]
    fn every_usual_kind_of_file_becomes_a_small_png() {
        for format in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::Gif,
            ImageFormat::WebP,
            ImageFormat::Bmp,
            ImageFormat::Ico,
        ] {
            let file = write(RgbaImage::from_pixel(200, 100, RED), format);
            let small = read_small(file).unwrap();
            assert_eq!(small.dimensions(), (64, 32), "{format:?}");
            let Rgba([red, green, ..]) = *small.get_pixel(32, 16);
            assert!(red > 250 && green < 5, "{format:?}");
        }
        // A small one stays sharp.
        let file = write(RgbaImage::from_pixel(16, 16, RED), ImageFormat::Png);
        assert_eq!(read_small(file).unwrap().dimensions(), (16, 16));
    }

    #[test]
    fn a_picture_that_a_mod_shows_keeps_its_size_and_is_never_a_drawing() {
        let read = |file: Vec<u8>| read_pixels_of_picture_from_website(file.into());
        for format in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::Gif,
            ImageFormat::WebP,
            ImageFormat::Bmp,
            ImageFormat::Ico,
        ] {
            let file = write(RgbaImage::from_pixel(200, 100, RED), format);
            assert_eq!(read(file).unwrap().dimensions(), (200, 100), "{format:?}");
        }
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>"#;
        let mut broken = write(RgbaImage::new(50, 50), ImageFormat::Png);
        broken.truncate(60);
        for (file, expected) in [
            (svg.into(), "it is an SVG"),
            (b"II*\0\x08\0\0\0".to_vec(), "it isn't a PNG"),
            (b"hello".to_vec(), "it isn't a PNG"),
            (Vec::new(), "it isn't a PNG"),
            (broken, ""),
            (
                write(RgbaImage::new(LARGEST_SIDE + 1, 1), ImageFormat::Png),
                "",
            ),
        ] {
            let error = format!("{:#}", read(file).unwrap_err());
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn only_the_first_frame_of_a_gif_is_read() {
        let mut file = Vec::new();
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut file);
        for color in [RED, Rgba([0, 0, 255, 255])] {
            let picture = RgbaImage::from_pixel(4, 4, color);
            encoder.encode_frame(Frame::new(picture)).unwrap();
        }
        drop(encoder);
        let picture = read_pixels_of_picture_from_website(file.into()).unwrap();
        assert_eq!(*picture.get_pixel(1, 1), RED);
    }

    #[test]
    fn an_edge_gets_no_colour_from_what_can_not_be_seen() {
        let half = |x, _| if x < 64 { RED } else { Rgba([0, 0, 0, 0]) };
        let file = write(RgbaImage::from_fn(127, 127, half), ImageFormat::Png);
        for pixel in read_small(file).unwrap().pixels() {
            assert!(pixel.0[3] < 8 || pixel.0[0] > 240, "{pixel:?}");
        }
    }

    #[test]
    fn blue_comes_first_when_it_is_drawn() {
        let file = write(RgbaImage::from_pixel(1, 1, RED), ImageFormat::Png);
        let drawn = prepare_to_draw(&file).unwrap();
        assert_eq!(drawn.as_bytes(0).unwrap(), [0, 0, 255, 255]);
    }

    #[test]
    fn an_svg_is_drawn() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 4">
            <rect width="4" height="4" fill="red"/></svg>"#;
        let small = read_small(svg).unwrap();
        assert_eq!(small.dimensions(), (64, 32));
        assert_eq!(*small.get_pixel(10, 10), RED);
        assert_eq!(small.get_pixel(50, 10).0[3], 0);

        let emoji = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
            <text y=".9em" font-size="90">🍎</text></svg>"#;
        let small = read_small(emoji).unwrap();
        let is_red = |pixel: &&Rgba<u8>| pixel.0[0] > 150 && pixel.0[1] < 100 && pixel.0[3] > 200;
        let red = small.pixels().filter(is_red).count();
        assert!(red > 300, "{red}");
    }

    #[test]
    fn an_svg_can_not_load_a_file() {
        let folder = TemporaryFolder::new();
        let file = write(RgbaImage::from_pixel(8, 8, RED), ImageFormat::Png);
        let path = folder.path().join("secret.png");
        std::fs::write(&path, &file).unwrap();
        let draw = |address: &str| {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8">
                <image width="8" height="8" href="{address}"/></svg>"#
            );
            read_small(svg).unwrap().get_pixel(32, 32).0[3]
        };
        assert_eq!(draw(&path.display().to_string()), 0);
        assert_eq!(draw(&format!("file://{}", path.display())), 0);
        // One that is in the SVG itself works.
        let inside: String = file.iter().map(|byte| format!("%{byte:02x}")).collect();
        assert_eq!(draw(&format!("data:image/png,{inside}")), 255);
    }

    #[test]
    fn a_hostile_file_is_only_an_error() {
        let too_large = write(RgbaImage::new(LARGEST_SIDE + 1, 1), ImageFormat::Png);
        let mut broken = write(RgbaImage::new(50, 50), ImageFormat::Png);
        broken.truncate(60);
        let nested = format!("<svg>{}", "<g>".repeat(100_000));
        let files = [
            Vec::new(),
            too_large,
            broken,
            b"<!doctype html><title>Not found</title>".to_vec(),
            b"<!doctype html><svg>".to_vec(),
            // A zip bomb would begin like this.
            vec![0x1f, 0x8b, 8, 0, 0, 0],
            nested.into_bytes(),
        ];
        for (number, file) in files.into_iter().enumerate() {
            assert!(read_small(file).is_err(), "{number}");
        }
        // Nested, but not a mistake.
        let nested = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg">{}{}</svg>"#,
            r#"<g opacity="0.9">"#.repeat(900),
            "</g>".repeat(900)
        );
        read_small(nested).ok();
    }
}

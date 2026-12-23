//! The pictures in `images/` of the config in use, which mods show with `Image` of `core/ui`.
//! The only box that reads them. It makes each as large as it is drawn, because GPUI blurs a
//! picture that it has to enlarge, and leaves out pixels of one that it makes much smaller.

use crate::reactivity::{Key, publish, read};
use anyhow::{Context as _, Result, ensure};
use gpui::{
    App, AppContext as _, Context, Entity, Global, ParsedSvg, Pixels, RenderImage, Size, SvgSize,
    px, size,
};
use image::{Frame, ImageReader, Limits, Rgba, Rgba32FImage, RgbaImage, imageops};
use resvg::usvg;
use std::{
    collections::HashMap,
    fs,
    io::{Cursor, ErrorKind},
    path::{Component, Path, PathBuf},
    sync::Arc,
};

/// They are read while the window waits, so they can't be endless.
const MOST_BYTES: u64 = 16 * 1024 * 1024;
const LARGEST_SIDE: u32 = 4096;
const MOST_MEMORY: u64 = 128 * 1024 * 1024;
/// Of every image together. Only a mod that changes a size all the time needs more.
const MOST_SIZES_KEPT: usize = 256;

pub struct ConfigImages {
    folder: PathBuf,
    /// Those that were asked for, or why they can't be shown.
    files: HashMap<String, Result<ImageFile, String>>,
    /// By name, and the size in pixels of the screen.
    drawn: HashMap<(String, Size<u32>), Arc<RenderImage>>,
}

struct ImageFile {
    size: Size<Pixels>,
    contents: Contents,
}

enum Contents {
    Pixels(RgbaImage),
    Drawing(Box<ParsedSvg>),
}

/// What a mod asked for. What it left out follows from the shape of the image.
#[derive(Clone, Copy, Debug, Default)]
pub struct WantedSize {
    pub width: Option<Pixels>,
    pub height: Option<Pixels>,
}

pub struct ImageToDraw {
    pub picture: Arc<RenderImage>,
    /// The space to give it. The picture fits in it, and may have another shape.
    pub size: Size<Pixels>,
}

/// For [`look_up_image`], because what draws a mod knows no boxes.
struct SharedConfigImages(Entity<ConfigImages>);

impl Global for SharedConfigImages {}

/// The image with this name, such as `buttons/back.png`, or what to tell whoever wrote the mod.
/// `scale_factor` is that of the window.
pub fn look_up_image(
    name: &str,
    wanted: WantedSize,
    scale_factor: f32,
    cx: &mut App,
) -> Result<ImageToDraw, String> {
    read(Key::ConfigImages);
    let Some(SharedConfigImages(images)) = cx.try_global() else {
        return Err("the images of the config aren't there yet".into());
    };
    images.clone().update(cx, |images, cx| {
        images.look_up(name, wanted, scale_factor, cx)
    })
}

/// Whether an image can have this name. The error is for whoever wrote the mod.
pub fn check_image_name(name: &str) -> Result<(), String> {
    let mut parts = Path::new(name).components();
    let stays_inside = parts.all(|part| matches!(part, Component::Normal(_)));
    if name.is_empty() || !stays_inside || name.contains(':') {
        return Err(format!(
            "{name:?} isn't the name of an image. It should be a file in the folder images/ of \
             the config, such as \"back.png\" or \"buttons/back.png\""
        ));
    }
    Ok(())
}

impl ConfigImages {
    /// It has no images until [`Self::read_folder`].
    pub fn start(cx: &mut App) -> Entity<Self> {
        let images = cx.new(|_| Self {
            folder: PathBuf::new(),
            files: HashMap::new(),
            drawn: HashMap::new(),
        });
        cx.set_global(SharedConfigImages(images.clone()));
        images
    }

    /// Call this at the start, and when a file in the folder has changed. The folder may be
    /// missing. Each image is only read when a mod shows it.
    pub fn read_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.folder = folder;
        self.files.clear();
        self.forget_drawn(cx);
        publish(Key::ConfigImages, cx);
    }

    /// GPUI keeps every picture that was ever drawn, until it is told.
    fn forget_drawn(&mut self, cx: &mut App) {
        for (_, picture) in self.drawn.drain() {
            cx.drop_image(picture, None);
        }
    }

    fn look_up(
        &mut self,
        name: &str,
        wanted: WantedSize,
        scale_factor: f32,
        cx: &mut Context<Self>,
    ) -> Result<ImageToDraw, String> {
        check_image_name(name)?;
        if !self.files.contains_key(name) {
            let file = read_image_file(&self.folder.join(name), cx);
            self.files.insert(name.into(), file);
        }
        let file = self.files[name].as_ref().map_err(String::clone)?;
        let space = choose_space(file.size, wanted);
        let pixels = count_pixels(file.size, space, scale_factor);
        let key = (name.to_string(), pixels);
        if let Some(picture) = self.drawn.get(&key) {
            let picture = picture.clone();
            return Ok(ImageToDraw {
                picture,
                size: space,
            });
        }
        let picture = file
            .draw(pixels, cx)
            .map_err(|error| format!("the image {name:?} can't be drawn: {error:#}"))?;
        if self.drawn.len() >= MOST_SIZES_KEPT {
            self.forget_drawn(cx);
        }
        self.drawn.insert(key, picture.clone());
        Ok(ImageToDraw {
            picture,
            size: space,
        })
    }
}

impl ImageFile {
    fn draw(&self, pixels: Size<u32>, cx: &App) -> Result<Arc<RenderImage>> {
        match &self.contents {
            Contents::Pixels(picture) => Ok(prepare_to_draw(resize(picture, pixels))),
            Contents::Drawing(drawing) => {
                let pixels = pixels.map(|side| (side as i32).into());
                Ok(cx
                    .svg_renderer()
                    .render_parsed(drawing, SvgSize::ExactSize(pixels))?)
            }
        }
    }
}

fn read_image_file(path: &Path, cx: &App) -> Result<ImageFile, String> {
    let shown = path.display();
    let details = match fs::metadata(path) {
        Ok(details) => details,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(format!(
                "there is no image {shown}. Put it there, or change the name in the mod"
            ));
        }
        Err(error) => return Err(format!("could not read the image {shown}: {error}")),
    };
    let understand = || {
        ensure!(details.is_file(), "it isn't a file");
        ensure!(
            details.len() <= MOST_BYTES,
            "it is larger than {} MB",
            MOST_BYTES / 1024 / 1024
        );
        understand_image(&fs::read(path)?, cx)
    };
    understand().map_err(|error| format!("the image {shown} can't be shown: {error:#}"))
}

fn understand_image(file: &[u8], cx: &App) -> Result<ImageFile> {
    if image::guess_format(file).is_ok() {
        let mut limits = Limits::default();
        limits.max_image_width = Some(LARGEST_SIDE);
        limits.max_image_height = Some(LARGEST_SIDE);
        limits.max_alloc = Some(MOST_MEMORY);
        let mut reader = ImageReader::new(Cursor::new(file)).with_guessed_format()?;
        reader.limits(limits);
        let picture = reader.decode()?.into_rgba8();
        return Ok(ImageFile {
            size: size(px(picture.width() as f32), px(picture.height() as f32)),
            contents: Contents::Pixels(picture),
        });
    }
    let is_svg = std::str::from_utf8(file).is_ok_and(|text| text.contains("<svg"));
    ensure!(
        is_svg,
        "it isn't a PNG, JPEG, GIF, WebP, BMP, ICO or SVG file"
    );
    // GPUI doesn't say how large a drawing is.
    let drawing =
        usvg::Tree::from_data(file, &usvg::Options::default()).context("it has a mistake")?;
    Ok(ImageFile {
        size: size(px(drawing.size().width()), px(drawing.size().height())),
        contents: Contents::Drawing(Box::new(cx.svg_renderer().parse_svg(file)?)),
    })
}

fn choose_space(image: Size<Pixels>, wanted: WantedSize) -> Size<Pixels> {
    match (wanted.width, wanted.height) {
        (Some(width), Some(height)) => size(width, height),
        (Some(width), None) => size(width, image.height * (width / image.width)),
        (None, Some(height)) => size(image.width * (height / image.height), height),
        (None, None) => image,
    }
}

/// How many pixels of the screen the image has when it fits in `space`.
fn count_pixels(image: Size<Pixels>, space: Size<Pixels>, scale_factor: f32) -> Size<u32> {
    let scale = (space.width / image.width).min(space.height / image.height) * scale_factor;
    image.map(|side| {
        let side = (f32::from(side) * scale).round() as u32;
        side.clamp(1, LARGEST_SIDE)
    })
}

fn resize(picture: &RgbaImage, to: Size<u32>) -> RgbaImage {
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

fn prepare_to_draw(mut picture: RgbaImage) -> Arc<RenderImage> {
    // GPUI wants blue first.
    for pixel in picture.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(picture)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{reactivity::when_something_changes, temporary_folder::TemporaryFolder};
    use gpui::{
        HeadlessAppContext, IntoElement, Render, TestAppContext, Window, div, img, prelude::*,
        white,
    };
    use std::{cell::Cell, rc::Rc};

    const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
    const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);
    const CLEAR: Rgba<u8> = Rgba([0, 255, 0, 0]);
    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="#ff0000"/></svg>"##;

    fn save(folder: &TemporaryFolder, name: &str, picture: &RgbaImage) {
        let path = folder.path().join("images").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        picture.save(path).unwrap();
    }

    /// Its left half is red, and its right half blue.
    fn two_colors(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, _| if x < width / 2 { RED } else { BLUE })
    }

    fn start(folder: &TemporaryFolder, cx: &mut TestAppContext) -> Entity<ConfigImages> {
        let images = cx.update(ConfigImages::start);
        read_again(&images, folder, cx);
        images
    }

    fn read_again(
        images: &Entity<ConfigImages>,
        folder: &TemporaryFolder,
        cx: &mut TestAppContext,
    ) {
        let folder = folder.path().join("images");
        images.update(cx, |images, cx| images.read_folder(folder, cx));
    }

    /// On a sharp screen. Returns the pixels, and the space that they get.
    fn look_up(
        name: &str,
        width: Option<f32>,
        height: Option<f32>,
        cx: &mut TestAppContext,
    ) -> Result<(RgbaImage, (f32, f32)), String> {
        let wanted = WantedSize {
            width: width.map(px),
            height: height.map(px),
        };
        let found = cx.update(|cx| look_up_image(name, wanted, 2., cx))?;
        let pixels = found.picture.size(0).map(|side| side.0 as u32);
        let mut bytes = found.picture.as_bytes(0).unwrap().to_vec();
        for pixel in bytes.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let picture = RgbaImage::from_raw(pixels.width, pixels.height, bytes).unwrap();
        Ok((picture, (found.size.width.into(), found.size.height.into())))
    }

    #[gpui::test]
    fn an_enlarged_image_keeps_its_pixels_sharp(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        save(&folder, "buttons/back.png", &two_colors(4, 2));
        start(&folder, cx);
        for (width, height, pixels, space) in [
            (None, None, (8, 4), (4., 2.)),
            (Some(12.), None, (24, 12), (12., 6.)),
            (None, Some(4.), (16, 8), (8., 4.)),
            // It fits in there, and isn't stretched.
            (Some(8.), Some(8.), (16, 8), (8., 8.)),
        ] {
            let (picture, given) = look_up("buttons/back.png", width, height, cx).unwrap();
            assert_eq!(picture.dimensions(), pixels);
            assert_eq!(given, space);
            assert_eq!(picture, two_colors(pixels.0, pixels.1));
        }
    }

    #[gpui::test]
    fn a_smaller_image_mixes_only_colors_that_can_be_seen(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        let stripes = RgbaImage::from_fn(64, 64, |x, _| if x % 2 == 0 { RED } else { CLEAR });
        save(&folder, "stripes.png", &stripes);
        start(&folder, cx);
        let (picture, _) = look_up("stripes.png", Some(4.), None, cx).unwrap();
        assert_eq!(picture.dimensions(), (8, 8));
        let Rgba([red, green, blue, alpha]) = *picture.get_pixel(4, 4);
        assert!(red > 250 && green < 5 && blue < 5, "{red} {green} {blue}");
        assert!((100..156).contains(&alpha), "{alpha}");
    }

    #[gpui::test]
    fn a_drawing_is_sharp_at_every_size(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        folder.write("images/logo.svg", SVG);
        start(&folder, cx);
        for (width, pixels) in [(None, (40, 20)), (Some(100.), (200, 100))] {
            let (picture, _) = look_up("logo.svg", width, None, cx).unwrap();
            assert_eq!(picture.dimensions(), pixels);
            assert_eq!(*picture.get_pixel(pixels.0 - 1, pixels.1 - 1), RED);
        }
    }

    #[gpui::test]
    fn what_can_not_be_shown_is_explained(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        folder.write("images/text.png", "hello");
        folder.write("images/broken.svg", "<svg");
        folder.write("images/folder/text.txt", "");
        folder.write("secret.svg", SVG);
        start(&folder, cx);
        let outside = folder.path().join("secret.svg").display().to_string();
        for (name, expected) in [
            ("missing.png", "/images/missing.png. Put it there"),
            ("text.png", "it isn't a PNG"),
            ("broken.svg", "it has a mistake"),
            ("folder", "it isn't a file"),
            ("", "isn't the name of an image"),
            ("../secret.svg", "isn't the name of an image"),
            (&outside, "isn't the name of an image"),
            ("https://example.com/a.png", "isn't the name of an image"),
        ] {
            let error = look_up(name, None, None, cx).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
    }

    #[gpui::test]
    fn a_saved_image_is_read_again_and_told(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        let images = start(&folder, cx);
        let told = Rc::new(Cell::new(0));
        let heard = told.clone();
        cx.update(|cx| when_something_changes(move |_, _| heard.set(heard.get() + 1), cx));
        assert!(look_up("a.png", None, None, cx).is_err());
        for color in [RED, BLUE] {
            save(&folder, "a.png", &RgbaImage::from_pixel(2, 2, color));
            read_again(&images, &folder, cx);
            let (picture, _) = look_up("a.png", None, None, cx).unwrap();
            assert_eq!(*picture.get_pixel(0, 0), color);
        }
        assert_eq!(told.get(), 2);
    }

    #[gpui::test]
    fn not_every_size_is_kept_forever(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        save(&folder, "a.png", &two_colors(2, 2));
        let images = start(&folder, cx);
        for width in 1..=MOST_SIZES_KEPT + 10 {
            look_up("a.png", Some(width as f32), None, cx).unwrap();
        }
        images.read_with(cx, |images, _| assert_eq!(images.drawn.len(), 10));
    }

    /// What `Image` draws, at the places that a mod may give it.
    struct Pictures;

    impl Render for Pictures {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mut show = |name: &str, width| {
                let wanted = WantedSize {
                    width: Some(width),
                    height: None,
                };
                let found = look_up_image(name, wanted, window.scale_factor(), cx).unwrap();
                let picture = img(found.picture).flex_none();
                picture.w(found.size.width).h(found.size.height)
            };
            let pictures = [show("squares.png", px(32.)), show("logo.svg", px(40.))];
            div()
                .size_full()
                .bg(white())
                .flex()
                .gap_4()
                .children(pictures)
        }
    }

    /// Looks at real pixels. GPUI by itself blurs what is larger than its file.
    #[test]
    fn images_are_sharp_on_the_screen() {
        let folder = TemporaryFolder::new();
        let squares = |x, y| if (x + y) % 2 == 0 { RED } else { BLUE };
        save(&folder, "squares.png", &RgbaImage::from_fn(8, 8, squares));
        folder.write("images/logo.svg", SVG);
        let text_system = Arc::new(gpui::NoopTextSystem::new());
        let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(()), || {
            gpui_platform::current_headless_renderer()
        });
        cx.update(|cx| {
            let images = ConfigImages::start(cx);
            let folder = folder.path().join("images");
            images.update(cx, |images, cx| images.read_folder(folder, cx));
        });
        let window = cx
            .open_window(size(px(100.), px(50.)), |_, cx| cx.new(|_| Pictures))
            .unwrap();
        cx.run_until_parked();
        let screen = cx.capture_screenshot(window.into()).unwrap();
        let scale = screen.width() / 100;
        let count = |color| screen.pixels().filter(|pixel| **pixel == color).count() as u32;
        let (half_of_squares, logo) = (32 * 32 / 2, 40 * 20);
        assert_eq!(count(BLUE), half_of_squares * scale * scale);
        assert_eq!(count(RED), (half_of_squares + logo) * scale * scale);
        // Anything else would be a blurred edge.
        let others = screen.pixels().filter(|pixel| {
            let white = Rgba([255; 4]);
            ![RED, BLUE, white].contains(pixel)
        });
        assert_eq!(others.count(), 0);
    }
}

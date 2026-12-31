//! `Image`.

use super::describe_to_mods::{
    describe_component_without_id, finish_without_children, read_length, read_made,
};
use crate::{
    config_images::{WantedSize, check_image_name, look_up_image},
    images_from_websites::{WhyThereIsNoImage, look_up_image_from_website},
    mod_runtime::{
        find_who_shows_images_while_drawing, note_problem_of_the_mod_that_draws,
        note_warning_of_the_mod_that_draws,
    },
};
use gpui::{AnyElement, div, img, prelude::*, px, size};
use gpui_component::ActiveTheme as _;
use gpui_shell::{ComponentDescriptor, MaterializeRequest, anyhow};

/// If the mod says no size: of an image from a website, and of the gray box in the place of one
/// from the config that can't be shown.
const SIZE_WITHOUT_IMAGE: f32 = 16.;

#[derive(Clone)]
enum MadeImage {
    FromConfig { name: String },
    FromWebsite { address: String },
}

pub(super) fn describe_image() -> ComponentDescriptor {
    describe_component_without_id(
        "Image",
        "A picture of your own, from the folder `images/` in the config in use: \
         `Image.new(\"back.png\")` shows `configs/<config>/images/back.png`. It can be a PNG, \
         JPEG, GIF, WebP, BMP, ICO or SVG file, and keeps its colours. A GIF doesn't move. \
         `.w(20)`, `.h(20)` or `.size(20)` sets its size in pixels, and it is never stretched. \
         Without one, it has the size of the file. The view draws again by itself when the file \
         is saved. If it isn't there, you see a gray box, and `check` says why. It can't be \
         clicked: put it in a `div` with an `id` and `on_click`.\n\nOr a picture from a website: \
         `Image.new(\"https://i.scdn.co/image/abc\").size(48)`, only from the websites in \
         `\"websitesThisModMayShowImagesFrom\"` of the mod's `mod.json`, such as \
         `[\"https://i.scdn.co/\"]`. No SVG. Give it a size: it is 16 × 16 without one, and a \
         square with only a width or a height, whatever the file is. It is a gray box while it \
         is on its way, and if it fails. The mod can't find out which.",
        &["fileOrAddress"],
        |arguments| {
            let given = arguments[0].clone();
            // The address often comes from a website, so a wrong one is only a gray box. An error
            // here would take the whole view away.
            if given.contains("://") || given.starts_with("data:") {
                return Ok(MadeImage::FromWebsite { address: given });
            }
            check_image_name(&given)?;
            Ok(MadeImage::FromConfig { name: given })
        },
        Vec::new(),
        |request| match read_made(&request)? {
            MadeImage::FromConfig { name } => draw_image_from_config(&name, request),
            MadeImage::FromWebsite { address } => draw_image_from_website(&address, request),
        },
    )
}

fn draw_image_from_config(
    name: &str,
    mut request: MaterializeRequest<'_>,
) -> anyhow::Result<AnyElement> {
    let style = request.take_style();
    let (found, wanted, gray) = request.with_window_app(|window, cx| {
        let rem = window.rem_size();
        let wanted = WantedSize {
            width: read_length(style.size.width, rem),
            height: read_length(style.size.height, rem),
        };
        let found = look_up_image(name, wanted, window.scale_factor(), cx);
        Ok((found, wanted, cx.theme().border))
    })?;
    match found {
        Ok(found) => {
            let mut drawn = img(found.picture)
                .debug_selector(|| format!("image {name}"))
                .flex_none()
                .w(found.size.width)
                .h(found.size.height);
            drawn.style().refine(&style);
            finish_without_children(&mut request, drawn)
        }
        Err(problem) => {
            note_problem_of_the_mod_that_draws(problem);
            let side = wanted.width.or(wanted.height);
            let side = side.unwrap_or(px(SIZE_WITHOUT_IMAGE));
            let mut drawn = div()
                .debug_selector(|| format!("gray box of image {name}"))
                .flex_none()
                .size(side)
                .bg(gray);
            drawn.style().refine(&style);
            finish_without_children(&mut request, drawn)
        }
    }
}

/// Everything around the picture is the same before it is there, after that, and if it fails. The
/// mod could find out the size of something it drew, for example by how far it can scroll.
fn draw_image_from_website(
    address: &str,
    mut request: MaterializeRequest<'_>,
) -> anyhow::Result<AnyElement> {
    let style = request.take_style();
    let (found, space, gray) = request.with_window_app(|window, cx| {
        let rem = window.rem_size();
        let width = read_length(style.size.width, rem);
        let height = read_length(style.size.height, rem);
        let side = width.or(height).unwrap_or(px(SIZE_WITHOUT_IMAGE));
        let space = size(width.unwrap_or(side), height.unwrap_or(side));
        let found = match find_who_shows_images_while_drawing() {
            Some(shown_by) => look_up_image_from_website(
                address,
                &shown_by.mod_id,
                &shown_by.may_show_images_from,
                space,
                window.scale_factor(),
                cx,
            ),
            None => Err(WhyThereIsNoImage::IsRefused(
                "an image from a website can't be shown here".into(),
            )),
        };
        Ok((found, space, cx.theme().border))
    })?;
    let picture = found.unwrap_or_else(|why| {
        match why {
            WhyThereIsNoImage::IsRefused(problem) => note_problem_of_the_mod_that_draws(problem),
            WhyThereIsNoImage::Failed(problem) => note_warning_of_the_mod_that_draws(problem),
        }
        None
    });
    let name = match picture {
        Some(_) => format!("image {address}"),
        None => format!("gray box of image {address}"),
    };
    let mut drawn = div()
        .debug_selector(|| name)
        .relative()
        .flex_none()
        .w(space.width)
        .h(space.height)
        .map(|drawn| match picture {
            None => drawn.bg(gray),
            Some(picture) => {
                // Not in the layout, so that its shape changes nothing around it.
                let mut picture = img(picture).absolute().top_0().left_0().size_full();
                picture.style().corner_radii = style.corner_radii.clone();
                drawn.child(picture)
            }
        });
    drawn.style().refine(&style);
    finish_without_children(&mut request, drawn)
}

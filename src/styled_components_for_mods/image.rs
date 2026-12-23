//! `Image`.

use super::describe_to_mods::{
    describe_component_without_id, finish_without_children, read_length, read_made,
};
use crate::{
    config_images::{WantedSize, check_image_name, look_up_image},
    mod_runtime::note_problem_of_the_mod_that_draws,
};
use gpui::{AnyElement, div, img, prelude::*, px};
use gpui_component::ActiveTheme as _;
use gpui_shell::{ComponentDescriptor, MaterializeRequest, anyhow};

/// Of the gray box in the place of an image that can't be shown, if the mod says no size.
const SIZE_WITHOUT_IMAGE: f32 = 16.;

#[derive(Clone)]
struct MadeImage {
    name: String,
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
         clicked: put it in a `div` with an `id` and `on_click`.",
        &["file"],
        |arguments| {
            check_image_name(&arguments[0])?;
            Ok(MadeImage {
                name: arguments[0].clone(),
            })
        },
        Vec::new(),
        draw_image,
    )
}

fn draw_image(mut request: MaterializeRequest<'_>) -> anyhow::Result<AnyElement> {
    let MadeImage { name } = read_made(&request)?;
    let style = request.take_style();
    let (found, wanted, gray) = request.with_window_app(|window, cx| {
        let rem = window.rem_size();
        let wanted = WantedSize {
            width: read_length(style.size.width, rem),
            height: read_length(style.size.height, rem),
        };
        let found = look_up_image(&name, wanted, window.scale_factor(), cx);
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

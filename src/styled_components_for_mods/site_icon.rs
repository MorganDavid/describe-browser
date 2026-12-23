//! `SiteIcon`.

use super::describe_to_mods::{describe_component_without_id, finish_without_children, read_made};
use crate::site_icons::{SiteIconNow, look_up_icon};
use gpui::{
    AbsoluteLength, AnyElement, DefiniteLength, FontWeight, Length, Pixels, StyleRefinement, div,
    img, prelude::*, px,
};
use gpui_component::ActiveTheme as _;
use gpui_shell::{ComponentDescriptor, MaterializeRequest, anyhow};

const SIZE: f32 = 16.;
/// Of the gray box and the letter, as parts of the size.
const CORNERS: f32 = 0.3;
const LETTER: f32 = 0.6;

#[derive(Clone)]
struct MadeSiteIcon {
    url: String,
}

pub(super) fn describe_site_icon() -> ComponentDescriptor {
    describe_component_without_id(
        "SiteIcon",
        "The icon of a website, for the full address of one of its pages: \
         `SiteIcon.new(tab.url)`. While that is on its way, it is a gray box, and without an icon \
         it is the first letter of the website. You never load or save anything, and the view \
         draws again by itself. It is 16 × 16; `.size(20)` makes it larger.",
        &["url"],
        |arguments| {
            Ok(MadeSiteIcon {
                url: arguments[0].clone(),
            })
        },
        Vec::new(),
        draw_site_icon,
    )
}

fn draw_site_icon(mut request: MaterializeRequest<'_>) -> anyhow::Result<AnyElement> {
    let MadeSiteIcon { url } = read_made(&request)?;
    let style = request.take_style();
    let (icon, size, gray, letter_background, letter_color) =
        request.with_window_app(|window, cx| {
            let size = read_size(&style, window.rem_size()).unwrap_or(px(SIZE));
            let icon = look_up_icon(&url, cx.theme().is_dark(), cx);
            let theme = cx.theme();
            let (gray, primary) = (theme.border, theme.primary);
            Ok((icon, size, gray, primary, theme.primary_foreground))
        })?;
    let frame = div().flex().flex_none().items_center().justify_center();
    let frame = frame.size(size).overflow_hidden();
    let mut drawn = match icon {
        SiteIconNow::Known(picture) => frame
            .debug_selector(|| format!("icon of {url}"))
            .child(img(picture).size_full()),
        SiteIconNow::OnItsWay => frame
            .debug_selector(|| format!("gray box of {url}"))
            .rounded(size * CORNERS)
            .bg(gray),
        SiteIconNow::Missing => frame
            .debug_selector(|| format!("letter of {url}"))
            .rounded(size * CORNERS)
            .bg(letter_background)
            .text_color(letter_color)
            .text_size(size * LETTER)
            .font_weight(FontWeight::SEMIBOLD)
            .child(first_letter(&url)),
    };
    drawn.style().refine(&style);
    finish_without_children(&mut request, drawn)
}

/// What the mod asked for. `None` if that depends on what is around it.
fn read_size(style: &StyleRefinement, rem: Pixels) -> Option<Pixels> {
    match style.size.width? {
        Length::Definite(DefiniteLength::Absolute(AbsoluteLength::Pixels(size))) => Some(size),
        Length::Definite(DefiniteLength::Absolute(AbsoluteLength::Rems(size))) => {
            Some(size.to_pixels(rem))
        }
        _ => None,
    }
}

/// Of the name of the website, such as `G` for `https://www.github.com/`.
fn first_letter(url: &str) -> String {
    let name = url.split_once(':').map_or(url, |(_, rest)| rest);
    let name = name.strip_prefix("//").unwrap_or(name);
    let name = name.strip_prefix("www.").unwrap_or(name);
    let letter = name.chars().next().unwrap_or('?');
    letter.to_uppercase().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_letter_is_that_of_the_website() {
        for (url, letter) in [
            ("https://www.github.com/a", "G"),
            ("http://élan.example", "É"),
            ("data:text/html,Hello", "T"),
            ("https://", "?"),
            ("", "?"),
        ] {
            assert_eq!(first_letter(url), letter, "{url}");
        }
    }
}

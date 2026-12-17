//! What a new user sees instead of a browser: "This is just the beginning", with a card for each
//! template. It only asks. What choosing one does is up to whoever opens it, so it knows no
//! files and no browser. See docs/22-configs-plan.md#templates-and-app-mods.

use crate::{
    layout::render_strip_that_moves_window,
    mod_finder::ListedConfig,
    theme::{Color, Theme, size_of_one_rem},
};
use anyhow::Result;
use gpui::{
    App, Context, Div, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _, px, relative,
};

/// How round the corners of a drawn window are, inside its line. What fills a corner needs
/// it too, because GPUI doesn't cut that off.
const INSIDE_WINDOW: Pixels = px(9.);

/// Gets the name of the template. If it fails, the screen says why and stays.
pub type UseTemplate = Box<dyn Fn(&str, &mut Window, &mut App) -> Result<()>>;

pub struct FirstStartScreen {
    templates: Vec<ListedConfig>,
    use_template: UseTemplate,
    theme: Entity<Theme>,
    /// Why the last choice didn't work.
    problem: Option<SharedString>,
}

impl FirstStartScreen {
    pub fn new(
        templates: Vec<ListedConfig>,
        use_template: UseTemplate,
        theme: Entity<Theme>,
    ) -> Self {
        Self {
            templates,
            use_template,
            theme,
            problem: None,
        }
    }

    fn choose(&mut self, template: &str, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = (self.use_template)(template, window, cx);
        self.problem = chosen.err().map(|error| format!("{error:#}").into());
        cx.notify();
    }

    fn render_card(&self, template: &ListedConfig, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = self.theme.read(cx).colors();
        let name = template.name.clone();
        let id = SharedString::from(format!("template {name}"));
        div()
            .id(id.clone())
            .debug_selector(move || id.to_string())
            .w(px(340.))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .rounded(px(16.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.surface)
            .cursor_pointer()
            .hover({
                let (border, background) = (colors.primary, colors.secondary);
                move |card| card.border_color(border).bg(background)
            })
            .child(self.draw_template(&name, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(template.title.clone()),
                    )
                    .child(
                        div()
                            .text_color(colors.muted_foreground)
                            .child(template.description.clone()),
                    ),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.choose(&name, window, cx)))
    }

    /// A small window with that template in it, made of shapes, so that it is sharp on every
    /// screen. One that this box doesn't know is a window with only a page.
    fn draw_template(&self, template: &str, cx: &App) -> Div {
        let colors = self.theme.read(cx).colors();
        let shape = |width: f32, height: f32, color: Color| {
            let radius = (height / 2.).min(5.);
            div()
                .w(px(width))
                .h(px(height))
                .rounded(px(radius))
                .bg(color)
        };
        let button = |color: u32| div().size(px(6.)).rounded_full().bg(gpui::rgb(color));
        let buttons = || {
            let colors = [0xff5f57, 0xfebc2e, 0x28c840];
            div()
                .flex()
                .flex_none()
                .gap(px(4.))
                .children(colors.map(button))
        };
        let (line, shown) = (colors.border, colors.primary);
        let page = || {
            div()
                .flex_1()
                .p(px(18.))
                .flex()
                .flex_col()
                .gap(px(9.))
                .bg(colors.background)
                .child(shape(84., 11., colors.muted_foreground))
                .children([150., 138., 146., 96.].map(|width| shape(width, 6., line)))
        };
        let window = div()
            .w_full()
            .h(px(184.))
            .flex()
            .overflow_hidden()
            .rounded(INSIDE_WINDOW + px(1.))
            .border_1()
            .border_color(line)
            .bg(colors.surface);
        match template {
            "vertical-tabs" => {
                let tabs = [(62., false), (70., true), (52., false), (66., false)];
                let tab = |(width, is_shown): (f32, bool)| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .p(px(5.))
                        .rounded(px(5.))
                        .when(is_shown, |tab| tab.bg(colors.background))
                        .child(shape(8., 8., if is_shown { shown } else { line }))
                        .child(shape(width, 6., line))
                };
                let sidebar = div()
                    .w(px(112.))
                    .flex_none()
                    .p(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .border_r_1()
                    .border_color(line)
                    .child(buttons())
                    .child(
                        div()
                            .my(px(6.))
                            .h(px(16.))
                            .w_full()
                            .rounded(px(5.))
                            .border_1()
                            .border_color(line)
                            .bg(colors.background),
                    )
                    .children(tabs.map(tab));
                window.child(sidebar).child(page().rounded_r(INSIDE_WINDOW))
            }
            "horizontal-tabs" => {
                // The tab on screen is wide, because the address is in it.
                let tab = |width: f32, is_shown: bool| {
                    div()
                        .w(px(width))
                        .h(px(18.))
                        .px(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .rounded(px(5.))
                        .when(is_shown, |tab| {
                            tab.bg(colors.background).border_1().border_color(line)
                        })
                        .child(shape(8., 8., if is_shown { shown } else { line }).flex_none())
                        .child(div().w(relative(0.6)).h(px(5.)).rounded(px(2.)).bg(line))
                };
                let bar = div()
                    .w_full()
                    .px(px(8.))
                    .py(px(7.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .border_b_1()
                    .border_color(line)
                    .child(buttons())
                    .children([tab(52., false), tab(116., true), tab(52., false)]);
                window
                    .flex_col()
                    .child(bar)
                    .child(page().rounded_b(INSIDE_WINDOW))
            }
            _ => window.child(page().rounded(INSIDE_WINDOW)),
        }
    }
}

impl Render for FirstStartScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.read(cx);
        let colors = theme.colors();
        let (background, foreground) = (colors.background, colors.foreground);
        let (red, quiet) = (colors.destructive, colors.muted_foreground);
        let font_family = SharedString::from(theme.font().family.clone());
        window.set_rem_size(px(size_of_one_rem(theme.font())));
        let cards: Vec<_> = self
            .templates
            .iter()
            .map(|template| self.render_card(template, cx))
            .collect();
        let problem = self.problem.clone().map(|problem| {
            div()
                .debug_selector(|| "problem of first start".into())
                .max_w(px(700.))
                .text_color(red)
                .child(problem)
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(background)
            .text_sm()
            .text_color(foreground)
            .font_family(font_family)
            .child(render_strip_that_moves_window())
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(20.))
                    .pb(px(44.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .text_size(px(28.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("This is just the beginning"),
                            )
                            .child(
                                div().text_size(px(16.)).text_color(quiet).child(
                                    "Your agent can change anything you see in change-browse.",
                                ),
                            )
                            .child(
                                div()
                                    .mt(px(22.))
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("For now, choose how you'd like to start:"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_center()
                            .gap(px(24.))
                            .children(cards),
                    )
                    .children(problem),
            )
    }
}

use fluent_gpui_components::{
    AnimatedIconSource::{self, *},
    button, copy_button, fluent_text, with_tooltip,
};
use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px};

use super::home_settings::{example_section, page_header};

fn examples(items: &[(&'static str, AnimatedIconSource)]) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .gap(px(10.0))
        .children(items.iter().map(|&(name, source)| {
            button(format!("icon-demo-{name}"), name)
                .animated_icon(source)
                .height(38.0)
        }))
}

pub(super) fn render() -> AnyElement {
    let navigation = examples(&[
        ("Menu", Menu),
        ("Back", Back),
        ("Find", Find),
        ("Settings", Settings),
    ]);
    let disclosure = examples(&[
        ("Accept", Accept),
        ("Drop down", ChevronDown),
        ("Expand", ChevronUpDown),
        ("Tree node", ChevronRightDown),
    ]);
    let copy = div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(fluent_text("AnimatedIcon"))
        .child(with_tooltip(
            "icon-copy-tip",
            copy_button("icon-copy", "AnimatedIcon"),
            "Copy to clipboard",
        ));
    let custom = examples(&[
        ("Favorite", Favorite),
        ("Play / pause", PlayPause),
        ("Refresh", Refresh),
        ("Delete", Delete),
        ("Mute", Mute),
        ("Show password", Password),
        ("Lock", Lock),
        ("Theme", Theme),
        ("Download", Download),
    ]);
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "AnimatedIcon",
            "Press and release to preview motion. Click a toggle again to reverse it. Only Copy performs an action.",
        ))
        .child(example_section("WinUI navigation and search", navigation, None))
        .child(example_section("WinUI selection and disclosure", disclosure, None))
        .child(example_section("Gallery copy feedback", copy, None))
        .child(example_section("Custom icon animations", custom, None))
        .into_any_element()
}

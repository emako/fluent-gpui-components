use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, WindowControlArea, div,
    px,
};

use crate::icon::font_icon;
use crate::theme::{ActiveFluentTheme, metrics, rgb_bytes};

type Callback = Rc<dyn Fn(&mut Window, &mut App)>;

/// WinUI 3 custom `TitleBar` with draggable caption area and native Windows caption controls.
#[derive(IntoElement)]
pub struct TitleBar {
    id: ElementId,
    title: SharedString,
    subtitle: Option<SharedString>,
    icon: Option<SharedString>,
    tall: bool,
    show_back: bool,
    show_pane_toggle: bool,
    show_window_controls: bool,
    center_slot: Option<AnyElement>,
    trailing_slot: Option<AnyElement>,
    on_back: Option<Callback>,
    on_pane_toggle: Option<Callback>,
}

impl TitleBar {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            icon: None,
            tall: false,
            show_back: false,
            show_pane_toggle: false,
            show_window_controls: true,
            center_slot: None,
            trailing_slot: None,
            on_back: None,
            on_pane_toggle: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn tall(mut self, tall: bool) -> Self {
        self.tall = tall;
        self
    }

    pub fn show_back(mut self, show: bool) -> Self {
        self.show_back = show;
        self
    }

    pub fn show_pane_toggle(mut self, show: bool) -> Self {
        self.show_pane_toggle = show;
        self
    }

    pub fn show_window_controls(mut self, show: bool) -> Self {
        self.show_window_controls = show;
        self
    }

    pub fn center(mut self, el: impl IntoElement) -> Self {
        self.center_slot = Some(el.into_any_element());
        self
    }

    pub fn trailing(mut self, el: impl IntoElement) -> Self {
        self.trailing_slot = Some(el.into_any_element());
        self
    }

    pub fn on_back(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.show_back = true;
        self.on_back = Some(Rc::new(f));
        self
    }

    pub fn on_pane_toggle(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.show_pane_toggle = true;
        self.on_pane_toggle = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let height = if self.tall { 48.0 } else { 32.0 };
        let hover_bg = colors.subtle_fill_secondary;
        let active_bg = colors.subtle_fill_tertiary;
        let close_hover = rgb_bytes(0xc4, 0x2b, 0x1c);
        let close_fg = rgb_bytes(255, 255, 255);
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let maximized = window.is_maximized();

        let id_str = self.id.to_string();
        let mut left = div().flex().items_center().gap(px(4.0)).pl(px(8.0));

        if self.show_back {
            let mut back_btn = div()
                .id(ElementId::Name(format!("{id_str}-back").into()))
                .size(px(32.0))
                .rounded(px(metrics::CORNER_RADIUS))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
                .child(font_icon("Back").size(16.0).color(text_primary));
            if let Some(cb) = self.on_back {
                back_btn = back_btn.on_click(move |_, w, cx| cb(w, cx));
            }
            left = left.child(back_btn);
        }

        if self.show_pane_toggle {
            let mut pane_btn = div()
                .id(ElementId::Name(format!("{id_str}-pane").into()))
                .size(px(32.0))
                .rounded(px(metrics::CORNER_RADIUS))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
                .child(font_icon("GlobalNavButton").size(16.0).color(text_primary));
            if let Some(cb) = self.on_pane_toggle {
                pane_btn = pane_btn.on_click(move |_, w, cx| cb(w, cx));
            }
            left = left.child(pane_btn);
        }

        if let Some(icon) = self.icon.filter(|icon| !icon.is_empty()) {
            left = left.child(
                div()
                    .pl(px(6.0))
                    .pr(px(4.0))
                    .child(font_icon(icon).size(16.0).color(text_primary)),
            );
        }

        left = left.child(
            div()
                .pl(px(6.0))
                .flex()
                .items_baseline()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(text_primary)
                        .child(self.title),
                )
                .children(self.subtitle.map(|sub| {
                    div()
                        .text_size(px(12.0))
                        .text_color(text_secondary)
                        .child(sub)
                })),
        );

        let mut bar = div()
            .id(self.id)
            .w_full()
            .h(px(height))
            .flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .child(left)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .window_control_area(WindowControlArea::Drag)
                    .children(self.center_slot),
            );

        let mut right = div().flex().items_center().h_full();
        if let Some(trailing) = self.trailing_slot {
            right = right.child(div().flex().items_center().pr(px(8.0)).child(trailing));
        }

        if self.show_window_controls {
            let min_btn = div()
                .id(ElementId::Name(format!("{id_str}-min").into()))
                .w(px(46.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .window_control_area(WindowControlArea::Min)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
                .on_click(|_, window, _| window.minimize_window())
                .child(font_icon("ChromeMinimize").size(10.5).color(text_primary));

            let max_glyph = if maximized {
                "ChromeRestore"
            } else {
                "ChromeMaximize"
            };
            let max_btn = div()
                .id(ElementId::Name(format!("{id_str}-max").into()))
                .w(px(46.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .window_control_area(WindowControlArea::Max)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
                .on_click(|_, window, _| window.zoom_window())
                .child(font_icon(max_glyph).size(10.5).color(text_primary));

            let close_btn = div()
                .id(ElementId::Name(format!("{id_str}-close").into()))
                .w(px(46.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .window_control_area(WindowControlArea::Close)
                .cursor_pointer()
                .hover(move |s| s.bg(close_hover).text_color(close_fg))
                .on_click(|_, window, _| window.remove_window())
                .child(font_icon("ChromeClose").size(10.5).color(text_primary));

            right = right.child(min_btn).child(max_btn).child(close_btn);
        }

        bar = bar.child(right);
        bar
    }
}

pub fn title_bar(id: impl Into<ElementId>, title: impl Into<SharedString>) -> TitleBar {
    TitleBar::new(id, title)
}

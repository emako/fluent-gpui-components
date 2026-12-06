use std::rc::Rc;

use gpui::{
    AnyElement, App, Corners, Edges, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, anchored,
    deferred, div, point, px,
};

use crate::controls::basic_input::{Button, ButtonStyle};
use crate::controls::primitives::{
    POPUP_FLYOUT_OFFSET_DIP, PopupAnimStyle, PopupPlacement, anchor_bounds_tracker,
    compute_popup_position, eval_popup_menu_frame_directed, hairline_px, inner_border_stroke_layer,
    inner_border_surface_layer, step_popup_open_progress,
};
use crate::icon::font_icon;
use crate::motion::{Easing, FluentAnimator, anim_key};
use crate::theme::{ActiveFluentTheme, metrics, rgba_bytes};

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App)>;
type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Entry in a `MenuFlyout` or `MenuBar` dropdown.
#[derive(Clone, Debug)]
pub enum MenuFlyoutEntry {
    Item {
        label: SharedString,
        icon: Option<SharedString>,
        shortcut: Option<SharedString>,
        checked: Option<bool>,
        disabled: bool,
    },
    Separator,
}

impl MenuFlyoutEntry {
    pub fn item(label: impl Into<SharedString>) -> Self {
        MenuFlyoutEntry::Item {
            label: label.into(),
            icon: None,
            shortcut: None,
            checked: None,
            disabled: false,
        }
    }

    pub fn with_icon(label: impl Into<SharedString>, icon: impl Into<SharedString>) -> Self {
        MenuFlyoutEntry::Item {
            label: label.into(),
            icon: Some(icon.into()),
            shortcut: None,
            checked: None,
            disabled: false,
        }
    }

    pub fn with_shortcut(
        label: impl Into<SharedString>,
        icon: Option<&str>,
        shortcut: impl Into<SharedString>,
    ) -> Self {
        MenuFlyoutEntry::Item {
            label: label.into(),
            icon: icon.map(SharedString::from),
            shortcut: Some(shortcut.into()),
            checked: None,
            disabled: false,
        }
    }

    pub fn toggle(label: impl Into<SharedString>, checked: bool) -> Self {
        MenuFlyoutEntry::Item {
            label: label.into(),
            icon: None,
            shortcut: None,
            checked: Some(checked),
            disabled: false,
        }
    }
}

/// WinUI 3 `MenuFlyout` surface.
#[derive(IntoElement)]
pub struct MenuFlyout {
    id: ElementId,
    entries: Vec<MenuFlyoutEntry>,
    width: f32,
    upward: bool,
    progress_override: Option<f32>,
    on_select: Option<IndexCallback>,
}

impl MenuFlyout {
    pub fn new(id: impl Into<ElementId>, entries: Vec<MenuFlyoutEntry>) -> Self {
        Self {
            id: id.into(),
            entries,
            width: 220.0,
            upward: false,
            progress_override: None,
            on_select: None,
        }
    }

    pub fn estimated_height(entries: &[MenuFlyoutEntry]) -> f32 {
        let items_h: f32 = entries
            .iter()
            .map(|e| match e {
                MenuFlyoutEntry::Separator => 7.0,
                MenuFlyoutEntry::Item { .. } => 32.0,
            })
            .sum();
        let gaps_h = entries.len().saturating_sub(1) as f32 * 2.0;
        (8.0 + items_h + gaps_h).max(36.0)
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn upward(mut self, upward: bool) -> Self {
        self.upward = upward;
        self
    }

    pub fn progress(mut self, eased: f32) -> Self {
        self.progress_override = Some(eased);
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for MenuFlyout {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let eased = match self.progress_override {
            Some(p) => p,
            None => step_popup_open_progress(key, true, PopupAnimStyle::Menu, window, cx)
                .map(|(e, _)| e)
                .unwrap_or(1.0),
        };
        let full_h = Self::estimated_height(&self.entries);
        let reveal = eval_popup_menu_frame_directed(full_h, eased, self.upward);
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let text_primary = colors.text_primary;
        let text_secondary = colors.text_secondary;
        let text_disabled = colors.text_disabled;
        let on_select = self.on_select;

        let mut content = div()
            .relative()
            .top(px(reveal.content_offset_y))
            .w(px(self.width))
            .p(px(4.0))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(2.0));

        for (i, entry) in self.entries.into_iter().enumerate() {
            match entry {
                MenuFlyoutEntry::Separator => {
                    content = content.child(
                        div()
                            .my(px(3.0))
                            .h(px(1.0))
                            .w_full()
                            .bg(colors.divider_stroke_default),
                    );
                }
                MenuFlyoutEntry::Item {
                    label,
                    icon,
                    shortcut,
                    checked,
                    disabled,
                } => {
                    let fg = if disabled {
                        text_disabled
                    } else {
                        text_primary
                    };
                    let cb = on_select.clone();
                    let mut row = div()
                        .id(ElementId::Name(format!("{id_str}-mi-{i}").into()))
                        .h(px(32.0))
                        .px(px(10.0))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0));

                    if !disabled {
                        row = row.cursor_pointer().hover(move |s| s.bg(hover_bg));
                        if let Some(cb) = cb {
                            row = row.on_click(move |_, w, cx| cb(i, w, cx));
                        }
                    }

                    let mut left = div().flex().items_center().gap(px(10.0));
                    if let Some(is_checked) = checked {
                        left = left.child(
                            div()
                                .w(px(16.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .children(
                                    is_checked.then(|| font_icon("CheckMark").size(12.0).color(fg)),
                                ),
                        );
                    } else if let Some(icon) = icon {
                        left = left.child(
                            div()
                                .w(px(16.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(font_icon(icon).size(16.0).color(fg)),
                        );
                    }
                    left = left.child(div().text_size(px(13.0)).text_color(fg).child(label));
                    row = row.child(left);

                    if let Some(sc) = shortcut {
                        row = row.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(text_secondary)
                                .child(sc),
                        );
                    }
                    content = content.child(row);
                }
            }
        }

        let radius = px(metrics::OVERLAY_CORNER_RADIUS);
        let mut shell = div()
            .id(self.id)
            .relative()
            .opacity(reveal.opacity)
            .w(px(self.width))
            .rounded(radius)
            .shadow_lg()
            .overflow_hidden()
            .child(inner_border_surface_layer(
                colors.flyout_background,
                colors.flyout_border,
                Corners::all(radius),
                Edges::all(true),
            ))
            .child(content);
        if eased < 0.999 {
            shell = shell.h(px(reveal.visible_h.max(1.0)));
        }
        shell
    }
}

pub fn menu_flyout(id: impl Into<ElementId>, entries: Vec<MenuFlyoutEntry>) -> MenuFlyout {
    MenuFlyout::new(id, entries)
}

/// Top-level `MenuBar` menu descriptor.
#[derive(Clone, Debug)]
pub struct MenuBarGroup {
    pub title: SharedString,
    pub items: Vec<MenuFlyoutEntry>,
}

/// WinUI 3 `MenuBar` with clickable top-level items and anchored dropdown flyout.
#[derive(IntoElement)]
pub struct MenuBar {
    id: ElementId,
    groups: Vec<MenuBarGroup>,
    open_group: Option<usize>,
    on_toggle_group: Option<Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>>,
    on_select: Option<Rc<dyn Fn(usize, usize, &mut Window, &mut App)>>,
}

impl MenuBar {
    pub fn new(id: impl Into<ElementId>, groups: Vec<MenuBarGroup>) -> Self {
        Self {
            id: id.into(),
            groups,
            open_group: None,
            on_toggle_group: None,
            on_select: None,
        }
    }

    pub fn open_group(mut self, open: Option<usize>) -> Self {
        self.open_group = open;
        self
    }

    pub fn on_toggle_group(
        mut self,
        f: impl Fn(Option<usize>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle_group = Some(Rc::new(f));
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for MenuBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let text_primary = colors.text_primary;
        let open_group = self.open_group;
        let on_toggle = self.on_toggle_group;
        let on_select = self.on_select;

        let mut bar = div().flex().items_center().gap(px(4.0));
        let mut open_flyout: Option<(u64, f32, f32, MenuFlyout)> = None;

        for (gi, group) in self.groups.into_iter().enumerate() {
            let is_open = open_group == Some(gi);
            let next = if is_open { None } else { Some(gi) };
            let cb_tog = on_toggle.clone();
            let btn_id = ElementId::Name(format!("{id_str}-mb-{gi}").into());
            let btn_key = anim_key(&btn_id);
            let mf_id = ElementId::Name(format!("{id_str}-mf-{gi}").into());
            let mf_key = anim_key(&mf_id);
            let popup_anim =
                step_popup_open_progress(mf_key, is_open, PopupAnimStyle::Menu, window, cx);
            let mut btn = div()
                .id(btn_id)
                .relative()
                .h(px(32.0))
                .px(px(10.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .cursor_pointer()
                .bg(if is_open {
                    hover_bg
                } else {
                    gpui::transparent_black()
                })
                .hover(move |s| s.bg(hover_bg))
                .text_size(px(14.0))
                .text_color(text_primary)
                .child(anchor_bounds_tracker(btn_key))
                .child(group.title);
            if let Some(cb) = cb_tog {
                btn = btn.on_click(move |_, w, cx| cb(next, w, cx));
            }
            bar = bar.child(btn);

            if let Some((eased, _)) = popup_anim {
                let est_h = MenuFlyout::estimated_height(&group.items);
                let cb_sel = on_select.clone();
                let mut mf = MenuFlyout::new(mf_id, group.items).progress(eased);
                if let Some(cb) = cb_sel {
                    mf = mf.on_select(move |ii, w, cx| cb(gi, ii, w, cx));
                }
                open_flyout = Some((btn_key, est_h, eased, mf));
            }
        }

        let mut root = div()
            .id(self.id)
            .relative()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(bar);
        if let Some((btn_key, est_h, eased, flyout)) = open_flyout {
            if let Some(anchor) = FluentAnimator::anchor_bounds(btn_key, cx) {
                let pos = compute_popup_position(
                    anchor,
                    220.0,
                    est_h,
                    PopupPlacement::BottomEdgeLeft,
                    window.viewport_size(),
                );
                let upward = pos.final_placement.is_top();
                let reveal = eval_popup_menu_frame_directed(est_h, eased, upward);
                let draw_y = if upward && eased < 0.999 {
                    pos.y + (est_h - reveal.visible_h)
                } else {
                    pos.y
                };
                let dismiss_cb = on_toggle;
                let mut popup_wrap = div().child(flyout.upward(upward));
                if let Some(cb) = dismiss_cb {
                    popup_wrap = popup_wrap.on_mouse_down_out(move |ev, w, cx| {
                        if anchor.contains(&ev.position) {
                            return;
                        }
                        cb(None, w, cx);
                    });
                }
                root = root.child(
                    deferred(
                        anchored()
                            .position(point(px(pos.x), px(draw_y)))
                            .snap_to_window()
                            .child(popup_wrap),
                    )
                    .with_priority(10),
                );
            } else {
                FluentAnimator::schedule_frame(window, cx);
            }
        }
        root
    }
}

pub fn menu_bar(id: impl Into<ElementId>, groups: Vec<MenuBarGroup>) -> MenuBar {
    MenuBar::new(id, groups)
}

/// CommandBar command entry.
#[derive(Clone, Debug)]
pub enum CommandBarItem {
    Button {
        label: SharedString,
        icon: SharedString,
    },
    Toggle {
        label: SharedString,
        icon: SharedString,
        checked: bool,
    },
    Separator,
}

/// WinUI 3 `CommandBar` with primary app bar buttons, toggles, separators, and overflow menu toggle.
#[derive(IntoElement)]
pub struct CommandBar {
    id: ElementId,
    primary: Vec<CommandBarItem>,
    secondary: Vec<SharedString>,
    show_labels: bool,
    overflow_open: bool,
    on_primary: Option<IndexCallback>,
    on_secondary: Option<IndexCallback>,
    on_toggle_overflow: Option<ClickCallback>,
}

impl CommandBar {
    pub fn new(id: impl Into<ElementId>, primary: Vec<CommandBarItem>) -> Self {
        Self {
            id: id.into(),
            primary,
            secondary: Vec::new(),
            show_labels: true,
            overflow_open: false,
            on_primary: None,
            on_secondary: None,
            on_toggle_overflow: None,
        }
    }

    pub fn secondary(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.secondary = items.into_iter().map(Into::into).collect();
        self
    }

    pub fn show_labels(mut self, show: bool) -> Self {
        self.show_labels = show;
        self
    }

    pub fn overflow_open(mut self, open: bool) -> Self {
        self.overflow_open = open;
        self
    }

    pub fn on_primary(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_primary = Some(Rc::new(f));
        self
    }

    pub fn on_secondary(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_secondary = Some(Rc::new(f));
        self
    }

    pub fn on_toggle_overflow(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_toggle_overflow = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for CommandBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let accent = colors.accent_default;
        let text_primary = colors.text_primary;
        let on_accent = colors.text_on_accent_primary;
        let on_primary = self.on_primary;

        let mut bar = div()
            .w_full()
            .relative()
            .px(px(6.0))
            .py(px(4.0))
            .rounded(px(metrics::CORNER_RADIUS))
            .flex()
            .items_center()
            .justify_between()
            .child(inner_border_surface_layer(
                colors.layer_default,
                colors.card_stroke_default,
                Corners::all(px(metrics::CORNER_RADIUS)),
                Edges::all(true),
            ));

        let mut left = div().flex().items_center().gap(px(2.0));
        for (i, item) in self.primary.into_iter().enumerate() {
            match item {
                CommandBarItem::Separator => {
                    left = left.child(
                        div()
                            .mx(px(4.0))
                            .w(px(1.0))
                            .h(px(24.0))
                            .bg(colors.divider_stroke_default),
                    );
                }
                CommandBarItem::Button { label, icon } => {
                    let cb = on_primary.clone();
                    let mut btn = div()
                        .id(ElementId::Name(format!("{id_str}-cb-{i}").into()))
                        .h(px(36.0))
                        .px(px(10.0))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(font_icon(icon).size(16.0).color(text_primary));
                    if self.show_labels {
                        btn = btn.child(
                            div()
                                .text_size(px(13.0))
                                .text_color(text_primary)
                                .child(label),
                        );
                    }
                    if let Some(cb) = cb {
                        btn = btn.on_click(move |_, w, cx| cb(i, w, cx));
                    }
                    left = left.child(btn);
                }
                CommandBarItem::Toggle {
                    label,
                    icon,
                    checked,
                } => {
                    let cb = on_primary.clone();
                    let fg = if checked { on_accent } else { text_primary };
                    let mut btn = div()
                        .id(ElementId::Name(format!("{id_str}-cbt-{i}").into()))
                        .h(px(36.0))
                        .px(px(10.0))
                        .rounded(px(4.0))
                        .bg(if checked {
                            accent
                        } else {
                            gpui::transparent_black()
                        })
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .cursor_pointer()
                        .child(font_icon(icon).size(16.0).color(fg));
                    if !checked {
                        btn = btn.hover(move |s| s.bg(hover_bg));
                    }
                    if self.show_labels {
                        btn = btn.child(div().text_size(px(13.0)).text_color(fg).child(label));
                    }
                    if let Some(cb) = cb {
                        btn = btn.on_click(move |_, w, cx| cb(i, w, cx));
                    }
                    left = left.child(btn);
                }
            }
        }
        bar = bar.child(left);

        if !self.secondary.is_empty() {
            let mut more = div()
                .id(ElementId::Name(format!("{id_str}-more").into()))
                .size(px(36.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(font_icon("More").size(20.0).color(text_primary));
            if let Some(cb) = self.on_toggle_overflow {
                more = more.on_click(move |_, w, cx| cb(w, cx));
            }
            bar = bar.child(more);
        }

        let mut root = div()
            .id(self.id)
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(bar);
        let ovf_id = ElementId::Name(format!("{id_str}-ovf").into());
        let ovf_key = anim_key(&ovf_id);
        let ovf_open = self.overflow_open && !self.secondary.is_empty();
        let ovf_anim =
            step_popup_open_progress(ovf_key, ovf_open, PopupAnimStyle::Menu, window, cx);
        if let Some((eased, _)) = ovf_anim {
            let entries: Vec<MenuFlyoutEntry> = self
                .secondary
                .into_iter()
                .map(MenuFlyoutEntry::item)
                .collect();
            let mut flyout = MenuFlyout::new(ovf_id, entries).progress(eased);
            if let Some(cb) = self.on_secondary {
                flyout = flyout.on_select(move |i, w, cx| cb(i, w, cx));
            }
            root = root.child(div().flex().justify_end().child(flyout));
        }
        root
    }
}

pub fn command_bar(id: impl Into<ElementId>, primary: Vec<CommandBarItem>) -> CommandBar {
    CommandBar::new(id, primary)
}

/// WinUI 3 `ContentDialog` modal overlay card.
#[derive(IntoElement)]
pub struct ContentDialog {
    id: ElementId,
    title: SharedString,
    body: Option<AnyElement>,
    primary_text: Option<SharedString>,
    secondary_text: Option<SharedString>,
    close_text: SharedString,
    on_primary: Option<ClickCallback>,
    on_secondary: Option<ClickCallback>,
    on_close: Option<ClickCallback>,
}

impl ContentDialog {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            body: None,
            primary_text: None,
            secondary_text: None,
            close_text: SharedString::from("Close"),
            on_primary: None,
            on_secondary: None,
            on_close: None,
        }
    }

    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }

    pub fn primary(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.primary_text = Some(label.into());
        self.on_primary = Some(Rc::new(f));
        self
    }

    pub fn secondary(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.secondary_text = Some(label.into());
        self.on_secondary = Some(Rc::new(f));
        self
    }

    pub fn close(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.close_text = label.into();
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ContentDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let pop_t = FluentAnimator::step_scalar(
            key,
            1.0,
            0.200,
            Easing::Bezier(0.1, 0.9, 0.2, 1.0),
            window,
            cx,
        );
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();

        let mut footer = div()
            .w_full()
            .px(px(24.0))
            .py(px(18.0))
            .bg(colors.solid_background_secondary)
            .border_t_1()
            .border_color(colors.divider_stroke_default)
            .flex()
            .items_center()
            .justify_end()
            .gap(px(8.0));

        if let Some(p_lbl) = self.primary_text {
            let mut btn = Button::new(ElementId::Name(format!("{id_str}-prim").into()), p_lbl)
                .style(ButtonStyle::Accent);
            if let Some(cb) = self.on_primary {
                btn = btn.on_click(move |w, cx| cb(w, cx));
            }
            footer = footer.child(btn);
        }
        if let Some(s_lbl) = self.secondary_text {
            let mut btn = Button::new(ElementId::Name(format!("{id_str}-sec").into()), s_lbl);
            if let Some(cb) = self.on_secondary {
                btn = btn.on_click(move |w, cx| cb(w, cx));
            }
            footer = footer.child(btn);
        }
        let mut close_btn = Button::new(
            ElementId::Name(format!("{id_str}-cls").into()),
            self.close_text,
        );
        if let Some(cb) = self.on_close {
            close_btn = close_btn.on_click(move |w, cx| cb(w, cx));
        }
        footer = footer.child(close_btn);

        div()
            .id(self.id)
            .w_full()
            .p(px(20.0))
            .rounded(px(metrics::CARD_CORNER_RADIUS))
            .bg(rgba_bytes(0, 0, 0, (0x48 as f32 * pop_t) as u8))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .relative()
                    .top(px(14.0 * (1.0 - pop_t)))
                    .relative()
                    .opacity(pop_t)
                    .w(px(420.0))
                    .rounded(px(metrics::OVERLAY_CORNER_RADIUS))
                    .p(hairline_px(window))
                    .shadow_lg()
                    .overflow_hidden()
                    .child(
                        div()
                            .w_full()
                            .rounded(px((metrics::OVERLAY_CORNER_RADIUS
                                - f32::from(hairline_px(window)))
                            .max(0.0)))
                            .bg(colors.flyout_background)
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .p(px(24.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .text_size(px(20.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.text_primary)
                                            .child(self.title),
                                    )
                                    .children(self.body),
                            )
                            .child(footer),
                    )
                    .child(inner_border_stroke_layer(
                        colors.flyout_border,
                        Corners::all(px(metrics::OVERLAY_CORNER_RADIUS)),
                        Edges::all(true),
                    )),
            )
    }
}

pub fn content_dialog(id: impl Into<ElementId>, title: impl Into<SharedString>) -> ContentDialog {
    ContentDialog::new(id, title)
}

/// WinUI 3 `TeachingTip` callout card.
#[derive(IntoElement)]
pub struct TeachingTip {
    id: ElementId,
    title: SharedString,
    subtitle: SharedString,
    icon: Option<SharedString>,
    action_text: Option<SharedString>,
    close_text: Option<SharedString>,
    on_action: Option<ClickCallback>,
    on_close: Option<ClickCallback>,
}

impl TeachingTip {
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        subtitle: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: subtitle.into(),
            icon: None,
            action_text: None,
            close_text: Some(SharedString::from("Got it")),
            on_action: None,
            on_close: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.action_text = Some(label.into());
        self.on_action = Some(Rc::new(f));
        self
    }

    pub fn close(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.close_text = Some(label.into());
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for TeachingTip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let pop_t = step_popup_open_progress(key, true, PopupAnimStyle::Flyout, window, cx)
            .map(|(e, _)| e)
            .unwrap_or(1.0);
        let _flyout_offset = POPUP_FLYOUT_OFFSET_DIP * (1.0 - pop_t);
        let colors = &cx.fluent_theme().colors;
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let on_close_x = self.on_close.clone();

        let mut header = div().flex().items_start().justify_between().gap(px(12.0));
        let mut title_row = div().flex().items_center().gap(px(8.0));
        if let Some(icon) = self.icon {
            title_row = title_row.child(font_icon(icon).size(16.0).color(colors.accent_default));
        }
        title_row = title_row.child(
            div()
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary)
                .child(self.title),
        );
        header = header.child(title_row);

        let mut close_x = div()
            .id(ElementId::Name(format!("{id_str}-x").into()))
            .size(px(28.0))
            .rounded(px(4.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .child(font_icon("Close").size(14.0).color(colors.text_secondary));
        if let Some(cb) = on_close_x {
            close_x = close_x.on_click(move |_, w, cx| cb(w, cx));
        }
        header = header.child(close_x);

        let mut buttons = div().flex().items_center().gap(px(8.0)).pt(px(6.0));
        if let Some(act) = self.action_text {
            let mut b = Button::new(ElementId::Name(format!("{id_str}-act").into()), act).accent();
            if let Some(cb) = self.on_action {
                b = b.on_click(move |w, cx| cb(w, cx));
            }
            buttons = buttons.child(b);
        }
        if let Some(cls) = self.close_text {
            let mut b = Button::new(ElementId::Name(format!("{id_str}-cls").into()), cls);
            if let Some(cb) = self.on_close {
                b = b.on_click(move |w, cx| cb(w, cx));
            }
            buttons = buttons.child(b);
        }

        div()
            .id(self.id)
            .relative()
            .top(px(16.0 * (1.0 - pop_t)))
            .opacity(pop_t)
            .relative()
            .w(px(340.0))
            .p(px(16.0))
            .rounded(px(metrics::OVERLAY_CORNER_RADIUS))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(inner_border_surface_layer(
                colors.flyout_background,
                colors.flyout_border,
                Corners::all(px(metrics::OVERLAY_CORNER_RADIUS)),
                Edges::all(true),
            ))
            .child(header)
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(colors.text_secondary)
                    .child(self.subtitle),
            )
            .child(buttons)
    }
}

pub fn teaching_tip(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
) -> TeachingTip {
    TeachingTip::new(id, title, subtitle)
}

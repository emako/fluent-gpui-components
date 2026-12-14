use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, FontWeight, Global, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::controls::list_view::{ListItemState, ListItemStyle, step_selection_pill_progress};
use crate::controls::scroll_viewer::scroll_viewer;
use crate::motion::anim_key;
use crate::theme::{ActiveFluentTheme, metrics};

type IndexCallback = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type ListBoxCustomCallback = Rc<dyn Fn(usize, ListItemState) -> AnyElement>;

struct ListBoxRuntime {
    focus: FocusHandle,
    hover_item: Option<usize>,
    pressed_item: Option<usize>,
    focused_row: Option<usize>,
    keyboard_focus: bool,
}

#[derive(Default)]
struct ListBoxStore {
    states: HashMap<u64, ListBoxRuntime>,
}

impl Global for ListBoxStore {}

impl ListBoxStore {
    fn ensure_entry(key: u64, cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        if !cx.global::<Self>().states.contains_key(&key) {
            let focus = cx.focus_handle();
            cx.global_mut::<Self>().states.insert(
                key,
                ListBoxRuntime {
                    focus,
                    hover_item: None,
                    pressed_item: None,
                    focused_row: None,
                    keyboard_focus: false,
                },
            );
        }
    }

    fn snapshot(
        key: u64,
        cx: &mut App,
    ) -> (
        FocusHandle,
        Option<usize>,
        Option<usize>,
        Option<usize>,
        bool,
    ) {
        Self::ensure_entry(key, cx);
        let st = &cx.global::<Self>().states[&key];
        (
            st.focus.clone(),
            st.hover_item,
            st.pressed_item,
            st.focused_row,
            st.keyboard_focus,
        )
    }

    fn set_hover(key: u64, item: Option<usize>, cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        if st.hover_item == item {
            false
        } else {
            st.hover_item = item;
            true
        }
    }

    fn clear_hover_if(key: u64, item: usize, cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        if st.hover_item == Some(item) {
            st.hover_item = None;
            true
        } else {
            false
        }
    }

    fn set_pressed(key: u64, item: Option<usize>, cx: &mut App) -> bool {
        let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) else {
            return false;
        };
        if st.pressed_item == item {
            false
        } else {
            st.pressed_item = item;
            true
        }
    }

    fn set_focused(key: u64, row: Option<usize>, by_keyboard: bool, cx: &mut App) {
        if let Some(st) = cx.global_mut::<Self>().states.get_mut(&key) {
            st.focused_row = row;
            st.keyboard_focus = by_keyboard;
        }
    }

    fn focused_row(key: u64, cx: &App) -> Option<usize> {
        cx.global::<Self>()
            .states
            .get(&key)
            .and_then(|st| st.focused_row)
    }
}

enum ListBoxItems {
    Strings(Vec<SharedString>),
    Elements(Vec<AnyElement>),
    Custom {
        count: usize,
        render: ListBoxCustomCallback,
    },
}

impl ListBoxItems {
    fn len(&self) -> usize {
        match self {
            Self::Strings(v) => v.len(),
            Self::Elements(v) => v.len(),
            Self::Custom { count, .. } => *count,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum ListBoxHeight {
    #[default]
    Auto,
    Fixed(f32),
    Max(f32),
    Flex1,
    Fill,
}

/// WinUI 3 `ListBox` inline list control ported from `vendor/fluxent`
/// (`flux_listbox_record`, `listbox_item_fill`, `list_item_apply_chrome`).
///
/// Unlike `ListView`, `ListBox` has no selection indicator pill: in standard
/// mode rows are flush full-width rectangles inside a rounded `list_box_bg`
/// surface, and selection fills the row with `accent_default` at WinUI's
/// 0.6 / 0.8 / 0.9 opacities (`0x99` / `0xcc` / `0xe6`).
///
/// Supports plain text items (`ListBox::new` / `list_box`), arbitrary custom
/// row elements (`ListBox::with_items` / `list_box_items`), and fully
/// custom-styled state-aware rows (`ListBox::custom` / `list_box_custom`).
#[derive(IntoElement)]
pub struct ListBox {
    id: ElementId,
    items: ListBoxItems,
    selected: Option<usize>,
    bordered: bool,
    transparent: bool,
    height_mode: ListBoxHeight,
    item_height: Option<f32>,
    item_style: ListItemStyle,
    gap: f32,
    pad_x: f32,
    pad_y: f32,
    on_select: Option<IndexCallback>,
}

impl ListBox {
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            items: ListBoxItems::Strings(items.into_iter().map(Into::into).collect()),
            selected: None,
            bordered: true,
            transparent: false,
            height_mode: ListBoxHeight::Auto,
            item_height: Some(40.0),
            item_style: ListItemStyle::Standard,
            gap: 0.0,
            pad_x: 0.0,
            pad_y: 0.0,
            on_select: None,
        }
    }

    /// Create a `ListBox` with arbitrary custom row elements (e.g. multi-line
    /// title/subtitle rows with status pills).
    ///
    /// Uses standard WinUI `ListBox` selection/hover chrome and auto-sizes row
    /// heights to fit content unless `.item_height(...)` is specified.
    pub fn with_items<E: IntoElement>(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = E>,
    ) -> Self {
        Self {
            id: id.into(),
            items: ListBoxItems::Elements(
                items
                    .into_iter()
                    .map(IntoElement::into_any_element)
                    .collect(),
            ),
            selected: None,
            bordered: true,
            transparent: false,
            height_mode: ListBoxHeight::Auto,
            item_height: None,
            item_style: ListItemStyle::Standard,
            gap: 0.0,
            pad_x: 0.0,
            pad_y: 0.0,
            on_select: None,
        }
    }

    /// Create a `ListBox` with a state-aware custom row renderer (`ListItemStyle::Custom`).
    ///
    /// No default row background, selection fill, or inner padding is applied;
    /// `item` receives `(index, ListItemState)` to draw custom cards, accent bars,
    /// and status pills directly while keeping selection, scrolling, and keyboard
    /// navigation.
    pub fn custom<E: IntoElement>(
        id: impl Into<ElementId>,
        count: usize,
        item: impl Fn(usize, ListItemState) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            items: ListBoxItems::Custom {
                count,
                render: Rc::new(move |i, state| item(i, state).into_any_element()),
            },
            selected: None,
            bordered: true,
            transparent: false,
            height_mode: ListBoxHeight::Auto,
            item_height: None,
            item_style: ListItemStyle::Custom,
            gap: 0.0,
            pad_x: 0.0,
            pad_y: 0.0,
            on_select: None,
        }
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    /// Use a transparent surface background (useful when hosting custom cards inside a sidebar).
    pub fn transparent(mut self, transparent: bool) -> Self {
        self.transparent = transparent;
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height_mode = ListBoxHeight::Fixed(h.max(1.0));
        self
    }

    pub fn max_height(mut self, h: f32) -> Self {
        self.height_mode = ListBoxHeight::Max(h.max(1.0));
        self
    }

    /// Stretch inside a flex column (`flex_1().min_h_0().w_full()`) with a smooth `ScrollViewer`.
    pub fn flex_1(mut self) -> Self {
        self.height_mode = ListBoxHeight::Flex1;
        self
    }

    /// Fill a parent container with an explicit size (`size_full()`) with a smooth `ScrollViewer`.
    pub fn fill(mut self) -> Self {
        self.height_mode = ListBoxHeight::Fill;
        self
    }

    /// Fixed item height in logical pixels. Pass `<= 0.0` for auto-sized rows.
    pub fn item_height(mut self, h: f32) -> Self {
        self.item_height = if h > 0.0 { Some(h) } else { None };
        self
    }

    /// Size each row automatically to its content height.
    pub fn auto_item_height(mut self) -> Self {
        self.item_height = None;
        self
    }

    /// Choose standard WinUI `ListBoxItem` chrome or unstyled `Custom` rows.
    pub fn item_style(mut self, style: ListItemStyle) -> Self {
        self.item_style = style;
        self
    }

    /// Vertical spacing in logical pixels between consecutive rows.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.0);
        self
    }

    /// Uniform inner padding around the list content.
    pub fn p(mut self, pad: f32) -> Self {
        let p = pad.max(0.0);
        self.pad_x = p;
        self.pad_y = p;
        self
    }

    /// Horizontal inner padding around the list content.
    pub fn px(mut self, pad_x: f32) -> Self {
        self.pad_x = pad_x.max(0.0);
        self
    }

    /// Vertical inner padding around the list content.
    pub fn py(mut self, pad_y: f32) -> Self {
        self.pad_y = pad_y.max(0.0);
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

fn list_accent_alpha(accent: Hsla, alpha: u8) -> Hsla {
    Hsla {
        a: alpha as f32 / 255.0,
        ..accent
    }
}

impl RenderOnce for ListBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let (focus, hover_item, pressed_item, focused_row, keyboard_focus) =
            ListBoxStore::snapshot(key, cx);
        let is_kb_focused = focus.is_focused(window) && keyboard_focus;

        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let press_bg = colors.subtle_fill_tertiary;
        let sel_rest_bg = list_accent_alpha(colors.accent_default, 0x99);
        let sel_hover_bg = list_accent_alpha(colors.accent_default, 0xcc);
        let sel_press_bg = list_accent_alpha(colors.accent_default, 0xe6);
        let text_primary = colors.text_primary;
        let focus_outer = colors.focus_stroke_outer;
        let focus_inner = colors.focus_stroke_inner;
        let selected = self.selected;
        let item_height = self.item_height;
        let item_style = self.item_style;
        let on_select = self.on_select;
        let count = self.items.len();

        let mut rows = div().w_full().flex().flex_col();
        if self.gap > 0.0 {
            rows = rows.gap(px(self.gap));
        }
        if self.pad_x > 0.0 {
            rows = rows.px(px(self.pad_x));
        }
        if self.pad_y > 0.0 {
            rows = rows.py(px(self.pad_y));
        }

        let tracks_state = matches!(self.items, ListBoxItems::Custom { .. });
        let is_strings = matches!(self.items, ListBoxItems::Strings(_));

        let built_items: Vec<AnyElement> = match self.items {
            ListBoxItems::Strings(strings) => strings
                .into_iter()
                .map(|item| {
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(text_primary)
                        .child(item)
                        .into_any_element()
                })
                .collect(),
            ListBoxItems::Elements(elements) => elements,
            ListBoxItems::Custom { count, render } => (0..count)
                .map(|i| {
                    let is_sel = selected == Some(i);
                    let is_prs = pressed_item == Some(i);
                    let cpill_key =
                        anim_key(&ElementId::Name(format!("{id_str}-cpill-{i}").into()));
                    let pill = step_selection_pill_progress(cpill_key, is_sel, is_prs, window, cx);
                    let state = ListItemState {
                        selected: is_sel,
                        hovered: hover_item == Some(i),
                        pressed: is_prs,
                        focused: is_kb_focused && focused_row == Some(i),
                        pill_progress: pill.extent,
                        pill_opacity: pill.opacity,
                    };
                    render(i, state)
                })
                .collect(),
        };

        for (i, content) in built_items.into_iter().enumerate() {
            let is_sel = selected == Some(i);
            let is_foc = is_kb_focused && focused_row == Some(i);
            let cb = on_select.clone();
            let focus_click = focus.clone();

            let mut row = div()
                .id(ElementId::Name(format!("{id_str}-li-{i}").into()))
                .relative()
                .w_full()
                .flex()
                .flex_col()
                .justify_center();

            if let Some(h) = item_height {
                row = row.h(px(h));
            }

            if item_style == ListItemStyle::Standard {
                let (rest, hov, press) = if is_sel {
                    (sel_rest_bg, sel_hover_bg, sel_press_bg)
                } else {
                    (gpui::transparent_black(), hover_bg, press_bg)
                };
                if is_strings && item_height.is_some() {
                    row = row.pl(px(12.0)).pt(px(9.0)).pr(px(12.0)).pb(px(12.0));
                } else {
                    row = row.min_h(px(36.0)).px(px(12.0)).py(px(8.0));
                }
                row = row
                    .bg(rest)
                    .hover(move |s| s.bg(hov))
                    .active(move |s| s.bg(press));
                if is_foc {
                    row = row.child(
                        div()
                            .absolute()
                            .inset_0()
                            .border_2()
                            .border_color(focus_outer)
                            .child(div().size_full().border_1().border_color(focus_inner)),
                    );
                }
            }

            if tracks_state {
                let focus_down = focus.clone();
                row = row
                    .on_hover(move |hovered, window, cx| {
                        let changed = if *hovered {
                            ListBoxStore::set_hover(key, Some(i), cx)
                        } else {
                            ListBoxStore::clear_hover_if(key, i, cx)
                        };
                        if changed {
                            window.refresh();
                        }
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.focus(&focus_down, cx);
                        ListBoxStore::set_focused(key, Some(i), false, cx);
                        if ListBoxStore::set_pressed(key, Some(i), cx) {
                            window.refresh();
                        }
                    })
                    .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                        if ListBoxStore::set_pressed(key, None, cx) {
                            window.refresh();
                        }
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                        if ListBoxStore::set_pressed(key, None, cx) {
                            window.refresh();
                        }
                    });
            }

            row = row.child(content).on_click(move |_, w, cx| {
                w.focus(&focus_click, cx);
                ListBoxStore::set_focused(key, Some(i), false, cx);
                ListBoxStore::set_pressed(key, None, cx);
                if let Some(cb) = &cb {
                    cb(i, w, cx);
                }
            });

            rows = rows.child(row);
        }

        let bg = if self.transparent {
            gpui::transparent_black()
        } else if self.bordered {
            colors.list_box_bg
        } else {
            colors.layer_default
        };
        let radius = px(metrics::CORNER_RADIUS);
        let on_select_key = on_select.clone();
        let shell = div()
            .id(self.id)
            .relative()
            .w_full()
            .rounded(radius)
            .bg(bg)
            .overflow_hidden()
            .tab_index(0)
            .track_focus(&focus)
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if count == 0 {
                    return;
                }
                let k = ev.keystroke.key.as_str();
                let cur = ListBoxStore::focused_row(key, cx)
                    .or(selected)
                    .unwrap_or(0)
                    .min(count - 1);
                let next = match k {
                    "up" => Some(cur.saturating_sub(1)),
                    "down" => Some((cur + 1).min(count - 1)),
                    "home" => Some(0),
                    "end" => Some(count - 1),
                    "enter" | "space" => Some(cur),
                    _ => None,
                };
                if let Some(idx) = next {
                    ListBoxStore::set_focused(key, Some(idx), true, cx);
                    if let Some(cb) = &on_select_key {
                        cb(idx, window, cx);
                    }
                    cx.stop_propagation();
                    window.refresh();
                }
            });

        match self.height_mode {
            ListBoxHeight::Fixed(h) => shell.h(px(h)).child(
                scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into()))
                    .h(h)
                    .child(rows),
            ),
            ListBoxHeight::Max(h) => shell.child(
                scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into()))
                    .max_h(h)
                    .child(rows),
            ),
            ListBoxHeight::Flex1 => shell.flex().flex_col().flex_1().min_h_0().child(
                scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into()))
                    .flex_1()
                    .child(rows),
            ),
            ListBoxHeight::Fill => shell.size_full().child(
                scroll_viewer(ElementId::Name(format!("{id_str}-scroll").into())).child(rows),
            ),
            ListBoxHeight::Auto => shell.child(rows),
        }
    }
}

pub fn list_box(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = impl Into<SharedString>>,
) -> ListBox {
    ListBox::new(id, items).bordered(true)
}

pub fn list_box_items<E: IntoElement>(
    id: impl Into<ElementId>,
    items: impl IntoIterator<Item = E>,
) -> ListBox {
    ListBox::with_items(id, items).bordered(true)
}

pub fn list_box_custom<E: IntoElement>(
    id: impl Into<ElementId>,
    count: usize,
    item: impl Fn(usize, ListItemState) -> E + 'static,
) -> ListBox {
    ListBox::custom(id, count, item).bordered(true)
}

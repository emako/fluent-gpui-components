use crate::controls::callbacks::UiEvent;
use crate::{
    ListSelectionMode, SelectionChanged, SelectionModel,
    controls::selection::{ChoiceBinding, ChoiceConfig, SelectionHandler},
};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, FontWeight, Global, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement,
    Styled, Window, div, px,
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
/// Standard rows use neutral fills with the shared animated selection indicator.
///
/// Supports plain text items (`ListBox::new` / `list_box`), arbitrary custom
/// row elements (`ListBox::with_items` / `list_box_items`), and fully
/// custom-styled state-aware rows (`ListBox::custom` / `list_box_custom`).
#[derive(IntoElement)]
pub struct ListBox {
    name: Option<SharedString>,
    item_name: Option<Rc<dyn Fn(usize) -> SharedString>>,
    cursor: Option<crate::CurrentItem>,
    key_changed: Option<SelectionHandler<SharedString>>,
    scroll_request: Option<usize>,
    controlled: bool,
    keys: Option<Rc<crate::controls::items_repeater::ItemKeys>>,
    mode: ListSelectionMode,
    enabled: bool,
    follows_focus: bool,
    model: Option<SelectionModel>,
    changed: Option<SelectionHandler>,
    on_click: Option<UiEvent<usize>>,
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
    /// Keep the source shared and build only visible fixed-height rows and
    /// their overscan. Use from_source for borrowed, content-sized elements.
    pub fn from_shared_source<T: 'static, E: IntoElement>(
        id: impl Into<ElementId>,
        source: Rc<crate::ItemsSourceView<T>>,
        template: impl Fn(&T) -> E + 'static,
    ) -> Self {
        let index = source.index.clone();
        let mut view = Self::custom(id, source.len(), move |i, _| {
            template(source.get(i).unwrap())
        });
        view.item_height = Some(40.);
        view.item_style = ListItemStyle::Standard;
        view.keys = Some(index);
        view
    }
    pub fn from_source<T, E: IntoElement>(
        id: impl Into<ElementId>,
        source: &crate::ItemsSourceView<T>,
        template: impl Fn(&T) -> E,
    ) -> Self {
        let mut list = Self::with_items(
            id,
            (0..source.len()).map(|i| template(source.get(i).unwrap())),
        );
        list.keys = Some(source.index.clone());
        list
    }
    pub fn new(
        id: impl Into<ElementId>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            items: ListBoxItems::Strings(items.into_iter().map(Into::into).collect()),
            selected: None,
            scroll_request: None,
            controlled: false,
            keys: None,
            name: None,
            item_name: None,
            cursor: None,
            key_changed: None,
            bordered: true,
            transparent: false,
            height_mode: ListBoxHeight::Auto,
            item_height: Some(40.0),
            item_style: ListItemStyle::Standard,
            gap: 0.0,
            pad_x: 0.0,
            pad_y: 0.0,
            on_select: None,
            mode: ListSelectionMode::Single,
            enabled: true,
            follows_focus: true,
            model: None,
            changed: None,
            on_click: None,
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
            scroll_request: None,
            controlled: false,
            keys: None,
            name: None,
            item_name: None,
            cursor: None,
            key_changed: None,
            bordered: true,
            transparent: false,
            height_mode: ListBoxHeight::Auto,
            item_height: None,
            item_style: ListItemStyle::Standard,
            gap: 0.0,
            pad_x: 0.0,
            pad_y: 0.0,
            on_select: None,
            mode: ListSelectionMode::Single,
            enabled: true,
            follows_focus: true,
            model: None,
            changed: None,
            on_click: None,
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
            scroll_request: None,
            controlled: false,
            keys: None,
            name: None,
            item_name: None,
            cursor: None,
            key_changed: None,
            bordered: true,
            transparent: false,
            height_mode: ListBoxHeight::Auto,
            item_height: None,
            item_style: ListItemStyle::Custom,
            gap: 0.0,
            pad_x: 0.0,
            pad_y: 0.0,
            on_select: None,
            mode: ListSelectionMode::Single,
            enabled: true,
            follows_focus: true,
            model: None,
            changed: None,
            on_click: None,
        }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }
    pub fn item_accessible_name(mut self, f: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.item_name = Some(Rc::new(f));
        self
    }
    pub fn synchronize_current_item(mut self, current: crate::CurrentItem) -> Self {
        self.cursor = Some(current);
        self
    }
    pub fn on_selection_keys_changed(
        mut self,
        f: impl Fn(crate::SelectionChanged<SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.key_changed = Some(Rc::new(f));
        self
    }
    pub fn selection_mode(mut self, mode: ListSelectionMode) -> Self {
        self.mode = mode;
        self
    }
    pub fn scroll_into_view(mut self, index: usize) -> Self {
        self.scroll_request = Some(index);
        self
    }
    /// Select by the stable key of an ItemsSourceView rather than by its current position.
    pub fn selected_key(self, key: &str) -> Self {
        let index = self.keys.as_ref().and_then(|keys| keys.position(key));
        self.selected(index)
    }
    pub fn selected_keys(self, values: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let indices = values
            .into_iter()
            .filter_map(|k| self.keys.as_ref()?.position(k.as_ref()))
            .collect::<Vec<_>>();
        self.selected_indices(indices)
    }
    pub fn selected_indices(mut self, indices: impl IntoIterator<Item = usize>) -> Self {
        self.model = Some(SelectionModel::from_indices(usize::MAX, indices));
        self
    }
    pub fn selection_model(mut self, model: SelectionModel) -> Self {
        self.model = Some(model);
        self
    }
    pub fn single_selection_follows_focus(mut self, enabled: bool) -> Self {
        self.follows_focus = enabled;
        self
    }
    pub fn on_selection_changed(
        mut self,
        f: impl Fn(SelectionChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn on_item_click(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.controlled = true;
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

impl RenderOnce for ListBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let (focus, hover_item, pressed_item, focused_row, keyboard_focus) =
            ListBoxStore::snapshot(key, cx);
        let is_kb_focused = self.enabled && focus.is_focused(window) && keyboard_focus;

        let colors = cx.fluent_theme().colors.clone();
        let id_str = self.id.to_string();
        let hover_bg = colors.subtle_fill_secondary;
        let press_bg = colors.subtle_fill_tertiary;
        let sel_rest_bg = colors.subtle_fill_secondary;
        let sel_hover_bg = colors.subtle_fill_tertiary;
        let sel_press_bg = colors.subtle_fill_secondary;
        let text_primary = colors.text_primary;
        let focus_outer = colors.focus_stroke_outer;
        let focus_inner = colors.focus_stroke_inner;
        let selected = self.selected;
        let count = self.items.len();
        let bound = self.model.or_else(|| {
            (self.cursor.is_none() && self.controlled && self.mode == ListSelectionMode::Single)
                .then(|| SelectionModel::from_indices(count, selected))
        });
        let choices = ChoiceBinding::bind(
            key,
            ChoiceConfig {
                count,
                mode: self.mode,
                selected: bound,
                source: self.keys.clone(),
                changed: self.changed,
            }
            .synchronized(self.cursor),
            window,
            cx,
        );
        if self.key_changed.is_some() {
            super::selection::observe_keys(
                key,
                choices.snapshot(cx).selected_indices(),
                self.keys.as_deref(),
                self.key_changed,
                window,
                cx,
            );
        }
        let selected = choices.first_selected(cx);
        let follows = self.follows_focus || self.mode != ListSelectionMode::Single;
        let invoke = self.on_click;
        let item_height = self.item_height;
        let item_style = self.item_style;
        let on_select = if self.mode == ListSelectionMode::None {
            None
        } else {
            self.on_select
        };

        let scroll_id = ElementId::Name(format!("{id_str}-scroll").into());
        let scroll_key = anim_key(&scroll_id);
        let requested = self.scroll_request.filter(|&i| i < count);
        let focus_row = focused_row.filter(|&i| i < count && is_kb_focused);
        let last = window.use_keyed_state(("box-scroll", key), cx, |_, _| {
            std::cell::Cell::new((None, None))
        });
        let prior = last.read(cx).replace((requested, focus_row));
        let target = if requested != prior.0 {
            requested
        } else if focus_row != prior.1 {
            focus_row
        } else {
            None
        };
        let mut rows = div().w_full().flex().flex_col();
        let mut range = 0..count;
        let stride = item_height.unwrap_or(0.) + self.gap;
        let pad = self.pad_y;
        let mut page_rows = 1;
        let fixed = item_height.filter(|h| {
            h.is_finite() && *h > 0. && !matches!(self.height_mode, ListBoxHeight::Auto)
        });
        if fixed.is_some() {
            let scroll = crate::FluentAnimator::scroll_handle(scroll_key, cx);
            let measured = f32::from(scroll.bounds().size.height);
            let viewport = match self.height_mode {
                ListBoxHeight::Fixed(h) | ListBoxHeight::Max(h) => h,
                _ if measured > 0. => measured,
                _ => 360.,
            };
            let offset = (-f32::from(scroll.offset().y) - pad).max(0.);
            let first = ((offset / stride).floor() as usize).min(count);
            page_rows = ((viewport / stride).floor() as usize).max(1);
            const OVERSCAN: usize = 4;
            range = first.saturating_sub(OVERSCAN)..(first + page_rows + 2 + OVERSCAN).min(count);
            // Top/bottom padding reserves the unrealized rows' exact extent
            // without adding an extra gap at the first or last rendered row.
            rows = rows
                .pt(px(pad + range.start as f32 * stride))
                .pb(px(pad + (count - range.end) as f32 * stride));
        }
        if let Some(i) = target
            && !matches!(self.height_mode, ListBoxHeight::Auto)
        {
            let scroll = crate::FluentAnimator::scroll_handle(scroll_key, cx);
            rows = rows.on_children_prepainted(move |items, w, cx| {
                let viewport = scroll.bounds();
                let (top, bottom) = if let Some(h) = fixed {
                    let y = viewport.top() + scroll.offset().y + px(pad + i as f32 * stride);
                    (y, y + px(h))
                } else if let Some(row) = items.get(i) {
                    (row.top(), row.bottom())
                } else {
                    return;
                };
                let delta = if top < viewport.top() {
                    top - viewport.top()
                } else {
                    (bottom - viewport.bottom()).max(px(0.))
                };
                if delta != px(0.) {
                    let y = f32::from(delta - scroll.offset().y);
                    w.defer(cx, move |w, cx| {
                        crate::FluentAnimator::scroll_set_immediate(
                            scroll_key,
                            None,
                            Some(y),
                            w,
                            cx,
                        )
                    });
                }
            });
        }
        if self.gap > 0.0 {
            rows = rows.gap(px(self.gap));
        }
        if self.pad_x > 0.0 {
            rows = rows.px(px(self.pad_x));
        }
        if fixed.is_none() && self.pad_y > 0.0 {
            rows = rows.py(px(self.pad_y));
        }

        let is_strings = matches!(self.items, ListBoxItems::Strings(_));

        let labels = if window.is_a11y_active() {
            range
                .clone()
                .map(|i| {
                    self.item_name
                        .as_ref()
                        .map(|f| f(i))
                        .or_else(|| match &self.items {
                            ListBoxItems::Strings(items) => items.get(i).cloned(),
                            _ => self.keys.as_ref()?.get(i).cloned(),
                        })
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let first = range.start;
        let built_items: Vec<AnyElement> = match self.items {
            ListBoxItems::Strings(strings) => strings
                .into_iter()
                .skip(range.start)
                .take(range.len())
                .map(|item| {
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(text_primary)
                        .child(item)
                        .into_any_element()
                })
                .collect(),
            ListBoxItems::Elements(elements) => elements
                .into_iter()
                .skip(range.start)
                .take(range.len())
                .collect(),
            ListBoxItems::Custom { render, .. } => range
                .clone()
                .map(|i| {
                    let is_sel = choices.contains(i, cx);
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

        for (i, content) in range.zip(built_items) {
            let is_sel = choices.contains(i, cx);
            let is_foc = is_kb_focused && focused_row == Some(i);
            let cb = on_select.clone();
            let select = choices.clone();
            let click = invoke.clone();
            let focus_click = focus.clone();

            let mut row = div()
                .id(ElementId::Name(format!("{id_str}-li-{i}").into()))
                .relative()
                .w_full()
                .flex()
                .flex_col()
                .justify_center();

            if window.is_a11y_active() {
                row = super::accessibility::option(
                    row,
                    labels.get(i - first).cloned().flatten(),
                    i,
                    is_sel,
                    focused_row == Some(i),
                    self.enabled,
                );
            }
            if let Some(h) = item_height {
                row = row.h(px(h)).flex_shrink_0();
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
                let pill = crate::controls::list_view::step_selection_pill(
                    anim_key(&ElementId::Name(format!("{id_str}-pill-{i}").into())),
                    is_sel,
                    pressed_item == Some(i),
                    16.,
                    10.,
                    window,
                    cx,
                );
                if pill.opacity > 0.001 {
                    row = row.child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .w(px(3.))
                                    .h(px(pill.extent))
                                    .rounded_full()
                                    .opacity(pill.opacity)
                                    .bg(colors.accent_default),
                            ),
                    );
                }
                if is_foc {
                    row = row.child(crate::controls::interaction::focus_ring_overlay(
                        4.,
                        0.0,
                        focus_outer,
                        focus_inner,
                    ));
                }
            }

            if self.enabled {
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

            if !self.enabled {
                rows = rows.child(row.opacity(0.5).child(content));
                continue;
            }
            row = row.child(content).on_click(move |ev, w, cx| {
                select.activate(i, ev.modifiers(), w, cx);
                if let Some(cb) = &click {
                    cb(i, w, cx)
                }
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
        let shell = super::accessibility::collection(
            div().id(self.id),
            self.name,
            count,
            self.mode.is_multi(),
            self.enabled,
        )
        .relative()
        .w_full()
        .rounded(radius)
        .bg(bg)
        .overflow_hidden()
        .tab_index(0)
        .track_focus(&focus.clone().tab_stop(self.enabled))
        .on_key_down(move |ev: &KeyDownEvent, window, cx| {
            if !self.enabled || count == 0 {
                return;
            }
            let k = ev.keystroke.key.as_str();
            if k == "a" && ev.keystroke.modifiers.control && choices.select_all(window, cx) {
                cx.stop_propagation();
                return;
            }
            let cur = ListBoxStore::focused_row(key, cx)
                .or(selected)
                .unwrap_or(0)
                .min(count - 1);
            let next = match k {
                "up" => Some(cur.saturating_sub(1)),
                "down" => Some((cur + 1).min(count - 1)),
                "pageup" => Some(cur.saturating_sub(page_rows)),
                "pagedown" => Some(cur.saturating_add(page_rows).min(count - 1)),
                "home" => Some(0),
                "end" => Some(count - 1),
                "enter" | "space" => Some(cur),
                _ => None,
            };
            if let Some(idx) = next {
                ListBoxStore::set_focused(key, Some(idx), true, cx);
                let activate = matches!(k, "enter" | "space");
                if activate && let Some(cb) = &invoke {
                    cb(idx, window, cx)
                }
                if activate || (follows && !ev.keystroke.modifiers.control) {
                    choices.activate(idx, ev.keystroke.modifiers, window, cx);
                } else {
                    cx.stop_propagation();
                    window.refresh();
                    return;
                }
                if let Some(cb) = &on_select_key {
                    cb(idx, window, cx);
                }
                cx.stop_propagation();
                window.refresh();
            }
        });

        let mut scroller = scroll_viewer(scroll_id);
        if fixed.is_some() {
            scroller = scroller.on_view_changing(|_, w, _| w.refresh());
        }
        let shell = match self.height_mode {
            ListBoxHeight::Fixed(h) => shell.h(px(h)).child(scroller.h(h).child(rows)),
            ListBoxHeight::Max(h) => shell.child(scroller.max_h(h).child(rows)),
            ListBoxHeight::Flex1 => shell
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(scroller.flex_1().child(rows)),
            ListBoxHeight::Fill => shell.size_full().child(scroller.child(rows)),
            ListBoxHeight::Auto => shell.child(rows),
        };
        if !self.enabled {
            return crate::controls::interaction::disabled_scope(shell, &focus, window, cx);
        }
        let clear = move |w: &mut Window, cx: &mut App| {
            if let Some(st) = cx.global_mut::<ListBoxStore>().states.get_mut(&key)
                && std::mem::take(&mut st.keyboard_focus)
            {
                w.refresh();
            }
        };
        shell
            .capture_any_mouse_down(move |_, w, cx| clear(w, cx))
            .capture_any_mouse_up(move |_, w, cx| clear(w, cx))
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

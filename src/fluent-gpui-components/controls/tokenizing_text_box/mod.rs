//! Wrap tokens and a movable native editor in one text-control surface.
//! Unbound instances keep their collection by element ID. For controlled use,
//! pass tokens() and feed on_change's items back on the next render.
mod model;
use crate::{
    ActiveFluentTheme, TextInputState, anim_key, auto_suggest_box,
    controls::primitives::input_chrome_layer,
    controls::{
        callbacks::{ItemTemplate, RefGuard, UiEvent},
        interaction::{focus_ring_overlay, measure_text_w},
    },
    font_icon, metrics,
};
use gpui::{
    AnyElement, App, ElementId, Entity, Focusable, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    Window, div, px,
};
use model::{Editor, Events, Input};
pub use model::{TokenItemEvent, TokenizingTextBoxHandle};
use std::rc::Rc;

#[derive(IntoElement)]
pub struct TokenizingTextBox {
    id: ElementId,
    input: Entity<TextInputState>,
    handle: Option<TokenizingTextBoxHandle>,
    bound: Option<Vec<SharedString>>,
    suggestions: Vec<SharedString>,
    header: Option<AnyElement>,
    placeholder: SharedString,
    query_icon: Option<SharedString>,
    spacing: f32,
    limit: usize,
    duplicates: bool,
    delimiter: SharedString,
    any_delimiter: bool,
    enabled: bool,
    tab_back: bool,
    token_template: Option<ItemTemplate>,
    suggestion_template: Option<ItemTemplate>,
    events: Events,
}
pub fn tokenizing_text_box(
    id: impl Into<ElementId>,
    input: Entity<TextInputState>,
) -> TokenizingTextBox {
    TokenizingTextBox::new(id, input)
}
impl TokenizingTextBox {
    pub fn new(id: impl Into<ElementId>, input: Entity<TextInputState>) -> Self {
        Self {
            id: id.into(),
            input,
            handle: None,
            bound: None,
            suggestions: vec![],
            header: None,
            placeholder: "".into(),
            query_icon: None,
            spacing: 2.,
            limit: usize::MAX,
            duplicates: true,
            delimiter: " ".into(),
            any_delimiter: false,
            enabled: true,
            tab_back: false,
            token_template: None,
            suggestion_template: None,
            events: Events::default(),
        }
    }
    pub fn handle(mut self, h: TokenizingTextBoxHandle) -> Self {
        self.handle = Some(h);
        self
    }
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }
    pub fn allow_duplicates(mut self, value: bool) -> Self {
        self.duplicates = value;
        self
    }
    pub fn tokens(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.bound = Some(items.into_iter().map(Into::into).collect());
        self
    }
    pub fn suggestions(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.suggestions = items.into_iter().map(Into::into).collect();
        self
    }
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }
    /// The entire separator must match. Use an empty string for Enter-only input.
    pub fn token_delimiter(mut self, separator: impl Into<SharedString>) -> Self {
        self.delimiter = separator.into();
        self.any_delimiter = false;
        self
    }
    /// Alternative for pasting data separated by any of several characters.
    pub fn delimiters(mut self, chars: impl Into<SharedString>) -> Self {
        self.delimiter = chars.into();
        self.any_delimiter = true;
        self
    }
    pub fn token_spacing(mut self, gap: f32) -> Self {
        self.spacing = gap.max(0.);
        self
    }
    pub fn query_icon(mut self, name: impl Into<SharedString>) -> Self {
        self.query_icon = Some(name.into());
        self
    }
    pub fn maximum_tokens(mut self, count: usize) -> Self {
        self.limit = count;
        self
    }
    pub fn tab_navigate_back_on_arrow(mut self, v: bool) -> Self {
        self.tab_back = v;
        self
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.enabled = value;
        self
    }
    pub fn token_item_template<E: IntoElement>(
        mut self,
        f: impl Fn(usize, &SharedString) -> E + 'static,
    ) -> Self {
        self.token_template = Some(Rc::new(move |i, t| f(i, t).into_any_element()));
        self
    }
    pub fn suggested_item_template<E: IntoElement>(
        mut self,
        f: impl Fn(usize, &SharedString) -> E + 'static,
    ) -> Self {
        self.suggestion_template = Some(Rc::new(move |i, t| f(i, t).into_any_element()));
        self
    }
    pub fn on_change(
        mut self,
        f: impl Fn(Vec<SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.changed = Some(Rc::new(f));
        self
    }
    pub fn on_text_changed(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.events.text = Some(Rc::new(f));
        self
    }
    pub fn on_token_adding(
        mut self,
        f: impl Fn(&TokenItemEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.events.adding = Some(Rc::new(f));
        self
    }
    pub fn on_token_removing(
        mut self,
        f: impl Fn(&TokenItemEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.events.removing = Some(Rc::new(f));
        self
    }
    pub fn on_token_added(
        mut self,
        f: impl Fn(TokenItemEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.added = Some(Rc::new(f));
        self
    }
    pub fn on_token_removed(
        mut self,
        f: impl Fn(TokenItemEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.removed = Some(Rc::new(f));
        self
    }
    pub fn on_token_click(
        mut self,
        f: impl Fn(TokenItemEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.clicked = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for TokenizingTextBox {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.fluent_theme().colors.clone();
        let focus = self.input.read(cx).focus_handle(cx);
        let enabled = self.enabled;
        let focused = enabled && focus.is_focused(w) && w.is_window_active();
        // The outer list keeps its normal chrome when its editable children
        // are disabled. Only the editor and individual presenters dim.
        let fill = if focused {
            c.ctrl_fill_input_active
        } else {
            c.ctrl_fill_default
        };
        let id = self.id.to_string();
        let handle = self.handle.unwrap_or_else(|| {
            w.use_keyed_state(("token-buffer", anim_key(&self.id)), cx, |_, _| {
                TokenizingTextBoxHandle::default()
            })
            .read(cx)
            .clone()
        });
        let mut supplied = self.bound.unwrap_or_else(|| handle.tokens());
        // Limit reductions are forced removals, in reverse collection order.
        // Remember an oversized controlled value until the owner feeds back
        // the clipped list so redraws do not repeatedly send the same event.
        let clipped = w.use_keyed_state(("token-clipped", anim_key(&self.id)), cx, |_, _| {
            std::cell::RefCell::new(None)
        });
        if supplied.len() > self.limit {
            let signature = (self.limit, supplied.clone());
            let notify = clipped.read(cx).borrow().as_ref() != Some(&signature);
            clipped.read(cx).replace(Some(signature));
            let extra = supplied.split_off(self.limit);
            if notify {
                let removed = self.events.removed.clone();
                let changed = self.events.changed.clone();
                let kept = supplied.clone();
                w.defer(cx, move |w, cx| {
                    if let Some(f) = removed {
                        for (i, text) in extra.into_iter().enumerate().rev() {
                            f(
                                TokenItemEvent {
                                    index: kept.len() + i,
                                    text,
                                },
                                w,
                                cx,
                            );
                        }
                    }
                    if let Some(f) = changed {
                        f(kept, w, cx);
                    }
                });
            }
        } else {
            clipped.read(cx).take();
        }
        handle.bind(supplied);
        let items = handle.tokens();
        let selection = handle.selection();
        let at = if selection.is_empty() {
            handle.active()
        } else {
            items.len()
        };
        let editor = Rc::new(Editor {
            handle: handle.clone(),
            state: self.input.clone(),
            events: self.events,
            limit: self.limit,
            delimiter: self.delimiter,
            any_delimiter: self.any_delimiter,
            duplicates: self.duplicates,
            tab_back: self.tab_back,
        });
        let mut search = auto_suggest_box(
            ElementId::Name(format!("{id}-input").into()),
            self.input.clone(),
        );
        let query = search.query_text(cx).trim().to_lowercase();
        let candidates = self.suggestions.into_iter().filter(|v| {
            !query.is_empty()
                && items.len() - selection.len() < self.limit
                && (self.duplicates || !items.iter().any(|item| item.eq_ignore_ascii_case(v)))
                && v.to_lowercase().contains(&query)
        });
        let typed = editor.clone();
        let accepted = editor.clone();
        search = search
            .query_icon("")
            .enabled(enabled)
            .placeholder(self.placeholder)
            .text_box_style(|tb| tb.token_editor())
            .suggestions(candidates)
            .on_text(move |text, w, cx| typed.commit(&text, Input::Edit, w, cx))
            .on_query(move |text, idx, w, cx| {
                accepted.commit(
                    &text,
                    if idx.is_some() {
                        Input::Chosen
                    } else {
                        Input::Submit
                    },
                    w,
                    cx,
                )
            });
        if let Some(f) = self.suggestion_template {
            search = search.item_template(move |i, t| f(i, t));
        }
        let snap = |v: f32| (v * w.scale_factor()).ceil() / w.scale_factor();
        let hair = snap(1.);
        let mut field = div()
            .flex()
            .items_center()
            .flex_1()
            .flex_basis(px(128.))
            .min_w_0()
            .h(px(28. + 2. * hair))
            .child(div().flex_1().min_w_0().child(search));
        if self.limit != usize::MAX {
            let color = if items.len() >= self.limit {
                c.info_error.icon_bg
            } else {
                c.text_secondary
            };
            field = field.child(
                div()
                    .text_size(px(12.))
                    .font_features(crate::typography::winui_text_features())
                    .line_height(px(16.))
                    .text_color(color)
                    .mr(px(2.))
                    .mb(px(2.))
                    .child(format!("{}/{}", items.len(), self.limit)),
            );
        }
        if let Some(icon) = self.query_icon {
            let submit = editor.clone();
            let mut button = div()
                .id(ElementId::Name(format!("{id}-query").into()))
                .w(px(32.))
                .h(px(28.))
                .mr(px(2.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .role(gpui::Role::Button)
                .aria_label("Submit token")
                .children(enabled.then(|| font_icon(icon).size(12.).color(c.text_primary)));
            if enabled {
                button = button
                    .hover(move |s| s.bg(c.subtle_fill_secondary))
                    .on_click(move |_, w, cx| {
                        let text = submit.state.read(cx).text().to_string();
                        submit.commit(&text, Input::Submit, w, cx);
                        w.focus(&submit.state.read(cx).focus_handle(cx), cx);
                    });
            }
            field = field.child(button);
        }
        let mut row = div()
            .id(self.id)
            .relative()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(self.spacing))
            .px(px(snap(3.)))
            .py(px(2.))
            .child(input_chrome_layer(
                fill,
                metrics::CORNER_RADIUS,
                true,
                focused,
                c.clone(),
                true,
            ));
        let mut field = Some(field);
        for (i, text) in items.iter().enumerate() {
            if i == at {
                row = row.children(field.take());
            }
            let selected = selection.contains(&i);
            let ink = if selected {
                c.text_on_accent_primary
            } else {
                c.text_primary
            };
            let bg = if selected {
                c.accent_default
            } else {
                c.ctrl_fill_default
            };
            let border = if selected { bg } else { c.ctrl_stroke_default };
            // XAML BackgroundSizing=InnerBorderEdge. A translucent border
            // painted on top of the fill is too bright in the dark theme.
            let surface = div()
                .absolute()
                .inset_0()
                .rounded(px((2. - hair).max(0.)))
                .bg(bg);
            let surface = if enabled {
                surface.group_hover("token-item", move |s| {
                    s.bg(if selected {
                        c.accent_secondary
                    } else {
                        c.ctrl_fill_secondary
                    })
                })
            } else {
                surface
            };
            let mut token = div()
                .id(ElementId::Name(format!("{id}-token-{i}").into()))
                .role(gpui::Role::ListBoxOption)
                .aria_label(text.clone())
                .aria_selected(selected)
                .relative()
                .flex()
                .flex_none()
                .max_w_full()
                .h(px(26. + 2. * hair))
                .pl(px(8.))
                .pr(px(4.))
                .border(px(hair))
                .border_color(border)
                .gap(px(8.))
                .rounded(px(2.))
                .group("token-item")
                .child(surface)
                .text_color(ink)
                .items_center();
            let mut label = div()
                .min_w_0()
                .opacity(if enabled { 1. } else { 0.3 })
                .truncate()
                .text_size(px(14.))
                .line_height(px(19.));
            if let Some(template) = &self.token_template {
                label = label.child(template(i, text));
            } else {
                let width = measure_text_w(w, text, 14., FontWeight::NORMAL);
                label = label.w(px(snap(width))).child(text.clone());
            }
            let mut remove = div()
                .id(ElementId::Name(format!("{id}-remove-{i}").into()))
                .role(gpui::Role::Button)
                .aria_label(format!("Remove {text}"))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(20.))
                .rounded_full()
                .child(font_icon("Close").size(12.).color(if enabled {
                    ink
                } else {
                    c.text_disabled
                }));
            if enabled {
                let del = editor.clone();
                let press = editor.clone();
                let item = text.clone();
                remove = remove
                    .hover(move |s| s.bg(c.subtle_fill_tertiary))
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, w, cx| {
                        del.remove(i..i + 1, w, cx);
                        w.focus(&del.state.read(cx).focus_handle(cx), cx);
                        cx.stop_propagation();
                    });
                token = token.on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                    press.handle.click(i, ev.modifiers.shift, w);
                    w.focus(&press.state.read(cx).focus_handle(cx), cx);
                    if let Some(f) = &press.events.clicked {
                        f(
                            TokenItemEvent {
                                index: i,
                                text: item.clone(),
                            },
                            w,
                            cx,
                        );
                    }
                    cx.stop_propagation();
                });
            }
            if !enabled {
                remove = remove.bg(c.ctrl_fill_disabled);
            }
            if focused && handle.keyboard() && selected && w.last_input_was_keyboard() {
                token = token.child(focus_ring_overlay(
                    2.,
                    0.,
                    c.focus_stroke_outer,
                    c.focus_stroke_inner,
                ));
            }
            row = row.child(token.child(label).child(remove));
        }
        row = row.children(field);
        if enabled {
            let down = handle.clone();
            let up = handle.clone();
            row = row
                .capture_any_mouse_down(move |_, _, _| down.pointer())
                .capture_any_mouse_up(move |_, _, _| up.pointer())
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    let end = items.len();
                    handle.select(end..end, w);
                    w.focus(&focus, cx);
                })
                .capture_key_down(move |e, w, cx| editor.key(e, w, cx));
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .text_size(px(14.))
            .line_height(px(snap(18.62)))
            .children(self.header)
            .child(row)
    }
}

//! Opt-in GPUI candidate strip for application-managed composition.
//! The ordinary platform IME never needs this provider. Its candidate window
//! is external, and may report its own bounds through TextInputState.
use super::{CandidateWindowAlignment, TextInputHandler, TextInputState, layout::InputLayout};
use crate::ActiveFluentTheme;
use gpui::{
    AnyElement, App, Bounds, ElementId, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, Window, anchored,
    deferred, div, point, px,
};
use std::{cell::Cell, ops::Range, rc::Rc};

type Rect = Bounds<Pixels>;
pub(crate) type Provider = Rc<dyn Fn(&str) -> Vec<SharedString>>;

#[derive(Default)]
pub(super) struct LocalWindow {
    pub bounds: Cell<Option<Rect>>,
    pub selected: Cell<usize>,
    anchor: Cell<Option<Rect>>,
}
impl LocalWindow {
    pub fn clear(&self) {
        self.bounds.set(None);
        self.anchor.set(None);
        self.selected.set(0);
    }
}
#[derive(Clone)]
pub(crate) struct CandidatePopup {
    revision: u64,
    mark: Range<usize>,
    source: String,
    items: Rc<[SharedString]>,
    alignment: CandidateWindowAlignment,
}
impl CandidatePopup {
    pub fn prepare(
        input: &TextInputState,
        provider: Option<Provider>,
        alignment: CandidateWindowAlignment,
    ) -> Option<Self> {
        let candidates = provider.and_then(|provider| {
            let mark = input.composition_range()?;
            let source = input.text().get(mark.clone())?;
            let items: Vec<_> = provider(source)
                .into_iter()
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                .collect();
            if items.is_empty() {
                return None;
            }
            let active = &input.local_candidates.selected;
            active.set(active.get().min(items.len() - 1));
            Some(Self {
                revision: input.revision(),
                mark,
                source: source.to_owned(),
                items: items.into(),
                alignment,
            })
        });
        if candidates.is_none() {
            input.local_candidates.clear();
        }
        candidates
    }
    fn current(&self, s: &TextInputState) -> bool {
        !s.secure_input.get()
            && !s.input_scope().is_sensitive()
            && s.revision() == self.revision
            && s.composition_range().as_ref() == Some(&self.mark)
            && s.text().get(self.mark.clone()) == Some(self.source.as_str())
    }
    pub fn place(
        &self,
        handler: &TextInputHandler,
        layout: &InputLayout,
        field: Rect,
        w: &mut Window,
        cx: &mut App,
    ) {
        let s = handler.state.read(cx);
        let caret = layout.bounds(s.cursor()..s.cursor());
        let start = layout.bounds(self.mark.start..self.mark.start);
        let mut anchor = if caret.top() == start.top() {
            start
        } else {
            caret
        };
        if self.alignment == CandidateWindowAlignment::BottomEdge {
            anchor.origin.y = field.bottom() - anchor.size.height;
        }
        if s.local_candidates.anchor.replace(Some(anchor)) != Some(anchor) {
            w.defer(cx, |w, _| w.refresh());
        }
    }
    fn commit(&self, index: usize, h: &TextInputHandler, w: &mut Window, cx: &mut App) {
        if let Some(value) = self.items.get(index)
            && self.current(h.state.read(cx))
        {
            h.commit(None, value, false, w, cx);
        }
    }
    pub fn key_down(
        &self,
        event: &KeyDownEvent,
        h: &TextInputHandler,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        let s = h.state.read(cx);
        if !self.current(s) || event.keystroke.modifiers.modified() {
            return false;
        }
        let selected = &s.local_candidates.selected;
        let i = selected.get();
        let count = self.items.len();
        match event.keystroke.key.as_str() {
            "right" | "down" => selected.set((i + 1) % count),
            "left" | "up" => selected.set((i + count - 1) % count),
            "home" => selected.set(0),
            "end" => selected.set(count - 1),
            "enter" => self.commit(i, h, w, cx),
            _ => return false,
        }
        w.refresh();
        true
    }

    pub fn element(
        &self,
        key: u64,
        h: &TextInputHandler,
        w: &Window,
        cx: &App,
    ) -> Option<AnyElement> {
        const HEIGHT: f32 = 40.;
        let local = &h.state.read(cx).local_candidates;
        let anchor = local.anchor.get()?;
        let active = local.selected.get();
        let colors = &cx.fluent_theme().colors;
        let max_width = (f32::from(w.viewport_size().width) - 8.).max(1.);
        let count = ((max_width / 72.) as usize)
            .clamp(1, 5)
            .min(self.items.len());
        let start = active / count * count;
        let end = (start + count).min(self.items.len());
        let width = ((end - start) as f32 * 88. + 8.).min(max_width);
        let mut surface = div()
            .id(ElementId::Name(format!("ime-strip-{key}").into()))
            .occlude()
            .flex()
            .items_center()
            .p(px(3.))
            .w(px(width))
            .h(px(HEIGHT))
            .rounded(px(7.))
            .shadow_lg()
            .bg(colors.flyout_background)
            .border_1()
            .border_color(colors.flyout_border)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        for i in start..end {
            let popup = self.clone();
            let handler = h.clone();
            let selected = i == active;
            let hover = colors.subtle_fill_secondary;
            let mut item = div()
                .id(("candidate", i))
                .h_full()
                .flex_1()
                .min_w(px(0.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .overflow_hidden()
                .child(
                    crate::fluent_text(self.items[i].clone()).color(if selected {
                        colors.text_on_accent_primary
                    } else {
                        colors.text_primary
                    }),
                )
                .on_click(move |_, w, cx| {
                    popup.commit(i, &handler, w, cx);
                    cx.stop_propagation();
                });
            item = if selected {
                item.bg(colors.accent_default)
            } else {
                item.hover(move |v| v.bg(hover))
            };
            surface = surface.child(item);
        }
        let state = h.state.clone();
        let popup = self.clone();
        let measured = div()
            .child(surface)
            .on_children_prepainted(move |children, w, cx| {
                let s = state.read(cx);
                if let Some(b) = children.first().copied()
                    && popup.current(s)
                    && s.local_candidates.bounds.replace(Some(b)) != Some(b)
                {
                    w.defer(cx, |w, _| w.refresh());
                }
            });
        let below = anchor.bottom() + px(4.);
        let y = if below + px(HEIGHT) <= w.viewport_size().height {
            below
        } else {
            anchor.top() - px(HEIGHT + 4.)
        };
        Some(
            deferred(
                anchored()
                    .position(point(anchor.left(), y))
                    .snap_to_window()
                    .child(measured),
            )
            .with_priority(22)
            .into_any_element(),
        )
    }
}

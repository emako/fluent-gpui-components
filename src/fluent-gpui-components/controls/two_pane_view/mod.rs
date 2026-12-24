use crate::controls::callbacks::UiEvent;
use gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement, RenderOnce, Styled, Window, canvas,
    div, px, relative,
};
use std::{cell::Cell, rc::Rc};
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum TwoPaneMode {
    #[default]
    Single,
    Wide,
    Tall,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum PaneOrder {
    #[default]
    FirstThenSecond,
    SecondThenFirst,
    Single,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PaneLength {
    Auto,
    Pixels(f32),
    Star(f32),
}
#[derive(IntoElement)]
pub struct TwoPaneView {
    id: ElementId,
    first: AnyElement,
    second: AnyElement,
    second_priority: bool,
    wide: f32,
    tall: f32,
    wide_order: PaneOrder,
    tall_order: PaneOrder,
    lengths: [PaneLength; 2],
    on_mode: Option<UiEvent<TwoPaneMode>>,
}
pub fn two_pane_view(
    id: impl Into<ElementId>,
    first: impl IntoElement,
    second: impl IntoElement,
) -> TwoPaneView {
    TwoPaneView::new(id, first, second)
}
impl TwoPaneView {
    pub fn new(
        id: impl Into<ElementId>,
        first: impl IntoElement,
        second: impl IntoElement,
    ) -> Self {
        Self {
            id: id.into(),
            first: first.into_any_element(),
            second: second.into_any_element(),
            second_priority: false,
            wide: 641.,
            tall: 641.,
            wide_order: Default::default(),
            tall_order: Default::default(),
            lengths: [PaneLength::Auto, PaneLength::Star(1.)],
            on_mode: None,
        }
    }
    pub fn min_wide_mode_width(mut self, v: f32) -> Self {
        self.wide = v.max(0.);
        self
    }
    pub fn min_tall_mode_height(mut self, v: f32) -> Self {
        self.tall = v.max(0.);
        self
    }
    pub fn prioritize_second(mut self, v: bool) -> Self {
        self.second_priority = v;
        self
    }
    pub fn pane_lengths(mut self, a: PaneLength, b: PaneLength) -> Self {
        self.lengths = [a, b];
        self
    }
    pub fn wide_mode_configuration(mut self, order: PaneOrder) -> Self {
        self.wide_order = order;
        self
    }
    pub fn tall_mode_configuration(mut self, order: PaneOrder) -> Self {
        self.tall_order = order;
        self
    }
    pub fn on_mode_changed(
        mut self,
        f: impl Fn(TwoPaneMode, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_mode = Some(Rc::new(f));
        self
    }
    pub fn mode_for(&self, width: f32, height: f32) -> TwoPaneMode {
        if width > self.wide && self.wide_order != PaneOrder::Single {
            TwoPaneMode::Wide
        } else if height > self.tall && self.tall_order != PaneOrder::Single {
            TwoPaneMode::Tall
        } else {
            TwoPaneMode::Single
        }
    }
}
impl RenderOnce for TwoPaneView {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = w.use_keyed_state(self.id.clone(), cx, |_, _| {
            Cell::new((0., 0., None::<TwoPaneMode>))
        });
        let (width, height, old) = state.read(cx).get();
        let mode = self.mode_for(width, height);
        state.read(cx).set((width, height, Some(mode)));
        if old.is_some_and(|old| old != mode)
            && let Some(cb) = self.on_mode
        {
            w.defer(cx, move |w, cx| cb(mode, w, cx));
        }
        let mut root = div().relative().size_full().flex().child(
            canvas(
                move |b, w, cx| {
                    let old = state.read(cx).get();
                    let next = (f32::from(b.size.width), f32::from(b.size.height), old.2);
                    if old != next {
                        state.read(cx).set(next);
                        w.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
        if mode == TwoPaneMode::Single {
            return root.child(if self.second_priority {
                self.second
            } else {
                self.first
            });
        }
        let horizontal = mode == TwoPaneMode::Wide;
        let order = if horizontal {
            self.wide_order
        } else {
            self.tall_order
        };
        if !horizontal {
            root = root.flex_col();
        }
        let total = self
            .lengths
            .iter()
            .map(|l| {
                if let PaneLength::Star(v) = l {
                    v.max(0.)
                } else {
                    0.
                }
            })
            .sum::<f32>()
            .max(0.01);
        let mut panes = [self.first, self.second]
            .into_iter()
            .zip(self.lengths)
            .map(|(content, length)| {
                let pane = div().overflow_hidden().child(content);
                match length {
                    PaneLength::Auto => pane.flex_shrink_0(),
                    PaneLength::Pixels(v) => {
                        if horizontal {
                            pane.w(px(v.max(0.)))
                        } else {
                            pane.h(px(v.max(0.)))
                        }
                    }
                    PaneLength::Star(v)
                        if self
                            .lengths
                            .iter()
                            .all(|l| matches!(l, PaneLength::Star(_))) =>
                    {
                        if horizontal {
                            pane.w(relative(v.max(0.) / total))
                        } else {
                            pane.h(relative(v.max(0.) / total))
                        }
                    }
                    _ => pane.flex_1().min_w_0().min_h_0(),
                }
            })
            .collect::<Vec<_>>();
        if order == PaneOrder::SecondThenFirst {
            panes.reverse();
        }
        root.children(panes)
    }
}

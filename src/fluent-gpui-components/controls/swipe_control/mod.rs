//! Directional swipe actions using pointer capture within the control.
use crate::{ActiveFluentTheme, FluentCommand, anim_key, button};
use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, Point, RenderOnce, Styled, Window, div, px,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum SwipeSide {
    Left,
    Right,
    Top,
    Bottom,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipeMode {
    Reveal,
    Execute,
}
#[derive(Clone, Debug)]
pub struct SwipeItems {
    actions: Vec<FluentCommand>,
    mode: SwipeMode,
    remain_open: bool,
}
impl SwipeItems {
    pub fn reveal(actions: impl IntoIterator<Item = FluentCommand>) -> Self {
        Self {
            actions: actions.into_iter().collect(),
            mode: SwipeMode::Reveal,
            remain_open: false,
        }
    }
    pub fn execute(action: FluentCommand) -> Self {
        Self {
            actions: vec![action],
            mode: SwipeMode::Execute,
            remain_open: false,
        }
    }
    pub fn remain_open(mut self, yes: bool) -> Self {
        self.remain_open = yes;
        self
    }
}
#[derive(Clone, Copy, Default)]
struct State {
    origin: Option<Point<Pixels>>,
    side: Option<SwipeSide>,
    offset: f32,
}
#[derive(Clone, Default)]
pub struct SwipeHandle(Rc<Cell<State>>);
impl SwipeHandle {
    pub fn open_side(&self) -> Option<SwipeSide> {
        self.0.get().side
    }
    pub fn close(&self, w: &mut Window) {
        self.0.set(State::default());
        w.refresh();
    }
}

#[derive(IntoElement)]
pub struct SwipeControl {
    id: ElementId,
    content: AnyElement,
    handle: Option<SwipeHandle>,
    sides: [Option<SwipeItems>; 4],
    height: f32,
    threshold: f32,
    enabled: bool,
}
pub fn swipe_control(id: impl Into<ElementId>, content: impl IntoElement) -> SwipeControl {
    SwipeControl::new(id, content)
}
impl SwipeControl {
    pub fn new(id: impl Into<ElementId>, content: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            content: content.into_any_element(),
            handle: None,
            sides: Default::default(),
            height: 64.,
            threshold: 72.,
            enabled: true,
        }
    }
    pub fn handle(mut self, h: SwipeHandle) -> Self {
        self.handle = Some(h);
        self
    }
    pub fn enabled(mut self, yes: bool) -> Self {
        self.enabled = yes;
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(32.);
        self
    }
    pub fn threshold(mut self, distance: f32) -> Self {
        self.threshold = distance.max(8.);
        self
    }
    pub fn left_items(mut self, items: SwipeItems) -> Self {
        self.sides[0] = Some(items);
        self
    }
    pub fn right_items(mut self, items: SwipeItems) -> Self {
        self.sides[1] = Some(items);
        self
    }
    pub fn top_items(mut self, items: SwipeItems) -> Self {
        self.sides[2] = Some(items);
        self
    }
    pub fn bottom_items(mut self, items: SwipeItems) -> Self {
        self.sides[3] = Some(items);
        self
    }
}

impl RenderOnce for SwipeControl {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let handle = self.handle.unwrap_or_else(|| {
            w.use_keyed_state(key, cx, |_, _| SwipeHandle::default())
                .read(cx)
                .clone()
        });
        let mut state = handle.0.get();
        if !self.enabled || state.side.is_some_and(|s| self.sides[s as usize].is_none()) {
            state = State::default();
            handle.0.set(state);
        }
        let down = handle.clone();
        let drag = handle.clone();
        let up = handle.clone();
        let dismiss = handle.clone();
        let height = self.height;
        let sides = Rc::new(self.sides);
        let for_move = sides.clone();
        let for_release = sides.clone();
        let mut root = div()
            .id(self.id)
            .relative()
            .overflow_hidden()
            .w_full()
            .h(px(height));
        let mut x = 0.;
        let mut y = 0.;
        if let Some(side) = state.side
            && let Some(items) = &sides[side as usize]
        {
            use SwipeSide::*;
            let amount = state.offset;
            let mut bar = div()
                .absolute()
                .flex()
                .items_center()
                .justify_center()
                .bg(cx.fluent_theme().colors.layer_default);
            match side {
                Left => {
                    x = amount;
                    bar = bar.left_0().h_full().w(px(amount));
                }
                Right => {
                    x = -amount;
                    bar = bar.right_0().h_full().w(px(amount));
                }
                Top => {
                    y = amount;
                    bar = bar.top_0().w_full().h(px(amount));
                }
                Bottom => {
                    y = -amount;
                    bar = bar.bottom_0().w_full().h(px(amount));
                }
            }
            for (i, command) in items.actions.iter().enumerate() {
                let h = handle.clone();
                let keep = items.remain_open;
                bar = bar.child(
                    button(ElementId::Name(format!("{key}-swipe-{i}").into()), "")
                        .command(command.clone())
                        .subtle()
                        .on_click(move |w, _| {
                            if !keep {
                                h.close(w)
                            }
                        }),
                );
            }
            root = root.child(bar);
        }
        let mut front = div()
            .id(("swipe-face", key))
            .absolute()
            .left(px(x))
            .top(px(y))
            .size_full()
            .bg(cx.fluent_theme().colors.solid_background)
            .child(self.content);
        if self.enabled {
            front = front.on_mouse_down(MouseButton::Left, move |ev, w, _| {
                if down.open_side().is_some() {
                    down.close(w);
                    return;
                }
                down.0.set(State {
                    origin: Some(ev.position),
                    ..Default::default()
                });
            });
            root = root
                .on_mouse_move(move |ev, w, cx| {
                    let mut st = drag.0.get();
                    let Some(origin) = st.origin else { return };
                    if !ev.dragging() {
                        drag.close(w);
                        return;
                    }
                    let d = ev.position - origin;
                    let (dx, dy) = (f32::from(d.x), f32::from(d.y));
                    let horizontal = dx.abs() >= dy.abs();
                    if dx.abs().max(dy.abs()) < 4. && st.side.is_none() {
                        return;
                    }
                    let side = st.side.unwrap_or(if horizontal {
                        if dx >= 0. {
                            SwipeSide::Left
                        } else {
                            SwipeSide::Right
                        }
                    } else if dy >= 0. {
                        SwipeSide::Top
                    } else {
                        SwipeSide::Bottom
                    });
                    let Some(items) = &for_move[side as usize] else {
                        return;
                    };
                    let (dist, max) = match side {
                        SwipeSide::Left => (dx, items.actions.len() as f32 * 104.),
                        SwipeSide::Right => (-dx, items.actions.len() as f32 * 104.),
                        SwipeSide::Top => (dy, height),
                        SwipeSide::Bottom => (-dy, height),
                    };
                    st.offset = dist.clamp(0., max.max(self.threshold));
                    st.side = Some(side);
                    drag.0.set(st);
                    w.refresh();
                    cx.stop_propagation();
                })
                .on_mouse_up(MouseButton::Left, move |_, w, cx| {
                    let mut st = up.0.get();
                    if st.origin.take().is_none() {
                        return;
                    }
                    up.0.set(st);
                    let Some(side) = st.side else { return };
                    let Some(items) = &for_release[side as usize] else {
                        up.close(w);
                        return;
                    };
                    let horizontal = matches!(side, SwipeSide::Left | SwipeSide::Right);
                    let size = if horizontal {
                        104. * items.actions.len() as f32
                    } else {
                        height
                    };
                    let threshold = if items.mode == SwipeMode::Execute {
                        self.threshold
                    } else {
                        (self.threshold * 0.5).min(size * 0.5)
                    };
                    if st.offset < threshold {
                        up.close(w);
                        return;
                    }
                    if items.mode == SwipeMode::Execute {
                        items.actions[0].execute(w, cx);
                        if !items.remain_open {
                            up.close(w);
                            cx.stop_propagation();
                            return;
                        }
                    }
                    st.offset = size;
                    up.0.set(st);
                    cx.stop_propagation();
                    w.refresh();
                })
                .on_mouse_up_out(MouseButton::Left, move |_, w, _| {
                    if dismiss.0.get().origin.is_some() {
                        dismiss.close(w)
                    }
                })
                .on_key_down(move |ev, w, cx| {
                    if ev.keystroke.key == "escape" && handle.open_side().is_some() {
                        handle.close(w);
                        cx.stop_propagation()
                    }
                });
        }
        root.child(front)
    }
}

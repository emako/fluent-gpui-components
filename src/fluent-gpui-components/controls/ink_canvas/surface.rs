use super::*;
use crate::{
    ActiveFluentTheme, anim_key,
    controls::{callbacks::UiEvent, interaction::focus_target},
};
use gpui::{
    App, Bounds, ContentMask, DispatchPhase, ElementId, HitboxBehavior, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    PathBuilder, Pixels, Point, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled,
    Window, canvas, div, fill, point, px, size,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InkStrokeInput {
    Started(InkPoint),
    Continued(InkPoint),
    Ended(InkPoint),
    Canceled,
}
#[derive(Default)]
struct Events {
    input: Option<UiEvent<InkStrokeInput>>,
    collected: Option<UiEvent<Vec<InkStroke>>>,
    erased: Option<UiEvent<Vec<InkStroke>>>,
}
#[derive(IntoElement)]
pub struct InkCanvas {
    id: ElementId,
    presenter: InkPresenter,
    events: Events,
    height: f32,
    enabled: bool,
    right_eraser: bool,
    brush: Option<Hsla>,
    name: SharedString,
}
pub fn ink_canvas(id: impl Into<ElementId>, presenter: InkPresenter) -> InkCanvas {
    InkCanvas {
        id: id.into(),
        presenter,
        events: Default::default(),
        height: 280.,
        enabled: true,
        right_eraser: false,
        brush: None,
        name: "Drawing".into(),
    }
}
impl InkCanvas {
    pub fn ink_presenter(&self) -> &InkPresenter {
        &self.presenter
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(1.);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn right_button_eraser(mut self, value: bool) -> Self {
        self.right_eraser = value;
        self
    }
    pub fn background(mut self, brush: impl Into<Hsla>) -> Self {
        self.brush = Some(brush.into());
        self
    }
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }
    pub fn on_strokes_collected(
        mut self,
        f: impl Fn(Vec<InkStroke>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.collected = Some(Rc::new(f));
        self
    }
    pub fn on_strokes_erased(
        mut self,
        f: impl Fn(Vec<InkStroke>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.erased = Some(Rc::new(f));
        self
    }
    pub fn on_stroke_input(
        mut self,
        f: impl Fn(InkStrokeInput, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.events.input = Some(Rc::new(f));
        self
    }
}

struct Input {
    owner: u64,
    presenter: InkPresenter,
    events: Events,
}
impl Input {
    fn tell(&self, event: InkStrokeInput, w: &mut Window, cx: &mut App) {
        if let Some(f) = &self.events.input {
            f(event, w, cx)
        }
        w.refresh()
    }
    fn button(&self) -> Option<MouseButton> {
        self.presenter
            .0
            .pending
            .borrow()
            .as_ref()
            .filter(|s| s.owner == self.owner)
            .map(|s| s.button)
    }
    fn begin(&self, point: InkPoint, button: MouseButton, w: &mut Window, cx: &mut App) {
        if !self.presenter.is_input_enabled() || self.presenter.is_drawing() {
            return;
        }
        let attributes = if button == MouseButton::Right {
            InkDrawingAttributes::for_tool(InkToolbarTool::Eraser)
        } else {
            self.presenter.copy_default_drawing_attributes()
        };
        self.presenter.0.pending.replace(Some(Live {
            owner: self.owner,
            points: vec![point],
            attributes,
            button,
        }));
        self.tell(InkStrokeInput::Started(point), w, cx)
    }
    fn extend(&self, p: InkPoint) -> bool {
        let mut pending = self.presenter.0.pending.borrow_mut();
        let Some(live) = pending.as_mut().filter(|v| v.owner == self.owner) else {
            return false;
        };
        if live
            .points
            .last()
            .is_some_and(|last| last.distance(p) < 0.25)
        {
            return false;
        }
        if self.presenter.is_ruler_checked() {
            live.points.truncate(1);
        }
        live.points.push(p);
        true
    }
    fn cancel(&self, w: &mut Window, cx: &mut App) {
        if self.button().is_some() {
            self.presenter.0.pending.take();
            self.tell(InkStrokeInput::Canceled, w, cx)
        }
    }
    fn finish(&self, p: InkPoint, w: &mut Window, cx: &mut App) {
        if self.button().is_none() {
            return;
        }
        self.extend(p);
        let Some(live) = self.presenter.0.pending.take() else {
            return;
        };
        if live.attributes.tool == InkToolbarTool::Eraser {
            let removed = self.presenter.edit_strokes(w, |doc| {
                doc.erase_path(&live.points, live.attributes.width * 0.5)
            });
            if !removed.is_empty()
                && let Some(f) = &self.events.erased
            {
                f(removed, w, cx)
            }
        } else if let Some(stroke) = InkStroke::new(live.points, live.attributes) {
            let id = self.presenter.edit_strokes(w, |doc| doc.add_stroke(stroke));
            if let Some(f) = &self.events.collected {
                let sample = self
                    .presenter
                    .stroke_container()
                    .get_stroke_by_id(id)
                    .cloned();
                if let Some(sample) = sample {
                    f(vec![sample], w, cx)
                }
            }
        }
        self.tell(InkStrokeInput::Ended(p), w, cx);
    }
}
fn paint(samples: &[InkPoint], style: InkDrawingAttributes, origin: Point<Pixels>, w: &mut Window) {
    let Some(&first) = samples.first() else {
        return;
    };
    let pos = |p: InkPoint| origin + point(px(p.x), px(p.y));
    let ink = style.color();
    let cap = |p: InkPoint, w: &mut Window| {
        let d = px(style.thickness(p));
        let r = d * 0.5;
        w.paint_quad(fill(Bounds::new(pos(p) - point(r, r), size(d, d)), ink).corner_radii(r));
    };
    if samples.len() == 1 || samples.iter().all(|p| p.distance(first) < f32::EPSILON) {
        cap(first, w);
        return;
    }
    // Tessellate round joins, end caps and the pressure profile as one
    // stroke. Painting separate dots over translucent lines darkens joins.
    use lyon_tessellation::{
        BuffersBuilder, LineCap, LineJoin, StrokeOptions, StrokeTessellator, StrokeVertex,
        VertexBuffers, math, path,
    };
    let mut curve = path::Path::builder_with_attributes(1);
    let xy = |p: InkPoint| math::point(f32::from(origin.x) + p.x, f32::from(origin.y) + p.y);
    curve.begin(xy(first), &[style.thickness(first)]);
    for &p in &samples[1..] {
        curve.line_to(xy(p), &[style.thickness(p)]);
    }
    curve.end(false);
    let options = StrokeOptions::default()
        .with_line_cap(LineCap::Round)
        .with_line_join(LineJoin::Round)
        .with_variable_line_width(0);
    let mut triangles: VertexBuffers<math::Point, u16> = VertexBuffers::new();
    let result = StrokeTessellator::new().tessellate_path(
        &curve.build(),
        &options,
        &mut BuffersBuilder::new(&mut triangles, |v: StrokeVertex| v.position()),
    );
    if result.is_ok() {
        w.paint_path(PathBuilder::build_path(triangles), ink);
    } else if samples.len() > 2 {
        // GPUI paths use u16 vertex indices. Preserve long pen gestures by
        // splitting only when the complete tessellation could not be built.
        let midpoint = samples.len() / 2;
        paint(&samples[..=midpoint], style, origin, w);
        paint(&samples[midpoint..], style, origin, w)
    }
}
impl RenderOnce for InkCanvas {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let presenter = self.presenter;
        let enabled = self.enabled && presenter.is_input_enabled();
        let session = w.use_keyed_state(("ink-surface", key), cx, |_, cx| {
            let owner = anim_key(&("ink-session", cx.entity_id()).into());
            let weak = Rc::downgrade(&presenter.0);
            cx.on_release(move |_, _| {
                if let Some(state) = weak.upgrade()
                    && state
                        .pending
                        .borrow()
                        .as_ref()
                        .is_some_and(|s| s.owner == owner)
                {
                    state.pending.take();
                }
            })
            .detach();
            (owner, cx.focus_handle().tab_stop(true))
        });
        let (owner, focus) = session.read(cx).clone();
        let input = Rc::new(Input {
            owner,
            presenter: presenter.clone(),
            events: self.events,
        });
        let background = self
            .brush
            .unwrap_or(cx.fluent_theme().colors.ctrl_solid_fill_default);
        let mut root = div()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.name)
            .aria_description(format!(
                "{} strokes",
                presenter.stroke_container().get_strokes().len()
            ))
            .relative()
            .bg(background)
            .h(px(self.height))
            .w_full()
            .flex_shrink_0();
        if enabled {
            let shortcuts = input.clone();
            root =
                focus_target(root, key, Some(focus.clone()), w, cx).on_key_down(move |e, w, cx| {
                    let key = &e.keystroke;
                    match key.key.as_str() {
                        "escape" => shortcuts.cancel(w, cx),
                        "z" if key.modifiers.control && !key.modifiers.shift => {
                            shortcuts.presenter.undo(w);
                        }
                        "y" | "z" if key.modifiers.control => {
                            shortcuts.presenter.redo(w);
                        }
                        _ => return,
                    }
                    cx.stop_propagation()
                });
        } else {
            if input.button().is_some() {
                let stopped = input.clone();
                w.defer(cx, move |w, cx| stopped.cancel(w, cx));
            }
            root = root.a11y_synthetic_children(|tree| tree.parent_node().set_disabled());
        }
        root.child(
            canvas(
                |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hit, w, _| {
                    let doc = presenter.stroke_container();
                    w.with_content_mask(Some(ContentMask { bounds }), |w| {
                        for stroke in doc.get_strokes() {
                            paint(stroke.points(), stroke.attributes, bounds.origin, w)
                        }
                        if let Some(live) = presenter
                            .0
                            .pending
                            .borrow()
                            .as_ref()
                            .filter(|s| s.owner == owner)
                        {
                            paint(&live.points, live.attributes, bounds.origin, w)
                        }
                    });
                    if !enabled {
                        return;
                    }
                    let local = move |p: Point<Pixels>| {
                        let q = p - bounds.origin;
                        InkPoint::new(q.x.into(), q.y.into())
                    };
                    let start = input.clone();
                    let down = hit.clone();
                    w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                        if phase != DispatchPhase::Bubble || !down.is_hovered(w) {
                            return;
                        }
                        if e.button == MouseButton::Left
                            || self.right_eraser && e.button == MouseButton::Right
                        {
                            w.focus(&focus, cx);
                            start.begin(local(e.position), e.button, w, cx);
                            cx.stop_propagation()
                        }
                    });
                    let movement = input.clone();
                    let moving = hit.clone();
                    w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let Some(button) = movement.button() else {
                            return;
                        };
                        if !moving.is_hovered(w) || e.pressed_button != Some(button) {
                            movement.cancel(w, cx);
                            return;
                        }
                        let point = local(e.position);
                        if movement.extend(point) {
                            movement.tell(InkStrokeInput::Continued(point), w, cx)
                        }
                    });
                    w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                        if phase != DispatchPhase::Capture || input.button() != Some(e.button) {
                            return;
                        }
                        if !hit.is_hovered(w) {
                            input.cancel(w, cx);
                            return;
                        }
                        input.finish(local(e.position), w, cx);
                    });
                },
            )
            .size_full(),
        )
    }
}

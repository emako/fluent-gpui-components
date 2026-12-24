//! Refresh feedback for a container or a standalone programmatic request.
use super::*;
use crate::controls::callbacks::UiPair;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RefreshVisualizerOrientation {
    #[default]
    Auto,
    Normal,
    Rotate90DegreesCounterclockwise,
    Rotate270DegreesCounterclockwise,
}
#[derive(IntoElement)]
pub struct RefreshVisualizer {
    id: ElementId,
    handle: Option<RefreshHandle>,
    orientation: RefreshVisualizerOrientation,
    requested: Option<Requested>,
    changed: Option<UiPair<RefreshState, RefreshState>>,
    content: Option<AnyElement>,
    attached: Option<(RefreshState, f32, PullDirection)>,
}
pub fn refresh_visualizer(id: impl Into<ElementId>) -> RefreshVisualizer {
    RefreshVisualizer {
        id: id.into(),
        handle: None,
        orientation: Default::default(),
        requested: None,
        changed: None,
        content: None,
        attached: None,
    }
}
impl RefreshVisualizer {
    pub fn handle(mut self, h: RefreshHandle) -> Self {
        self.handle = Some(h);
        self
    }
    pub fn orientation(mut self, value: RefreshVisualizerOrientation) -> Self {
        self.orientation = value;
        self
    }
    pub fn content(mut self, item: impl IntoElement) -> Self {
        self.content = Some(item.into_any_element());
        self
    }
    pub fn on_refresh_requested(
        mut self,
        f: impl Fn(&RefreshRequest, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.requested = Some(Rc::new(f));
        self
    }
    pub fn on_state_changed(
        mut self,
        f: impl Fn(RefreshState, RefreshState, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for RefreshVisualizer {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let mut rt = RefreshRt::default();
        let cfg = RefreshCfg {
            dir: PullDirection::TopToBottom,
            size: 32.,
            thr: 1.,
        };
        let (state, ratio, direction) = if let Some(gesture) = self.attached {
            gesture
        } else {
            let h = self.handle.unwrap_or_default();
            let busy = h.is_refreshing();
            let current = if busy {
                RefreshState::Refreshing
            } else {
                RefreshState::Idle
            };
            h.state.set(current);
            if h.queued.get() {
                w.defer(cx, move |w, cx| h.dispatch(&self.requested, w, cx));
            }
            (current, if busy { 1. } else { 0. }, cfg.dir)
        };
        let now = FluentAnimator::global(cx).now();
        let prev = w.use_keyed_state(("refresh-visual", key), cx, |_, _| {
            std::cell::Cell::new((RefreshState::Idle, now))
        });
        let (old, start) = prev.read(cx).get();
        let since = if old != state {
            prev.read(cx).set((state, now));
            if let Some(cb) = self.changed {
                w.defer(cx, move |w, cx| cb(old, state, w, cx))
            }
            now
        } else {
            start
        };
        if let Some(el) = self.content {
            return el;
        }
        if state == RefreshState::Idle {
            return div().size(px(32.)).into_any_element();
        }
        let dir = match self.orientation {
            RefreshVisualizerOrientation::Auto => direction,
            RefreshVisualizerOrientation::Normal => PullDirection::TopToBottom,
            RefreshVisualizerOrientation::Rotate90DegreesCounterclockwise => {
                PullDirection::LeftToRight
            }
            RefreshVisualizerOrientation::Rotate270DegreesCounterclockwise => {
                PullDirection::RightToLeft
            }
        };
        rt.state = state;
        rt.interaction_ratio = ratio;
        rt.spin_start = since;
        rt.pop_start = since;
        let animate = FluentAnimator::global(cx).animations_enabled();
        if refresh_step(&mut rt, now, animate) {
            FluentAnimator::schedule_frame(w, cx);
        }
        let mut glyph = refresh_visual(
            &rt,
            now,
            RefreshCfg { dir, ..cfg },
            animate,
            cx.fluent_theme().colors.text_primary,
        );
        glyph.revealed = 32.;
        canvas(
            |_, _, _| {},
            move |bounds, _, w, _| paint_refresh_glyph(w, bounds, glyph),
        )
        .size(px(32.))
        .into_any_element()
    }
}
impl RefreshContainer {
    /// Attach a visualizer to this gesture. The container and visualizer
    /// share a single request and deferral count. A container handle wins
    /// if both builders specify different handles.
    pub fn refresh_visualizer(mut self, visual: RefreshVisualizer) -> Self {
        self.feedback = Some(visual);
        self.visualizer = None;
        self
    }
    pub(super) fn attach(mut self, mut visual: RefreshVisualizer) -> Self {
        if self.handle.is_none() {
            self.handle = visual.handle.take();
        }
        if let Some(child) = visual.requested.take() {
            let parent = self.requested.take();
            self.requested = Some(Rc::new(move |request, w, cx| {
                if let Some(f) = &parent {
                    f(request, w, cx);
                }
                child(request, w, cx);
            }));
        }
        let dir = self.direction;
        self.visualizer(move |state, ratio| {
            visual.attached = Some((state, ratio, dir));
            visual
        })
    }
}

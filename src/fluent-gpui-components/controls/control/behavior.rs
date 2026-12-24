use crate::FluentAnimator;
use gpui::{
    AnyElement, App, ElementId, FocusHandle, Global, IntoElement, ParentElement, Styled, Window,
    div, px,
};
use std::{rc::Rc, time::Duration};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContentAlignment {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackgroundSizing {
    InnerBorderEdge,
    #[default]
    OuterBorderEdge,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RequiresPointer {
    #[default]
    Never,
    WhenEngaged,
    WhenFocused,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyboardNavigationMode {
    #[default]
    Local,
    Cycle,
    Once,
}
impl KeyboardNavigationMode {
    pub(crate) fn navigate(self, scope: &FocusHandle, reverse: bool, w: &mut Window, cx: &mut App) {
        let Some(origin) = w.focused(cx) else { return };
        let mut visited = vec![origin.clone()];
        loop {
            if reverse {
                w.focus_prev(cx)
            } else {
                w.focus_next(cx)
            }
            let Some(current) = w.focused(cx) else { break };
            if visited.contains(&current) {
                w.focus(&origin, cx);
                break;
            }
            let inside = scope.contains_focused(w, cx);
            if (self == Self::Cycle && inside) || (self == Self::Once && !inside) {
                break;
            }
            visited.push(current);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ElementSoundMode {
    #[default]
    Default,
    FocusOnly,
    Off,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementSoundKind {
    Focus,
    Invoke,
    Show,
    Hide,
    MovePrevious,
    MoveNext,
    GoBack,
}
type Play = Rc<dyn Fn(ElementSoundKind, &mut Window, &mut App)>;
/// The application supplies audio playback. No audio device or global
/// sound setting is changed when a player has not been installed.
pub struct ElementSoundPlayer(Play);
impl Global for ElementSoundPlayer {}
impl ElementSoundPlayer {
    pub fn install(
        cx: &mut App,
        player: impl Fn(ElementSoundKind, &mut Window, &mut App) + 'static,
    ) {
        cx.set_global(Self(Rc::new(player)));
    }
}
impl ElementSoundMode {
    pub(crate) fn request(self, kind: ElementSoundKind, w: &mut Window, cx: &mut App) {
        if self == Self::Off || (self == Self::FocusOnly && kind != ElementSoundKind::Focus) {
            return;
        }
        if let Some(player) = cx.try_global::<ElementSoundPlayer>().map(|p| p.0.clone()) {
            player(kind, w, cx);
        }
    }
}

/// Entry transition. Use a different content key to animate replacement,
/// or keep the same key to preserve the running animation on redraw.
#[derive(Clone, Copy, Debug)]
pub struct ContentTransition {
    pub duration: Duration,
    pub offset_x: f32,
    pub offset_y: f32,
    pub fade: bool,
}
impl Default for ContentTransition {
    fn default() -> Self {
        Self {
            duration: Duration::from_millis(167),
            offset_x: 0.,
            offset_y: 8.,
            fade: true,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContentPose {
    pub x: f32,
    pub y: f32,
    pub opacity: f32,
}
impl ContentTransition {
    pub fn sample(self, elapsed: Duration, reduced_motion: bool) -> ContentPose {
        let progress = if reduced_motion || self.duration.is_zero() {
            1.
        } else {
            (elapsed.as_secs_f32() / self.duration.as_secs_f32()).min(1.)
        };
        let remaining = (1. - progress).powi(3);
        ContentPose {
            x: self.offset_x * remaining,
            y: self.offset_y * remaining,
            opacity: if self.fade { progress } else { 1. },
        }
    }
    pub(crate) fn frame(
        self,
        id: impl Into<ElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> ContentPose {
        let now = FluentAnimator::global(cx).now();
        let start = *w.use_keyed_state(id, cx, |_, _| now).read(cx);
        let elapsed = Duration::from_secs_f64((now - start).max(0.));
        let reduced = !FluentAnimator::global(cx).animations_enabled();
        if !reduced && elapsed < self.duration {
            FluentAnimator::schedule_frame(w, cx);
        }
        self.sample(elapsed, reduced)
    }
    pub(crate) fn wrap(
        self,
        id: impl Into<ElementId>,
        child: AnyElement,
        w: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let p = self.frame(id, w, cx);
        div()
            .relative()
            .left(px(p.x))
            .top(px(p.y))
            .opacity(p.opacity)
            .child(child)
            .into_any_element()
    }
}

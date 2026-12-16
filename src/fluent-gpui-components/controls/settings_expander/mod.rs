//! A Community Toolkit settings group. The header and the nested rows share
//! the SettingsCard template, including its width breakpoints.

use std::cell::Cell;

use gpui::{
    AnyElement, App, Corners, Edges, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, Styled, Window, div, px,
};

use crate::controls::primitives::inner_border_stroke_layer;
use crate::controls::settings_card::{Row, SettingsCard};
use crate::motion::{Easing, FluentAnimator, MotionTween};
use crate::theme::{ActiveFluentTheme, ContrastColors, FlowDirection, metrics};

type Change = Box<dyn Fn(&mut Window, &mut App)>;
type Toggle = Box<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(Default)]
struct Disclosure {
    tween: MotionTween,
    height: Cell<f32>,
}

impl Disclosure {
    /// `ExpandDown` / `CollapseUp` from SettingsExpander.xaml. Keep changes
    /// to the controlled value distinct from animation frames and first mount.
    fn update(&mut self, expanded: bool, now: f64, animate: bool) -> bool {
        let (target, duration, easing) = if expanded {
            (1.0, 0.333, Easing::Bezier(0.0, 0.0, 0.0, 1.0))
        } else {
            (0.0, 0.167, Easing::Bezier(1.0, 1.0, 0.0, 1.0))
        };
        let changed = self.tween.initialized && self.tween.target != target;
        self.tween.update(target, duration, now, easing, animate);
        changed
    }
}

/// Controlled disclosure. `on_toggle` requests a new value; `on_expanded` and
/// `on_collapsed` report committed transitions, including programmatic ones.
#[derive(IntoElement)]
pub struct SettingsExpander {
    id: ElementId,
    header: SettingsCard,
    expanded: bool,
    enabled: bool,
    direction: Option<FlowDirection>,
    items: Vec<SettingsCard>,
    items_header: Option<AnyElement>,
    items_footer: Option<AnyElement>,
    on_toggle: Option<Toggle>,
    on_expanded: Option<Change>,
    on_collapsed: Option<Change>,
}

impl SettingsExpander {
    pub fn new(id: impl Into<ElementId>, header: impl Into<SharedString>) -> Self {
        let id = id.into();
        Self {
            header: SettingsCard::new(format!("{id}-header"), header),
            id,
            expanded: false,
            enabled: true,
            direction: None,
            items: Vec::new(),
            items_header: None,
            items_footer: None,
            on_toggle: None,
            on_expanded: None,
            on_collapsed: None,
        }
    }

    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = self.header.header(header);
        self
    }

    pub fn description(mut self, description: impl IntoElement) -> Self {
        self.header = self.header.description(description);
        self
    }

    pub fn header_icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.header = self.header.header_icon(icon);
        self
    }

    pub fn header_icon_element(mut self, icon: impl IntoElement) -> Self {
        self.header = self.header.header_icon_element(icon);
        self
    }

    /// A separate header action, not part of the collapsible items.
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.header = self.header.content(content);
        self
    }

    pub fn flow_direction(mut self, direction: FlowDirection) -> Self {
        self.header = self.header.flow_direction(direction);
        self.direction = Some(direction);
        self
    }

    pub fn wrap_thresholds(mut self, wrap: f32, hide_icon: f32) -> Self {
        self.header = self.header.wrap_thresholds(wrap, hide_icon);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn item(mut self, card: SettingsCard) -> Self {
        self.items.push(card);
        self
    }

    pub fn items(mut self, cards: impl IntoIterator<Item = SettingsCard>) -> Self {
        self.items.extend(cards);
        self
    }

    pub fn items_header(mut self, header: impl IntoElement) -> Self {
        self.items_header = Some(header.into_any_element());
        self
    }

    pub fn items_footer(mut self, footer: impl IntoElement) -> Self {
        self.items_footer = Some(footer.into_any_element());
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }

    pub fn on_expanded(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_expanded = Some(Box::new(f));
        self
    }

    pub fn on_collapsed(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_collapsed = Some(Box::new(f));
        self
    }
}

impl RenderOnce for SettingsExpander {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let expanded = self.expanded;
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| Disclosure::default());
        let changed = state.update(cx, |state, cx| {
            let anim = FluentAnimator::global(cx);
            state.update(expanded, anim.now(), anim.animations_enabled())
        });
        if changed {
            let event = if expanded {
                self.on_expanded
            } else {
                self.on_collapsed
            };
            if let Some(event) = event {
                window.defer(cx, move |w, cx| event(w, cx));
            }
        }
        let mut header = self.header.enabled(self.enabled).on_click(move |w, cx| {
            if let Some(cb) = &self.on_toggle {
                cb(!expanded, w, cx);
            }
        });
        header.row = Row::Header { expanded };
        let mut root = div()
            .id(self.id)
            .w_full()
            .min_w(px(148.0))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(header);
        let disclosure = state.read(cx);
        let moving = disclosure.tween.active;
        if expanded || moving {
            let count = self.items.len();
            let footer = self.items_footer.is_some();
            let items = self.items.into_iter().enumerate().map(|(i, mut card)| {
                card.row = Row::Item {
                    last: !footer && i + 1 == count,
                };
                if !self.enabled {
                    card = card.enabled(false);
                }
                if let Some(direction) = self.direction {
                    card = card.flow_direction(direction);
                }
                card
            });
            let radius = px(metrics::CORNER_RADIUS);
            let stroke = ContrastColors::system()
                .map_or(cx.fluent_theme().colors.card_stroke_default, |hc| hc.text);
            let outline = inner_border_stroke_layer(
                stroke,
                Corners {
                    top_left: px(0.),
                    top_right: px(0.),
                    bottom_left: radius,
                    bottom_right: radius,
                },
                Edges {
                    top: false,
                    left: true,
                    right: true,
                    bottom: true,
                },
            );
            let mut panel = div()
                .relative()
                .w_full()
                .flex()
                .flex_col()
                .children(self.items_header)
                .children(items)
                .children(self.items_footer)
                .child(outline);
            let mut clip = div().relative().w_full();
            if moving {
                let height = disclosure.height.get();
                panel = panel.top(px((disclosure.tween.current - 1.0) * height));
                FluentAnimator::schedule_frame(window, cx);
                if height == 0.0 {
                    panel = panel.opacity(0.0);
                }
                // Only clip during the slide: at rest the keyboard rings extend
                // beyond both sides of the group.
                clip = clip.overflow_hidden();
            }
            clip = clip
                .on_children_prepainted(move |bounds, _, cx| {
                    if let Some(panel) = bounds.first() {
                        state.read(cx).height.set(f32::from(panel.size.height));
                    }
                })
                .child(panel);
            if !expanded || !self.enabled {
                clip = clip.child(div().absolute().inset_0().block_mouse_except_scroll());
            }
            root = root.child(clip);
        }
        root
    }
}

pub fn settings_expander(
    id: impl Into<ElementId>,
    header: impl Into<SharedString>,
) -> SettingsExpander {
    SettingsExpander::new(id, header)
}

#[cfg(test)]
mod tests {
    use super::Disclosure;

    #[test]
    fn disclosure_only_reports_committed_changes_and_reverses_in_place() {
        let mut state = Disclosure::default();
        assert!(!state.update(false, 0.0, true));
        assert!(state.update(true, 0.1, true));
        assert!(!state.update(true, 0.2, true));
        let partial = state.tween.current;
        assert!(partial > 0.0 && partial < 1.0);
        assert!(state.update(false, 0.2, true));
        assert_eq!(state.tween.current, partial);
        assert!(!state.update(false, 0.368, true));
        assert!(!state.tween.active);
        assert_eq!(state.tween.current, 0.0);
    }

    #[test]
    fn initial_expansion_and_reduced_motion_snap_to_target() {
        let mut state = Disclosure::default();
        assert!(!state.update(true, 0.0, true));
        assert_eq!(state.tween.current, 1.0);
        assert!(state.update(false, 0.1, false));
        assert!(!state.tween.active);
        assert_eq!(state.tween.current, 0.0);
    }
}

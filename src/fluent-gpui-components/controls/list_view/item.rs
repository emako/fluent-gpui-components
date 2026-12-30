//! Presenters receive interaction state from the owning selector. The owner
//! remains the single source of keyboard focus and pointer hit testing.
use super::*;
use gpui::{Div, StyleRefinement};

#[derive(IntoElement)]
pub struct GroupItem {
    root: Div,
    header: Option<AnyElement>,
    content: AnyElement,
}
pub fn group_item(content: impl IntoElement) -> GroupItem {
    GroupItem {
        root: div().flex().flex_col(),
        header: None,
        content: content.into_any_element(),
    }
}
impl GroupItem {
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }
}
impl Styled for GroupItem {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for GroupItem {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.root.children(self.header).child(self.content)
    }
}
#[derive(IntoElement)]
pub struct ListViewItemPresenter {
    id: ElementId,
    state: ListItemState,
    child: AnyElement,
    height: f32,
    check: bool,
    indicator: bool,
    selected_background: Option<Hsla>,
    pointer_over_background: Option<Hsla>,
    disabled_opacity: f32,
    enabled: bool,
}
pub fn list_view_item_presenter(
    id: impl Into<ElementId>,
    state: ListItemState,
    content: impl IntoElement,
) -> ListViewItemPresenter {
    ListViewItemPresenter {
        id: id.into(),
        state,
        child: content.into_any_element(),
        height: LIST_DEFAULT_ITEM_H,
        check: false,
        indicator: true,
        selected_background: None,
        pointer_over_background: None,
        disabled_opacity: 0.4,
        enabled: true,
    }
}
impl ListViewItemPresenter {
    pub fn selection_check_mark_visual_enabled(mut self, v: bool) -> Self {
        self.check = v;
        self
    }
    pub fn selection_indicator_visual_enabled(mut self, v: bool) -> Self {
        self.indicator = v;
        self
    }
    pub fn selected_background(mut self, v: impl Into<Hsla>) -> Self {
        self.selected_background = Some(v.into());
        self
    }
    pub fn pointer_over_background(mut self, v: impl Into<Hsla>) -> Self {
        self.pointer_over_background = Some(v.into());
        self
    }
    pub fn disabled_opacity(mut self, v: f32) -> Self {
        self.disabled_opacity = v.clamp(0., 1.);
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }
    pub fn height(mut self, v: f32) -> Self {
        self.height = v.max(1.);
        self
    }
    pub fn reveal(self) -> RevealListViewItemPresenter {
        RevealListViewItemPresenter(self)
    }
}
impl RenderOnce for ListViewItemPresenter {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let s = self.state;
        let mut colors = cx.fluent_theme().colors.clone();
        if s.selected
            && let Some(fill) = self.selected_background
        {
            colors.subtle_fill_secondary = fill;
        }
        if !s.selected
            && s.hovered
            && let Some(fill) = self.pointer_over_background
        {
            colors.subtle_fill_secondary = fill;
        }
        let row = render_list_item(
            &self.id.to_string(),
            0,
            self.height,
            true,
            s.selected,
            self.check,
            self.indicator,
            self.enabled && s.hovered,
            self.enabled && s.pressed,
            self.enabled && s.focused,
            &colors,
            self.child,
            w,
            cx,
        );
        if self.enabled {
            row
        } else {
            div()
                .w_full()
                .opacity(self.disabled_opacity)
                .child(row)
                .into_any_element()
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevealBrushState {
    Normal,
    PointerOver,
    Pressed,
}
impl RevealBrushState {
    pub fn from_item(state: ListItemState, enabled: bool) -> Self {
        if !enabled {
            Self::Normal
        } else if state.pressed {
            Self::Pressed
        } else if state.hovered {
            Self::PointerOver
        } else {
            Self::Normal
        }
    }
}
/// The WinUI Reveal presenter maps CommonStates to a brush state. GPUI
/// paints a clipped pointer highlight in place of a Composition light.
#[derive(IntoElement)]
pub struct RevealListViewItemPresenter(ListViewItemPresenter);
impl RevealListViewItemPresenter {
    pub fn brush_state(&self) -> RevealBrushState {
        RevealBrushState::from_item(self.0.state, self.0.enabled)
    }
}
impl RenderOnce for RevealListViewItemPresenter {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = self.brush_state();
        let key = anim_key(&self.0.id);
        let opacity = FluentAnimator::step_scalar(
            key,
            match state {
                RevealBrushState::Normal => 0.,
                RevealBrushState::PointerOver => 0.10,
                RevealBrushState::Pressed => 0.18,
            },
            ANIM_FAST_SECS,
            Easing::OutQuad,
            w,
            cx,
        );
        let fill = if cx.fluent_theme().is_dark() {
            gpui::white()
        } else {
            cx.fluent_theme().colors.accent_default
        };
        let mut root = div().w_full().relative().h(px(self.0.height)).child(self.0);
        if opacity > 0.001 {
            let overlay = canvas(
                |_, _, _| (),
                move |_, _, w, _| {
                    let center = w.mouse_position();
                    for j in 1..=16 {
                        let r = px(j as f32 * 4.);
                        w.paint_quad(gpui::quad(
                            gpui::Bounds::new(center - point(r, r), gpui::size(r + r, r + r)),
                            gpui::Corners::all(r),
                            fill.opacity(opacity / 16.),
                            gpui::Edges::default(),
                            gpui::transparent_black(),
                            gpui::BorderStyle::Solid,
                        ));
                    }
                },
            )
            .size_full();
            root = root.child(
                div()
                    .absolute()
                    .left(px(7.))
                    .right(px(4.))
                    .top(px(2.))
                    .bottom(px(2.))
                    .overflow_hidden()
                    .child(overlay),
            )
        }
        root.on_mouse_move(|_, w, _| w.refresh())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reveal_ignores_selection_and_disabled_input() {
        for selected in [true, false] {
            let mut s = ListItemState {
                selected,
                ..Default::default()
            };
            assert_eq!(
                RevealBrushState::from_item(s, true),
                RevealBrushState::Normal
            );
            s.hovered = true;
            assert_eq!(
                RevealBrushState::from_item(s, true),
                RevealBrushState::PointerOver
            );
            s.pressed = true;
            assert_eq!(
                RevealBrushState::from_item(s, true),
                RevealBrushState::Pressed
            );
            assert_eq!(
                RevealBrushState::from_item(s, false),
                RevealBrushState::Normal
            );
        }
    }
}

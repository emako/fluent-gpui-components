//! Standalone command bar elements use the same renderer as the primary row.
use super::*;
use crate::controls::callbacks::UiAction;

/// The scrollable surface used for secondary commands. CommandBar manages
/// the opening animation, keyboard navigation and dismissal when embedded.
#[derive(IntoElement)]
pub struct CommandBarOverflowPresenter {
    id: ElementId,
    style: gpui::StyleRefinement,
    scroll: Option<ScrollHandle>,
    children: Vec<AnyElement>,
}
pub fn command_bar_overflow_presenter(id: impl Into<ElementId>) -> CommandBarOverflowPresenter {
    CommandBarOverflowPresenter {
        id: id.into(),
        style: Default::default(),
        scroll: None,
        children: vec![],
    }
}
impl CommandBarOverflowPresenter {
    pub fn scroll_handle(mut self, scroll: ScrollHandle) -> Self {
        self.scroll = Some(scroll);
        self
    }
    pub(super) fn surface(
        id: ElementId,
        colors: &FluentThemeColors,
        background: Option<gpui::Hsla>,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .relative()
            .rounded(px(OVF_CORNER))
            .shadow_lg()
            .py(px(OVF_PAD_V))
            .border_1()
            .border_color(colors.flyout_border)
            .bg(background.unwrap_or(colors.flyout_background))
            .flex()
            .flex_col()
    }
}
impl ParentElement for CommandBarOverflowPresenter {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children)
    }
}
impl Styled for CommandBarOverflowPresenter {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        &mut self.style
    }
}
impl RenderOnce for CommandBarOverflowPresenter {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut surface = Self::surface(self.id, &cx.fluent_theme().colors, None)
            .occlude()
            .min_w(px(OVF_MIN_W))
            .max_w(px(OVF_MAX_W))
            .overflow_x_hidden()
            .overflow_y_scroll();
        surface.style().refine(&self.style);
        if let Some(handle) = self.scroll {
            surface = surface.track_scroll(&handle)
        }
        surface.children(self.children)
    }
}

#[derive(IntoElement)]
pub struct AppBarButton {
    id: ElementId,
    item: CommandBarItem,
    compact: bool,
    icon: Option<crate::AnimatedIconSource>,
    action: Option<UiAction>,
    command: Option<crate::FluentCommand>,
}
pub fn app_bar_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: impl Into<SharedString>,
) -> AppBarButton {
    AppBarButton {
        id: id.into(),
        item: CommandBarItem::button(label, icon),
        compact: false,
        icon: None,
        action: None,
        command: None,
    }
}
impl AppBarButton {
    pub fn is_compact(mut self, v: bool) -> Self {
        self.compact = v;
        self
    }
    pub fn label_position(mut self, v: AppBarButtonLabelPosition) -> Self {
        self.item = self.item.label_position(v);
        self
    }
    pub fn keyboard_accelerator_text_override(mut self, v: impl Into<SharedString>) -> Self {
        self.item = self.item.accel(v);
        self
    }
    pub fn template_settings(&self, w: &Window) -> AcceleratorTemplateSettings {
        self.item.template_settings(w)
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.item = self.item.enabled(v);
        self
    }
    pub fn animated_icon(mut self, v: crate::AnimatedIconSource) -> Self {
        self.icon = Some(v);
        self
    }
    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.action = Some(Rc::new(f));
        self
    }
    pub fn command(mut self, c: crate::FluentCommand) -> Self {
        self.command = Some(c);
        self
    }
}
impl RenderOnce for AppBarButton {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let enabled = self.command.as_ref().is_none_or(|c| c.can_execute(cx));
        let theme = cx.fluent_theme();
        let colors = theme.colors.clone();
        let dark = theme.is_dark();
        render_primary_item(
            &self.id.to_string(),
            false,
            0,
            &self.item,
            self.icon,
            self.item
                .view_for(CommandBarLabelPosition::Bottom, !self.compact),
            APPBAR_MIN_H,
            enabled,
            dark,
            &colors,
            Rc::new(move |_, w, cx| {
                if self.command.as_ref().is_some_and(|c| !c.execute(w, cx)) {
                    return;
                }
                if let Some(f) = &self.action {
                    f(w, cx)
                }
            }),
            w,
            cx,
        )
    }
}
#[derive(IntoElement)]
pub struct AppBarToggleButton(AppBarButton);
pub fn app_bar_toggle_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: impl Into<SharedString>,
    checked: bool,
) -> AppBarToggleButton {
    AppBarToggleButton(AppBarButton {
        item: CommandBarItem::toggle(label, icon, checked),
        ..app_bar_button(id, "", "")
    })
}
impl AppBarToggleButton {
    pub fn is_compact(self, v: bool) -> Self {
        Self(self.0.is_compact(v))
    }
    pub fn label_position(self, v: AppBarButtonLabelPosition) -> Self {
        Self(self.0.label_position(v))
    }
    pub fn keyboard_accelerator_text_override(self, v: impl Into<SharedString>) -> Self {
        Self(self.0.keyboard_accelerator_text_override(v))
    }
    pub fn template_settings(&self, w: &Window) -> AcceleratorTemplateSettings {
        self.0.template_settings(w)
    }
    pub fn enabled(self, v: bool) -> Self {
        Self(self.0.enabled(v))
    }
    pub fn animated_icon(self, v: crate::AnimatedIconSource) -> Self {
        Self(self.0.animated_icon(v))
    }
    pub fn command(self, c: crate::FluentCommand) -> Self {
        Self(self.0.command(c))
    }
    pub fn on_change(self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        let next = !matches!(self.0.item, CommandBarItem::Toggle { checked: true, .. });
        Self(self.0.on_click(move |w, cx| f(next, w, cx)))
    }
}
impl RenderOnce for AppBarToggleButton {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.0
    }
}
#[derive(Default, IntoElement)]
pub struct AppBarSeparator {
    compact: bool,
}
impl AppBarSeparator {
    pub fn is_compact(mut self, v: bool) -> Self {
        self.compact = v;
        self
    }
}
impl RenderOnce for AppBarSeparator {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let stroke = px(w.scale_factor().round() / w.scale_factor());
        div()
            .h(px(APPBAR_MIN_H))
            .px(px(ABB_SEP_PAD_H))
            .pt(px(ABB_SEP_PAD_V))
            .child(
                div()
                    .w(stroke)
                    .h(px(if self.compact {
                        APPBAR_COMPACT_H
                    } else {
                        APPBAR_MIN_H
                    } - 2. * ABB_SEP_PAD_V))
                    .bg(cx.fluent_theme().colors.divider_stroke_default),
            )
    }
}

#[derive(IntoElement)]
pub struct AppBarElementContainer {
    pub(super) content: AnyElement,
    pub(super) width: f32,
    pub(super) secondary: bool,
    pub(super) order: i32,
    compact: bool,
}
impl AppBarElementContainer {
    pub fn new(content: impl IntoElement, width: f32) -> Self {
        Self {
            content: content.into_any_element(),
            width: width.max(1.),
            secondary: false,
            order: 0,
            compact: false,
        }
    }
    pub fn secondary(mut self, v: bool) -> Self {
        self.secondary = v;
        self
    }
    pub fn dynamic_overflow_order(mut self, v: i32) -> Self {
        self.order = v;
        self
    }
    pub fn is_compact(mut self, v: bool) -> Self {
        self.compact = v;
        self
    }
}
impl RenderOnce for AppBarElementContainer {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .w(px(self.width))
            .h(px(if self.compact {
                APPBAR_COMPACT_H
            } else {
                APPBAR_MIN_H
            }))
            .flex()
            .items_center()
            .child(self.content)
    }
}

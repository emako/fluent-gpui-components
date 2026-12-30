//! In-tree popup chrome. For placement and light dismiss, use Flyout or
//! MenuFlyout::anchored. These surfaces still occlude controls behind them.
use crate::{
    AcceleratorTemplateSettings, ActiveFluentTheme, AnchoredMenuFlyout, MenuFlyout,
    MenuFlyoutEntry, MenuFlyoutHandle, SystemBackdrop, menu_flyout,
};
use gpui::{
    AnyElement, App, Div, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement,
    Refineable, RenderOnce, StyleRefinement, Styled, Window, div, px,
};

pub(super) fn flyout_surface(padding: f32, shadow: bool, fill: Hsla, border: Hsla) -> Div {
    let surface = div()
        .occlude()
        .relative()
        .p(px(padding))
        .rounded(px(8.))
        .border_1()
        .border_color(border)
        .bg(fill)
        .overflow_hidden();
    if shadow { surface.shadow_lg() } else { surface }
}
#[derive(IntoElement)]
pub struct FlyoutPresenter {
    content: AnyElement,
    padding: f32,
    shadow: bool,
    style: StyleRefinement,
}
pub fn flyout_presenter(content: impl IntoElement) -> FlyoutPresenter {
    FlyoutPresenter {
        content: content.into_any_element(),
        padding: 12.,
        shadow: true,
        style: Default::default(),
    }
}
impl FlyoutPresenter {
    pub fn is_default_shadow_enabled(mut self, v: bool) -> Self {
        self.shadow = v;
        self
    }
    pub fn padding(mut self, v: f32) -> Self {
        self.padding = v.max(0.);
        self
    }
}
impl Styled for FlyoutPresenter {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}
impl RenderOnce for FlyoutPresenter {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.fluent_theme().colors;
        let mut root = flyout_surface(
            self.padding,
            self.shadow,
            c.flyout_background,
            c.flyout_border,
        );
        root.style().refine(&self.style);
        root.child(self.content)
    }
}

#[derive(IntoElement)]
pub struct MenuFlyoutPresenter(MenuFlyout);
pub fn menu_flyout_presenter(
    id: impl Into<ElementId>,
    items: Vec<MenuFlyoutEntry>,
) -> MenuFlyoutPresenter {
    MenuFlyoutPresenter(menu_flyout(id, items))
}
impl MenuFlyoutPresenter {
    pub fn width(self, v: f32) -> Self {
        Self(self.0.width(v))
    }
    pub fn is_default_shadow_enabled(self, v: bool) -> Self {
        Self(self.0.is_default_shadow_enabled(v))
    }
    pub fn system_backdrop(self, v: impl Into<SystemBackdrop>) -> Self {
        Self(self.0.system_backdrop(v))
    }
    pub fn template_settings(&self, w: &Window) -> AcceleratorTemplateSettings {
        self.0.template_settings(w)
    }
    pub fn on_select_path(self, f: impl Fn(Vec<usize>, &mut Window, &mut App) + 'static) -> Self {
        Self(self.0.on_select_path(f))
    }
    pub fn anchored(self, handle: MenuFlyoutHandle) -> AnchoredMenuFlyout {
        self.0.anchored(handle)
    }
}
impl RenderOnce for MenuFlyoutPresenter {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.0
    }
}

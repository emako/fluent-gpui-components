//! Single-child hosts. Templates own their data and build a new GPUI
//! element on demand. A template selector can change with the data.
use super::*;
use gpui::{Div, Hsla, px};

#[derive(IntoElement)]
pub struct ContentPresenter {
    root: Div,
    child: AnyElement,
    alignment: [ContentAlignment; 2],
    transition: Option<(ElementId, ContentTransition)>,
    template: Option<ControlTemplate>,
}
pub fn content_presenter(content: impl IntoElement) -> ContentPresenter {
    ContentPresenter {
        root: div(),
        child: content.into_any_element(),
        alignment: [ContentAlignment::Stretch; 2],
        transition: None,
        template: None,
    }
}
impl ContentPresenter {
    pub fn content_template(mut self, v: ControlTemplate) -> Self {
        self.template = Some(v);
        self
    }
    pub fn horizontal_content_alignment(mut self, v: ContentAlignment) -> Self {
        self.alignment[0] = v;
        self
    }
    pub fn vertical_content_alignment(mut self, v: ContentAlignment) -> Self {
        self.alignment[1] = v;
        self
    }
    pub fn padding(self, v: f32) -> Self {
        self.p(px(v.max(0.)))
    }
    pub fn corner_radius(self, v: f32) -> Self {
        self.rounded(px(v.max(0.)))
    }
    pub fn background(self, v: impl Into<Hsla>) -> Self {
        self.bg(v.into())
    }
    pub fn border_brush(self, v: impl Into<Hsla>) -> Self {
        self.border_color(v.into())
    }
    pub fn border_thickness(self, v: f32) -> Self {
        self.border(px(v.max(0.)))
    }
    pub fn content_transition(
        mut self,
        key: impl Into<ElementId>,
        transition: ContentTransition,
    ) -> Self {
        self.transition = Some((key.into(), transition));
        self
    }
}
impl Styled for ContentPresenter {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for ContentPresenter {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut child = self.child;
        if let Some(template) = self.template {
            child = template.apply_template(
                ControlState {
                    enabled: true,
                    ..Default::default()
                },
                child,
            )
        }
        if let Some((id, transition)) = self.transition {
            child = transition.wrap(id, child, w, cx)
        }
        let root = self.root.flex().flex_col();
        let root = match self.alignment[0] {
            ContentAlignment::Start => root.items_start(),
            ContentAlignment::Center => root.items_center(),
            ContentAlignment::End => root.items_end(),
            ContentAlignment::Stretch => root.items_stretch(),
        };
        let root = match self.alignment[1] {
            ContentAlignment::Start => root.justify_start(),
            ContentAlignment::Center => root.justify_center(),
            ContentAlignment::End => root.justify_end(),
            ContentAlignment::Stretch => root,
        };
        root.child(child)
    }
}

#[derive(IntoElement)]
pub struct ContentControl {
    base: Control,
    template: Option<ControlTemplate>,
    selector: Option<Box<dyn FnOnce(ControlState) -> Option<ControlTemplate>>>,
}
pub fn content_control(
    id: impl Into<ElementId>,
    content: impl IntoElement + 'static,
) -> ContentControl {
    ContentControl {
        base: control(id, content),
        template: None,
        selector: None,
    }
}
impl ContentControl {
    pub fn content_template(mut self, template: ControlTemplate) -> Self {
        self.template = Some(template);
        self
    }
    pub fn content_template_selector(
        mut self,
        select: impl FnOnce(ControlState) -> Option<ControlTemplate> + 'static,
    ) -> Self {
        self.selector = Some(Box::new(select));
        self
    }
    pub fn content_transition(
        mut self,
        key: impl Into<ElementId>,
        transition: ContentTransition,
    ) -> Self {
        self.base = self.base.content_transition(key, transition);
        self
    }
    pub fn horizontal_content_alignment(mut self, v: ContentAlignment) -> Self {
        self.base = self.base.horizontal_content_alignment(v);
        self
    }
    pub fn vertical_content_alignment(mut self, v: ContentAlignment) -> Self {
        self.base = self.base.vertical_content_alignment(v);
        self
    }
    pub fn handle(mut self, handle: ControlHandle) -> Self {
        self.base = self.base.handle(handle);
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.base = self.base.enabled(v);
        self
    }
    pub fn padding(self, v: f32) -> Self {
        self.p(px(v.max(0.)))
    }
}
impl Styled for ContentControl {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}
impl RenderOnce for ContentControl {
    fn render(mut self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let original = self.base.content;
        self.base.content = Box::new(move |state| {
            let content = original(state);
            match self
                .template
                .or_else(|| self.selector.and_then(|selector| selector(state)))
            {
                Some(template) => template.apply_template(state, content),
                None => content,
            }
        });
        self.base
    }
}

/// A user-defined composite with a single root, an independent focus
/// scope, and the same initialization and enablement rules as Control.
#[derive(IntoElement)]
pub struct UserControl(Control);
pub fn user_control(id: impl Into<ElementId>, child: impl IntoElement + 'static) -> UserControl {
    UserControl(control(id, child))
}
impl UserControl {
    pub fn from_template<E: IntoElement>(
        id: impl Into<ElementId>,
        build: impl FnOnce(ControlState) -> E + 'static,
    ) -> Self {
        Self(Control::from_template(id, build))
    }
    pub fn handle(self, v: ControlHandle) -> Self {
        Self(self.0.handle(v))
    }
    pub fn enabled(self, v: bool) -> Self {
        Self(self.0.enabled(v))
    }
    pub fn tab_navigation(self, v: KeyboardNavigationMode) -> Self {
        Self(self.0.tab_navigation(v))
    }
    pub fn accessible_name(self, v: impl Into<SharedString>) -> Self {
        Self(self.0.accessible_name(v))
    }
}
impl Styled for UserControl {
    fn style(&mut self) -> &mut StyleRefinement {
        self.0.style()
    }
}
impl RenderOnce for UserControl {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.0
    }
}

#[derive(IntoElement)]
pub struct ItemsPresenter {
    root: Div,
    header: Option<AnyElement>,
    footer: Option<AnyElement>,
    panel: AnyElement,
}
pub fn items_presenter(panel: impl IntoElement) -> ItemsPresenter {
    ItemsPresenter {
        root: div().flex().flex_col(),
        header: None,
        footer: None,
        panel: panel.into_any_element(),
    }
}
impl ItemsPresenter {
    pub fn header(mut self, item: impl IntoElement) -> Self {
        self.header = Some(item.into_any_element());
        self
    }
    pub fn footer(mut self, item: impl IntoElement) -> Self {
        self.footer = Some(item.into_any_element());
        self
    }
    pub fn padding(self, padding: f32) -> Self {
        self.p(px(padding.max(0.)))
    }
    pub fn orientation(mut self, orientation: crate::PanelOrientation) -> Self {
        self.root = if orientation == crate::PanelOrientation::Horizontal {
            self.root.flex_row()
        } else {
            self.root.flex_col()
        };
        self
    }
}
impl Styled for ItemsPresenter {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for ItemsPresenter {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.root
            .children(self.header)
            .child(self.panel)
            .children(self.footer)
    }
}

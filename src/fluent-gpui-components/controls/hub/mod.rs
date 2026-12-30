//! Section-based WinUI Hub. The fixed header remains above the scrolling
//! sections. Navigation shares ScrollViewer's motion and snap points.
use super::callbacks::UiEvent;
use crate::{FluentAnimator, PanelOrientation, ScrollViewerHandle, anim_key, scroll_viewer};
use gpui::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub struct HubSection {
    title: SharedString,
    header: Option<AnyElement>,
    content: Option<AnyElement>,
    interactive: bool,
    extent: f32,
}
impl HubSection {
    pub fn new(header: impl Into<SharedString>) -> Self {
        Self {
            title: header.into(),
            header: None,
            content: None,
            interactive: false,
            extent: 300.,
        }
    }
    pub fn header_template(mut self, el: impl IntoElement) -> Self {
        self.header = Some(el.into_any_element());
        self
    }
    pub fn content_template(mut self, el: impl IntoElement) -> Self {
        self.content = Some(el.into_any_element());
        self
    }
    pub fn is_header_interactive(mut self, v: bool) -> Self {
        self.interactive = v;
        self
    }
    pub fn extent(mut self, length: f32) -> Self {
        self.extent = length.max(1.);
        self
    }
}
#[derive(Default, Clone)]
pub struct HubHandle {
    viewer: ScrollViewerHandle,
    headers: Rc<RefCell<Vec<SharedString>>>,
    visible: Rc<RefCell<Vec<usize>>>,
    requested: Rc<Cell<Option<usize>>>,
}
impl HubHandle {
    pub fn sections_in_view(&self) -> Vec<usize> {
        self.visible.borrow().clone()
    }
    pub fn section_headers(&self) -> Vec<SharedString> {
        self.headers.borrow().clone()
    }
    pub fn scroll_to_section(&self, index: usize, w: &mut Window) {
        self.requested.set(Some(index));
        w.refresh();
    }
    pub fn scroll_viewer(&self) -> ScrollViewerHandle {
        self.viewer.clone()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionsInViewChanged {
    pub removed: Vec<usize>,
    pub added: Vec<usize>,
}
fn visible_sections(starts: &[f32], offset: f32, viewport: f32) -> Vec<usize> {
    starts
        .windows(2)
        .enumerate()
        .filter_map(|(i, p)| (p[1] > offset && p[0] < offset + viewport).then_some(i))
        .collect()
}
#[derive(IntoElement)]
pub struct Hub {
    id: ElementId,
    header: Option<AnyElement>,
    sections: Vec<HubSection>,
    handle: Option<HubHandle>,
    default_section: usize,
    vertical: bool,
    height: f32,
    click: Option<UiEvent<usize>>,
    changed: Option<UiEvent<SectionsInViewChanged>>,
}
pub fn hub(id: impl Into<ElementId>) -> Hub {
    Hub {
        id: id.into(),
        header: None,
        sections: vec![],
        handle: None,
        default_section: 0,
        vertical: false,
        height: 280.,
        click: None,
        changed: None,
    }
}
impl Hub {
    pub fn header(self, title: impl Into<SharedString>) -> Self {
        self.header_template(
            div()
                .text_size(px(34.))
                .line_height(px(45.33))
                .font_weight(FontWeight::LIGHT)
                .child(title.into()),
        )
    }
    pub fn header_template(mut self, child: impl IntoElement) -> Self {
        self.header = Some(child.into_any_element());
        self
    }
    pub fn section(mut self, section: HubSection) -> Self {
        self.sections.push(section);
        self
    }
    pub fn sections(mut self, sections: impl IntoIterator<Item = HubSection>) -> Self {
        self.sections.extend(sections);
        self
    }
    pub fn default_section_index(mut self, index: usize) -> Self {
        self.default_section = index;
        self
    }
    pub fn handle(mut self, handle: HubHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn orientation(mut self, axis: PanelOrientation) -> Self {
        self.vertical = axis == PanelOrientation::Vertical;
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(1.);
        self
    }
    pub fn on_section_header_click(
        mut self,
        f: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.click = Some(Rc::new(f));
        self
    }
    pub fn on_sections_in_view_changed(
        mut self,
        f: impl Fn(SectionsInViewChanged, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for Hub {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let handle = self.handle.unwrap_or_else(|| {
            w.use_keyed_state(("hub", key), cx, |_, _| HubHandle::default())
                .read(cx)
                .clone()
        });
        let vertical = self.vertical;
        let header_h = if self.header.is_some() { 57.33 } else { 0. };
        let view_h = (self.height - header_h).max(1.);
        let mut starts = vec![0.];
        handle
            .headers
            .replace(self.sections.iter().map(|s| s.title.clone()).collect());
        let n = self.sections.len();
        let mut body = div().flex().flex_none();
        if vertical {
            body = body.flex_col().w_full()
        } else {
            body = body.h(px(view_h))
        }
        for (i, s) in self.sections.into_iter().enumerate() {
            let id: ElementId = format!("{}-section-{i}", self.id).into();
            let mut header =
                div()
                    .flex()
                    .w_full()
                    .h(px(36.))
                    .justify_between()
                    .child(s.header.unwrap_or_else(|| {
                        div()
                            .text_size(px(20.))
                            .line_height(px(26.6))
                            .child(s.title.clone())
                            .into_any_element()
                    }));
            let mut cell = div()
                .flex_none()
                .flex()
                .flex_col()
                .px(px(12.))
                .pt(px(10.))
                .overflow_hidden();
            cell = if vertical {
                cell.h(px(s.extent)).w_full()
            } else {
                cell.w(px(s.extent)).h_full()
            };
            if s.interactive {
                let action = self.click.clone();
                header = header.child(
                    div()
                        .pt(px(6.))
                        .text_color(gpui::rgb(0x0078d4))
                        .child("See more"),
                );
                let target = super::interaction::click_target(
                    div().id(id.clone()).w_full().child(header),
                    anim_key(&id),
                    w,
                    cx,
                )
                .role(gpui::Role::Button)
                .aria_label(s.title)
                .cursor_pointer()
                .on_click(move |_, w, cx| {
                    if let Some(f) = &action {
                        f(i, w, cx)
                    }
                });
                cell = cell.child(target);
            } else {
                cell = cell.child(header)
            }
            body = body.child(cell.children(s.content));
            starts.push(starts[i] + s.extent);
        }
        let extent = starts[n];
        body = if vertical {
            body.h(px(extent))
        } else {
            body.w(px(extent))
        };
        let initial = w.use_keyed_state(("hub-initial", key), cx, |_, _| Cell::new(None));
        let changed = initial
            .read(cx)
            .replace(Some((self.default_section, vertical)))
            != Some((self.default_section, vertical));
        let request = handle.requested.take();
        let id: ElementId = format!("{}-viewer", self.id).into();
        let view = handle.viewer.view();
        let (offset, viewport) = if vertical {
            (view.vertical_offset, view.viewport_height)
        } else {
            (view.horizontal_offset, view.viewport_width)
        };
        if let Some(index) = request.or(changed.then_some(self.default_section))
            && index < n
        {
            let target = starts[index];
            if request.is_none() || viewport == 0. {
                handle.viewer.change_view(
                    Some(if vertical { 0. } else { target }),
                    Some(if vertical { target } else { 0. }),
                    None,
                    w,
                );
            } else {
                let delta = target - offset;
                FluentAnimator::scroll_wheel(
                    anim_key(&id),
                    if vertical { 0. } else { delta },
                    if vertical { delta } else { 0. },
                    true,
                    !vertical,
                    vertical,
                    w,
                    cx,
                );
            }
        }
        let visible = visible_sections(&starts, offset, viewport);
        let old = handle.visible.replace(visible.clone());
        if old != visible
            && let Some(f) = self.changed
        {
            let event = SectionsInViewChanged {
                removed: old
                    .iter()
                    .copied()
                    .filter(|i| !visible.contains(i))
                    .collect(),
                added: visible
                    .iter()
                    .copied()
                    .filter(|i| !old.contains(i))
                    .collect(),
            };
            w.defer(cx, move |w, cx| f(event, w, cx))
        }
        let mut viewer = scroll_viewer(id)
            .horizontal_scroll_bar_visibility(crate::ScrollBarVisibility::Visible)
            .vertical_scroll_bar_visibility(crate::ScrollBarVisibility::Visible)
            .handle(handle.viewer)
            .h(view_h)
            .horizontal(!vertical)
            .vertical(vertical)
            .on_view_changing(|_, w, _| w.refresh())
            .child(body);
        viewer = if vertical {
            viewer.vertical_snap_points(starts)
        } else {
            viewer.horizontal_snap_points(starts)
        };
        let mut root = div()
            .id(self.id)
            .text_color(if crate::ActiveFluentTheme::fluent_theme(cx).is_dark() {
                gpui::white()
            } else {
                gpui::black()
            })
            .flex()
            .flex_col()
            .w_full()
            .h(px(self.height))
            .overflow_hidden();
        if let Some(header) = self.header {
            root = root.child(
                div()
                    .h(px(header_h))
                    .flex_none()
                    .pt(px(12.))
                    .pl(px(12.))
                    .child(header),
            )
        }
        root.child(viewer)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn section_visibility_is_half_open() {
        assert_eq!(
            visible_sections(&[0., 300., 600., 900.], 300., 560.),
            [1, 2]
        );
        assert_eq!(visible_sections(&[0., 300., 600., 900.], 23., 280.), [0, 1]);
        assert!(visible_sections(&[0.], 0., 100.).is_empty());
    }
}

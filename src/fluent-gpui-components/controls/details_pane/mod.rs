//! A right-hand inspector for the selected item in a list, table, or other view.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{
    SplitViewDisplayMode, TypeStyle, anim_key, controls::callbacks::UiAction, fluent_text,
    icon_button, scroll_viewer, split_view,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DetailsPaneMode {
    /// Use the available container width to choose between inline and overlay.
    #[default]
    Auto,
    Inline,
    Overlay,
}

/// Displays a fixed heading and close button above scrollable item details.
///
/// The host owns the selection and open state. Set `open(true)` when an item
/// is selected and handle `on_close` by setting it back to false. Keep the
/// last item's details mounted while the pane slides closed.
#[derive(IntoElement)]
pub struct DetailsPane {
    id: ElementId,
    title: SharedString,
    open: bool,
    mode: DetailsPaneMode,
    min_inline_width: f32,
    pane_width: f32,
    height: f32,
    content: Option<AnyElement>,
    details: Option<AnyElement>,
    on_close: Option<UiAction>,
}

pub fn details_pane(id: impl Into<ElementId>) -> DetailsPane {
    DetailsPane::new(id)
}

impl DetailsPane {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            title: "Details".into(),
            open: false,
            mode: DetailsPaneMode::Auto,
            min_inline_width: 640.,
            pane_width: 320.,
            height: 400.,
            content: None,
            details: None,
            on_close: None,
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn display_mode(mut self, mode: DetailsPaneMode) -> Self {
        self.mode = mode;
        self
    }

    /// Minimum total width for side-by-side content in auto mode (default 640 px).
    pub fn min_inline_width(mut self, width: f32) -> Self {
        self.min_inline_width = width.max(0.);
        self
    }

    pub fn pane_width(mut self, width: f32) -> Self {
        self.pane_width = width.max(1.);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(1.);
        self
    }

    /// Main view, which remains mounted when the details are dismissed.
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn details(mut self, details: impl IntoElement) -> Self {
        self.details = Some(details.into_any_element());
        self
    }

    /// Called for the close button, Escape, or a click on the overlay backdrop.
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for DetailsPane {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let mut header = div()
            .w_full()
            .flex()
            .flex_shrink_0()
            .items_center()
            .pl(px(20.))
            .pr(px(12.))
            .py(px(10.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(fluent_text(self.title.clone()).style(TypeStyle::BodyStrong)),
            );
        if let Some(close) = self.on_close.clone() {
            header = header.child(
                icon_button(("details-close", key), "dismiss")
                    .subtle()
                    .accessible_name("Close details")
                    .enabled(self.open)
                    .on_click(move |w, cx| close(w, cx)),
            );
        }
        let pane = div()
            .id(("details-panel", key))
            .role(Role::Group)
            .aria_label(self.title)
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                scroll_viewer(("details-scroll", key))
                    .flex_1()
                    .px(20.)
                    .py(8.)
                    .child(div().w_full().children(self.details)),
            );

        let split = split_view(self.id)
            .height(self.height)
            .open_pane_length(self.pane_width)
            .pane_open(self.open)
            .pane(pane);
        let mut split = match self.mode {
            DetailsPaneMode::Auto => {
                split.right_inspector(self.min_inline_width.max(self.pane_width + 1.))
            }
            DetailsPaneMode::Overlay => split
                .right_inspector(0.)
                .display_mode(SplitViewDisplayMode::Overlay),
            DetailsPaneMode::Inline => split.right_inspector(0.),
        };
        if let Some(content) = self.content {
            split = split.content(content);
        }
        if let Some(close) = self.on_close {
            split = split.on_open(move |_, w, cx| close(w, cx));
        }
        split
    }
}

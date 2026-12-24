//! Compact toolbar operating on the same InkPresenter as its target canvas.
use crate::{
    InkDrawingAttributes, InkPresenter, InkStroke, InkToolbarTool, PanelOrientation, anim_key,
    button, controls::callbacks::UiEvent, fluent_text, icon_button,
};
use gpui::{
    App, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use std::{cell::Cell, rc::Rc};

#[derive(IntoElement)]
pub struct InkToolbar {
    id: ElementId,
    target: InkPresenter,
    tools: Vec<InkToolbarTool>,
    palette: Vec<Hsla>,
    orientation: PanelOrientation,
    show_ruler: bool,
    active: Option<UiEvent<InkToolbarTool>>,
    drawing: Option<UiEvent<InkDrawingAttributes>>,
    ruler: Option<UiEvent<bool>>,
    erased: Option<UiEvent<Vec<InkStroke>>>,
}
pub fn ink_toolbar(id: impl Into<ElementId>, target: InkPresenter) -> InkToolbar {
    use InkToolbarTool::*;
    InkToolbar {
        id: id.into(),
        target,
        tools: vec![BallpointPen, Pencil, Highlighter, Eraser],
        palette: vec![],
        orientation: PanelOrientation::Horizontal,
        show_ruler: true,
        active: None,
        drawing: None,
        ruler: None,
        erased: None,
    }
}
impl InkToolbar {
    pub fn target_ink_presenter(mut self, presenter: InkPresenter) -> Self {
        self.target = presenter;
        self
    }
    pub fn tools(mut self, tools: impl IntoIterator<Item = InkToolbarTool>) -> Self {
        self.tools.clear();
        for tool in tools {
            if !self.tools.contains(&tool) {
                self.tools.push(tool)
            }
        }
        self
    }
    pub fn orientation(mut self, value: PanelOrientation) -> Self {
        self.orientation = value;
        self
    }
    pub fn palette(mut self, values: impl IntoIterator<Item = impl Into<Hsla>>) -> Self {
        self.palette = values.into_iter().map(Into::into).collect();
        self
    }
    pub fn ruler_visible(mut self, show: bool) -> Self {
        self.show_ruler = show;
        self
    }
    pub fn on_active_tool_changed(
        mut self,
        f: impl Fn(InkToolbarTool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.active = Some(Rc::new(f));
        self
    }
    pub fn on_ink_drawing_attributes_changed(
        mut self,
        f: impl Fn(InkDrawingAttributes, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.drawing = Some(Rc::new(f));
        self
    }
    pub fn on_ruler_checked_changed(
        mut self,
        f: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ruler = Some(Rc::new(f));
        self
    }
    pub fn on_erase_all_clicked(
        mut self,
        f: impl Fn(Vec<InkStroke>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.erased = Some(Rc::new(f));
        self
    }
}
impl RenderOnce for InkToolbar {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let presenter = self.target;
        let style = presenter.copy_default_drawing_attributes();
        let ruler = presenter.is_ruler_checked();
        let (old, checked) = w
            .use_keyed_state(("ink-tools", key), cx, |_, _| Cell::new((style, ruler)))
            .read(cx)
            .replace((style, ruler));
        if old.tool != style.tool
            && let Some(f) = self.active
        {
            w.defer(cx, move |w, cx| f(style.tool, w, cx))
        }
        if old != style
            && let Some(f) = self.drawing
        {
            w.defer(cx, move |w, cx| f(style, w, cx))
        }
        if checked != ruler
            && let Some(f) = self.ruler
        {
            w.defer(cx, move |w, cx| f(ruler, w, cx))
        }
        let mut bar = div()
            .id(self.id)
            .role(Role::Toolbar)
            .aria_label("Ink tools")
            .aria_orientation(self.orientation)
            .flex()
            .items_center()
            .gap(px(4.));
        bar = if self.orientation == PanelOrientation::Vertical {
            bar.flex_col()
        } else {
            bar.flex_wrap()
        };
        for tool in self.tools {
            let (label, glyph) = match tool {
                InkToolbarTool::BallpointPen => ("Pen", "pen"),
                InkToolbarTool::Pencil => ("Pencil", "Edit"),
                InkToolbarTool::Highlighter => ("Highlighter", "highlight"),
                InkToolbarTool::Eraser => ("Eraser", "eraser"),
            };
            let h = presenter.clone();
            let choice = icon_button(("tool", key.wrapping_add(tool as u64)), glyph)
                .width(34.)
                .accessible_name(label)
                .toggle_state(crate::CheckState::from_bool(style.tool == tool))
                .on_click(move |w, _| h.set_active_tool(tool, w));
            bar = bar.child(if style.tool == tool {
                choice.accent()
            } else {
                choice.subtle()
            });
        }
        if self.show_ruler {
            let h = presenter.clone();
            let toggle = icon_button(("ink-ruler", key), "ruler")
                .width(34.)
                .accessible_name("Straight line")
                .toggle_state(crate::CheckState::from_bool(ruler))
                .on_click(move |w, _| h.set_ruler_checked(!ruler, w));
            bar = bar.child(if ruler {
                toggle.accent()
            } else {
                toggle.subtle()
            });
        }
        for (index, color) in self.palette.into_iter().enumerate() {
            let h = presenter.clone();
            bar = bar.child(
                button(("ink-brush", key.wrapping_add(index as u64)), "")
                    .accessible_name(format!("Ink color {}", index + 1))
                    .width(30.)
                    .subtle()
                    .content(div().size(px(16.)).flex_shrink_0().rounded_full().bg(color))
                    .enabled(style.tool != InkToolbarTool::Eraser)
                    .on_click(move |w, _| {
                        h.update_default_drawing_attributes(
                            InkDrawingAttributes {
                                brush: color,
                                ..style
                            },
                            w,
                        )
                    }),
            );
        }
        for delta in [-1., 1.] {
            let h = presenter.clone();
            let (label, glyph) = if delta < 0. {
                ("Thinner", "Subtract")
            } else {
                ("Thicker", "Add")
            };
            if delta > 0. {
                bar = bar.child(
                    div()
                        .w(px(26.))
                        .flex()
                        .justify_center()
                        .child(fluent_text(format!("{:.0}", style.width)).size(13.)),
                );
            }
            bar = bar.child(
                icon_button((label, key), glyph)
                    .width(30.)
                    .subtle()
                    .accessible_name(label)
                    .enabled((1.0..=64.0).contains(&(style.width + delta)))
                    .on_click(move |w, _| {
                        h.update_default_drawing_attributes(
                            InkDrawingAttributes {
                                width: style.width + delta,
                                ..style
                            },
                            w,
                        )
                    }),
            );
        }
        let undo = presenter.clone();
        let redo = presenter.clone();
        let clear = presenter.clone();
        let doc = presenter.stroke_container();
        bar.child(
            icon_button(("ink-undo", key), "Undo")
                .width(34.)
                .subtle()
                .accessible_name("Undo")
                .enabled(doc.can_undo())
                .on_click(move |w, _| {
                    undo.undo(w);
                }),
        )
        .child(
            icon_button(("ink-redo", key), "Redo")
                .width(34.)
                .subtle()
                .accessible_name("Redo")
                .enabled(doc.can_redo())
                .on_click(move |w, _| {
                    redo.redo(w);
                }),
        )
        .child(
            icon_button(("ink-clear", key), "Delete")
                .width(34.)
                .subtle()
                .accessible_name("Clear all")
                .enabled(!doc.get_strokes().is_empty())
                .on_click(move |w, cx| {
                    let erased = clear.clear(w);
                    if let Some(cb) = &self.erased {
                        cb(erased, w, cx)
                    }
                }),
        )
    }
}

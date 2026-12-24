//! Editable ink using GPUI pointer events. Samples can also be supplied by
//! a host pen device. No system handwriting service is required.
mod document;
mod surface;
pub use document::*;
use gpui::{Hsla, Window};
use std::{
    cell::{Cell, Ref, RefCell},
    rc::Rc,
};
pub use surface::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InkToolbarTool {
    #[default]
    BallpointPen,
    Pencil,
    Highlighter,
    Eraser,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkDrawingAttributes {
    pub tool: InkToolbarTool,
    pub brush: Hsla,
    pub width: f32,
    pub ignore_pressure: bool,
}
impl Default for InkDrawingAttributes {
    fn default() -> Self {
        Self {
            tool: Default::default(),
            brush: gpui::rgb(0x226ece).into(),
            width: 3.,
            ignore_pressure: false,
        }
    }
}
impl InkDrawingAttributes {
    pub fn for_tool(tool: InkToolbarTool) -> Self {
        let (brush, width) = match tool {
            InkToolbarTool::BallpointPen => (0x226ece, 3.),
            InkToolbarTool::Pencil => (0x566773, 2.),
            InkToolbarTool::Highlighter => (0xf6c200, 18.),
            InkToolbarTool::Eraser => (0x777777, 16.),
        };
        Self {
            tool,
            brush: gpui::rgb(brush).into(),
            width,
            ignore_pressure: tool == InkToolbarTool::Highlighter,
        }
    }
    pub fn color(self) -> Hsla {
        let mut c = self.brush;
        c.a *= match self.tool {
            InkToolbarTool::Highlighter => 0.36,
            InkToolbarTool::Pencil => 0.78,
            _ => 1.,
        };
        c
    }
    pub fn thickness(self, p: InkPoint) -> f32 {
        let factor = if self.ignore_pressure {
            1.
        } else {
            0.25 + 0.75 * p.pressure.clamp(0., 1.)
        };
        factor * self.width
    }
}

struct Live {
    owner: u64,
    points: Vec<InkPoint>,
    attributes: InkDrawingAttributes,
    button: gpui::MouseButton,
}
struct InkState {
    attributes: Cell<InkDrawingAttributes>,
    tools: RefCell<[InkDrawingAttributes; 4]>,
    input: Cell<bool>,
    ruler: Cell<bool>,
    doc: RefCell<InkStrokeContainer>,
    pending: RefCell<Option<Live>>,
}
/// Share one presenter between an InkCanvas and an InkToolbar.
#[derive(Clone)]
pub struct InkPresenter(Rc<InkState>);
impl Default for InkPresenter {
    fn default() -> Self {
        use InkToolbarTool::*;
        Self(Rc::new(InkState {
            attributes: Default::default(),
            tools: RefCell::new(
                [BallpointPen, Pencil, Highlighter, Eraser].map(InkDrawingAttributes::for_tool),
            ),
            input: Cell::new(true),
            ruler: Cell::new(false),
            doc: Default::default(),
            pending: Default::default(),
        }))
    }
}
impl InkPresenter {
    /// Load initial strokes without adding them as the first undo action.
    pub fn from_strokes(strokes: impl IntoIterator<Item = InkStroke>) -> Self {
        let presenter = Self::default();
        presenter
            .0
            .doc
            .replace(InkStrokeContainer::from_strokes(strokes));
        presenter
    }
    pub fn active_tool(&self) -> InkToolbarTool {
        self.0.attributes.get().tool
    }
    pub fn copy_default_drawing_attributes(&self) -> InkDrawingAttributes {
        self.0.attributes.get()
    }
    pub fn update_default_drawing_attributes(
        &self,
        mut value: InkDrawingAttributes,
        w: &mut Window,
    ) {
        if !value.width.is_finite() {
            return;
        }
        value.width = value.width.clamp(0.25, 256.);
        self.0.tools.borrow_mut()[value.tool as usize] = value;
        self.0.attributes.set(value);
        w.refresh();
    }
    pub fn set_active_tool(&self, tool: InkToolbarTool, w: &mut Window) {
        self.0.attributes.set(self.0.tools.borrow()[tool as usize]);
        w.refresh()
    }
    pub fn is_ruler_checked(&self) -> bool {
        self.0.ruler.get()
    }
    pub fn set_ruler_checked(&self, value: bool, w: &mut Window) {
        self.0.ruler.set(value);
        w.refresh()
    }
    pub fn is_input_enabled(&self) -> bool {
        self.0.input.get()
    }
    pub fn set_input_enabled(&self, enabled: bool, w: &mut Window) {
        if !enabled {
            self.0.pending.take();
        }
        self.0.input.set(enabled);
        w.refresh();
    }
    pub fn stroke_container(&self) -> Ref<'_, InkStrokeContainer> {
        self.0.doc.borrow()
    }
    pub fn edit_strokes<R>(
        &self,
        w: &mut Window,
        edit: impl FnOnce(&mut InkStrokeContainer) -> R,
    ) -> R {
        let value = edit(&mut self.0.doc.borrow_mut());
        w.refresh();
        value
    }
    pub fn strokes(&self) -> Vec<InkStroke> {
        self.stroke_container().get_strokes().to_vec()
    }
    pub fn is_drawing(&self) -> bool {
        self.0.pending.borrow().is_some()
    }
    pub fn clear(&self, w: &mut Window) -> Vec<InkStroke> {
        self.0.pending.take();
        self.edit_strokes(w, InkStrokeContainer::clear)
    }
    pub fn undo(&self, w: &mut Window) -> bool {
        if self.0.pending.take().is_some() {
            w.refresh();
            return true;
        }
        self.edit_strokes(w, InkStrokeContainer::undo)
    }
    pub fn redo(&self, w: &mut Window) -> bool {
        self.edit_strokes(w, InkStrokeContainer::redo)
    }
}

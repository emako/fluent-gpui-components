mod spectrum;
mod toolkit;
pub use toolkit::*;
mod values;
use crate::{ActiveFluentTheme, NumberBox, Slider, TextBox, TextInputState, rgba_bytes};
use gpui::{
    App, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
pub use spectrum::*;
use std::{cell::Cell, rc::Rc};
use values::Limits;
pub use values::*;
type ColorCallback = Rc<dyn Fn(Hsla, &mut Window, &mut App)>;
type ColorChanged = Rc<dyn Fn(Hsla, Hsla, &mut Window, &mut App)>;

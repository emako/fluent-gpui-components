use std::rc::Rc;

use gpui::{App, ElementId, IntoElement, RenderOnce, SharedString, Window};

use crate::controls::button::{Button, ButtonStyle};

type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// WinUI 3 `ToggleButton` (smoothly crossfades to Accent style when checked).
#[derive(IntoElement)]
pub struct ToggleButton {
    id: ElementId,
    label: SharedString,
    icon: Option<SharedString>,
    animated_icon: Option<crate::AnimatedIconSource>,
    checked: bool,
    enabled: bool,
    on_change: Option<BoolCallback>,
}

impl ToggleButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            animated_icon: None,
            checked: false,
            enabled: true,
            on_change: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.animated_icon = None;
        self.icon = Some(icon.into());
        self
    }

    /// Animate the icon in response to interaction with the whole button.
    pub fn animated_icon(mut self, source: crate::AnimatedIconSource) -> Self {
        self.icon = None;
        self.animated_icon = Some(source);
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ToggleButton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let next = !self.checked;
        let on_change = self.on_change;
        let mut btn = Button::new(self.id, self.label)
            .style(if self.checked {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            })
            .enabled(self.enabled);
        if let Some(source) = self.animated_icon {
            btn = btn.animated_icon(source).icon_checked(self.checked);
        }
        if let Some(icon) = self.icon {
            btn = btn.icon(icon);
        }
        if let Some(cb) = on_change {
            btn = btn.on_click(move |w, cx| cb(next, w, cx));
        }
        btn
    }
}

pub fn toggle_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> ToggleButton {
    ToggleButton::new(id, label)
}

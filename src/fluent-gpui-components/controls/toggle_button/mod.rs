use crate::controls::callbacks::UiEvent;
use std::rc::Rc;

use gpui::{App, ElementId, IntoElement, RenderOnce, SharedString, Window};

use crate::controls::button::{Button, ButtonStyle};

type BoolCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// WinUI 3 `ToggleButton` (smoothly crossfades to Accent style when checked).
#[derive(IntoElement)]
pub struct ToggleButton {
    id: ElementId,
    click_mode: crate::ClickMode,
    content: Option<gpui::AnyElement>,
    focus: Option<gpui::FocusHandle>,
    events: super::checkbox::CheckEvents,
    click: Option<super::callbacks::UiAction>,
    label: SharedString,
    icon: Option<SharedString>,
    animated_icon: Option<crate::AnimatedIconSource>,
    state: crate::CheckState,
    three_state: bool,
    command: Option<crate::FluentCommand>,
    state_change: Option<UiEvent<crate::CheckState>>,
    enabled: bool,
    on_change: Option<BoolCallback>,
}

impl ToggleButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            click_mode: Default::default(),
            content: None,
            focus: None,
            events: Default::default(),
            click: None,
            label: label.into(),
            icon: None,
            animated_icon: None,
            state: Default::default(),
            three_state: false,
            command: None,
            state_change: None,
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

    pub fn state(mut self, state: crate::CheckState) -> Self {
        self.state = state;
        self
    }
    pub fn three_state(mut self, three: bool) -> Self {
        self.three_state = three;
        self
    }
    pub fn click_mode(mut self, mode: crate::ClickMode) -> Self {
        self.click_mode = mode;
        self
    }
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }
    pub fn focus_handle(mut self, handle: gpui::FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }
    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(f));
        self
    }
    pub fn on_checked(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.checked = Some(Rc::new(f));
        self
    }
    pub fn on_unchecked(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.unchecked = Some(Rc::new(f));
        self
    }
    pub fn on_indeterminate(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.events.indeterminate = Some(Rc::new(f));
        self
    }
    pub fn command(mut self, cmd: crate::FluentCommand) -> Self {
        self.command = Some(cmd);
        self
    }
    pub fn on_state_change(
        mut self,
        f: impl Fn(crate::CheckState, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.state_change = Some(Rc::new(f));
        self
    }
    pub fn checked(mut self, checked: bool) -> Self {
        self.state = crate::CheckState::from_bool(checked);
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
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.events
            .observe(crate::anim_key(&self.id), self.state, window, cx);
        let next = self.state.next(self.three_state);
        let on_change = self.on_change;
        let mut btn = Button::new(self.id, self.label)
            .toggle_state(self.state)
            .style(if self.state.is_checked() {
                ButtonStyle::Accent
            } else {
                ButtonStyle::Default
            })
            .enabled(self.enabled)
            .click_mode(self.click_mode);
        if let Some(focus) = self.focus {
            btn = btn.focus_handle(focus);
        }
        if let Some(content) = self.content {
            btn = btn.content(content);
        }
        if let Some(source) = self.animated_icon {
            btn = btn
                .animated_icon(source)
                .icon_checked(self.state.is_checked());
        }
        if let Some(icon) = self.icon {
            btn = btn.icon(icon);
        }
        if self.state == crate::CheckState::Indeterminate {
            btn = btn.icon("Subtract");
        }
        if let Some(cmd) = self.command {
            btn = btn.command(cmd)
        }
        btn = btn.on_click(move |w, cx| {
            if let Some(cb) = &on_change {
                cb(next.is_checked(), w, cx)
            }
            if let Some(cb) = &self.state_change {
                cb(next, w, cx)
            }
            if let Some(cb) = &self.click {
                cb(w, cx)
            }
        });
        btn
    }
}

pub fn toggle_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> ToggleButton {
    ToggleButton::new(id, label)
}

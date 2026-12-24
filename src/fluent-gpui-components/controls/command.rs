//! One command can drive a button, menu, toolbar, accelerator and dialog.
//! Bind typed parameters once at the call site. Recheck availability on invocation.
use crate::controls::callbacks::UiAction;
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, KeyDownEvent, Keystroke, ParentElement,
    RenderOnce, SharedString, Window, div,
};
use std::rc::Rc;

#[derive(Clone)]
pub struct FluentCommand {
    pub label: SharedString,
    pub icon: Option<SharedString>,
    pub description: Option<SharedString>,
    pub accelerator: Option<Keystroke>,
    can_execute: Rc<dyn Fn(&App) -> bool>,
    action: UiAction,
}

impl std::fmt::Debug for FluentCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FluentCommand")
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}
impl FluentCommand {
    pub fn new(
        label: impl Into<SharedString>,
        action: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            icon: None,
            description: None,
            accelerator: None,
            can_execute: Rc::new(|_| true),
            action: Rc::new(action),
        }
    }
    pub fn with_parameter<T: Clone + 'static>(
        label: impl Into<SharedString>,
        value: T,
        action: impl Fn(T, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::new(label, move |w, cx| action(value.clone(), w, cx))
    }
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = Some(icon.into());
        self
    }
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }
    pub fn accelerator(mut self, key: Keystroke) -> Self {
        self.accelerator = Some(key);
        self
    }
    pub fn can_execute_when(mut self, f: impl Fn(&App) -> bool + 'static) -> Self {
        self.can_execute = Rc::new(f);
        self
    }
    pub fn can_execute(&self, cx: &App) -> bool {
        (self.can_execute)(cx)
    }
    pub fn execute(&self, w: &mut Window, cx: &mut App) -> bool {
        if !self.can_execute(cx) {
            return false;
        }
        (self.action)(w, cx);
        true
    }
    pub fn handle_key_down(&self, event: &KeyDownEvent, w: &mut Window, cx: &mut App) -> bool {
        if self.accelerator.as_ref().is_some_and(|k| {
            k.key == event.keystroke.key && k.modifiers == event.keystroke.modifiers
        }) && !event.is_held
            && self.execute(w, cx)
        {
            cx.stop_propagation();
            true
        } else {
            false
        }
    }
}

/// Put this around the focus subtree in which the accelerators should work.
#[derive(IntoElement)]
pub struct CommandScope {
    commands: Vec<FluentCommand>,
    content: AnyElement,
}
impl CommandScope {
    pub fn new(
        commands: impl IntoIterator<Item = FluentCommand>,
        content: impl IntoElement,
    ) -> Self {
        Self {
            commands: commands.into_iter().collect(),
            content: content.into_any_element(),
        }
    }
}
impl RenderOnce for CommandScope {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div().child(self.content).on_key_down(move |event, w, cx| {
            self.commands
                .iter()
                .any(|c| c.handle_key_down(event, w, cx));
        })
    }
}

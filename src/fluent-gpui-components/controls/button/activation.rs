//! One activation path for ButtonBase descendants, including their attached flyouts.
use super::ClickMode;
use crate::{
    FluentAnimator, FluentCommand,
    controls::{
        callbacks::{UiAction, UiEvent},
        interaction::{click_target_with_focus, focus_target},
    },
};
use gpui::{
    AccessibleAction, App, ClickEvent, Div, FocusHandle, InteractiveElement, MouseButton, Stateful,
    StatefulInteractiveElement, Window,
};
use std::rc::Rc;

pub(crate) struct Activation {
    pub key: u64,
    pub mode: ClickMode,
    pub focus: Option<FocusHandle>,
    pub command: Option<FluentCommand>,
    pub callback: Option<UiAction>,
}
impl Activation {
    pub fn bind(
        self,
        el: Stateful<Div>,
        flyout: Option<UiEvent<bool>>,
        w: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let key = self.key;
        let invoke: UiEvent<bool> = Rc::new(move |keyboard, w, cx| {
            // CanExecute may have changed since the last render. This guard must
            // cover the attached popup, URI and group selection as well.
            if self.command.as_ref().is_some_and(|cmd| !cmd.execute(w, cx)) {
                return;
            }
            if let Some(cb) = &self.callback {
                cb(w, cx)
            }
            if let Some(cb) = &flyout {
                cb(keyboard, w, cx)
            }
        });
        if self.mode == ClickMode::Hover {
            let hover = invoke.clone();
            return focus_target(el, key, self.focus, w, cx)
                .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
                .on_hover(move |inside, w, cx| {
                    FluentAnimator::set_hovered(key, *inside, w, cx);
                    FluentAnimator::set_pressed(key, *inside, w, cx);
                    if *inside {
                        hover(false, w, cx)
                    }
                })
                .on_a11y_action(AccessibleAction::Click, move |_, w, cx| invoke(true, w, cx));
        }
        let el = click_target_with_focus(el, key, self.focus, w, cx);
        if self.mode == ClickMode::Release {
            // GPUI synthesizes the matching keyboard click on key-up.
            return el
                .on_click(move |e, w, cx| invoke(matches!(e, ClickEvent::Keyboard(_)), w, cx));
        }
        let mouse = invoke.clone();
        let keyboard = invoke.clone();
        let touch = invoke.clone();
        el.on_mouse_down(MouseButton::Left, move |_, w, cx| mouse(false, w, cx))
            .on_key_down(move |e, w, cx| {
                if !e.keystroke.modifiers.modified()
                    && matches!(e.keystroke.key.as_str(), "space" | "enter")
                {
                    if !e.is_held {
                        keyboard(true, w, cx)
                    }
                    cx.stop_propagation()
                }
            })
            .on_click(move |e, w, cx| {
                if matches!(e, ClickEvent::Touch(_)) {
                    touch(false, w, cx)
                }
            })
            .on_a11y_action(AccessibleAction::Click, move |_, w, cx| invoke(true, w, cx))
    }
}

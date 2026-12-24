use fluent_gpui_components::*;
use gpui::{
    Context, IntoElement, Modifiers, ParentElement, Render, Styled, TestAppContext, Window, div,
    point, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default)]
struct Probe {
    underlying: Cell<usize>,
    inside: Cell<usize>,
    log: RefCell<Vec<&'static str>>,
}
struct Root(Rc<Probe>);
impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let under = self.0.clone();
        let inside = self.0.clone();
        let opened = self.0.clone();
        let closed = self.0.clone();
        let fly = flyout(
            "sheet",
            button("inner", "inside")
                .width(144.)
                .on_click(move |_, _| inside.inside.set(inside.inside.get() + 1)),
        )
        .size(170., 66.)
        .padding(8.)
        .placement(PopupPlacement::BottomEdgeLeft)
        .on_opened(move |_, _| opened.log.borrow_mut().push("opened"))
        .on_closed(move |_, _| closed.log.borrow_mut().push("closed"));
        div()
            .w(px(170.))
            .flex()
            .flex_col()
            .child(button("target", "open").width(170.).flyout(fly))
            .child(
                button("covered", "under")
                    .height(70.)
                    .width(170.)
                    .on_click(move |_, _| under.underlying.set(under.underlying.get() + 1)),
            )
    }
}
#[test]
fn flyout_blocks_underlying_button_and_escape_dismisses_once() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
    });
    let s = Rc::new(Probe::default());
    let (_, cx) = app.add_window_view(|_, _| Root(s.clone()));
    cx.simulate_click(point(px(30.), px(15.)), Modifiers::default());
    assert_eq!(*s.log.borrow(), ["opened"]);
    cx.simulate_click(point(px(30.), px(60.)), Modifiers::default());
    assert_eq!(s.underlying.get(), 0);
    assert_eq!(s.inside.get(), 1);
    cx.simulate_keystrokes("escape");
    assert_eq!(*s.log.borrow(), ["opened", "closed"]);
    cx.simulate_click(point(px(30.), px(60.)), Modifiers::default());
    assert_eq!(s.underlying.get(), 1);
}

#[test]
fn flyout_trigger_supports_enter_space_and_restores_focus() {
    use gpui::{InputEvent, KeyUpEvent, Keystroke};
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let probe = Rc::new(Probe::default());
    let (_, cx) = app.add_window_view(|_, _| Root(probe.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    let target = cx.update(|w, cx| w.focused(cx).unwrap());
    for key in ["enter", "space"] {
        probe.log.borrow_mut().clear();
        cx.simulate_keystrokes(key);
        cx.update(|w, cx| {
            w.dispatch_event(
                KeyUpEvent {
                    keystroke: Keystroke::parse(key).unwrap(),
                }
                .to_platform_input(),
                cx,
            );
        });
        cx.run_until_parked();
        assert_eq!(*probe.log.borrow(), ["opened"]);
        cx.simulate_keystrokes("escape");
        assert_eq!(*probe.log.borrow(), ["opened", "closed"]);
        cx.update(|w, _| assert!(target.is_focused(w)));
    }
}
#[test]
fn programmatic_hide_can_be_vetoed() {
    struct View(FlyoutHandle, Rc<Cell<bool>>, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let allow = self.1.clone();
            let closed = self.2.clone();
            flyout("card", "Ready")
                .handle(self.0.clone())
                .animations_enabled(false)
                .on_closing(move |_, _| allow.get())
                .on_closed(move |_, _| closed.set(closed.get() + 1))
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = FlyoutHandle::default();
    let allow = Rc::new(Cell::new(false));
    let count = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), allow.clone(), count.clone()));
    cx.update(|w, _| h.show(w));
    cx.run_until_parked();
    cx.update(|w, _| h.hide(w));
    cx.run_until_parked();
    assert!(h.is_open());
    assert_eq!(count.get(), 0);
    allow.set(true);
    cx.update(|w, _| h.hide(w));
    cx.run_until_parked();
    assert!(!h.is_open());
    assert_eq!(count.get(), 1);
}

#[test]
fn overlay_only_passes_input_through_its_designated_rectangle() {
    use gpui::{Bounds, size};
    struct View(FlyoutHandle, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.1.clone();
            let target = Bounds::new(point(px(0.), px(0.)), size(px(72.), px(48.)));
            div()
                .w(px(240.))
                .child(
                    button("base", "Base")
                        .width(240.)
                        .on_click(move |_, _| log.set(log.get() + 1)),
                )
                .child(
                    flyout("tip", "Popup")
                        .handle(self.0.clone())
                        .light_dismiss_overlay(true)
                        .overlay_input_pass_through(target)
                        .light_dismiss(false)
                        .animations_enabled(false)
                        .show_mode(FlyoutShowMode::Transient),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let count = Rc::new(Cell::new(0));
    let handle = FlyoutHandle::default();
    let (_, cx) = app.add_window_view(|_, _| View(handle.clone(), count.clone()));
    cx.update(|w, cx| {
        w.focus_next(cx);
        handle.show_at_with_input(
            Bounds::new(point(px(460.), px(200.)), size(px(24.), px(24.))),
            FlyoutInputDevice::Pen,
            w,
        )
    });
    cx.run_until_parked();
    let original = cx.update(|w, cx| w.focused(cx).unwrap());
    assert!(handle.input_device_prefers_primary_commands());
    cx.simulate_click(point(px(135.), px(14.)), Modifiers::default());
    assert_eq!(count.get(), 0);
    cx.simulate_click(point(px(24.), px(14.)), Modifiers::default());
    assert_eq!(count.get(), 1);
    cx.update(|w, _| {
        assert!(original.is_focused(w));
        handle.hide(w)
    });
    cx.run_until_parked();
    assert!(!handle.input_device_prefers_primary_commands());
}
#[test]
fn flyout_keyboard_accelerator_rechecks_the_shared_command() {
    use gpui::Keystroke;
    struct View(FluentCommand);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            flyout("keys", "A")
                .open(true)
                .animations_enabled(false)
                .keyboard_accelerator(self.0.clone())
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let fired = Rc::new(Cell::new(0));
    let n = fired.clone();
    let enabled = Rc::new(Cell::new(true));
    let check = enabled.clone();
    let command = FluentCommand::new("Save", move |_, _| n.set(n.get() + 1))
        .accelerator(Keystroke::parse("ctrl-s").unwrap())
        .can_execute_when(move |_| check.get());
    let (_, cx) = app.add_window_view(|_, _| View(command));
    cx.simulate_keystrokes("ctrl-s");
    assert_eq!(fired.get(), 1);
    enabled.set(false);
    cx.simulate_keystrokes("ctrl-s");
    assert_eq!(fired.get(), 1);
}

#[test]
fn scoped_backdrops_connect_once_follow_material_changes_and_disconnect_on_close() {
    use gpui::{AnyElement, App, ElementId};
    #[derive(Default)]
    struct Material {
        log: RefCell<Vec<(bool, Backdrop)>>,
        rendered: Cell<bool>,
    }
    impl SystemBackdropController for Material {
        fn connect(&self, id: &ElementId, kind: Backdrop) {
            assert_eq!(id, &"material".into());
            self.log.borrow_mut().push((true, kind))
        }
        fn disconnect(&self, _: &ElementId, kind: Backdrop) {
            self.log.borrow_mut().push((false, kind))
        }
        fn render(
            &self,
            target: &BackdropTarget,
            _: &mut Window,
            _: &mut App,
        ) -> Option<AnyElement> {
            assert_eq!(target.size.width, px(168.));
            self.rendered.set(true);
            (target.material == Backdrop::Acrylic)
                .then(|| div().size_full().bg(gpui::red()).into_any_element())
        }
    }
    struct View(FlyoutHandle, Rc<Material>, Rc<Cell<Backdrop>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            flyout("material", "More")
                .handle(self.0.clone())
                .size(168., 80.)
                .system_backdrop(SystemBackdrop::new(self.2.get()).controller(self.1.clone()))
                .animations_enabled(false)
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = FlyoutHandle::default();
    let ctl = Rc::new(Material::default());
    let kind = Rc::new(Cell::new(Backdrop::Acrylic));
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), ctl.clone(), kind.clone()));
    let initial = cx.update(|_, cx| cx.fluent_theme().backdrop);
    assert_eq!(h.backdrop_state(), None);
    cx.update(|w, _| h.show(w));
    cx.run_until_parked();
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert!(ctl.rendered.get());
    assert_eq!(h.backdrop_state(), Some(BackdropState::Custom));
    assert_eq!(*ctl.log.borrow(), [(true, Backdrop::Acrylic)]);
    kind.set(Backdrop::MicaAlt);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(h.backdrop_state(), Some(BackdropState::Fallback));
    cx.update(|w, _| h.hide(w));
    cx.run_until_parked();
    assert_eq!(
        *ctl.log.borrow(),
        [
            (true, Backdrop::Acrylic),
            (false, Backdrop::Acrylic),
            (true, Backdrop::MicaAlt),
            (false, Backdrop::MicaAlt)
        ]
    );
    assert_eq!(h.backdrop_state(), None);
    cx.update(|_, cx| assert_eq!(initial, cx.fluent_theme().backdrop));
}

#[test]
fn windowed_flyout_belongs_to_its_owner_and_vetoes_escape_without_changing_owner_backdrop() {
    use gpui::{Bounds, Keystroke, size};
    let mut app = TestAppContext::single();
    app.update(init);
    let gate = Rc::new(Cell::new(false));
    let log = Rc::new(RefCell::new(vec![]));
    struct View;
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }
    let (_, cx) = app.add_window_view(|_, _| View);
    let anchor = Bounds::new(point(px(60.), px(80.)), size(px(120.), px(32.)));
    let (popup, material) = cx.update(|w, cx| {
        let material = cx.fluent_theme().backdrop;
        let allowed = gate.clone();
        let actions = log.clone();
        let handle = Flyout::windowed("detached", |_, _| button("choice", "Choice"))
            .size(180., 90.)
            .system_backdrop(Backdrop::Acrylic)
            .visible(false)
            .on_closing(move |_, _, _| allowed.get())
            .on_closed(move |reason, _| actions.borrow_mut().push(reason))
            .show_at(anchor, w, cx)
            .unwrap();
        assert_eq!(handle.owner(), w.window_handle());
        assert_ne!(handle.window(), Some(w.window_handle()));
        (handle, material)
    });
    cx.run_until_parked();
    assert!(popup.is_open());
    assert_eq!(popup.backdrop_state(), Some(BackdropState::Fallback));
    let close = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            popup
                .window()
                .unwrap()
                .update(cx, |_, w, cx| {
                    w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                })
                .unwrap()
        });
        cx.run_until_parked();
    };
    close(cx);
    assert!(popup.is_open());
    assert!(log.borrow().is_empty());
    gate.set(true);
    close(cx);
    assert!(!popup.is_open());
    assert_eq!(*log.borrow(), [PopupCloseReason::Escape]);
    cx.update(|_, cx| {
        popup.hide(cx);
        assert_eq!(material, cx.fluent_theme().backdrop);
    });
    cx.run_until_parked();
    assert_eq!(log.borrow().len(), 1);
}

#[test]
fn removing_owner_does_not_orphan_a_popup_or_allow_a_stale_veto_to_strand_it() {
    use gpui::{Bounds, size};
    struct View;
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let (_, cx) = app.add_window_view(|_, _| View);
    let result = Rc::new(Cell::new(None));
    let track = result.clone();
    let popup = cx.update(|w, cx| {
        popup("owned", |_, _| "Contents")
            .visible(false)
            .on_closing(|_, _, _| false)
            .on_closed(move |r, _| track.set(Some(r)))
            .show_at(
                Bounds::new(point(px(28.), px(24.)), size(px(85.), px(28.))),
                w,
                cx,
            )
            .unwrap()
    });
    cx.run_until_parked();
    assert!(popup.is_open());
    cx.update(|w, _| w.remove_window());
    cx.run_until_parked();
    assert!(!popup.is_open());
    assert_eq!(result.get(), Some(PopupCloseReason::OwnerClosed));
}

#[test]
fn flyout_custom_trigger_and_explicit_show_report_opening_before_opened_and_scope_accelerators() {
    use gpui::{Bounds, KeyDownEvent, Keystroke, size};
    struct View(FlyoutHandle, Rc<RefCell<Vec<&'static str>>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let opening = self.1.clone();
            let opened = opening.clone();
            div().child(
                flyout("panel", "More")
                    .handle(self.0.clone())
                    .trigger(div().size(px(80.)).child("More"))
                    .animations_enabled(false)
                    .allow_focus_on_interaction(false)
                    .allow_focus_when_disabled(false)
                    .constrain_to_root_bounds(true)
                    .element_sound_mode(ElementSoundMode::Off)
                    .on_opening(move |_, _| opening.borrow_mut().push("starting"))
                    .on_opened(move |_, _| opened.borrow_mut().push("open")),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let handle = FlyoutHandle::default();
    let log = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = app.add_window_view(|_, _| View(handle.clone(), log.clone()));
    cx.simulate_click(point(px(20.), px(20.)), Modifiers::default());
    assert_eq!(*log.borrow(), ["starting", "open"]);
    cx.update(|w, _| handle.hide(w));
    cx.run_until_parked();
    assert!(!handle.is_open());
    cx.update(|w, cx| {
        let triggers = log.clone();
        handle.show_at(
            Bounds::new(point(px(80.), px(100.)), size(px(20.), px(44.))),
            w,
        );
        let shortcut = Keystroke::parse("ctrl-s").unwrap();
        let fly = flyout("shortcuts", "Save").keyboard_accelerator(
            FluentCommand::new("Save", move |_, _| triggers.borrow_mut().push("save"))
                .accelerator(shortcut.clone()),
        );
        assert!(fly.try_invoke_keyboard_accelerator(
            &KeyDownEvent {
                keystroke: shortcut,
                is_held: false,
                prefer_character_input: false
            },
            w,
            cx
        ));
    });
    cx.run_until_parked();
    assert_eq!(
        *log.borrow(),
        ["starting", "open", "save", "starting", "open"]
    );
}

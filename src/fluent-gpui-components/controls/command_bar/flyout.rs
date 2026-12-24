//! Compact command flyout with a primary toolbar and an optional secondary list.
use crate::{
    ActiveFluentTheme, Button, ButtonStyle, FluentCommand, Flyout, FlyoutHandle, PopupPlacement,
    anim_key, button, flyout,
};
use gpui::{
    App, ElementId, FocusHandle, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use std::{cell::Cell, rc::Rc};

/// Commands use the same live eligibility, icons and accelerators as buttons.
/// Secondary commands are behind More unless always_expanded is set.
#[derive(IntoElement)]
pub struct CommandBarFlyout {
    id: ElementId,
    primary: Vec<FluentCommand>,
    secondary: Vec<FluentCommand>,
    trigger: Option<Button>,
    handle: Option<FlyoutHandle>,
    placement: PopupPlacement,
    always: bool,
}
pub fn command_bar_flyout(id: impl Into<ElementId>) -> CommandBarFlyout {
    CommandBarFlyout::new(id)
}
impl CommandBarFlyout {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            primary: vec![],
            secondary: vec![],
            trigger: None,
            handle: None,
            placement: PopupPlacement::Bottom,
            always: false,
        }
    }
    pub fn primary_commands(mut self, commands: impl IntoIterator<Item = FluentCommand>) -> Self {
        self.primary = commands.into_iter().collect();
        self
    }
    pub fn secondary_commands(mut self, commands: impl IntoIterator<Item = FluentCommand>) -> Self {
        self.secondary = commands.into_iter().collect();
        self
    }
    pub fn always_expanded(mut self, value: bool) -> Self {
        self.always = value;
        self
    }
    pub fn trigger(mut self, value: Button) -> Self {
        self.trigger = Some(value);
        self
    }
    pub fn handle(mut self, handle: FlyoutHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn placement(mut self, placement: PopupPlacement) -> Self {
        self.placement = placement;
        self
    }
    /// Construct the underlying Flyout so callers can add focus, placement,
    /// close guards or presentation options before attaching their trigger.
    pub fn into_flyout(self, w: &mut Window, cx: &mut App) -> Flyout {
        let key = anim_key(&self.id);
        let handle = self.handle.unwrap_or_else(|| {
            w.use_keyed_state(("command-flyout", key), cx, |_, _| FlyoutHandle::default())
                .read(cx)
                .clone()
        });
        let expanded = w
            .use_keyed_state(("command-expanded", key), cx, |_, _| {
                Rc::new(Cell::new(false))
            })
            .read(cx)
            .clone();
        let more = !self.secondary.is_empty() && !self.always && !self.primary.is_empty();
        let extended = !more || expanded.get();
        let measure = |c: &FluentCommand| {
            let text = crate::controls::interaction::measure_text_w(
                w,
                &c.label,
                14.,
                gpui::FontWeight::NORMAL,
            );
            text + if c.icon.is_some() { 58. } else { 32. }
        };
        let width = self.primary.iter().map(measure).sum::<f32>() + if more { 48. } else { 0. };
        let width = width.max(self.secondary.iter().map(measure).fold(144., f32::max)) + 16.;
        let height = 16.
            + if self.primary.is_empty() { 0. } else { 36. }
            + if extended {
                (self.secondary.len() as f32 * 36. + 6.).min(324.)
            } else {
                0.
            };
        let panel = CommandPanel {
            key,
            handle: handle.clone(),
            expanded: expanded.clone(),
            more,
            extended,
            primary: self.primary,
            secondary: self.secondary,
        };
        flyout(self.id, panel)
            .size(width, height)
            .padding(6.)
            .handle(handle)
            .placement(self.placement)
            .on_closed(move |_, _| expanded.set(false))
    }
}
impl RenderOnce for CommandBarFlyout {
    fn render(mut self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let trigger = self.trigger.take();
        let host = self.into_flyout(w, cx);
        match trigger {
            Some(button) => button.flyout(host).into_any_element(),
            None => host.into_any_element(),
        }
    }
}

#[derive(IntoElement)]
struct CommandPanel {
    key: u64,
    handle: FlyoutHandle,
    expanded: Rc<Cell<bool>>,
    more: bool,
    extended: bool,
    primary: Vec<FluentCommand>,
    secondary: Vec<FluentCommand>,
}
impl RenderOnce for CommandPanel {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = self.key;
        let handle = self.handle;
        let colors = cx.fluent_theme().colors.clone();
        let focus = |name: &str, i: usize, w: &mut Window, cx: &mut App| {
            w.use_keyed_state(
                ElementId::Name(format!("{key}-{name}-{i}").into()),
                cx,
                |_, cx| cx.focus_handle().tab_stop(true),
            )
            .read(cx)
            .clone()
        };
        let expanded = self.expanded;
        let mut hotkeys = vec![];
        let mut next_focus = None;
        let mut list: Vec<FocusHandle> = vec![];
        let mut row = div()
            .id(("actions", key))
            .w_full()
            .h(px(36.))
            .px(px(4.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .overflow_x_scroll();
        let mut extra = div()
            .id(("options", key))
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .px(px(4.))
            .pt(px(4.));
        let mut separator = 0;
        let show_main = !self.primary.is_empty();
        let show_options = self.extended && !self.secondary.is_empty();
        for (secondary, commands) in [(false, self.primary), (true, self.secondary)] {
            for (i, cmd) in commands.into_iter().enumerate() {
                if cmd.accelerator.is_some() {
                    hotkeys.push(cmd.clone());
                }

                let section = if secondary { "secondary" } else { "primary" };
                let fh = focus(section, i, w, cx);
                if secondary && !show_options {
                    if next_focus.is_none() && cmd.can_execute(cx) {
                        next_focus = Some(fh);
                    }
                    continue;
                }
                if cmd.can_execute(cx) {
                    list.push(fh.clone());
                }
                let close = handle.clone();
                let item = button(format!("{key}-command-{section}-{i}"), "")
                    .style(ButtonStyle::Subtle)
                    .command(cmd)
                    .focus_handle(fh)
                    .on_click(move |w, _| close.hide(w));
                if secondary {
                    extra = extra.child(div().w_full().h(px(36.)).child(item.full_width(true)))
                } else {
                    row = row.child(item)
                }
            }
            if !secondary {
                if self.more {
                    let fh = focus("more", 0, w, cx);
                    list.push(fh.clone());
                    let open = expanded.clone();
                    row = row.child(
                        button(format!("{key}-more"), "")
                            .icon("More")
                            .focus_handle(fh)
                            .style(ButtonStyle::Subtle)
                            .on_click(move |w, _| {
                                open.set(!open.get());
                                w.refresh()
                            }),
                    );
                }
                separator = list.len();
            }
        }
        let mounted =
            w.use_keyed_state(("command-focus-mounted", key), cx, |_, _| Cell::new(false));
        if handle.is_open()
            && !mounted.read(cx).replace(true)
            && let Some(fh) = list.first()
        {
            w.focus(fh, cx);
        }
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(move |ev, w, cx| {
                if hotkeys.iter().any(|cmd| cmd.handle_key_down(ev, w, cx)) {
                    handle.hide(w);
                    return;
                }
                let key = ev.keystroke.key.as_str();
                let index = list.iter().position(|fh| fh.is_focused(w)).unwrap_or(0);
                let n = list.len();
                if n == 0 {
                    return;
                }
                let target = match key {
                    "home" => 0,
                    "end" => n - 1,
                    "left" if index < separator => (index + separator - 1) % separator,
                    "right" if index < separator => (index + 1) % separator,
                    "down" if !show_options && self.more => {
                        // Resolve eligibility before expanding so a disabled first item is skipped.
                        expanded.set(true);
                        if let Some(next) = &next_focus {
                            w.focus(next, cx);
                        }
                        cx.stop_propagation();
                        w.refresh();
                        return;
                    }
                    "down" if index < separator && n > separator => separator,
                    "down" => (index + 1) % n,
                    "up" => (index + n - 1) % n,
                    _ => return,
                };
                w.focus(&list[target], cx);
                cx.stop_propagation();
                w.refresh();
            });
        if show_main {
            root = root.child(row);
        }
        if show_options {
            if show_main {
                root = root.child(div().w_full().h(px(1.)).bg(colors.divider_stroke_default));
            }
            root = root.child(extra);
        }
        root
    }
}

mod buttons;
mod command_bars;
mod commands;
mod dialog;
mod flyout;
mod ink;
mod layout;
mod menus;
mod notifications;
mod panels;
mod presenters;
mod title;
mod toolkit;
mod toolkit_parity;
mod web_view;

/// GPUI synthesizes a button activation when a complete key is released.
fn press(cx: &mut gpui::VisualTestContext, keys: &'static str) {
    use gpui::{InputEvent, KeyUpEvent, Keystroke};
    for key in keys.split_ascii_whitespace() {
        cx.update(|w, cx| {
            let keystroke = Keystroke::parse(key).unwrap();
            w.dispatch_keystroke(keystroke.clone(), cx);
            w.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
        });
        cx.run_until_parked();
    }
}

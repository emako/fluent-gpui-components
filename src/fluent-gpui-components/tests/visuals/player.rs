use fluent_gpui_components::*;
use gpui::{
    App, Context, IntoElement, Modifiers, ParentElement, Render, Styled, TestAppContext, Window,
    div, point, px,
};
use std::{cell::Cell, rc::Rc, time::Duration};

fn stable(cx: &mut App) {
    init(cx);
    FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
}
#[test]
fn playback_rate_pause_seek_repeat_and_tracks_share_a_deterministic_clock() {
    let time = Rc::new(Cell::new(Duration::ZERO));
    let clock = time.clone();
    let player = MediaPlayerHandle::with_clock(move || clock.get());
    player
        .set_playlist([
            MediaPlaybackSource::new("intro", 8., |_| "Intro"),
            MediaPlaybackSource::new("credits", 5., |_| "Credits"),
        ])
        .unwrap();
    assert_eq!(player.state().duration, 8.);
    let mut app = TestAppContext::single();
    app.update(stable);
    let (_, cx) = app.add_window_view(|_, _| Empty);
    cx.update(|w, _| {
        player.play(w).unwrap();
        time.set(Duration::from_secs(2));
        assert_eq!(player.state().position, 2.);
        player.set_playback_rate(2., w).unwrap();
        time.set(Duration::from_secs(3));
        assert_eq!(player.state().position, 4.);
        player.pause(w).unwrap();
        time.set(Duration::from_secs(20));
        assert_eq!(player.state().position, 4.);
        player.seek(7., w).unwrap();
        assert!(player.seek(f64::NAN, w).is_err());
        assert_eq!(player.state().position, 7.);
        player.set_repeat(true, w).unwrap();
        player.play(w).unwrap();
        time.set(Duration::from_secs(21));
        assert_eq!(player.state().position, 1.);
        player.set_repeat(false, w).unwrap();
        player.next_track(w).unwrap();
        assert_eq!(player.source().unwrap().id.as_ref(), "credits");
        assert_eq!(player.state().position, 0.);
        assert!(player.next_track(w).is_err());
        time.set(Duration::from_secs(24));
        assert_eq!(player.state().position, 5.);
        assert!(!player.state().playing);
        player.previous_track(w).unwrap();
        player.stop(w).unwrap();
        assert_eq!(player.state().position, 0.);
        player.set_volume(1.5, w).unwrap();
        player.set_muted(true, w).unwrap();
        assert_eq!(player.state().volume, 1.);
        assert!(player.state().muted);
    });
}
struct Empty;
impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
#[test]
fn transport_button_visibility_and_enablement_gate_commands_but_keep_direct_api_available() {
    struct View(MediaPlayerHandle, Rc<Cell<bool>>, Rc<Cell<u32>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let count = self.2.clone();
            let controls = media_transport_controls("bar", self.0.clone())
                .compact(true)
                .show_and_hide_automatically(false)
                .seek_bar_visible(false)
                .buttons([MediaTransportButton::SkipForward])
                .button_enabled(MediaTransportButton::SkipForward, self.1.get())
                .on_command(move |_, _, _| count.set(count.get() + 1));
            div().w(px(450.)).child(controls)
        }
    }
    let player = MediaPlayerHandle::default();
    player
        .set_playlist([MediaPlaybackSource::new("video", 36., |_| "frame")])
        .unwrap();
    let mut app = TestAppContext::single();
    app.update(stable);
    let enabled = Rc::new(Cell::new(false));
    let invoked = Rc::new(Cell::new(0));
    let (_, cx) =
        app.add_window_view(|_, _| View(player.clone(), enabled.clone(), invoked.clone()));
    let p = point(px(23.), px(20.));
    cx.simulate_click(p, Modifiers::default());
    assert_eq!(invoked.get(), 0);
    assert_eq!(player.state().position, 0.);
    enabled.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.simulate_click(p, Modifiers::default());
    assert_eq!(invoked.get(), 1);
    assert_eq!(player.state().position, 10.);
    cx.update(|w, _| player.hide_controls(w));
    cx.run_until_parked();
    cx.simulate_click(p, Modifiers::default());
    assert_eq!(invoked.get(), 1);
    cx.update(|w, _| {
        player.show_controls(w);
        player.seek(34., w).unwrap()
    });
    cx.run_until_parked();
    cx.simulate_click(p, Modifiers::default());
    assert_eq!(player.state().position, 36.);
}

#[test]
fn full_window_occludes_later_siblings_and_space_to_end_raises_one_completion() {
    struct Surface(MediaPlayerHandle, Rc<Cell<u32>>, Rc<Cell<u32>>);
    impl Render for Surface {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.1.clone();
            let ended = self.2.clone();
            div()
                .flex()
                .flex_col()
                .w(px(380.))
                .child(
                    media_player_element("movie")
                        .set_media_player(self.0.clone())
                        .height(130.)
                        .natural_size(400., 200.)
                        .source(MediaPlaybackSource::new("clip", 5., |_| div().size_full()))
                        .poster_source(div().size_full())
                        .on_media_ended(move |_, _| ended.set(ended.get() + 1)),
                )
                .child(
                    button("behind", "Behind")
                        .width(200.)
                        .on_click(move |_, _| clicks.set(clicks.get() + 1)),
                )
        }
    }
    let clock = Rc::new(Cell::new(Duration::ZERO));
    let read = clock.clone();
    let h = MediaPlayerHandle::with_clock(move || read.get());
    let clicks = Rc::new(Cell::new(0));
    let ended = Rc::new(Cell::new(0));
    let mut app = TestAppContext::single();
    app.update(stable);
    let (_, cx) = app.add_window_view(|_, _| Surface(h.clone(), clicks.clone(), ended.clone()));
    cx.update(|w, cx| w.focus_next(cx));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.dispatch_keystroke(gpui::Keystroke::parse("space").unwrap(), cx);
        assert!(h.state().playing);
        w.draw(cx).clear(cx);
        clock.set(Duration::from_secs(7));
        w.refresh();
    });
    cx.run_until_parked();
    for _ in 0..3 {
        cx.update(|w, _| w.refresh());
        cx.run_until_parked()
    }
    assert_eq!(ended.get(), 1);
    let old = cx.update(|w, cx| w.focused(cx));
    cx.update(|w, _| h.execute(MediaCommand::FullWindow(true), w).unwrap());
    cx.run_until_parked();
    let p = point(px(50.), px(148.));
    cx.simulate_click(p, Modifiers::default());
    assert_eq!(clicks.get(), 0);
    cx.simulate_keystrokes("escape");
    assert!(!h.is_full_window());
    assert_eq!(cx.update(|w, cx| w.focused(cx)), old);
    cx.simulate_click(p, Modifiers::default());
    assert_eq!(clicks.get(), 1);
}

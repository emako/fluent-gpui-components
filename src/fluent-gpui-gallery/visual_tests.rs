//! Explicit, reproducible visual acceptance. Uses the actual Gallery view and
//! GPUI's DirectX renderer, not a desktop screenshot or an emulated widget.
mod accessibility;
mod media;
mod replay;
mod toolkit;
mod web_view2;
use super::*;
use crate::gallery_pages::Page;
use fluent_gpui_components::ReducedMotionOverride;

#[test]
#[ignore = "requires Windows DirectX and an interactive session"]
fn render_gallery_evidence() {
    if let Some(dir) = std::env::var_os("FLUENT_TOOLKIT_FRAMES") {
        toolkit::run(std::path::PathBuf::from(dir));
        return;
    }
    let out = std::env::var_os("FLUENT_ACCEPTANCE_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/acceptance")
        });
    std::fs::create_dir_all(&out).unwrap();
    let result = std::rc::Rc::new(std::cell::RefCell::new(None));
    let complete = result.clone();
    gpui_platform::application().run(move |cx| {
        crate::init_gallery(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
        FluentTheme::set_mode(ThemeMode::Light, cx);
        let viewport = size(px(1160.), px(780.));
        let win = {
            let bounds = Bounds::centered(None, viewport, cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    show: false,
                    focus: false,
                    titlebar: Some(TitlebarOptions {
                        title: Some("Gallery acceptance".into()),
                        appears_transparent: true,
                        traffic_light_position: None,
                    }),
                    ..Default::default()
                },
                |w, cx| {
                    // DirectX readback precedes DWM composition. Render an opaque theme
                    // surface so the test captures the actual foreground contrast.
                    FluentTheme::set_backdrop_initial(
                        fluent_gpui_components::Backdrop::None,
                        w,
                        cx,
                    );
                    cx.new(GalleryApp::new)
                },
            )
            .unwrap()
        };
        cx.spawn(async move |cx| {
            let output = check_async_render(async {
                // Centered bounds are capped by the desktop work area. Restore the
                // reference viewport before measuring samples in the hidden window.
                resize_gallery(win, viewport, cx, || true).await;
                capture_pages(win, &out, cx).await;
            })
            .await;
            complete.replace(Some(output));
            cx.update(|cx| {
                let _ = cx.update_window(*win, |_, w, _| w.remove_window());
                cx.quit();
            });
        })
        .detach();
    });
    let result = result
        .take()
        .expect("Gallery stopped before all captures were checked");
    if let Err(payload) = result {
        std::panic::resume_unwind(payload)
    }
}

/// Carry assertion failures back to the test runner, even when the failing
/// frame is painted in an async task after an image decode.
async fn check_async_render(f: impl std::future::Future<Output = ()>) -> std::thread::Result<()> {
    let mut f = std::pin::pin!(f);
    std::future::poll_fn(move |context| {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f.as_mut().poll(context))) {
            Ok(poll) => poll.map(Ok),
            Err(payload) => std::task::Poll::Ready(Err(payload)),
        }
    })
    .await
}

/// The platform may refresh its idea of the cursor when native UIA or
/// WebView2 activity changes focus. Do not let a physical desktop pointer
/// select a random hover target in an otherwise static reference frame.
fn draw_reference_frame(w: &mut Window, cx: &mut App) {
    use gpui::{InputEvent, MouseMoveEvent};
    let parked = gpui::point(px(-20.), px(-20.));
    if w.mouse_position() != parked {
        w.dispatch_event(
            MouseMoveEvent {
                position: parked,
                pressed_button: None,
                modifiers: Default::default(),
            }
            .to_platform_input(),
            cx,
        );
    }
    w.draw(cx).clear(cx);
}

async fn capture_pages(
    win: gpui::WindowHandle<GalleryApp>,
    out: &std::path::Path,
    app: &mut gpui::AsyncApp,
) {
    if std::env::var_os("FLUENT_TOOLKIT_REPLAY").is_some() {
        replay::run(win, out, app).await;
        return;
    }
    if std::env::var_os("FLUENT_PAGE_MOTION").is_some() {
        for (mode, theme) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
            let folder = out.join(theme);
            std::fs::create_dir_all(&folder).unwrap();
            app.update(|cx| {
                FluentTheme::set_mode(mode, cx);
                win.update(cx, |a, _, _| a.pivot_idx = 0).unwrap();
            });
            check_page_motion(win, &folder, app);
        }
        return;
    }
    if std::env::var_os("FLUENT_TEST_WEBVIEW2").is_some() {
        web_view2::check(out, app).await;
    }
    if std::env::var_os("FLUENT_TEST_MEDIA").is_some() {
        media::check(win, out, app).await;
    }
    accessibility::check(out, app).await;
    let timestamp = app.update(|cx| {
        FluentAnimator::hold_reference_frame(true, cx);
        FluentAnimator::global(cx).now()
    });
    for (mode, theme) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        let folder = out.join(theme);
        std::fs::create_dir_all(&folder).unwrap();
        app.update(|cx| FluentTheme::set_mode(mode, cx));
        let mut tested = 0;
        for entry in ENTRIES.iter().filter(|e| e.page != Page::Sep) {
            let page = entry.page;
            let name = format!("{page:?}").to_lowercase();
            app.update(|cx| {
                win.update(cx, |app, _, cx| {
                    app.navigate(page, cx);
                    if page == Page::Textbox {
                        app.textbox_input
                            .update(cx, |s, cx| s.set_text("上海 · Fluent", cx));
                    }
                    app.dialog_open = page == Page::Dialog;
                    app.tip_open = page == Page::TeachingTip;
                    app.badge_value = 0;
                    app.calendar_date =
                        Some(fluent_gpui_components::CalendarDate::new(2026, 12, 22));
                    app.combo_color_open = page == Page::Combo;
                    cx.notify();
                })
                .unwrap();
            });
            // GPUI schedules image probes through App::defer, then decodes
            // on the background executor. Consecutive synchronous draws
            // cannot run either the deferred subscriptions or completions.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
            let mut stable = 0;
            loop {
                let pending = app.update(|cx| {
                    cx.update_window(*win, |_, w, cx| draw_reference_frame(w, cx))
                        .unwrap();
                    fluent_gpui_components::FluentImageStore::global(cx)
                        .cache_stats()
                        .pending
                });
                stable = if pending == 0 { stable + 1 } else { 0 };
                if stable >= 4 {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "{name} still has {pending} image loads"
                );
                if pending != 0 {
                    app.background_executor()
                        .timer(std::time::Duration::from_millis(8))
                        .await;
                }
            }
            app.update(|cx| capture_page(win, page, theme, &name, &folder, cx));
            tested += 1;
        }
        assert_eq!(tested, ENTRIES.len() - 1);
        println!("{theme}: {tested} pages rendered");
    }
    app.update(|cx| {
        assert_eq!(timestamp, FluentAnimator::global(cx).now());
        FluentAnimator::hold_reference_frame(false, cx);
        exercise_gallery(win, &out.join("scenarios"), cx)
    });
    // Resolve Flyout's deferred closing guard before reading final state.
    app.update(|cx| {
        for _ in 0..4 {
            cx.update_window(*win, |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
        }
        let (action, open) = win
            .update(cx, |a, _, _| (a.flyout_action, a.editor_menu.is_open()))
            .unwrap();
        assert_eq!(action, Some("Properties"));
        assert!(!open);
        cx.update_window(*win, |_, w, _| w.render_to_image())
            .unwrap()
            .unwrap()
            .save(out.join("scenarios/25-command-accepted.png"))
            .unwrap();
        println!("PASS CommandBarFlyout pointer open, keyboard expansion and commit");
    });
    check_popup_window(win, &out.join("scenarios"), app).await;
    check_annotated_scroll(win, &out.join("scenarios"), app);
    check_grouped_views(win, &out.join("scenarios"), app);
    check_page_motion(win, &out.join("scenarios"), app);
    check_frame_cache(win, &out.join("scenarios"), app);
    check_panel_resize(win, &out.join("scenarios"), app);
    check_table(win, &out.join("scenarios"), app);
    check_details_pane(win, &out.join("scenarios"), app);
    check_ink(win, out, app);
    check_map(win, &out.join("scenarios"), app);
    check_player(win, &out.join("scenarios"), app).await;
    accessibility::check_selection(win, out, app).await;
    hover_and_resize(win, &out.join("scenarios"), app).await;
}

fn click_at(position: gpui::Point<gpui::Pixels>, w: &mut Window, cx: &mut App) {
    use gpui::{InputEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
    let modifiers = gpui::Modifiers::default();
    let button = MouseButton::Left;
    w.dispatch_event(
        MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers,
        }
        .to_platform_input(),
        cx,
    );
    w.dispatch_event(
        MouseDownEvent {
            position,
            button,
            modifiers,
            click_count: 1,
            first_mouse: false,
        }
        .to_platform_input(),
        cx,
    );
    w.dispatch_event(
        MouseUpEvent {
            position,
            button,
            modifiers,
            click_count: 1,
        }
        .to_platform_input(),
        cx,
    );
}

struct GalleryProbe<'a> {
    win: gpui::WindowHandle<GalleryApp>,
    out: &'a std::path::Path,
    app: &'a mut gpui::AsyncApp,
}
impl GalleryProbe<'_> {
    fn window<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.app
            .update(|cx| cx.update_window(*self.win, |_, w, cx| f(w, cx)).unwrap())
    }
    fn draw(&mut self) {
        // Flush GPUI's deferred event queue between draws as on a normal event loop.
        for _ in 0..4 {
            self.window(|w, cx| w.draw(cx).clear(cx));
        }
    }
    fn navigate<R>(&mut self, page: Page, get: impl FnOnce(&GalleryApp) -> R) -> R {
        let value = self.app.update(|cx| {
            self.win
                .update(cx, |a, _, cx| {
                    a.navigate(page, cx);
                    cx.notify();
                    get(a)
                })
                .unwrap()
        });
        self.draw();
        value
    }
    fn click(&mut self, id: &'static str, offset: Option<(f32, f32)>) {
        self.window(|w, cx| {
            let b = FluentAnimator::anchor_bounds(anim_key(&id.into()), cx)
                .unwrap_or_else(|| panic!("missing click target {id}"));
            let position =
                offset.map_or_else(|| b.center(), |(x, y)| b.origin + gpui::point(px(x), px(y)));
            assert!(b.contains(&position));
            click_at(position, w, cx);
        });
        self.draw();
    }
    fn key(&mut self, key: &'static str) {
        use gpui::{InputEvent, KeyUpEvent};
        self.window(|w, cx| {
            let keystroke = gpui::Keystroke::parse(key).unwrap();
            w.dispatch_keystroke(keystroke.clone(), cx);
            w.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
        });
        self.draw();
    }
    fn capture(&mut self, name: &str) {
        let file = self.out.join(name);
        self.window(|w, _| w.render_to_image().unwrap().save(file).unwrap());
    }
}
fn check_annotated_scroll(
    win: gpui::WindowHandle<GalleryApp>,
    out: &std::path::Path,
    app: &mut gpui::AsyncApp,
) {
    let mut gallery = GalleryProbe { win, out, app };
    let scroll = gallery.navigate(Page::ScrollView, |a| a.document_scroll.clone());
    assert_eq!(scroll.view().scrollable_height(), 800.);
    gallery.click("chapter-index", None);
    assert!((scroll.view().vertical_offset - 400.).abs() < 1.);
    gallery.capture("30-scroll-color.png");
    gallery.key("end");
    assert_eq!(scroll.view().vertical_offset, 800.);
    gallery.capture("31-scroll-end.png");
    println!("PASS AnnotatedScrollBar click navigated to 400 px, End reached 800 px");
}

fn check_grouped_views(
    win: gpui::WindowHandle<GalleryApp>,
    out: &std::path::Path,
    app: &mut gpui::AsyncApp,
) {
    let mut gallery = GalleryProbe { win, out, app };
    let (zoom, scroll) = gallery.navigate(Page::SemanticZoom, |a| {
        (a.directory_zoom.clone(), a.directory_scroll.clone())
    });
    assert!(zoom.is_zoomed_in_view_active());
    gallery.click("directory-switch", None);
    gallery.capture("32-directory-index.png");
    assert!(!zoom.is_zoomed_in_view_active());
    gallery.click("group-m", None);
    gallery.capture("33-directory-m.png");
    assert!(zoom.is_zoomed_in_view_active());
    assert_eq!(zoom.anchor().as_deref(), Some("M"));
    assert!(
        (scroll.view().vertical_offset - 492.).abs() < 1.,
        "directory {:?}",
        scroll.view()
    );
    println!(
        "PASS SemanticZoom alphabetical index, pointer selection M, detail scroll offset 492 px"
    );
    gallery.navigate(Page::Pivot, |_| ());
    gallery.click("calendar-pivot", Some((36., 71.)));
    gallery.key("right");
    gallery.capture("34-pivot-upcoming.png");
    let selected =
        |app: &mut gpui::AsyncApp| app.update(|cx| win.update(cx, |a, _, _| a.pivot_idx).unwrap());
    assert_eq!(selected(gallery.app), 2);
    gallery.key("end");
    assert_eq!(selected(gallery.app), 3);
    gallery.key("right");
    assert_eq!(selected(gallery.app), 0);
    gallery.capture("35-pivot-wrap.png");
    println!(
        "PASS Pivot pointer focus, arrow skipped disabled header, End selected last page, Right wrapped to first"
    );
}

fn check_page_motion(
    win: gpui::WindowHandle<GalleryApp>,
    out: &std::path::Path,
    app: &mut gpui::AsyncApp,
) {
    let mut gallery = GalleryProbe { win, out, app };
    gallery.navigate(Page::Pivot, |_| ());
    gallery.capture("pivot.png");
    let advance = |g: &mut GalleryProbe<'_>, ms| {
        g.app.update(|cx| {
            FluentAnimator::advance_reference_frame(std::time::Duration::from_millis(ms), cx)
        });
        g.draw();
    };
    gallery.app.update(|cx| {
        FluentAnimator::hold_reference_frame(true, cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOn, cx);
    });
    gallery.click("calendar-pivot", Some((36., 71.)));
    gallery.capture("pivot-pointer.png");
    gallery.key("right");
    advance(&mut gallery, 34);
    gallery.capture("pivot-out.png");
    advance(&mut gallery, 83);
    gallery.capture("pivot-in.png");
    advance(&mut gallery, 750);
    gallery.capture("pivot-settled.png");
    assert_eq!(
        gallery
            .app
            .update(|cx| win.update(cx, |a, _, _| a.pivot_idx).unwrap()),
        2
    );

    gallery.app.update(|cx| {
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
        win.update(cx, |a, _, _| a.pager_page = 0).unwrap();
    });
    gallery.navigate(Page::Pager, |_| ());
    let pixel = |g: &mut GalleryProbe<'_>, x: f32| {
        g.window(|w, cx| {
            let panel = FluentAnimator::anchor_bounds(anim_key(&"pg-panel".into()), cx).unwrap();
            let p = panel.bottom_left() + gpui::point(px(x), px(-1.));
            *w.render_to_image().unwrap().get_pixel(
                (f32::from(p.x) * w.scale_factor()).floor() as u32,
                (f32::from(p.y) * w.scale_factor()).floor() as u32,
            )
        })
    };
    let accent = pixel(&mut gallery, 16.);
    assert_ne!(pixel(&mut gallery, 90.), accent);
    gallery
        .app
        .update(|cx| FluentAnimator::set_override(ReducedMotionOverride::ForceOn, cx));
    gallery.click("pg-panel", Some((164., 20.)));
    assert_eq!(
        gallery
            .app
            .update(|cx| win.update(cx, |a, _, _| a.pager_page).unwrap()),
        4
    );
    // Selecting 5 folds the range to [1, …, 4, 5, 6, …, 32]. The new left edge is 99.
    assert_eq!(pixel(&mut gallery, 16.), accent);
    advance(&mut gallery, 40);
    gallery.capture("pager-moving.png");
    assert_eq!(pixel(&mut gallery, 70.), accent);
    advance(&mut gallery, 330);
    assert_eq!(pixel(&mut gallery, 115.), accent);
    gallery.capture("pager-settled.png");
    gallery.app.update(|cx| {
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx);
        FluentAnimator::hold_reference_frame(false, cx);
    });
    gallery.click("pg-panel", Some((16., 20.)));
    assert_eq!(pixel(&mut gallery, 16.), accent);
    println!("PASS Pager indicator moved through the folded range and snapped with reduced motion");
    gallery.click("pg-number-numbox", None);
    gallery.key("ctrl-a");
    gallery.key("backspace");
    gallery.key("2");
    gallery.key("3");
    gallery.click("pg-number-numbox", Some((52., 16.)));
    gallery.capture("pager-edit.png");
    gallery.window(|_, cx| {
        let input = fluent_gpui_components::NumberBox::input_state("pg-number-numbox", cx).unwrap();
        assert_eq!(input.read(cx).text(), "23");
        assert_eq!(input.read(cx).scroll_offset_x(), 0.);
    });
    gallery.key("enter");
    gallery.capture("pager-enter.png");
    assert_eq!(
        gallery
            .app
            .update(|cx| win.update(cx, |a, _, _| a.pager_page).unwrap()),
        22
    );
    println!("PASS Pager NumberBox kept both digits visible and committed page 23");
}

fn check_frame_cache(
    win: gpui::WindowHandle<GalleryApp>,
    out: &std::path::Path,
    app: &mut gpui::AsyncApp,
) {
    let mut gallery = GalleryProbe { win, out, app };
    gallery.navigate(Page::Frame, |_| ());
    let snapshot = |app: &mut gpui::AsyncApp| {
        app.update(|cx| {
            win.update(cx, |a, _, cx| crate::pages::views::draft_text(a, cx))
                .unwrap()
        })
    };
    gallery.click("draft-input", Some((65., 28.)));
    gallery.key("ctrl-a");
    for key in ["d", "r", "a", "f", "t"] {
        gallery.key(key);
    }
    let (editor, text, visits) = snapshot(gallery.app);
    assert_eq!(text, "draft");
    assert_eq!(visits, 1);
    gallery.capture("36-frame-edit.png");
    gallery.click("draft-details", None);
    let details = |app: &mut gpui::AsyncApp| {
        app.update(|cx| {
            win.update(cx, |a, _, _| {
                let frame = a.sample_frame.borrow();
                assert_eq!(frame.current().page, "details");
                assert_eq!(frame.back_stack_depth(), 1);
            })
            .unwrap()
        })
    };
    details(gallery.app);
    gallery.capture("37-frame-details.png");
    gallery.click("draft-back", None);
    gallery.capture("38-frame-return.png");
    assert_eq!(snapshot(gallery.app), (editor, text.clone(), 2));
    gallery.click("draft-forward", None);
    details(gallery.app);
    gallery.click("draft-back", None);
    assert_eq!(snapshot(gallery.app), (editor, text, 3));
    println!(
        "PASS Frame retained draft and editor identity over Back, Forward and Back with 3 visits"
    );
}

async fn check_player(
    win: gpui::WindowHandle<GalleryApp>,
    out: &std::path::Path,
    app: &mut gpui::AsyncApp,
) {
    let mut gallery = GalleryProbe { win, out, app };
    let player = gallery.navigate(Page::Player, |a| a.media.clone());
    assert_eq!(player.state().position, 0.);
    let region = gallery.window(|_, cx| {
        FluentAnimator::anchor_bounds(anim_key(&"media-raster".into()), cx).unwrap()
    });
    let bar = gallery
        .window(|_, cx| FluentAnimator::anchor_bounds(anim_key(&"playback".into()), cx).unwrap());
    let shot = |g: &mut GalleryProbe<'_>, name: &str| {
        let image = g.window(|w, _| w.render_to_image().unwrap());
        image.save(out.join(name)).unwrap();
        image
    };
    let start = shot(&mut gallery, "55-player-ready.png");
    let icon_y = f32::from(bar.size.height) - 25.;
    let press = |g: &mut GalleryProbe<'_>, index: usize| {
        g.click("playback", Some((27. + index as f32 * 40., icon_y)))
    };
    press(&mut gallery, 0);
    assert!(player.state().playing);
    gallery
        .app
        .background_executor()
        .timer(std::time::Duration::from_millis(175))
        .await;
    press(&mut gallery, 0);
    assert!(!player.state().playing && player.state().position > 0.1);
    gallery.click("playback", Some((f32::from(bar.size.width) * 0.7, 24.)));
    let target = player.state().position;
    assert!(
        (10.5..12.).contains(&target),
        "seek landed at {target}, bar {bar:?}"
    );
    let moved = shot(&mut gallery, "56-player-seek.png");
    let shifted = gallery.window(|_, cx| {
        FluentAnimator::anchor_bounds(anim_key(&"media-raster".into()), cx).unwrap()
    });
    assert!(
        region.size.width >= px(96.)
            && region.size.height >= px(96.)
            && region.bottom() < bar.top()
    );
    let scale = gallery.window(|w, _| w.scale_factor());
    let changed = start
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            let pos = gpui::point(px(*x as f32 / scale), px(*y as f32 / scale));
            if !region.contains(&pos) {
                return false;
            }
            let hit = shifted.origin + (pos - region.origin);
            let tx = (f32::from(hit.x) * scale).round() as u32;
            let ty = (f32::from(hit.y) * scale).round() as u32;
            let target = moved.get_pixel(tx, ty);
            p[0].abs_diff(target[0]) > 20
                || p[1].abs_diff(target[1]) > 20
                || p[2].abs_diff(target[2]) > 20
        })
        .count();
    assert!(
        changed > 500,
        "seek bar moved but only {changed} picture pixels changed"
    );
    press(&mut gallery, 3);
    assert_eq!(player.track_index(), 1);
    assert_eq!(player.state().duration, 12.);
    gallery.capture("57-player-track.png");
    press(&mut gallery, 9);
    assert!(player.is_full_window());
    gallery.capture("58-player-full.png");
    gallery.key("escape");
    assert!(!player.is_full_window());
    println!(
        "PASS MediaPlayerElement play/pause, seek {target:.1}s changed {changed} raster-only pixels, next track and Escape from full window"
    );
}

fn check_map(win: gpui::WindowHandle<GalleryApp>, out: &std::path::Path, app: &mut gpui::AsyncApp) {
    use gpui::{InputEvent, ScrollDelta, ScrollEvent, point};
    let mut gallery = GalleryProbe { win, out, app };
    let map = gallery.navigate(Page::Map, |v| v.map.clone());
    let center = map
        .point_from_location(fluent_gpui_components::GeoPoint::default())
        .unwrap();
    gallery.window(|w, cx| click_at(center, w, cx));
    gallery.draw();
    gallery.app.update(|cx| {
        win.update(cx, |v, _, _| {
            assert_eq!(v.map_place.as_deref(), Some("Studio"))
        })
        .unwrap()
    });
    gallery.capture("53-map-studio.png");
    let position = center + point(px(105.), px(-53.));
    let target = map.location_from_point(position).unwrap();
    gallery.window(|w, cx| {
        w.dispatch_event(
            ScrollEvent {
                position,
                delta: ScrollDelta::Lines(point(0., 3.)),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
    });
    gallery.draw();
    let moved = map.point_from_location(target).unwrap();
    assert_eq!(map.camera().zoom_level, 16.5);
    assert!((moved.x - position.x).abs() < px(0.1) && (moved.y - position.y).abs() < px(0.1));
    gallery.capture("54-map-zoom.png");
    println!(
        "PASS MapControl Studio selected, pointer zoom 16 to 16.5 preserved geographic anchor"
    );
}

fn check_ink(win: gpui::WindowHandle<GalleryApp>, out: &std::path::Path, app: &mut gpui::AsyncApp) {
    use gpui::{
        InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, point,
    };
    let scenes = out.join("scenarios");
    let mut gallery = GalleryProbe {
        win,
        out: &scenes,
        app,
    };
    let presenter = gallery.navigate(Page::Ink, |a| a.ink.clone());
    assert_eq!(presenter.strokes().len(), 2);
    gallery.click("ink-tools", Some((92., 16.)));
    assert_eq!(
        presenter.active_tool(),
        fluent_gpui_components::InkToolbarTool::Highlighter
    );
    let bounds = gallery
        .window(|_, cx| FluentAnimator::anchor_bounds(anim_key(&"ink-area".into()), cx).unwrap());
    let samples = (0..=80)
        .map(|i| {
            let t = i as f32 / 80.;
            bounds.origin
                + point(
                    px(52. + t * 360.),
                    px(60. + (t * std::f32::consts::TAU).sin() * 23.),
                )
        })
        .collect::<Vec<_>>();
    gallery.window(|w, cx| {
        let modifiers = Modifiers::default();
        let button = MouseButton::Left;
        let position = samples[0];
        w.dispatch_event(
            MouseMoveEvent {
                position,
                pressed_button: None,
                modifiers,
            }
            .to_platform_input(),
            cx,
        );
        w.dispatch_event(
            MouseDownEvent {
                position,
                button,
                first_mouse: false,
                click_count: 1,
                modifiers,
            }
            .to_platform_input(),
            cx,
        );
        for &position in &samples[1..] {
            w.dispatch_event(
                MouseMoveEvent {
                    position,
                    pressed_button: Some(button),
                    modifiers,
                }
                .to_platform_input(),
                cx,
            );
        }
        w.dispatch_event(
            MouseUpEvent {
                position: samples[80],
                button,
                click_count: 1,
                modifiers,
            }
            .to_platform_input(),
            cx,
        );
    });
    gallery.draw();
    let strokes = presenter.strokes();
    assert_eq!(strokes.len(), 3);
    assert_eq!(strokes[2].points().len(), 81);
    gallery.capture("50-ink-stroke.png");
    gallery.window(|w, _| {
        let image = w.render_to_image().unwrap();
        let sample = |x: f32, y: f32| {
            let p = bounds.origin + point(px(x), px(y));
            *image.get_pixel(
                (f32::from(p.x) * w.scale_factor()).round() as u32,
                (f32::from(p.y) * w.scale_factor()).round() as u32,
            )
        };
        let cap = sample(56., 193.);
        let line = sample(100., 191.);
        assert!(
            line[2] < 210 && cap[2].abs_diff(line[2]) <= 3,
            "highlighter double blend at endpoint {cap:?} vs {line:?}"
        );
        println!("PASS Ink endpoint and shaft match within 3 levels, cap {cap:?} shaft {line:?}");
    });
    gallery.click("ink-tools", Some((130., 16.)));
    assert_eq!(
        presenter.active_tool(),
        fluent_gpui_components::InkToolbarTool::Eraser
    );
    gallery.click("ink-area", Some((232., 60.)));
    assert_eq!(presenter.strokes().len(), 2);
    gallery.capture("51-ink-erased.png");
    gallery.key("ctrl-z");
    gallery.capture("52-ink-undo.png");
    let restored = presenter.strokes();
    assert_eq!(restored.len(), 3);
    assert_eq!(restored[2].id(), strokes[2].id());
    assert_eq!(restored[2].points(), strokes[2].points());
    let svg = presenter
        .stroke_container()
        .to_svg(bounds.size.width.into(), bounds.size.height.into());
    std::fs::write(out.join("strokes.svg"), svg).unwrap();
    println!(
        "PASS InkToolbar and InkCanvas drew 81 highlighter samples, erased one stroke, Ctrl+Z restored its ID and geometry"
    );
}

fn check_details_pane(
    win: gpui::WindowHandle<GalleryApp>,
    out: &std::path::Path,
    app: &mut gpui::AsyncApp,
) {
    let mut gallery = GalleryProbe { win, out, app };
    let state = |gallery: &mut GalleryProbe<'_>| {
        gallery.app.update(|cx| {
            win.update(cx, |a, _, _| (a.details_file, a.details_open))
                .unwrap()
        })
    };
    gallery.navigate(Page::DetailsPane, |_| ());
    gallery.click("details-demo", Some((80., 22.)));
    assert_eq!(state(&mut gallery), (0, true));
    gallery.key("escape");
    assert_eq!(state(&mut gallery), (0, false));
    gallery.app.update(|cx| {
        win.update(cx, |a, _, cx| {
            a.details_overlay = true;
            cx.notify();
        })
        .unwrap()
    });
    gallery.draw();
    gallery.click("details-demo", Some((80., 66.)));
    assert_eq!(state(&mut gallery), (1, true));
    gallery.capture("57-details-overlay.png");
    gallery.click("details-demo", Some((80., 22.)));
    assert_eq!(
        state(&mut gallery),
        (1, false),
        "backdrop must block the list"
    );
}

fn check_table(
    win: gpui::WindowHandle<GalleryApp>,
    out: &std::path::Path,
    app: &mut gpui::AsyncApp,
) {
    let mut gallery = GalleryProbe { win, out, app };
    let table = gallery.navigate(Page::Table, |a| a.table.clone());
    let order = table.display_order();
    assert_eq!(order, (0..8).collect::<Vec<_>>());
    gallery.click("project-table", Some((77., 60.)));
    assert_eq!(table.selected_index(), Some(0));
    gallery.capture("48-table-original.png");
    gallery.click("project-table", Some((542., 20.)));
    gallery.capture("49-table-sorted.png");
    assert_eq!(table.selected_view_index(), Some(7));
    assert_eq!(table.selected_key().as_deref(), Some("Walkthrough"));
    assert_eq!(table.display_order(), [4, 6, 1, 7, 3, 2, 5, 0]);
    gallery.click("project-table", Some((542., 20.)));
    assert_eq!(table.display_order(), [0, 5, 2, 3, 7, 1, 6, 4]);
    gallery.click("project-table", Some((542., 20.)));
    assert_eq!(table.display_order(), order);
    assert!(table.sort().is_none());
    println!(
        "PASS TableView selection followed the original item from row 1 to row 8, ascending, descending, reset"
    );
}

fn check_panel_resize(
    win: gpui::WindowHandle<GalleryApp>,
    out: &std::path::Path,
    app: &mut gpui::AsyncApp,
) {
    let bounds = |gallery: &mut GalleryProbe<'_>| {
        gallery.window(|_, cx| {
            FluentAnimator::anchor_bounds(anim_key(&"folder-action".into()), cx).unwrap()
        })
    };
    let mut gallery = GalleryProbe { win, out, app };
    gallery.navigate(Page::Panels, |_| ());
    let initial = bounds(&mut gallery);
    gallery.click("folder-action", None);
    gallery.capture("46-panel-wide.png");
    gallery.click("panel-width", None);
    let narrow = bounds(&mut gallery);
    assert!((initial.left() - narrow.left()).abs() <= px(1.));
    assert!(
        (initial.size.width - narrow.size.width - px(262.)).abs() <= px(1.),
        "wide {initial:?} narrow {narrow:?}"
    );
    gallery.window(|w, cx| {
        click_at(
            gpui::point(initial.right() - px(16.), initial.center().y),
            w,
            cx,
        )
    });
    gallery.draw();
    gallery.click("folder-action", None);
    gallery.capture("47-panel-narrow.png");
    gallery.app.update(|cx| {
        win.update(cx, |a, _, _| assert_eq!(a.panel_clicks, 2))
            .unwrap()
    });
    println!(
        "PASS Panels shrink from 638 to 376, measured action widths {:?} to {:?}, old hit target inactive",
        initial.size.width, narrow.size.width
    );
}

async fn resize_gallery(
    win: gpui::WindowHandle<GalleryApp>,
    target: gpui::Size<gpui::Pixels>,
    app: &mut gpui::AsyncApp,
    ready: impl Fn() -> bool,
) {
    use std::time::{Duration, Instant};
    app.update(|cx| cx.update_window(*win, |_, w, _| w.resize(target)).unwrap());
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        app.background_executor()
            .timer(Duration::from_millis(18))
            .await;
        let actual = app.update(|cx| {
            cx.update_window(*win, |_, w, cx| {
                for _ in 0..3 {
                    draw_reference_frame(w, cx);
                }
                w.viewport_size()
            })
            .unwrap()
        });
        if (actual.width - target.width).abs() < px(1.)
            && (actual.height - target.height).abs() < px(1.)
            && ready()
        {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "Gallery resize did not settle: {actual:?}, expected {target:?}"
        );
    }
}

async fn hover_and_resize(
    win: gpui::WindowHandle<GalleryApp>,
    out: &std::path::Path,
    app: &mut gpui::AsyncApp,
) {
    use fluent_gpui_components::NavDisplayMode;
    use gpui::{InputEvent, MouseMoveEvent};
    use std::time::{Duration, Instant};
    let mut gallery = GalleryProbe { win, out, app };
    let probe = gallery.navigate(Page::Tooltip, |a| a.tip_probe.clone());
    gallery.app.update(|cx| {
        win.update(cx, |a, _, cx| {
            a.nav_mode = NavPaneMode::Auto;
            cx.notify();
        })
        .unwrap()
    });
    gallery.draw();
    // Start from a point outside the sample. Settle the page before the
    // enter event, including any pending focus changes from UI Automation.
    let move_pointer = |w: &mut Window, cx: &mut App, position| {
        w.dispatch_event(
            MouseMoveEvent {
                position,
                pressed_button: None,
                modifiers: gpui::Modifiers::default(),
            }
            .to_platform_input(),
            cx,
        );
    };
    gallery.window(|w, cx| move_pointer(w, cx, gpui::point(px(12.), px(12.))));
    gallery.draw();
    assert!(probe.get().is_none());
    let anchor = gallery.window(|w, cx| {
        let b = FluentAnimator::anchor_bounds(anim_key(&"tt-hover".into()), cx).unwrap();
        move_pointer(w, cx, b.center());
        b
    });
    gallery.draw();
    gallery.window(|w, cx| {
        let state = fluent_gpui_components::ControlState::pointer_state("tt-btn-hover", cx);
        println!(
            "Tooltip target {anchor:?}, mouse {:?}, hover state {state:?}, keyboard={}, touch={}",
            w.mouse_position(),
            w.last_input_was_keyboard(),
            w.last_input_was_touch()
        );
    });
    let start = Instant::now();
    let mut entered = start;
    let mut interrupted = 0;
    loop {
        app.background_executor()
            .timer(Duration::from_millis(25))
            .await;
        app.update(|cx| {
            cx.update_window(*win, |_, w, cx| {
                w.draw(cx).clear(cx);
                // On Windows the platform may refresh its cursor coordinates
                // after a UIA request. Measure continuous hover from re-entry.
                if !anchor.contains(&w.mouse_position()) && probe.get().is_none() {
                    interrupted += 1;
                    entered = Instant::now();
                    move_pointer(w, cx, anchor.center());
                }
            })
            .unwrap();
        });
        if probe.get().is_some() {
            break;
        }
        if start.elapsed() >= Duration::from_secs(4) {
            app.update(|cx| {
                cx.update_window(*win, |_, w, cx| {
                    w.render_to_image()
                        .unwrap()
                        .save(out.join("hover-failure.png"))
                        .unwrap();
                    panic!(
                        "ToolTip did not open, cursor {:?} target {:?} state {:?}",
                        w.mouse_position(),
                        FluentAnimator::anchor_bounds(anim_key(&"tt-hover".into()), cx),
                        fluent_gpui_components::ControlState::pointer_state("tt-btn-hover", cx)
                    );
                })
                .unwrap()
            });
        }
    }
    let delay = entered.elapsed();
    println!(
        "ToolTip continuous hover took {}ms with {interrupted} platform cursor resets",
        delay.as_millis()
    );
    assert!(
        delay >= Duration::from_millis(680),
        "the first hover skipped its delay"
    );
    let tooltip = probe.get().unwrap();
    app.update(|cx| {
        cx.update_window(*win, |_, w, cx| {
            let image = w.render_to_image().unwrap();
            image.save(out.join("26-tooltip-hover.png")).unwrap();
            let trigger = FluentAnimator::anchor_bounds(anim_key(&"tt-hover".into()), cx).unwrap();
            assert!(tooltip.bounds.size.width > px(100.) && tooltip.bounds.size.height > px(12.));
            assert!(
                tooltip.bounds.top() >= trigger.bottom()
                    || tooltip.bounds.bottom() <= trigger.top()
            );
            w.dispatch_event(
                MouseMoveEvent {
                    position: gpui::point(px(10.), px(10.)),
                    pressed_button: None,
                    modifiers: gpui::Modifiers::default(),
                }
                .to_platform_input(),
                cx,
            );
            for _ in 0..3 {
                w.draw(cx).clear(cx);
            }
        })
        .unwrap()
    });
    assert!(
        probe.get().is_none(),
        "tooltip remained after leaving target"
    );
    println!(
        "PASS ToolTip opened after {}ms on hover, was outside the target and dismissed on pointer exit",
        delay.as_millis()
    );
    let nav = app.update(|cx| {
        win.update(cx, |a, _, cx| {
            a.navigate(Page::Home, cx);
            cx.notify();
            a.nav_probe.clone()
        })
        .unwrap()
    });
    for (width, mode, name) in [
        (860., NavDisplayMode::Compact, "27-compact"),
        (520., NavDisplayMode::Minimal, "28-minimal"),
        (1140., NavDisplayMode::Expanded, "29-expanded"),
    ] {
        resize_gallery(win, size(px(width), px(640.)), app, || {
            nav.display_mode() == Some(mode)
        })
        .await;
        app.update(|cx| {
            cx.update_window(*win, |_, w, _| {
                let image = w.render_to_image().unwrap();
                assert!((image.width() as f32 - width * w.scale_factor()).abs() <= 2.);
                image.save(out.join(format!("{name}.png"))).unwrap();
            })
            .unwrap()
        });
    }
    println!(
        "PASS NavigationView adapted to 860, 520 and 1140 logical pixels in the same window, Compact, Minimal and Expanded"
    );
}

async fn check_popup_window(
    owner: gpui::WindowHandle<GalleryApp>,
    out: &std::path::Path,
    app: &mut gpui::AsyncApp,
) {
    use fluent_gpui_components::{Backdrop, BackdropState};
    let (base, child) = app.update(|cx| {
        let base = FluentTheme::global(cx).backdrop;
        let child = owner
            .update(cx, |_, w, cx| {
                let anchor = Bounds::new(gpui::point(px(100.), px(80.)), size(px(120.), px(30.)));
                crate::pages::nav_status_text_win::material_popup()
                    .visible(false)
                    .show_at(anchor, w, cx)
                    .unwrap()
            })
            .unwrap();
        (base, child)
    });
    let popup = child.window().expect("popup did not open");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        let actual = app.update(|cx| popup.update(cx, |_, w, _| w.viewport_size()).unwrap());
        if (f32::from(actual.width) - 300.).abs() < 1.
            && (f32::from(actual.height) - 128.).abs() < 1.
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "The offscreen popup did not reach 300x128: {actual:?}"
        );
        app.background_executor()
            .timer(std::time::Duration::from_millis(10))
            .await;
    }
    app.update(|cx|{
    assert_ne!(popup, *owner);
    assert_eq!(child.owner(), *owner);
    let result = child.backdrop_result();
    let state = child.backdrop_state();
    if Backdrop::os_supported() && state != Some(BackdropState::HighContrast) {
        assert_eq!(result, Some(0), "DWM rejected the material on the popup");
        assert_eq!(state, Some(BackdropState::System));
    } else {
        assert!(matches!(
            state,
            Some(BackdropState::Fallback | BackdropState::HighContrast)
        ));
    }
    let image = popup
        .update(cx, |_, w, cx| {
            w.draw(cx).clear(cx);
            w.render_to_image().unwrap()
        })
        .unwrap();
    let alpha = image.get_pixel(1, 1)[3];
    if state==Some(BackdropState::System){assert!(alpha>0 && alpha<255,"material is covered");}
    image.save(out.join("22-windowed-material.png")).unwrap();
    assert!(
        image
            .pixels()
            .filter(|p| *p != image.get_pixel(1, 1))
            .take(200)
            .count()
            >= 200
    );
    popup
        .update(cx, |_, w, cx| {
            w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
        })
        .unwrap();
    assert!(!child.is_open());
    assert_eq!(base, FluentTheme::global(cx).backdrop);
    assert!(cx.windows().contains(&*owner));
    println!(
        "PASS Independent GPUI popup, backdrop {state:?}, DWM result {result:?}, 300x128 logical, pre-composition alpha {alpha}, Esc closed only the child"
    );
    });
}

fn capture_page(
    win: gpui::WindowHandle<GalleryApp>,
    page: Page,
    theme: &str,
    name: &str,
    folder: &std::path::Path,
    cx: &mut App,
) {
    let image = cx
        .update_window(*win, |_, w, cx| {
            draw_reference_frame(w, cx);
            assert!(
                w.mouse_position().x < px(0.) && w.mouse_position().y < px(0.),
                "unexpected hover in {name}"
            );
            w.render_to_image()
        })
        .unwrap()
        .unwrap();
    assert!(image.width() >= 800 && image.height() >= 500);
    let first = image.get_pixel(0, 0);
    assert_eq!(first[3], 255, "missing backdrop: {name}");
    assert_eq!(
        first[0] < 128,
        theme == "dark",
        "incorrect backdrop: {name}"
    );
    assert!(
        image.pixels().filter(|p| *p != first).take(5000).count() >= 5000,
        "empty frame {name}"
    );
    image.save(folder.join(format!("{name}.png"))).unwrap();
    if page == Page::Image {
        let scale = win.update(cx, |_, w, _| w.scale_factor()).unwrap();
        for label in [
            "Uniform",
            "UniformToFill",
            "SVG",
            "Animated GIF",
            "APNG",
            "SVG at 192 × 192",
            "Image mask",
            "Text mask",
        ] {
            let key = anim_key(&gpui::ElementId::Name(
                format!("media-check-{label}").into(),
            ));
            let bounds = FluentAnimator::anchor_bounds(key, cx)
                .unwrap_or_else(|| panic!("Missing image bounds for {label}"));
            let cv = |p: gpui::Pixels| (f32::from(p) * scale).round() as u32;
            let (l, t) = (cv(bounds.left()), cv(bounds.top()));
            let (r, b) = (cv(bounds.right()), cv(bounds.bottom()));
            assert!(
                bounds.left() >= px(0.)
                    && bounds.top() >= px(0.)
                    && l < r
                    && t < b
                    && r <= image.width()
                    && b <= image.height(),
                "clipped media {theme} / {label}: {bounds:?} at {scale}x in {:?}",
                image.dimensions()
            );
            let sample = image.get_pixel(l, t);
            let mut changed = 0;
            let mut ink = 0;
            let target = if theme == "dark" {
                [218u8, 152, 249]
            } else {
                [128u8, 42, 164]
            };
            for y in t..b {
                for x in l..r {
                    let v = image.get_pixel(x, y);
                    if (0..3).all(|i| target[i].abs_diff(v[i]) <= 4) {
                        ink += 1
                    }
                    if (0..3).any(|i| sample[i].abs_diff(v[i]) >= 18) {
                        changed += 1
                    }
                }
            }
            if label.ends_with("mask") {
                assert!(
                    ink > 20,
                    "missing tint on {theme} {label}, only {ink} pixels match"
                );
            }
            assert!(
                changed > 20,
                "blank media {theme} / {label}: {bounds:?}, {changed} contrasting pixels"
            );
            println!("media {theme} / {label} has {changed} contrasting and {ink} tinted pixels");
        }
    }

    println!("{name} {}x{}", image.width(), image.height());
}

fn exercise_gallery(win: gpui::WindowHandle<GalleryApp>, out: &std::path::Path, cx: &mut App) {
    use fluent_gpui_components::{DialogResult, TextInputHandler};
    use gpui::{InputEvent, InputHandler, KeyUpEvent, Keystroke};
    std::fs::create_dir_all(out).unwrap();
    FluentTheme::set_mode(ThemeMode::Light, cx);
    let draw = |cx: &mut App| {
        for _ in 0..4 {
            cx.update_window(*win, |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
        }
    };
    let capture = |name: &str, cx: &mut App| {
        draw(cx);
        let frame = cx
            .update_window(*win, |_, w, _| w.render_to_image())
            .unwrap()
            .unwrap();
        frame.save(out.join(format!("{name}.png"))).unwrap();
        frame
    };
    let key = |key: &'static str, cx: &mut App| {
        cx.update_window(*win, |_, w, cx| {
            let keystroke = Keystroke::parse(key).unwrap();
            w.dispatch_keystroke(keystroke.clone(), cx);
            w.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
        })
        .unwrap();
        draw(cx);
    };
    win.update(cx, |app, _, cx| {
        app.navigate(Page::Combo, cx);
        app.combo_color_open = false;
        app.combo_color_selected = Some(0);
        cx.notify();
    })
    .unwrap();
    let closed = capture("01-combo-closed", cx);
    let click = |id: &'static str, cx: &mut App| {
        cx.update_window(*win, |_, w, cx| {
            let anchor = FluentAnimator::anchor_bounds(anim_key(&id.into()), cx).unwrap();
            let position = anchor.center();
            click_at(position, w, cx);
        })
        .unwrap();
    };
    click("combo-color", cx);
    let open = capture("02-combo-open", cx);
    win.update(cx, |app, _, _| {
        assert!(app.combo_color_open, "pointer failed to open combo")
    })
    .unwrap();
    let difference = closed
        .pixels()
        .zip(open.pixels())
        .filter(|(a, b)| a != b)
        .count();
    assert!(difference > 3000, "combo popup not painted");
    key("down", cx);
    let preview = capture("03-combo-preview", cx);
    let changed = preview
        .pixels()
        .zip(open.pixels())
        .filter(|(a, b)| a != b)
        .count();
    assert!(changed > 200, "missing keyboard preview");
    win.update(cx, |app, _, _| {
        assert!(app.combo_color_open);
        assert_eq!(app.combo_color_selected, Some(0));
    })
    .unwrap();
    key("escape", cx);
    win.update(cx, |app, _, _| {
        assert!(!app.combo_color_open);
        assert_eq!(app.combo_color_selected, Some(0));
    })
    .unwrap();
    for k in ["f4", "down", "enter"] {
        key(k, cx);
    }
    capture("04-combo-commit", cx);
    win.update(cx, |app, _, _| {
        assert!(!app.combo_color_open);
        assert_eq!(app.combo_color_selected, Some(1));
    })
    .unwrap();
    println!(
        "PASS ComboBox pointer open ({difference} pixels changed), arrow preview ({changed}), Esc retained 0, Enter committed 1"
    );
    let input = win
        .update(cx, |app, w, cx| {
            app.navigate(Page::Textbox, cx);
            app.textbox_input.update(cx, |s, cx| s.set_text("", cx));
            let input = app.textbox_input.clone();
            w.focus(&input.read(cx).focus_handle(cx), cx);
            cx.notify();
            input
        })
        .unwrap();
    draw(cx);
    key("a", cx);
    assert_eq!(input.read(cx).text(), "a", "native window input handler");
    key("ctrl-a", cx);
    let mut handler = TextInputHandler::new(input.clone(), Bounds::default());
    cx.update_window(*win, |_, w, cx| {
        handler.replace_and_mark_text_in_range(None, "shang", None, w, cx)
    })
    .unwrap();
    assert!(input.read(cx).is_composing());
    let composition = capture("05-text-preedit", cx);
    key("escape", cx);
    assert_eq!(input.read(cx).text(), "a");
    assert!(!input.read(cx).is_composing());
    let cancel = capture("06-text-cancel", cx);
    assert!(
        composition
            .pixels()
            .zip(cancel.pixels())
            .filter(|(a, b)| a != b)
            .count()
            > 100
    );
    cx.update_window(*win, |_, w, cx| {
        handler.replace_and_mark_text_in_range(None, "shanghai", None, w, cx);
        handler.replace_text_in_range(None, "上海", w, cx);
    })
    .unwrap();
    capture("07-text-commit", cx);
    assert_eq!(input.read(cx).text(), "上海");
    key("ctrl-z", cx);
    assert_eq!(input.read(cx).text(), "a");
    println!("PASS TextBox registered native adapter, preedit, Esc, UTF-16 commit and single undo");
    win.update(cx, |app, _, cx| {
        app.navigate(Page::Dialog, cx);
        app.dialog_open = true;
        app.dialog_result = None;
        cx.notify();
    })
    .unwrap();
    let modal = capture("08-dialog-open", cx);
    key("escape", cx);
    let dismissed = capture("09-dialog-closed", cx);
    win.update(cx, |app, _, _| {
        assert!(!app.dialog_open);
        assert_eq!(app.dialog_result, Some(DialogResult::None));
    })
    .unwrap();
    let delta = modal
        .pixels()
        .zip(dismissed.pixels())
        .filter(|(a, b)| a != b)
        .count();
    assert!(delta as u64 > u64::from(modal.width()) * u64::from(modal.height()) / 2);
    println!("PASS ContentDialog Esc returned None and removed the smoke ({delta} pixels changed)");

    let mut validation = Box::pin(
        win.update(cx, |app, w, cx| {
            app.review_checked = false;
            app.review_feedback.clear();
            cx.notify();
            app.review_dialog.show_async(w)
        })
        .unwrap(),
    );
    draw(cx);
    key("enter", cx);
    capture("10-review-blocked", cx);
    win.update(cx, |app, _, _| {
        assert!(app.review_dialog.is_open());
        assert_eq!(app.review_feedback, "Check the box before saving.");
    })
    .unwrap();
    let mut ctx = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(std::future::Future::poll(validation.as_mut(), &mut ctx).is_pending());
    key("escape", cx);
    assert_eq!(
        std::future::Future::poll(validation.as_mut(), &mut ctx),
        std::task::Poll::Ready(DialogResult::None)
    );
    println!(
        "PASS ContentDialog invalid save was vetoed and show_async resolved after cancellation"
    );
    win.update(cx, |app, _, cx| {
        app.navigate(Page::Commandbar, cx);
        app.save_enabled = true;
        app.save_count = 0;
        cx.notify();
    })
    .unwrap();
    draw(cx);
    click("cmd-shared-abb-0", cx);
    draw(cx);
    win.update(cx, |app, _, _| {
        assert_eq!(app.save_count, 1, "toolbar click")
    })
    .unwrap();
    key("ctrl-s", cx);
    capture("11-command-enabled", cx);
    win.update(cx, |app, _, cx| {
        assert_eq!(app.save_count, 2, "accelerator");
        app.save_enabled = false;
        cx.notify();
    })
    .unwrap();
    draw(cx);
    click("cmd-shared-abb-0", cx);
    key("ctrl-s", cx);
    capture("12-command-disabled", cx);
    win.update(cx, |app, _, _| {
        assert_eq!(app.save_count, 2, "disabled shared command")
    })
    .unwrap();
    println!(
        "PASS CommandBar click and Ctrl+S each invoked once, then disabled input left the count at 2"
    );
    let proofing = win
        .update(cx, |app, w, cx| {
            app.navigate(Page::Textbox, cx);
            let input = app.proofing_input.clone();
            input.update(cx, |s, cx| s.set_text("Hello wrold", cx));
            w.focus(&input.read(cx).focus_handle(cx), cx);
            cx.notify();
            input
        })
        .unwrap();
    draw(cx);
    key("shift-f10", cx);
    let marked = capture("13-proofing-menu", cx);
    assert_eq!(proofing.read(cx).text(), "Hello wrold");
    key("down", cx);
    key("enter", cx);
    let corrected = capture("14-proofing-corrected", cx);
    assert_eq!(proofing.read(cx).text(), "Hello world");
    assert!(
        marked
            .pixels()
            .zip(corrected.pixels())
            .filter(|(a, b)| a != b)
            .count()
            > 3000
    );
    key("ctrl-z", cx);
    assert_eq!(proofing.read(cx).text(), "Hello wrold");
    println!(
        "PASS TextBox local dictionary corrected the word at the caret, Ctrl+Z restored the original"
    );

    win.update(cx, |_, w, cx| {
        input.update(cx, |s, cx| {
            s.set_text("שלום 123 עולם", cx);
            s.select(0, 0, cx);
        });
        w.focus(&input.read(cx).focus_handle(cx), cx);
        w.refresh();
    })
    .unwrap();
    let original = capture("15-bidi-initial", cx);
    let at = |i, cx: &App| {
        input
            .read(cx)
            .get_rect_from_character_index(i, false)
            .unwrap()
            .left()
    };
    assert!(
        at(0, cx) > at(1, cx)
            && at(1, cx) > at(6, cx)
            && at(5, cx) < at(6, cx)
            && at(7, cx) > at(10, cx)
    );
    key("shift-left", cx);
    key("shift-left", cx);
    let selected = capture("16-bidi-selection", cx);
    assert_eq!(input.read(cx).text(), "שלום 123 עולם");
    assert_eq!(input.read(cx).selected_text(), "של");
    assert!(
        original
            .pixels()
            .zip(selected.pixels())
            .filter(|(a, b)| a != b)
            .count()
            > 75
    );
    println!(
        "PASS TextBox RTL caret advanced visually left through Hebrew, numbers retained LTR ordering and selection kept logical text"
    );
    click("tb-preview-anchor", cx);
    capture("17-local-candidates", cx);
    assert_eq!(input.read(cx).text(), "shang");
    assert_eq!(input.read(cx).committed_text(), "שלום 123 עולם");
    let rect = input
        .read(cx)
        .candidate_window_bounds()
        .expect("visible local choices");
    assert!(rect.size.width > px(240.) && rect.size.height > px(24.));
    key("right", cx);
    capture("18-candidate-next", cx);
    assert_eq!(input.read(cx).candidate_window_bounds(), Some(rect));
    key("enter", cx);
    capture("19-candidate-committed", cx);
    assert_eq!(input.read(cx).text(), "商");
    assert!(input.read(cx).candidate_window_bounds().is_none());
    key("ctrl-z", cx);
    assert_eq!(input.read(cx).text(), "שלום 123 עולם");
    println!(
        "PASS Local candidate popup measured {:?}, Right then Enter committed 商, Ctrl+Z restored the mixed text",
        rect.size
    );
    win.update(cx, |app, _, cx| {
        app.navigate(Page::Pager, cx);
        app.pager_page = 0;
        cx.notify()
    })
    .unwrap();
    draw(cx);
    win.update(cx, |_, w, cx| {
        let number =
            fluent_gpui_components::NumberBox::input_state("pg-number-numbox", cx).unwrap();
        w.focus(&number.read(cx).focus_handle(cx), cx);
        w.refresh();
    })
    .unwrap();
    draw(cx);
    key("ctrl-a", cx);
    key("2", cx);
    key("3", cx);
    capture("20-pager-draft", cx);
    win.update(cx, |a, _, _| assert_eq!(a.pager_page, 0))
        .unwrap();
    key("enter", cx);
    capture("21-pager-changed", cx);
    win.update(cx, |a, _, _| assert_eq!(a.pager_page, 22))
        .unwrap();
    println!(
        "PASS Pager NumberBox kept draft 23 separate, Enter selected index 22 and updated three presentations"
    );
    win.update(cx, |a, _, cx| {
        a.navigate(Page::CommandFlyout, cx);
        a.flyout_action = None;
        cx.notify();
    })
    .unwrap();
    draw(cx);
    click("file-actions-anchor", cx);
    capture("23-command-flyout", cx);
    win.update(cx, |a, _, _| assert!(a.editor_menu.is_open()))
        .unwrap();
    key("down", cx);
    capture("24-command-secondary", cx);
    key("end", cx);
    key("enter", cx);
}

#[test]
fn review_example_defers_save_and_does_not_double_submit() {
    use fluent_gpui_components::DialogResult;
    use std::{
        future::Future,
        task::{Poll, Waker},
        time::Duration,
    };
    let mut app = gpui::TestAppContext::single();
    app.update(|cx| {
        crate::init_gallery(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let (view, cx) = app.add_window_view(|_, cx| {
        let mut app = GalleryApp::new(cx);
        app.navigate(Page::Dialog, cx);
        app.review_checked = true;
        app
    });
    let mut result = Box::pin(cx.update(|w, cx| view.read(cx).review_dialog.show_async(w)));
    cx.run_until_parked();
    cx.simulate_keystrokes("enter enter");
    let mut ctx = std::task::Context::from_waker(Waker::noop());
    assert!(result.as_mut().poll(&mut ctx).is_pending());
    cx.update(|_, cx| assert_eq!(view.read(cx).review_feedback, "Saving…"));
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert!(result.as_mut().poll(&mut ctx).is_pending());
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert_eq!(
        result.as_mut().poll(&mut ctx),
        Poll::Ready(DialogResult::Primary)
    );
}

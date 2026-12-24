//! UI Automation integration against a private GPUI test window only.
use fluent_gpui_components::*;
use gpui::{
    AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
    WindowBounds, WindowOptions, div, px, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::{Value, json};
use windows::Win32::{Foundation::HWND, System::Com::*, UI::Accessibility::*};

const SECRET: &str = "SAMPLE-PASSWORD-4x89";
struct Controls {
    archive: bool,
    saves: usize,
    volume: f32,
    name: Entity<TextInputState>,
    secret: Entity<TextInputState>,
}
impl Render for Controls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let checked = cx.entity().clone();
        let saved = checked.clone();
        let volume = checked.clone();
        div()
            .bg(gpui::rgb(0xf7f7f7))
            .size_full()
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(fluent_text("Accessibility settings").style(TypeStyle::Subtitle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(button("save", "Save changes").on_click(move |_, cx| {
                        saved.update(cx, |s, cx| {
                            s.saves += 1;
                            cx.notify()
                        })
                    }))
                    .child(fluent_text(format!("Saves   ·   {}", self.saves))),
            )
            .child(button("locked", "Unavailable").enabled(false))
            .child(
                checkbox("archive", "Archive")
                    .checked(self.archive)
                    .on_change(move |value, _, cx| {
                        checked.update(cx, |s, cx| {
                            s.archive = value;
                            cx.notify()
                        })
                    }),
            )
            .child(
                text_box("name", self.name.clone())
                    .header("Display name")
                    .max_length(6)
                    .width(290.),
            )
            .child(
                password_box("token", self.secret.clone())
                    .header("Test password")
                    .width(290.),
            )
            .child(
                slider("level")
                    .header("Volume")
                    .range(0., 80.)
                    .value(self.volume)
                    .show_value(true)
                    .on_change(move |value, _, cx| {
                        volume.update(cx, |s, cx| {
                            s.volume = value;
                            cx.notify()
                        })
                    })
                    .width(320.),
            )
            .child(fluent_text("Copy progress").size(14.))
            .child(
                progress_bar(0.75)
                    .id("copy-progress")
                    .accessible_name("Copy progress")
                    .width(300.),
            )
    }
}

#[derive(Clone, Copy)]
enum Request {
    Read,
    Edit,
    Select(&'static str),
    SetOpacity,
    Expansion(&'static str, bool),
}
// The helper owns no UI. COM objects are created and dropped on this same
// MTA thread before it exits, and only plain JSON crosses back to the UI.
fn query(hwnd: isize, request: Request) -> windows::core::Result<Vec<Value>> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: constructed only after successful CoInitializeEx here.
            unsafe { CoUninitialize() }
        }
    }
    // SAFETY: the caller holds the test window open throughout the operation.
    // Every interface is obtained via COM on this worker and stays on it.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _guard = Apartment;
        let client: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let root = client.ElementFromHandle(HWND(hwnd as *mut _))?;
        let nodes = root.FindAll(TreeScope_Descendants, &client.CreateTrueCondition()?)?;
        let mut rows = vec![];
        for i in 0..nodes.Length()? {
            let node = nodes.GetElement(i)?;
            let name = node.CurrentName()?.to_string();
            if let Request::Expansion(target, expand) = request {
                if name == target {
                    let tree = node.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                        UIA_ExpandCollapsePatternId,
                    )?;
                    if expand {
                        tree.Expand()?
                    } else {
                        tree.Collapse()?
                    }
                    return Ok(vec![]);
                }
                continue;
            }
            if let Request::Select(target) = request {
                if name == target {
                    node.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                        UIA_SelectionItemPatternId,
                    )?
                    .Select()?;
                    return Ok(vec![]);
                }
                continue;
            }
            if matches!(request, Request::SetOpacity) {
                if name == "Opacity" {
                    node.GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(
                        UIA_RangeValuePatternId,
                    )?
                    .SetValue(72.)?;
                    return Ok(vec![]);
                }
                continue;
            }
            if matches!(request, Request::Edit) {
                match name.as_str() {
                    "Save changes" => node
                        .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
                        .Invoke()?,
                    "Archive" => node
                        .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)?
                        .Toggle()?,
                    "Volume" => node
                        .GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(
                            UIA_RangeValuePatternId,
                        )?
                        .SetValue(51.)?,
                    "Display name" => node
                        .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)?
                        .SetValue(&windows::core::BSTR::from("LambdaStone"))?,
                    _ => {}
                }
                continue;
            }
            let protected = node.CurrentIsPassword()?.as_bool();
            let value = if protected {
                None
            } else {
                node.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .and_then(|p| p.CurrentValue())
                    .ok()
                    .map(|s| s.to_string())
            };
            let range = node
                .GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId)
                .ok()
                .and_then(|p| {
                    Some([
                        p.CurrentMinimum().ok()?,
                        p.CurrentValue().ok()?,
                        p.CurrentMaximum().ok()?,
                    ])
                });
            let toggled = node
                .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                .and_then(|p| p.CurrentToggleState())
                .ok()
                .map(|v| v.0);
            let expansion = node
                .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                    UIA_ExpandCollapsePatternId,
                )
                .and_then(|p| p.CurrentExpandCollapseState())
                .ok()
                .map(|v| v.0);
            let selected = node
                .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                    UIA_SelectionItemPatternId,
                )
                .and_then(|p| p.CurrentIsSelected())
                .ok()
                .map(|value| value.as_bool());
            rows.push(json!({"type":node.CurrentControlType()?.0,"name":name,
                "enabled":node.CurrentIsEnabled()?.as_bool(),"password":protected,"value":value,"range":range,"toggle":toggled,"selected":selected,"expansion":expansion}));
        }
        Ok(rows)
    }
}
async fn windows_tree(hwnd: isize, request: Request, app: &gpui::AsyncApp) -> Vec<Value> {
    app.background_executor()
        .spawn(async move {
            std::thread::spawn(move || query(hwnd, request))
                .join()
                .unwrap()
                .unwrap()
        })
        .await
}

pub(super) async fn check(out: &std::path::Path, app: &mut gpui::AsyncApp) {
    let options = app.update(|cx| WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(620.), px(690.)),
            cx,
        ))),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("Controls acceptance".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        focus: false,
        show: false,
        ..Default::default()
    });
    let win = app.update(|cx| {
        cx.open_window(options, |_, cx| {
            cx.new(|cx| Controls {
                volume: 35.,
                saves: 0,
                archive: true,
                name: cx.new(|cx| TextInputState::new("River", cx)),
                secret: cx.new(|cx| TextInputState::new(SECRET, cx)),
            })
        })
        .unwrap()
    });
    let hwnd = app.update(|cx| {
        cx.update_window(*win, |_, w, _| {
            w.resize(size(px(440.), px(550.)));
            let RawWindowHandle::Win32(raw) = HasWindowHandle::window_handle(w).unwrap().as_raw()
            else {
                unreachable!()
            };
            raw.hwnd.get()
        })
        .unwrap()
    });
    let scenes = out.join("scenarios");
    std::fs::create_dir_all(&scenes).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let size = app.update(|cx| {
            cx.update_window(*win, |_, w, cx| {
                super::draw_reference_frame(w, cx);
                w.viewport_size()
            })
            .unwrap()
        });
        if size.width >= px(370.) && size.height >= px(450.) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "invalid hidden viewport {size:?}"
        );
        app.background_executor()
            .timer(std::time::Duration::from_millis(16))
            .await;
    }
    let _initial = windows_tree(hwnd, Request::Read, app).await;
    let tree = app.update(|cx| {
        cx.update_window(*win, |_, w, cx| {
            for _ in 0..3 {
                super::draw_reference_frame(w, cx)
            }
            assert!(
                w.is_a11y_active(),
                "UIA subscription did not activate AccessKit"
            );
            w.render_to_image()
                .unwrap()
                .save(scenes.join("39-uia-before.png"))
                .unwrap();
            w.debug_a11y_tree_json().expect("no AccessKit snapshot")
        })
        .unwrap()
    });
    let nodes = windows_tree(hwnd, Request::Read, app).await;
    let report = serde_json::to_string_pretty(&nodes).unwrap();
    assert!(
        !report.contains(SECRET) && !tree.contains(SECRET),
        "sensitive input exposed in the accessibility tree"
    );
    std::fs::write(out.join("accesskit.json"), tree).unwrap();
    std::fs::write(out.join("uia.json"), &report).unwrap();
    let named = |label: &str| {
        nodes
            .iter()
            .find(|row| row["name"] == label)
            .unwrap_or_else(|| panic!("missing UIA node {label} in {report}"))
    };
    assert_eq!(named("Save changes")["type"], UIA_ButtonControlTypeId.0);
    assert_eq!(named("Unavailable")["enabled"], false);
    assert_eq!(named("Archive")["toggle"], ToggleState_On.0);
    assert_eq!(named("Test password")["password"], true);
    assert_eq!(named("Display name")["value"], "River");
    assert_eq!(named("Volume")["range"], json!([0., 35., 80.]));
    assert_eq!(named("Copy progress")["range"], json!([0., 0.75, 1.]));
    windows_tree(hwnd, Request::Edit, app).await;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    loop {
        let state = app.update(|cx| {
            cx.update_window(*win, |_, w, cx| super::draw_reference_frame(w, cx))
                .unwrap();
            win.update(cx, |v, _, cx| {
                (
                    v.saves,
                    v.archive,
                    v.volume,
                    v.name.read(cx).text().to_string(),
                )
            })
            .unwrap()
        });
        if state == (1, false, 51., "Lambda".to_owned()) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "unexpected UIA result {state:?}"
        );
        app.background_executor()
            .timer(std::time::Duration::from_millis(16))
            .await;
    }
    let after = app.update(|cx| {
        cx.update_window(*win, |_, w, cx| {
            for _ in 0..3 {
                super::draw_reference_frame(w, cx)
            }
            w.render_to_image()
                .unwrap()
                .save(scenes.join("40-uia-after.png"))
                .unwrap();
            w.debug_a11y_tree_json().unwrap()
        })
        .unwrap()
    });
    let observed = windows_tree(hwnd, Request::Read, app).await;
    app.update(|cx| cx.update_window(*win, |_, w, _| w.remove_window()).unwrap());
    let report = serde_json::to_string_pretty(&observed).unwrap();
    assert!(!report.contains(SECRET) && !after.contains(SECRET));
    std::fs::write(out.join("accesskit-after.json"), after).unwrap();
    std::fs::write(out.join("uia-after.json"), report).unwrap();
    let read = |label: &str| observed.iter().find(|row| row["name"] == label).unwrap();
    assert_eq!(read("Display name")["value"], "Lambda");
    assert_eq!(read("Volume")["range"], json!([0., 51., 80.]));
    assert_eq!(read("Archive")["toggle"], ToggleState_Off.0);
    println!(
        "\nPASS UIA Invoke, Toggle, RangeValue.SetValue and Value.SetValue honored callbacks and text length limit"
    );
    println!(
        "PASS Windows UI Automation read {} nodes with disabled, checked, password and numeric states",
        nodes.len()
    );
}

pub(super) async fn check_selection(
    win: gpui::WindowHandle<crate::state::GalleryApp>,
    out: &std::path::Path,
    app: &mut gpui::AsyncApp,
) {
    use super::GalleryProbe;
    use crate::gallery_pages::Page as GalleryPage;
    let scenes = out.join("scenarios");
    let mut gallery = GalleryProbe {
        win,
        out: &scenes,
        app,
    };
    let current = gallery.navigate(GalleryPage::Selection, |a| a.palette_item.clone());
    let hwnd = gallery.window(|w, _| {
        let RawWindowHandle::Win32(raw) = HasWindowHandle::window_handle(w).unwrap().as_raw()
        else {
            unreachable!()
        };
        raw.hwnd.get()
    });
    let _ = windows_tree(hwnd, Request::Read, gallery.app).await;
    gallery.draw();
    let before = windows_tree(hwnd, Request::Read, gallery.app).await;
    let named = |nodes: &[Value], label: &str| {
        nodes
            .iter()
            .find(|item| item["name"] == label)
            .cloned()
            .unwrap_or_else(|| panic!("missing UIA selector {label}"))
    };
    std::fs::write(
        out.join("selection-before.json"),
        serde_json::to_string_pretty(&before).unwrap(),
    )
    .unwrap();
    assert_eq!(named(&before, "Opacity")["range"], json!([0., 90., 100.]));
    for label in ["List Lake", "Box Lake", "Grid Lake"] {
        assert_eq!(named(&before, label)["selected"], true, "{label}")
    }
    for (label, key) in [
        ("Box Forest", "forest"),
        ("List Lake", "lake"),
        ("Grid Amber", "amber"),
    ] {
        windows_tree(hwnd, Request::Select(label), gallery.app).await;
        for _ in 0..80 {
            gallery.draw();
            if current.key().as_deref() == Some(key) {
                break;
            }
            gallery
                .app
                .background_executor()
                .timer(std::time::Duration::from_millis(10))
                .await;
        }
        assert_eq!(current.key().as_deref(), Some(key), "Select {label}");
    }
    gallery.capture("41-amber-selected.png");
    windows_tree(hwnd, Request::SetOpacity, gallery.app).await;
    gallery.click("palette-reverse", None);
    gallery.draw();
    gallery.capture("42-amber-reordered.png");
    assert_eq!(current.key().as_deref(), Some("amber"));
    gallery.app.update(|cx| {
        win.update(cx, |a, _, _| {
            assert_eq!(a.palette_opacity, 72.);
            assert!(a.palette_reversed)
        })
        .unwrap()
    });
    let after = windows_tree(hwnd, Request::Read, gallery.app).await;
    std::fs::write(
        out.join("selection-after.json"),
        serde_json::to_string_pretty(&after).unwrap(),
    )
    .unwrap();
    for label in ["List Amber", "Box Amber", "Grid Amber"] {
        assert_eq!(named(&after, label)["selected"], true, "{label}")
    }
    for label in ["List Lake", "Box Lake", "Grid Lake"] {
        assert_eq!(named(&after, label)["selected"], false, "{label}")
    }
    assert_eq!(named(&after, "Opacity")["range"], json!([0., 72., 100.]));
    assert_eq!(named(&after, "Color name")["value"], "Amber");
    assert_eq!(named(&after, "Color preview")["value"], "amber");
    println!(
        "PASS UIA SelectionItem.Select in ListBox, ListView and GridView, NumberBox 90 to 72, keyed Amber moved from 2 to 0"
    );

    gallery.navigate(GalleryPage::TreeView, |_| ());
    let original = windows_tree(hwnd, Request::Read, gallery.app).await;
    assert_eq!(
        named(&original, "Pictures")["expansion"],
        ExpandCollapseState_Collapsed.0
    );
    assert!(original.iter().all(|v| v["name"] != "Vacation"));
    for (request, documents, pictures, selected) in [
        (Request::Expansion("Pictures", true), true, true, false),
        (Request::Select("Vacation"), true, true, true),
        (Request::Expansion("Documents", false), false, true, true),
        (Request::Expansion("Pictures", false), false, false, true),
        (Request::Expansion("Pictures", true), false, true, true),
    ] {
        windows_tree(hwnd, request, gallery.app).await;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            gallery.draw();
            let state = gallery.app.update(|cx| {
                win.update(cx, |a, _, _| {
                    (
                        a.tree_nodes[0].expanded,
                        a.tree_nodes[1].expanded,
                        a.tree_sel.clone(),
                    )
                })
                .unwrap()
            });
            if state == (documents, pictures, selected.then(|| vec![1, 0])) {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "tree state was {state:?}"
            );
            gallery
                .app
                .background_executor()
                .timer(std::time::Duration::from_millis(8))
                .await;
        }
        if documents && selected {
            gallery.capture("43-tree-chosen.png")
        }
        if !pictures {
            let hidden = windows_tree(hwnd, Request::Read, gallery.app).await;
            assert!(hidden.iter().all(|v| v["name"] != "Vacation"));
            assert_eq!(named(&hidden, "Music")["selected"], false);
            gallery.capture("44-tree-hidden.png")
        }
    }
    let restored = windows_tree(hwnd, Request::Read, gallery.app).await;
    assert_eq!(
        named(&restored, "Pictures")["expansion"],
        ExpandCollapseState_Expanded.0
    );
    assert_eq!(named(&restored, "Vacation")["selected"], true);
    assert_eq!(named(&restored, "Music")["selected"], false);
    gallery.capture("45-tree-restored.png");
    std::fs::write(
        out.join("tree-after.json"),
        serde_json::to_string_pretty(&restored).unwrap(),
    )
    .unwrap();
    println!(
        "PASS UIA TreeView expanded Pictures, selected Vacation, collapsed Documents and Pictures, restored the same selected child"
    );
}

use super::home_settings::{example_section, page_header};
use crate::state::GalleryApp;
use fluent_gpui_components::{
    ActiveFluentTheme, NavigationCacheMode, PivotItem, SemanticZoomLocation, TextInputState,
    TypeStyle, anchor_bounds_tracker, anim_key, button, fluent_text, font_icon, page,
    person_picture, pivot, scroll_view, semantic_zoom, text_box,
};
use gpui::{
    AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
    div, px,
};

fn mark(id: &'static str, content: impl IntoElement) -> impl IntoElement {
    div()
        .relative()
        .child(content)
        .child(anchor_bounds_tracker(anim_key(&id.into())))
}
pub fn render_pivot(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let view = cx.entity().clone();
    let ink = cx.fluent_theme().colors.accent_text_primary;
    const TABS: [(&str, &str, &str, &str); 4] = [
        (
            "Today",
            "calendar_today",
            "Plan the day",
            "09:30   Design review\n11:00   Team check-in\n15:00   Accessibility walkthrough",
        ),
        ("Drafts", "edit", "Drafts", "This section is disabled."),
        (
            "Upcoming",
            "calendar_ltr",
            "Later this week",
            "Thursday   Research interviews\nFriday        Project demo",
        ),
        (
            "History",
            "history",
            "Last week",
            "Monday      Sprint planning\nTuesday     Component review",
        ),
    ];
    let pages = TABS
        .iter()
        .enumerate()
        .map(|(i, &(name, icon, title, items))| {
            let content = div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .pt(px(10.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(font_icon(icon).size(22.).color(ink))
                        .child(fluent_text(title).style(TypeStyle::Subtitle)),
                )
                .children(items.lines().map(|line| fluent_text(line).size(15.)));
            PivotItem::new(name, content).enabled(i != 1)
        })
        .collect();
    let control = pivot("calendar-sections", pages, app.pivot_idx)
        .title(
            fluent_text("My calendar")
                .style(TypeStyle::BodyStrong)
                .color(ink),
        )
        .header_items_carousel_enabled(true)
        .on_select(move |i, _, cx| {
            view.update(cx, |app, cx| {
                app.pivot_idx = i;
                cx.notify()
            })
        });
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(page_header(
            "Pivot",
            "Select a header or use the Left and Right keys. Drafts is disabled.",
        ))
        .child(example_section(
            "Calendar sections",
            div()
                .relative()
                .w_full()
                .h(px(272.))
                .child(control)
                .child(anchor_bounds_tracker(anim_key(&"calendar-pivot".into()))),
            Some(format!("Selected page   ·   {}", TABS[app.pivot_idx].0)),
        ))
        .into_any_element()
}

const PEOPLE: [(&str, [(&str, &str); 3]); 4] = [
    (
        "A",
        [
            ("Alex Chen", "Product design"),
            ("Anika Rao", "Engineering"),
            ("Aya Mori", "Research"),
        ],
    ),
    (
        "C",
        [
            ("Camille Laurent", "Research"),
            ("Carlos Pérez", "Operations"),
            ("Charlotte Park", "Engineering"),
        ],
    ),
    (
        "M",
        [
            ("Maya Ali", "Design systems"),
            ("Mika Ito", "Engineering"),
            ("Morgan Silva", "Product design"),
        ],
    ),
    (
        "R",
        [
            ("Rae Lin", "Operations"),
            ("Reese Kim", "Content design"),
            ("Robin Ek", "Engineering"),
        ],
    ),
];
const GROUP_HEIGHT: f32 = 246.;
pub fn render_zoom(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let handle = app.directory_zoom.clone();
    let scroll = app.directory_scroll.clone();
    let ink = cx.fluent_theme().colors.accent_text_primary;
    let current = handle.anchor().unwrap_or_else(|| "A".into());
    let mut names = div().flex().flex_col().w_full();
    let mut groups = div().flex().flex_wrap().gap(px(12.)).p(px(12.));
    for (i, (letter, people)) in PEOPLE.into_iter().enumerate() {
        let zoom = handle.clone();
        let group = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .w_full()
            .h(px(GROUP_HEIGHT))
            .flex_shrink_0()
            .child(fluent_text(letter).style(TypeStyle::Subtitle).color(ink))
            .children(people.into_iter().map(|(name, team)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(person_picture(name).size(40.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(fluent_text(name).style(TypeStyle::BodyStrong))
                            .child(fluent_text(team).size(13.).secondary()),
                    )
            }));
        names = names.child(group);
        let mut button = button(("name-group", i), letter)
            .width(78.)
            .height(62.)
            .on_click(move |w, _| {
                zoom.show_details(Some(letter.into()), w);
            });
        if current.as_ref() == letter {
            button = button.accent()
        }
        if letter == "M" {
            groups = groups.child(mark("group-m", button));
        } else {
            groups = groups.child(button)
        }
    }
    let track = handle.clone();
    let details = scroll_view("contacts")
        .height(GROUP_HEIGHT)
        .content(names)
        .presenter(scroll.clone())
        .on_view_changed(move |s, w, _| {
            if !s.is_intermediate && track.is_zoomed_in_view_active() {
                let i = ((s.vertical_offset + 0.5) / GROUP_HEIGHT).floor() as usize;
                if let Some(&(letter, _)) = PEOPLE.get(i)
                    && track.anchor().as_deref() != Some(letter)
                {
                    track.set_location(SemanticZoomLocation::new(letter));
                    w.refresh()
                }
            }
        });
    let target = handle.clone();
    let control = semantic_zoom("directory", details, groups)
        .handle(handle.clone())
        .on_make_visible(move |location, w, _| {
            if target.is_zoomed_in_view_active()
                && let Some(i) = PEOPLE
                    .iter()
                    .position(|&(letter, _)| location.item.as_deref() == Some(letter))
            {
                scroll.scroll_to(0., GROUP_HEIGHT * i as f32, w);
            }
        });
    let active = handle.is_zoomed_in_view_active();
    div()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(20.))
        .child(page_header(
            "SemanticZoom",
            "Open the index, then choose a letter to scroll to the first name in that group.",
        ))
        .child(example_section(
            "People",
            div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(15.))
                        .child(mark(
                            "directory-switch",
                            button(
                                "directory-groups",
                                if active {
                                    "All groups"
                                } else {
                                    "Back to contacts"
                                },
                            )
                            .on_click(move |w, _| {
                                handle.toggle_active_view(w);
                            }),
                        ))
                        .child(
                            fluent_text(format!("Group {current}   ·   3 contacts")).secondary(),
                        ),
                )
                .child(div().h(px(GROUP_HEIGHT)).w_full().child(control)),
            None,
        ))
        .into_any_element()
}

struct DraftEditor {
    title: &'static str,
    text: Entity<TextInputState>,
    visits: usize,
}
impl Render for DraftEditor {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let editor = div().py(px(12.)).child(
            text_box("draft-text", self.text.clone())
                .width(326.)
                .placeholder("Write a note"),
        );
        page(mark("draft-input", editor))
            .top_app_bar(fluent_text(self.title).style(TypeStyle::Subtitle))
            .bottom_app_bar(
                fluent_text(format!("Cached editor   ·   Visits {}", self.visits)).secondary(),
            )
    }
}
#[cfg(test)]
pub(crate) fn draft_text(app: &GalleryApp, cx: &gpui::App) -> (gpui::EntityId, String, usize) {
    let frame = app.sample_frame.borrow();
    let editor = frame
        .current_view()
        .unwrap()
        .clone()
        .downcast::<DraftEditor>()
        .unwrap();
    let draft = editor.read(cx);
    (
        editor.entity_id(),
        draft.text.read(cx).text().to_string(),
        draft.visits,
    )
}
pub fn render_frame(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let mut frame = app.sample_frame.borrow_mut();
    let back = cx.entity().clone();
    let forward = back.clone();
    let details = back.clone();
    let editing = frame.current().page == "editor";
    let content = if editing {
        let editor = frame.resolve_page(
            NavigationCacheMode::Required,
            |entry, cx| DraftEditor {
                title: entry.parameter,
                text: cx.new(|cx| TextInputState::new("", cx)),
                visits: 0,
            },
            |v, entry, _, _| {
                v.title = entry.parameter;
                v.visits += 1;
            },
            cx,
        );
        frame.view("sample-frame", |_, _| editor)
    } else {
        frame.view("sample-frame", |_, name| {
            page(fluent_text("Select Back to return to your draft.").secondary())
                .top_app_bar(fluent_text(*name).style(TypeStyle::Subtitle))
                .bottom_app_bar(
                    fluent_text("The editor stays in memory while this page is open.").secondary(),
                )
        })
    };
    let commands = div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .child(mark(
            "draft-back",
            button("sample-back", "Back")
                .enabled(frame.can_go_back())
                .on_click(move |_, cx| {
                    back.update(cx, |app, cx| {
                        if app.sample_frame.get_mut().go_back() {
                            cx.notify()
                        }
                    });
                }),
        ))
        .child(mark(
            "draft-forward",
            button("sample-forward", "Forward")
                .enabled(frame.can_go_forward())
                .on_click(move |_, cx| {
                    forward.update(cx, |app, cx| {
                        if app.sample_frame.get_mut().go_forward() {
                            cx.notify()
                        }
                    });
                }),
        ))
        .child(mark(
            "draft-details",
            button("sample-info", "Details")
                .enabled(editing)
                .on_click(move |_, cx| {
                    details.update(cx, |app, cx| {
                        if app
                            .sample_frame
                            .get_mut()
                            .navigate("details", "Document details")
                        {
                            cx.notify()
                        }
                    });
                }),
        ));
    div().w_full().flex().flex_col().gap(px(20.))
        .child(page_header("Frame","Type in the editor, open Details, and return with Back. The same editor keeps your draft."))
        .child(example_section("Navigation history",commands,Some(format!("Back stack depth   ·   {}",frame.back_stack_depth()))))
        .child(example_section("Page",div().w_full().h(px(128.)).child(content),None))
        .into_any_element()
}

/// Each selector is bound to the same key even when the source order changes.
pub fn render_selection(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    use fluent_gpui_components::{
        ComboBox, FlipView, GridView, ItemsSourceView, ListBox, ListView, card, number_box,
    };
    use std::rc::Rc;
    let mut colors = [
        ("lake", "Lake", 0x2065ab_u32),
        ("forest", "Forest", 0x176749),
        ("amber", "Amber", 0x98490f),
    ];
    if app.palette_reversed {
        colors.reverse()
    }
    let source = Rc::new(ItemsSourceView::new(colors, |c| c.0).expect("unique palette"));
    let current = app.palette_item.clone();
    let index = current
        .key()
        .and_then(|key| source.index_from_key(&key))
        .unwrap_or_default();
    let opacity = app.palette_opacity;
    let value = cx.entity().clone();
    let sort = value.clone();
    let choices = ComboBox::from_source("palette-combo", &source, |c| c.1.into())
        .accessible_name("Color name")
        .width(165.)
        .synchronize_current_item(current.clone());
    let reverse = mark(
        "palette-reverse",
        button("palette-reverse-btn", "Reverse order").on_click(move |_, cx| {
            sort.update(cx, |app, cx| {
                app.palette_reversed = !app.palette_reversed;
                cx.notify()
            })
        }),
    );
    let amount = number_box("palette-alpha", opacity)
        .range(0., 100.)
        .step(1.)
        .width(126.)
        .accessible_name("Opacity")
        .on_change(move |next, _, cx| {
            value.update(cx, |app, cx| {
                app.palette_opacity = if next.is_finite() { next } else { 100. };
                cx.notify()
            })
        });
    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .child(choices)
        .child(reverse)
        .child(fluent_text("Opacity (%)"))
        .child(amount);
    let row = |c: &(&'static str, &'static str, u32)| {
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().size(px(14.)).rounded(px(3.)).bg(gpui::rgb(c.2)))
            .child(fluent_text(c.1))
    };
    let list = ListView::from_source("palette-rows", source.clone(), row)
        .height(126.)
        .item_height(40.)
        .names(colors.map(|(_, name, _)| format!("List {name}")))
        .accessible_name("Available colors")
        .synchronize_current_item(current.clone());
    let options = ListBox::from_shared_source("palette-choices", source.clone(), row)
        .height(126.)
        .item_accessible_name(move |i| format!("Box {}", colors[i].1).into())
        .accessible_name("Color list")
        .synchronize_current_item(current.clone());
    let tiles = GridView::from_source("palette-tiles", source.clone(), |c| {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .child(div().size(px(40.)).rounded(px(6.)).bg(gpui::rgb(c.2)))
            .child(fluent_text(c.1))
    })
    .height(104.)
    .columns(3)
    .item_size(85., 94.)
    .accessible_name("Color tiles")
    .item_accessible_name(move |i| format!("Grid {}", colors[i].1).into())
    .synchronize_current_item(current.clone());
    let preview = FlipView::from_source("palette-preview", source, move |c| {
        div()
            .flex()
            .size_full()
            .relative()
            .items_center()
            .justify_center()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(gpui::rgb(c.2))
                    .opacity((opacity / 100.) as f32),
            )
            .child(
                div()
                    .px(px(14.))
                    .py(px(6.))
                    .rounded(px(6.))
                    .bg(gpui::rgb(0xffffff))
                    .child(
                        fluent_text(format!("{}   ·   #{:06X}   ·   {opacity:.0}%", c.1, c.2))
                            .color(gpui::rgb(0x1c1c1c).into())
                            .style(TypeStyle::BodyStrong),
                    ),
            )
    })
    .height(102.)
    .accessible_name("Color preview")
    .synchronize_current_item(current);
    let column = |label: &'static str, width: f32, child: AnyElement| {
        div()
            .w(px(width))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(fluent_text(label).style(TypeStyle::BodyStrong))
            .child(child)
    };
    div().w_full().flex().flex_col().gap(px(16.))
        .child(page_header("Shared selection","Choose a color in any view. Reverse the order to see the same selection move with its key."))
        .child(card().w_full().child(div().flex().flex_col().gap(px(16.)).w_full().child(controls)
            .child(div().flex().flex_wrap().justify_between().gap(px(14.))
                .child(column("ListView",158.,list.into_any_element()))
                .child(column("ListBox",158.,options.into_any_element()))
                .child(column("GridView",264.,tiles.into_any_element())))))
        .child(fluent_text(format!("FlipView    ·    Key {}    ·    Index {index}",colors[index].0)).style(TypeStyle::BodyStrong))
        .child(div().w_full().h(px(102.)).rounded(px(6.)).overflow_hidden().child(preview))
        .into_any_element()
}

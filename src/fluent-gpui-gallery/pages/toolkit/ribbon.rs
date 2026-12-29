use super::*;

pub(super) struct RibbonDemo {
    selected: usize,
    query: Entity<TextInputState>,
    picture: bool,
    format: [bool; 3],
    last: String,
}
impl RibbonDemo {
    pub(super) fn new(cx: &mut Context<GalleryApp>) -> Self {
        Self {
            selected: 0,
            query: cx.new(|cx| TextInputState::new("", cx)),
            picture: true,
            format: [false; 3],
            last: "Choose a command".into(),
        }
    }
}
const COMMANDS: [&[(&str, &str)]; 3] = [
    &[
        ("Undo", "Undo"),
        ("Redo", "Redo"),
        ("Paste", "Paste"),
        ("", ""),
        ("Bold", "text_bold"),
        ("Italic", "text_italic"),
        ("Underline", "text_underline"),
    ],
    &[
        ("Pictures", "image"),
        ("Shapes", "shapes"),
        ("Icons", "star"),
        ("3D Models", "cube"),
        ("Add-ins", "add"),
    ],
    &[
        ("Remove background", "image"),
        ("Picture effects", "star"),
        ("Rotate", "arrow_rotate_clockwise"),
    ],
];
fn activate(app: &mut GalleryApp, tab: usize, i: usize) {
    let demo = &mut app.toolkit.ribbon;
    demo.selected = tab;
    if tab == 0 && i >= 4 {
        demo.format[i - 4] = !demo.format[i - 4];
    }
    demo.last = COMMANDS[tab][i].0.into();
}
pub(crate) fn render(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let demo = &app.toolkit.ribbon;
    let mut tabs = Vec::new();
    let mut results = Vec::new();
    let query = auto_suggest_box("toolbar-search", demo.query.clone());
    let filter = query.query_text(cx).to_lowercase();
    for (tab, title) in ["Home", "Insert", "Picture Format"].into_iter().enumerate() {
        let owner = cx.entity().clone();
        let commands = COMMANDS[tab]
            .iter()
            .enumerate()
            .map(|(i, &(text, icon))| {
                if text.is_empty() {
                    return CommandBarItem::separator();
                }
                if (!filter.is_empty() && text.to_lowercase().contains(&filter))
                    && (tab != 2 || demo.picture)
                {
                    results.push((tab, i, text));
                }
                if tab == 0 && i >= 4 {
                    CommandBarItem::toggle(text, icon, demo.format[i - 4])
                } else {
                    CommandBarItem::button(text, icon)
                }
            })
            .collect();
        let bar = command_bar(format!("ribbon-{tab}"), commands).on_invoke(move |i, _, cx| {
            owner.update(cx, |app, cx| {
                activate(app, tab, i);
                cx.notify()
            })
        });
        tabs.push(
            TabbedCommandBarItem::new(title, bar)
                .contextual(tab == 2)
                .visible(tab != 2 || demo.picture),
        );
    }
    let search_owner = cx.entity().clone();
    let search = query
        .placeholder("Search")
        .suggestions(results.iter().map(|r| r.2))
        .on_query(move |_, picked, _, cx| {
            if let Some(&(tab, i, _)) = results.get(picked.unwrap_or_default()) {
                search_owner.update(cx, |app, cx| {
                    activate(app, tab, i);
                    app.toolkit.ribbon.query.update(cx, |s, cx| s.clear(cx));
                    cx.notify();
                });
            }
        });
    let owner = cx.entity().clone();
    let toggle = owner.clone();
    let mut ribbon =
        tabbed_command_bar("ribbon", tabs, demo.selected).on_select(move |i, _, cx| {
            owner.update(cx, |a, cx| {
                a.toolkit.ribbon.selected = i;
                cx.notify()
            })
        });
    let footer =
        div()
            .flex()
            .gap(px(4.))
            .children(
                [("Share", "share"), ("Comments", "comment")].map(|(name, icon)| {
                    let owner = cx.entity().clone();
                    icon_button(format!("doc-{name}"), icon)
                        .accessible_name(name)
                        .width(34.)
                        .subtle()
                        .on_click(move |_, cx| {
                            owner.update(cx, |app, cx| {
                                app.toolkit.ribbon.last = name.into();
                                cx.notify()
                            })
                        })
                }),
            );
    ribbon = ribbon
        .auto_suggest_box(164., search)
        .pane_footer(72., footer);
    let show = checkbox("show-picture-tools", "Show Picture Format")
        .checked(demo.picture)
        .on_change(move |picture, _, cx| {
            toggle.update(cx, |app, cx| {
                let demo = &mut app.toolkit.ribbon;
                demo.picture = picture;
                if !picture && demo.selected == 2 {
                    demo.selected = 0;
                }
                cx.notify()
            })
        });
    let mut sample = div().text_size(px(18.)).child("Project notes");
    if demo.format[0] {
        sample = sample.font_weight(gpui::FontWeight::BOLD);
    }
    if demo.format[1] {
        sample = sample.italic();
    }
    if demo.format[2] {
        sample = sample.underline();
    }
    page("TabbedCommandBar","Switch tabs, search for a command or toggle formatting. Picture Format is a contextual tab.")
        .child(example_section("Document commands",div().flex().flex_col().w_full().gap(px(20.))
            .child(ribbon).child(show).child(sample).child(fluent_text(format!("Last command    {}",demo.last)).secondary()),None)).into_any_element()
}

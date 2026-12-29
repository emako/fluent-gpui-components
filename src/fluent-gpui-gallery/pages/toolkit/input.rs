use super::*;
use gpui::SharedString;

pub(super) struct InputDemo {
    pub draft: Entity<TextInputState>,
    pub attached: bool,
    pub action: String,
    pub gauge: f32,
    pub interactive: bool,
    pub step: f32,
    pub needle: f32,
    pub band: f32,
    pub ticks: f32,
}
impl InputDemo {
    pub(super) fn new(cx: &mut Context<GalleryApp>) -> Self {
        Self {
            draft: cx.new(|cx| TextInputState::new("", cx)),
            attached: false,
            action: String::new(),
            gauge: 120.,
            interactive: true,
            step: 30.,
            needle: 60.,
            band: 12.,
            ticks: 15.,
        }
    }
}
const ACTIONS: [(&str, &str); 25] = [
    ("Account", "person"),
    ("Add friend", "person_add"),
    ("Attach", "attach"),
    ("Attach camera", "camera"),
    ("Audio", "speaker_2"),
    ("Block contact", "person_prohibited"),
    ("Calculator", "calculator"),
    ("Calendar", "calendar"),
    ("Camera", "camera"),
    ("Contact", "person"),
    ("Favorite", "star"),
    ("Link", "link"),
    ("Mail", "mail"),
    ("Map", "map"),
    ("Phone", "call"),
    ("Pin", "pin"),
    ("Rotate", "arrow_rotate_clockwise"),
    ("Rotate camera", "camera_switch"),
    ("Send", "send"),
    ("Tags", "tag"),
    ("UnFavorite", "star_off"),
    ("UnPin", "pin_off"),
    ("Zoom", "Search"),
    ("ZoomIn", "zoom_in"),
    ("ZoomOut", "zoom_out"),
];
fn token_label(_: usize, label: &SharedString) -> gpui::Div {
    let symbol = ACTIONS
        .iter()
        .find(|(name, _)| *name == label.as_ref())
        .map_or("star", |v| v.1);
    div()
        .flex()
        .gap(px(8.))
        .items_center()
        .child(font_icon(symbol).size(16.))
        .child(label.clone())
}

pub(crate) fn tokens(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let owner = cx.entity().clone();
    let clicked = owner.clone();
    let editor = tokenizing_text_box("project-tags", app.token_input.clone())
        .header(
            div()
                .flex()
                .gap(px(4.))
                .child("Start typing and select up to")
                .child(fluent_text("5").style(TypeStyle::BodyStrong))
                .child("actions"),
        )
        .tokens(app.tags.clone())
        .maximum_tokens(5)
        .token_delimiter(",")
        .suggestions(ACTIONS.map(|a| a.0))
        .placeholder("Add actions")
        .query_icon("Search")
        .token_item_template(token_label)
        .suggested_item_template(token_label)
        .on_token_click(move |event, _, cx| {
            clicked.update(cx, |a, cx| {
                a.toolkit.input.action = event.text.to_string();
                cx.notify();
            })
        })
        .on_change(move |items, _, cx| {
            owner.update(cx, |a, cx| {
                a.tags = items;
                a.toolkit.input.action.clear();
                cx.notify();
            })
        });
    let list = app
        .tags
        .iter()
        .map(|s| s.as_ref())
        .collect::<Vec<&str>>()
        .join(", ");
    let current = app.token_input.read(cx).text();
    let output = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(fluent_text(format!("Selected actions    {list}")))
        .child(fluent_text(format!("Current text    {current}")).secondary())
        .child(fluent_text(format!("Last clicked    {}", app.toolkit.input.action)).secondary());
    page("TokenizingTextBox","Type an action, pick a suggestion or press Enter. Use Shift and the arrow keys to select several tokens.")
        .child(example_section("Actions",div().flex().flex_col().w_full().max_w(px(620.)).gap(px(22.)).child(editor).child(output),None))
        .into_any_element()
}
pub(crate) fn mentions(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let demo = &app.toolkit.input;
    let draft = demo.draft.clone();
    let owner = cx.entity().clone();
    let items = draft
        .read(cx)
        .suggest_tokens()
        .iter()
        .map(|t| {
            let label = t.item.display_text();
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(fluent_text(label).style(TypeStyle::BodyStrong))
                .child(
                    fluent_text(format!(
                        "Position {}    ·    Item {}",
                        t.range.start, t.item.id
                    ))
                    .secondary(),
                )
        })
        .collect::<Vec<_>>();
    let ink = cx.fluent_theme().colors.accent_text_primary;
    let editor = rich_suggest_box("review-draft", draft.clone())
        .prefixes("@#")
        .header("RichSuggestBox that supports multiple prefixes (@ and #)")
        .description("Type @ for a person or # for a topic.")
        .placeholder("Write a comment")
        .mentions(
            '@',
            [
                ("u-1", "Alex Chen"),
                ("u-2", "Alex Wilber"),
                ("u-3", "Allan Deyoung"),
                ("u-4", "Adele Vance"),
                ("u-5", "Megan Bowen"),
                ("u-6", "Emily Braun"),
            ],
        )
        .mentions(
            '#',
            [
                ("t-1", "Design"),
                ("t-2", "Layout"),
                ("t-3", "Windows"),
                ("t-4", "Rust"),
            ],
        )
        .popup_placement(if demo.attached {
            SuggestionPopupPlacement::Attached
        } else {
            SuggestionPopupPlacement::Floating
        })
        .item_template(move |_, item| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    font_icon(if item.prefix == '@' { "person" } else { "tag" })
                        .size(16.)
                        .color(ink),
                )
                .child(item.label.clone())
        });
    let controls = div()
        .flex()
        .items_center()
        .flex_wrap()
        .gap(px(16.))
        .child(
            checkbox("attach-list", "Attach suggestions to the editor")
                .checked(demo.attached)
                .on_change(move |v, _, cx| {
                    owner.update(cx, |a, cx| {
                        a.toolkit.input.attached = v;
                        cx.notify();
                    })
                }),
        )
        .child(button("clear-mentions", "Clear").on_click(move |w, cx| {
            draft.update(cx, |s, cx| s.clear_suggest_document(cx));
            w.refresh();
        }));
    let details = headered_items_control(fluent_text("Tokens").style(TypeStyle::BodyStrong))
        .spacing(8.)
        .item_spacing(4.)
        .children(
            items
                .is_empty()
                .then(|| fluent_text("No tokens yet").secondary()),
        )
        .children(items);
    page("RichSuggestBox","Use the arrow keys to choose a suggestion, then press Enter or Tab. Escape dismisses the list.")
        .child(example_section("Review comment",div().w_full().flex().flex_col().gap(px(18.)).child(editor).child(controls).child(details),None))
        .into_any_element()
}

pub(crate) fn gauge(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let demo = &app.toolkit.input;
    let owner = cx.entity().clone();
    let enabled = owner.clone();
    let reset = owner.clone();
    let option = |name: &'static str,
                  value: f32,
                  min: f32,
                  max: f32,
                  step: f32,
                  set: fn(&mut InputDemo, f32)| {
        let owner = cx.entity().clone();
        div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(fluent_text(format!("{name}    {value:.0}")))
            .child(
                slider(format!("gauge-{name}"))
                    .range(min, max)
                    .step(step)
                    .value(value)
                    .width(222.)
                    .show_value(false)
                    .accessible_name(name)
                    .on_change(move |v, _, cx| {
                        owner.update(cx, |a, cx| {
                            set(&mut a.toolkit.input, v);
                            cx.notify()
                        })
                    }),
            )
    };
    let dial = radial_gauge("speed", demo.gauge)
        .accessible_name("Speed")
        .range(0., 240.)
        .size(280.)
        .angles(-150., 150.)
        .step(demo.step)
        .tick_spacing(demo.ticks)
        .scale_width(demo.band)
        .unit("km/h")
        .interactive(demo.interactive)
        .needle(GaugeNeedle {
            width: 4.,
            length: demo.needle,
            ..Default::default()
        })
        .on_change(move |v, _, cx| {
            owner.update(cx, |a, cx| {
                a.toolkit.input.gauge = v;
                cx.notify()
            })
        });
    let controls = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(option(
            "Value",
            dial.value(),
            0.,
            240.,
            demo.step.max(1.),
            |d, v| d.gauge = v,
        ))
        .child(option("Step size", demo.step, 0., 30., 5., |d, v| {
            d.step = v;
            d.gauge = radial_gauge("speed", d.gauge)
                .range(0., 240.)
                .step(v)
                .value();
        }))
        .child(option("Tick spacing", demo.ticks, 5., 30., 5., |d, v| {
            d.ticks = v
        }))
        .child(option("Scale width", demo.band, 4., 36., 1., |d, v| {
            d.band = v
        }))
        .child(option("Needle length", demo.needle, 0., 96., 1., |d, v| {
            d.needle = v
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(20.))
                .child(
                    checkbox("gauge-interactive", "Interactive")
                        .checked(demo.interactive)
                        .on_change(move |v, _, cx| {
                            enabled.update(cx, |a, cx| {
                                a.toolkit.input.interactive = v;
                                cx.notify()
                            })
                        }),
                )
                .child(button("reset-gauge", "Reset").on_click(move |_, cx| {
                    reset.update(cx, |a, cx| {
                        let d = &mut a.toolkit.input;
                        d.gauge = 120.;
                        d.step = 30.;
                        d.ticks = 15.;
                        d.band = 12.;
                        d.needle = 60.;
                        d.interactive = true;
                        cx.notify()
                    })
                })),
        );
    page("RadialGauge","Click the scale or drag the needle. Arrow keys change the value. Ctrl and an arrow use a larger step.")
        .child(example_section("Speed",div().flex().flex_wrap().items_center().gap(px(44.)).child(dial).child(controls),None))
        .into_any_element()
}

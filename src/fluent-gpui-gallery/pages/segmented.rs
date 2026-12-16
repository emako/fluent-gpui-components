use fluent_gpui_components::{
    FlowDirection, SegmentedItem, SegmentedOrientation, SegmentedSelectionMode, SegmentedStyle,
    checkbox, segmented,
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::pages::home_settings::{example_section, page_header};
use crate::state::GalleryApp;

pub struct SegmentedDemo {
    selected: [Vec<usize>; 5],
    vertical: bool,
    multiple: bool,
    rtl: bool,
    disabled: bool,
}

impl Default for SegmentedDemo {
    fn default() -> Self {
        Self {
            // Toolkit's Basic and Styles samples, plus an initially empty text-only group.
            selected: [vec![0], vec![2], vec![], vec![1], vec![0]],
            vertical: false,
            multiple: false,
            rtl: false,
            disabled: false,
        }
    }
}

impl SegmentedDemo {
    fn set_multiple(&mut self, multiple: bool) {
        self.multiple = multiple;
        if !multiple {
            for selection in &mut self.selected {
                selection.truncate(1);
            }
        }
    }
}

pub fn render_segmented(
    app: &GalleryApp,
    window: &mut Window,
    cx: &mut Context<GalleryApp>,
) -> AnyElement {
    let demo = &app.segmented;
    let option = |label: &'static str, checked, update: fn(&mut SegmentedDemo, bool)| {
        let view = cx.entity();
        checkbox(format!("segmented-{label}"), label)
            .checked(checked)
            .on_change(move |value, _, cx| {
                view.update(cx, |app, cx| {
                    update(&mut app.segmented, value);
                    cx.notify();
                });
            })
    };
    let mut page = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(page_header(
            "Segmented",
            "Use Tab to enter a group, arrow keys to move focus, and Space or Enter to select.",
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(16.0))
                .child(option("Vertical", demo.vertical, |d, v| d.vertical = v))
                .child(option(
                    "Multiple selection",
                    demo.multiple,
                    SegmentedDemo::set_multiple,
                ))
                .child(option("Right to left", demo.rtl, |d, v| d.rtl = v))
                .child(option("Disabled", demo.disabled, |d, v| d.disabled = v)),
        );

    let views = [
        ("Day", "calendar_day", "Day view"),
        ("Week", "calendar_week_start", "Week view"),
        ("Month", "calendar_month", "Month view"),
    ];
    // Keep all four equal-width segments visible on smaller gallery windows.
    let third = if demo.vertical || window.viewport_size().width >= px(1200.0) {
        "Item 3 with a long label"
    } else if window.viewport_size().width >= px(940.0) {
        "Item 3 (long)"
    } else {
        "Item 3"
    };
    let examples = [
        (
            "Icon + content",
            SegmentedStyle::Default,
            ["Item 1", "Item 2", third, "Item 4"]
                .map(|s| SegmentedItem::new(s).icon("star"))
                .to_vec(),
        ),
        (
            "Icon only",
            SegmentedStyle::Default,
            views
                .map(|(_, icon, tip)| SegmentedItem::icon_only(icon, tip))
                .to_vec(),
        ),
        (
            "Text only · no initial selection",
            SegmentedStyle::Default,
            views.map(|(text, _, _)| SegmentedItem::new(text)).to_vec(),
        ),
        (
            "PivotSegmentedStyle",
            SegmentedStyle::Pivot,
            ["Item 1", "Item 2", "Item with long label", "Item 4"]
                .map(SegmentedItem::new)
                .to_vec(),
        ),
        (
            "ButtonSegmentedStyle",
            SegmentedStyle::Button,
            views
                .map(|(text, icon, tip)| SegmentedItem::new(text).icon(icon).tooltip(tip))
                .to_vec(),
        ),
    ];
    for (index, (title, style, items)) in examples.into_iter().enumerate() {
        let selected = &demo.selected[index];
        let output = if selected.is_empty() {
            "No selection".to_owned()
        } else {
            selected
                .iter()
                .map(|&i| {
                    let item = &items[i];
                    item.tooltip.as_deref().unwrap_or(&item.text)
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let view = cx.entity();
        let control = segmented(("segmented-demo", index), items)
            .accessible_name(title)
            .style(style)
            .enabled(!demo.disabled)
            .orientation(if demo.vertical {
                SegmentedOrientation::Vertical
            } else {
                SegmentedOrientation::Horizontal
            })
            .flow_direction(if demo.rtl {
                FlowDirection::Rtl
            } else {
                FlowDirection::Ltr
            })
            .selection_mode(if demo.multiple {
                SegmentedSelectionMode::Multiple
            } else {
                SegmentedSelectionMode::Single
            })
            .selected_indices(selected.iter().copied())
            .on_select(move |indices, _, cx| {
                view.update(cx, |app, cx| {
                    app.segmented.selected[index] = indices;
                    cx.notify();
                });
            });
        page = page.child(example_section(title, control, Some(output)));
    }
    page.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returning_to_single_keeps_one_choice_without_forcing_a_selection() {
        let mut demo = SegmentedDemo::default();
        demo.set_multiple(true);
        demo.selected[0].push(3);
        demo.set_multiple(false);
        assert_eq!(demo.selected, [vec![0], vec![2], vec![], vec![1], vec![0]]);
    }
}

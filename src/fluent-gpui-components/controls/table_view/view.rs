use super::*;
use crate::{
    ActiveFluentTheme, DetailsColumn, GridTrack, ListItemState, ListSelectionMode, anim_key,
    button, details_header, fluent_text, icon_button, list_view_custom,
};
use gpui::{
    Div, FontWeight, InteractiveElement, ParentElement, Refineable, RenderOnce, Role,
    StatefulInteractiveElement, Styled, container_query, div, px,
};

impl<T: 'static> RenderOnce for TableView<T> {
    fn render(mut self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = anim_key(&self.id);
        let h = self.handle.take().unwrap_or_else(|| {
            w.use_keyed_state(("table-data", id), cx, |_, _| TableViewHandle::default())
                .read(cx)
                .clone()
        });
        let request = {
            let mut data = h.0.borrow_mut();
            data.reconcile(
                &self.source.index,
                &self.columns,
                self.mode,
                [self.group.is_some(), self.parent.is_some()],
            );
            data.pending.take().filter(|request| {
                data.columns
                    .get(&request.column)
                    .is_some_and(|col| col.cycle.is_some())
            })
        };
        if let Some(request) = request
            && self.sorting.as_ref().is_none_or(|f| f(&request))
        {
            let mut state = h.0.borrow_mut();
            state.sort = (request.direction != SortDir::None).then(|| request.clone());
            state.changed = true;
            if let Some(cb) = self.sorted.take() {
                w.defer(cx, move |w, cx| cb(request, w, cx))
            }
        }
        let reordered = std::mem::take(&mut h.0.borrow_mut().reordered);
        if !reordered.is_empty()
            && let Some(cb) = self.reordered.take()
        {
            w.defer(cx, move |w, cx| {
                for event in reordered {
                    cb(event, w, cx)
                }
            });
        }
        if h.0.borrow().changed {
            let display = Projection::build(&self, &h.0.borrow());
            let mut state = h.0.borrow_mut();
            state.display = Rc::new(display);
            state.changed = false;
        }
        let selection = (h.selected_key(), h.selected_index());
        let previous = w
            .use_keyed_state(("table-selection", id), cx, |_, _| {
                std::cell::RefCell::new(selection.clone())
            })
            .read(cx)
            .replace(selection.clone());
        if previous.0 != selection.0
            && let Some(cb) = self.changed.take()
        {
            let mut event = SelectionChanged::between(previous.1, selection.1);
            if previous.1 == selection.1 {
                event.added.extend(selection.1);
                event.removed.extend(previous.1);
            }
            w.defer(cx, move |w, cx| cb(event, w, cx))
        }
        let count = h.0.borrow().display.rows.len();
        div()
            .id(self.id.clone())
            .w_full()
            .min_w_0()
            .h(px(self.height))
            .role(Role::Table)
            .aria_label(self.name.take().unwrap_or_default())
            .aria_row_count(count)
            .aria_column_count(h.column_order().len())
            .child(container_query(move |size, w, cx| {
                self.content(h, size.width.into(), w, cx)
            }))
    }
}
struct Column<T> {
    config: TableViewColumn<T>,
    width: f32,
}
fn fit<T>(col: &TableViewColumn<T>, source: &ItemsSourceView<T>, w: &Window) -> f32 {
    use crate::controls::interaction::measure_text_w;
    let mut measured = measure_text_w(w, &col.header, 13., FontWeight::SEMIBOLD) + 42.;
    // Sampling keeps auto width bounded even with very large sources.
    for i in 0..source.len().min(64) {
        let text = (col.label)(source.get(i).unwrap());
        measured = measured.max(measure_text_w(w, &text, 14., FontWeight::NORMAL) + 26.);
    }
    measured.clamp(col.min, col.max)
}
impl<T: 'static> TableView<T> {
    fn content(mut self, h: TableViewHandle, width: f32, w: &mut Window, cx: &mut App) -> Div {
        let id = anim_key(&self.id);
        let order = h.column_order();
        let mut spec = std::mem::take(&mut self.columns);
        let mut ordered = vec![];
        let mut tracks = vec![];
        for name in order {
            let Some(i) = spec.iter().position(|col| col.key == name) else {
                continue;
            };
            let c = spec.swap_remove(i);
            let manual = h.0.borrow().widths.get(&name).copied();
            let track = if let Some(width) = manual {
                GridTrack::pixels(width)
            } else if c.width == GridLength::Auto {
                GridTrack::pixels(fit(&c, &self.source, w))
            } else {
                c.width.into()
            };
            tracks.push(track.min(c.min).max(c.max));
            ordered.push(c);
        }
        // Match DetailsHeader's left and right padding.
        let widths = crate::controls::grid::track_widths(&tracks, (width - 28.).max(0.));
        let total = widths.iter().sum::<f32>() + 28.;
        let columns = Rc::new(
            ordered
                .into_iter()
                .zip(widths)
                .map(|(config, width)| Column { config, width })
                .collect::<Vec<_>>(),
        );
        h.0.borrow_mut().actual = columns
            .iter()
            .map(|c| (c.config.key.clone(), c.width))
            .collect();
        let mut body = div().min_w(px(total)).w_full().flex().flex_col();
        let mut height = self.height;
        if self.headers == TableViewHeadersVisibility::Column {
            height -= 40.;
            let sorted = h.sort();
            let headers = columns
                .iter()
                .enumerate()
                .map(|(i, col)| {
                    let cfg = &col.config;
                    let direction = sorted
                        .as_ref()
                        .filter(|s| s.column == cfg.key)
                        .map_or(SortDir::None, |s| s.direction);
                    DetailsColumn::new(cfg.header.clone(), col.width)
                        .key(i)
                        .min_width(cfg.min)
                        .max_width(cfg.max)
                        .align(cfg.align)
                        .sort_dir(direction)
                        .sortable(self.sort && cfg.can_sort)
                        .resizable(self.resize && cfg.can_resize)
                })
                .collect();
            let mut header = details_header(("table-labels", id), headers, vec![]);
            if self.sort {
                let handle = h.clone();
                let cols = columns.clone();
                header = header.on_sort(move |i, w, _| {
                    if let Some(c) = cols.get(i) {
                        handle.toggle_sort_direction(&c.config.key, w);
                    }
                });
            }
            if self.resize {
                let handle = h.clone();
                let cols = columns.clone();
                header = header.on_resize(move |i, width, w, _| {
                    if let Some(c) = cols.get(i) {
                        handle.resize_column(&c.config.key, width, w);
                    }
                });
                let handle = h.clone();
                let cols = columns.clone();
                let source = self.source.clone();
                header = header.on_fit(move |i, w, _| {
                    if let Some(c) = cols.get(i) {
                        handle.resize_column(&c.config.key, fit(&c.config, &source, w), w);
                    }
                });
            }
            if self.reorder {
                let handle = h.clone();
                let cols = columns.clone();
                header = header.on_reorder(move |i, to, w, _| {
                    if let (Some(c), Ok(slot)) = (cols.get(i), usize::try_from(to)) {
                        handle.reorder_column(&c.config.key, slot, w);
                    }
                });
            }
            let mut strip = div().w_full().h(px(40.)).flex_shrink_0();
            if let Some(style) = &self.header_style {
                strip.style().refine(style)
            }
            body = body.child(strip.child(header));
        }
        let projection = h.0.borrow().display.clone();
        if self.source.is_empty() {
            body =
                body.child(
                    div()
                        .h(px(height))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(self.empty.unwrap_or_else(|| {
                            fluent_text("No items").secondary().into_any_element()
                        })),
                )
        } else {
            let row_height = match self.density {
                TableViewDensity::Compact => 30.,
                TableViewDensity::Standard => 40.,
                TableViewDensity::Comfortable => 52.,
            };
            let grid_lines = self.lines;
            let selection = if self.mode == TableViewSelectionMode::Single {
                ListSelectionMode::Single
            } else {
                ListSelectionMode::None
            };
            let colors = cx.fluent_theme().colors.clone();
            let data = projection.clone();
            let handle = h.clone();
            let source = self.source.clone();
            let names = columns.clone();
            let named = source.clone();
            let ids = data.clone();
            let mut list = list_view_custom(
                ("table-rows", id),
                projection.rows.len(),
                move |i, state| {
                    let row = &data.rows[i];
                    let item = source.get(row.index).unwrap();
                    let tint = if i % 2 == 1 {
                        self.alternating.or(self.background)
                    } else {
                        self.background
                    };
                    let mut line = div()
                        .relative()
                        .flex()
                        .items_center()
                        .w_full()
                        .h(px(row_height))
                        .pl(px(16.))
                        .bg(row_background(state, tint, &colors));
                    if matches!(
                        grid_lines,
                        TableViewGridLinesVisibility::All
                            | TableViewGridLinesVisibility::Horizontal
                    ) {
                        line = line
                            .border_b_1()
                            .border_color(colors.divider_stroke_default)
                    }
                    for (j, column) in columns.iter().enumerate() {
                        let col = &column.config;
                        let mut cell = div()
                            .id(("table-cell", i * columns.len() + j))
                            .role(Role::Cell)
                            .aria_column_index(j)
                            .aria_row_index(i)
                            .w(px(column.width))
                            .flex_shrink_0()
                            .h_full()
                            .flex()
                            .items_center()
                            .px(px(8.))
                            .gap(px(4.))
                            .overflow_hidden();
                        if matches!(
                            grid_lines,
                            TableViewGridLinesVisibility::All
                                | TableViewGridLinesVisibility::Vertical
                        ) {
                            cell = cell
                                .border_r_1()
                                .border_color(colors.divider_stroke_default);
                        }
                        cell = match col.align {
                            DetailsAlign::Left => cell,
                            DetailsAlign::Center => cell.justify_center(),
                            DetailsAlign::Right => cell.justify_end(),
                        };
                        if j == 0 {
                            cell = cell.pl(px(8. + 16. * row.level as f32));
                            if row.expandable {
                                let target = source.key_from_index(row.index).unwrap().clone();
                                let expanded = row.expanded;
                                let control = handle.clone();
                                let glyph = if expanded {
                                    "ChevronDown"
                                } else {
                                    "ChevronRight"
                                };
                                cell = cell.child(
                                    div().occlude().child(
                                        icon_button(("table-expand", i), glyph)
                                            .accessible_name(if expanded {
                                                "Collapse row"
                                            } else {
                                                "Expand row"
                                            })
                                            .subtle()
                                            .width(24.)
                                            .height(24.)
                                            .on_click(move |w, _| {
                                                control.set_row_expanded(
                                                    target.clone(),
                                                    !expanded,
                                                    w,
                                                )
                                            }),
                                    ),
                                );
                            }
                        }
                        let text = (col.label)(item);
                        cell = cell.aria_label(text.clone());
                        if let Some(template) = &col.template {
                            cell = cell.child(template(item))
                        } else {
                            cell = cell.child(div().text_size(px(14.)).truncate().child(text))
                        }
                        line = line.child(cell);
                    }
                    if state.focused {
                        line = line.child(crate::controls::interaction::focus_ring_overlay(
                            4.,
                            0.,
                            colors.focus_stroke_outer,
                            colors.focus_stroke_inner,
                        ))
                    }
                    line
                },
            )
            .height(height)
            .item_height(row_height)
            .gap(0.)
            .selection_mode(selection)
            .selection_pill(true)
            .selected(h.selected_view_index())
            .item_accessible_name(move |i| {
                let value = named.get(ids.rows[i].index).unwrap();
                names
                    .iter()
                    .map(|c| (c.config.label)(value).to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
                    .into()
            });
            let entries = projection.clone();
            let handle = h.clone();
            list = list.on_select(move |index, w, _| {
                if let Some(row) = index.and_then(|i| entries.rows.get(i)) {
                    handle.select(row.index, w);
                } else {
                    handle.deselect_all(w);
                }
            });
            if !projection.groups.is_empty() {
                let groups = projection.clone();
                let counts = projection.groups.iter().map(|g| g.visible_count as i32);
                list = list.groups(counts, move |i| {
                    let group = &groups.groups[i];
                    let key = group.key.clone();
                    let open = group.expanded;
                    let handle = h.clone();
                    let mut label = button(
                        ("table-section", i),
                        format!("{} ({})", key, group.item_count),
                    )
                    .subtle()
                    .icon(if open { "ChevronDown" } else { "ChevronRight" })
                    .height(28.);
                    if let Some(template) = &self.group_header {
                        label = label.content(template(group))
                    }
                    label.on_click(move |w, _| handle.set_group_expanded(key.clone(), !open, w))
                });
            }
            body = body.child(list);
        }
        div().size_full().child(
            div()
                .id(("table-scroll", id))
                .size_full()
                .overflow_x_scroll()
                .child(body),
        )
    }
}
fn row_background(
    state: ListItemState,
    fill: Option<Hsla>,
    colors: &crate::FluentThemeColors,
) -> Hsla {
    if state.pressed || state.selected && state.hovered {
        colors.subtle_fill_tertiary
    } else if state.selected || state.hovered {
        colors.subtle_fill_secondary
    } else {
        fill.unwrap_or_else(gpui::transparent_black)
    }
}

use super::*;
use crate::controls::datetime::paint_styled_text_in_rect;

#[derive(Clone, Debug)]
pub struct CalendarViewDayItem {
    pub date: CalendarDate,
    pub is_blackout: bool,
    pub density_colors: Vec<Hsla>,
    pub foreground: Option<Hsla>,
    pub background: Option<Hsla>,
    pub border: Option<Hsla>,
    pub label: Option<String>,
}

impl CalendarViewDayItem {
    pub fn new(date: CalendarDate) -> Self {
        Self {
            date,
            is_blackout: false,
            density_colors: Vec::new(),
            foreground: None,
            background: None,
            border: None,
            label: None,
        }
    }
    pub fn set_density_colors(&mut self, colors: impl IntoIterator<Item = Hsla>) {
        self.density_colors = colors.into_iter().take(10).collect();
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub enum CalendarVerticalAlignment {
    Top,
    #[default]
    Center,
    Bottom,
}

#[derive(Clone, Default)]
pub struct CalendarTextStyle {
    pub font_family: Option<gpui::SharedString>,
    pub font_size: Option<f32>,
    pub font_style: Option<gpui::FontStyle>,
    pub font_weight: Option<FontWeight>,
    pub horizontal_alignment: Option<TextAlign>,
    pub vertical_alignment: CalendarVerticalAlignment,
    pub margin: Option<f32>,
}

#[derive(Clone, Default)]
pub struct CalendarViewStyle {
    pub day_item: CalendarTextStyle,
    pub month_year_item: CalendarTextStyle,
    pub first_of_month_label: CalendarTextStyle,
    pub first_of_year_decade_label: CalendarTextStyle,
    pub today_font_weight: Option<FontWeight>,
    pub group_label_visible: bool,
    pub weekdays: Option<[String; 7]>,
    pub calendar_item_border_thickness: Option<f32>,
    pub calendar_item_corner_radius: Option<f32>,
    pub focus_border_brush: Option<Hsla>,
    pub selected_hover_border_brush: Option<Hsla>,
    pub selected_pressed_border_brush: Option<Hsla>,
    pub selected_disabled_border_brush: Option<Hsla>,
    pub selected_border_brush: Option<Hsla>,
    pub hover_border_brush: Option<Hsla>,
    pub pressed_border_brush: Option<Hsla>,
    pub today_selected_inner_border_brush: Option<Hsla>,
    pub blackout_strikethrough_brush: Option<Hsla>,
    pub calendar_item_border_brush: Option<Hsla>,
    pub blackout_background: Option<Hsla>,
    pub out_of_scope_background: Option<Hsla>,
    pub calendar_item_background: Option<Hsla>,
    pub calendar_item_hover_background: Option<Hsla>,
    pub calendar_item_pressed_background: Option<Hsla>,
    pub calendar_item_disabled_background: Option<Hsla>,
    pub today_background: Option<Hsla>,
    pub today_blackout_background: Option<Hsla>,
    pub today_hover_background: Option<Hsla>,
    pub today_pressed_background: Option<Hsla>,
    pub today_disabled_background: Option<Hsla>,
    pub pressed_foreground: Option<Hsla>,
    pub today_foreground: Option<Hsla>,
    pub blackout_foreground: Option<Hsla>,
    pub today_blackout_foreground: Option<Hsla>,
    pub selected_foreground: Option<Hsla>,
    pub selected_hover_foreground: Option<Hsla>,
    pub selected_pressed_foreground: Option<Hsla>,
    pub selected_disabled_foreground: Option<Hsla>,
    pub out_of_scope_foreground: Option<Hsla>,
    pub out_of_scope_hover_foreground: Option<Hsla>,
    pub out_of_scope_pressed_foreground: Option<Hsla>,
    pub calendar_item_foreground: Option<Hsla>,
    pub disabled_foreground: Option<Hsla>,
}

impl CalendarViewStyle {
    pub(super) fn colors(
        &self,
        t: &FluentThemeColors,
        s: &ItemVisualState,
        day: &CalendarViewDayItem,
    ) -> (Hsla, Hsla, Hsla) {
        let (bg, border, fg) = cal_item_colors(t, s);
        let fill = match () {
            _ if day.is_blackout && s.today => {
                self.today_blackout_background.or(self.blackout_background)
            }
            _ if day.is_blackout => self.blackout_background,
            _ if !s.enabled && s.today => self.today_disabled_background,
            _ if !s.enabled => self.calendar_item_disabled_background,
            _ if s.today && s.pressed => self.today_pressed_background,
            _ if s.today && s.hovered => self.today_hover_background,
            _ if s.today => self.today_background,
            _ if s.pressed => self.calendar_item_pressed_background,
            _ if s.hovered => self.calendar_item_hover_background,
            _ if s.out_of_scope => self.out_of_scope_background,
            _ => self.calendar_item_background,
        };
        let edge = match () {
            _ if s.selected && !s.enabled => self.selected_disabled_border_brush,
            _ if s.selected && s.pressed => self.selected_pressed_border_brush,
            _ if s.selected && s.hovered => self.selected_hover_border_brush,
            _ if s.selected => self.selected_border_brush,
            _ if s.pressed => self.pressed_border_brush,
            _ if s.hovered => self.hover_border_brush,
            _ => self.calendar_item_border_brush,
        };
        let ink = match () {
            _ if day.is_blackout && s.today => {
                self.today_blackout_foreground.or(self.blackout_foreground)
            }
            _ if day.is_blackout => self.blackout_foreground,
            _ if !s.enabled && s.selected => self.selected_disabled_foreground,
            _ if !s.enabled => self.disabled_foreground,
            _ if s.today => self.today_foreground,
            _ if s.selected && s.pressed => self.selected_pressed_foreground,
            _ if s.selected && s.hovered => self.selected_hover_foreground,
            _ if s.selected => self.selected_foreground,
            _ if s.out_of_scope && s.pressed => self.out_of_scope_pressed_foreground,
            _ if s.out_of_scope && s.hovered => self.out_of_scope_hover_foreground,
            _ if s.out_of_scope => self.out_of_scope_foreground,
            _ if s.pressed => self.pressed_foreground,
            _ => self.calendar_item_foreground,
        };
        (
            day.background.or(fill).unwrap_or(bg),
            day.border.or(edge).unwrap_or(border),
            day.foreground.or(ink).unwrap_or(fg),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_label(
        &self,
        view: CalView,
        calendar: CalendarIdentifier,
        s: &ItemVisualState,
        day: &CalendarViewDayItem,
        item: FRect,
        ox: f32,
        oy: f32,
        label: &str,
        scale: f32,
        color: Hsla,
        alpha: f32,
        w: &mut Window,
        cx: &mut App,
    ) {
        let mut label_area = item;
        let date = calendar.fields(day.date);
        let group = match view {
            CalView::Month if date.day == 1 => Some((
                calendar.month_label(date.year, date.month, true),
                &self.first_of_month_label,
            )),
            CalView::Year if date.month == 1 => Some((
                calendar.year_label(day.date),
                &self.first_of_year_decade_label,
            )),
            CalView::Decade if date.year % 10 == 0 => Some((
                format!("{}–{}", date.year, date.year + 9),
                &self.first_of_year_decade_label,
            )),
            _ => None,
        };
        let paint = |label: &str,
                     mut rect: FRect,
                     font: &CalendarTextStyle,
                     base: f32,
                     weight: Option<FontWeight>,
                     w: &mut Window,
                     cx: &mut App| {
            let size = font.font_size.unwrap_or(base).max(1.) * scale;
            let h = (1.35 * size).min(rect.h);
            rect.y += match font.vertical_alignment {
                CalendarVerticalAlignment::Top => 0.,
                CalendarVerticalAlignment::Center => (rect.h - h) * 0.5,
                CalendarVerticalAlignment::Bottom => rect.h - h,
            };
            rect.h = h;
            let face = gpui::Font {
                family: font
                    .font_family
                    .clone()
                    .unwrap_or_else(|| crate::UI_FONT_FAMILY.into()),
                weight: weight.or(font.font_weight).unwrap_or(FontWeight::NORMAL),
                style: font.font_style.unwrap_or(gpui::FontStyle::Normal),
                ..Default::default()
            };
            paint_styled_text_in_rect(
                rect,
                ox,
                oy,
                label,
                size,
                face,
                font.horizontal_alignment.unwrap_or(TextAlign::Center),
                color,
                true,
                w,
                cx,
            )
        };
        if self.group_label_visible
            && let Some((group, style)) = group
        {
            let h = (item.h * 0.4).min(15. * scale);
            let margin = style.margin.unwrap_or(0.) * scale;
            paint(
                &group,
                FRect::new(item.x, item.y + scale, item.w, h).deflate(margin, margin),
                style,
                10.,
                None,
                w,
                cx,
            );
            label_area.y += h;
            label_area.h -= h;
        }
        let font = if view == CalView::Month {
            &self.day_item
        } else {
            &self.month_year_item
        };
        paint(
            day.label.as_deref().unwrap_or(label),
            label_area,
            font,
            14.,
            self.today_font_weight.filter(|_| s.today),
            w,
            cx,
        );
        if day.is_blackout {
            let line = FRect::new(
                item.x + 0.23 * item.w,
                label_area.y + label_area.h * 0.5,
                item.w * 0.54,
                scale,
            );
            paint_fill_rounded(
                line.to_bounds(ox, oy),
                0.,
                self.blackout_strikethrough_brush
                    .map_or(color, |c| scale_alpha(c, alpha)),
                w,
            );
        }
        let count = day.density_colors.len().min(10);
        let width = (item.w * 0.72 - 2. * scale).max(0.);
        for (idx, c) in day.density_colors.iter().take(count).enumerate() {
            let step = width / count as f32;
            let rect = FRect::new(
                item.x + 0.14 * item.w + idx as f32 * step,
                item.y + item.h - 6. * scale,
                (step - scale).max(1.),
                3. * scale,
            );
            paint_fill_rounded(rect.to_bounds(ox, oy), scale, scale_alpha(*c, alpha), w);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_brush_priority_includes_selection_disabled_blackout_and_per_day_overrides() {
        let color = |id: u8| crate::rgb_bytes(id, 64, 220);
        let style = CalendarViewStyle {
            calendar_item_background: Some(color(1)),
            calendar_item_hover_background: Some(color(2)),
            calendar_item_pressed_background: Some(color(3)),
            calendar_item_disabled_background: Some(color(4)),
            out_of_scope_background: Some(color(5)),
            blackout_background: Some(color(6)),
            today_background: Some(color(7)),
            today_hover_background: Some(color(8)),
            today_pressed_background: Some(color(9)),
            today_disabled_background: Some(color(10)),
            today_blackout_background: Some(color(11)),
            calendar_item_border_brush: Some(color(12)),
            hover_border_brush: Some(color(13)),
            pressed_border_brush: Some(color(14)),
            selected_border_brush: Some(color(15)),
            selected_hover_border_brush: Some(color(16)),
            selected_pressed_border_brush: Some(color(17)),
            selected_disabled_border_brush: Some(color(18)),
            calendar_item_foreground: Some(color(19)),
            pressed_foreground: Some(color(20)),
            disabled_foreground: Some(color(21)),
            out_of_scope_foreground: Some(color(22)),
            out_of_scope_hover_foreground: Some(color(23)),
            out_of_scope_pressed_foreground: Some(color(24)),
            selected_foreground: Some(color(25)),
            selected_hover_foreground: Some(color(26)),
            selected_pressed_foreground: Some(color(27)),
            selected_disabled_foreground: Some(color(28)),
            today_foreground: Some(color(29)),
            blackout_foreground: Some(color(30)),
            today_blackout_foreground: Some(color(31)),
            ..Default::default()
        };
        let normal = ItemVisualState {
            today: false,
            selected: false,
            hovered: false,
            pressed: false,
            out_of_scope: false,
            enabled: true,
        };
        let hover = ItemVisualState {
            hovered: true,
            ..normal
        };
        let press = ItemVisualState {
            pressed: true,
            ..hover
        };
        let disabled = ItemVisualState {
            enabled: false,
            ..normal
        };
        let mut day = CalendarViewDayItem::new(CalendarDate::new(2024, 2, 29));
        let palette = FluentThemeColors::light();
        for (state, bg, border, ink) in [
            (normal, 1, 12, 19),
            (hover, 2, 13, 19),
            (press, 3, 14, 20),
            (disabled, 4, 12, 21),
            (
                ItemVisualState {
                    out_of_scope: true,
                    ..normal
                },
                5,
                12,
                22,
            ),
            (
                ItemVisualState {
                    out_of_scope: true,
                    ..hover
                },
                2,
                13,
                23,
            ),
            (
                ItemVisualState {
                    out_of_scope: true,
                    ..press
                },
                3,
                14,
                24,
            ),
            (
                ItemVisualState {
                    selected: true,
                    ..normal
                },
                1,
                15,
                25,
            ),
            (
                ItemVisualState {
                    selected: true,
                    ..hover
                },
                2,
                16,
                26,
            ),
            (
                ItemVisualState {
                    selected: true,
                    ..press
                },
                3,
                17,
                27,
            ),
            (
                ItemVisualState {
                    selected: true,
                    ..disabled
                },
                4,
                18,
                28,
            ),
            (
                ItemVisualState {
                    today: true,
                    ..normal
                },
                7,
                12,
                29,
            ),
            (
                ItemVisualState {
                    today: true,
                    ..hover
                },
                8,
                13,
                29,
            ),
            (
                ItemVisualState {
                    today: true,
                    ..press
                },
                9,
                14,
                29,
            ),
            (
                ItemVisualState {
                    today: true,
                    ..disabled
                },
                10,
                12,
                21,
            ),
        ] {
            assert_eq!(
                style.colors(&palette, &state, &day),
                (color(bg), color(border), color(ink))
            );
        }
        day.is_blackout = true;
        assert_eq!(
            style.colors(&palette, &disabled, &day),
            (color(6), color(12), color(30))
        );
        let today = ItemVisualState {
            today: true,
            ..disabled
        };
        assert_eq!(
            style.colors(&palette, &today, &day),
            (color(11), color(12), color(31))
        );
        day.foreground = Some(color(32));
        day.background = Some(color(33));
        day.border = Some(color(34));
        assert_eq!(
            style.colors(&palette, &today, &day),
            (color(33), color(34), color(32))
        );
    }
}

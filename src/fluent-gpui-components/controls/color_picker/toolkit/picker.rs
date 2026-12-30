use super::*;
use crate::{
    ComboBox, DropDownButton, Flyout, PopupPlacement, SegmentedItem, segmented, uniform_grid,
};
use std::cell::RefCell;

pub trait ColorPalette {
    fn color_count(&self) -> usize;
    fn shade_count(&self) -> usize;
    fn get_color(&self, color: usize, shade: usize) -> Option<Hsla>;
}
#[derive(Default, Clone, Copy)]
pub struct FluentColorPalette;
impl FluentColorPalette {
    pub const DEFAULT_SHADE_INDEX: usize = 0;
    // Personalization colors, in the Toolkit FluentColorPalette display order.
    const COLORS: [[u32; 8]; 6] = [
        [
            0xffb900, 0xd13438, 0xe3008c, 0x8e8cd8, 0x0099bc, 0x00cc6a, 0x567c73, 0x69797e,
        ],
        [
            0xff8c00, 0xff4343, 0xbf0077, 0x6b69d6, 0x2d7d9a, 0x10893e, 0x486860, 0x4a5459,
        ],
        [
            0xf7630c, 0xe74856, 0xc239b3, 0x8764b8, 0x00b7c3, 0x7a7574, 0x498205, 0x647c64,
        ],
        [
            0xca5010, 0xe81123, 0x9a0089, 0x744da9, 0x038387, 0x5d5a58, 0x107c10, 0x525e54,
        ],
        [
            0xda3b01, 0xea005e, 0x0078d4, 0xb146c2, 0x00b294, 0x68768a, 0x767676, 0x847545,
        ],
        [
            0xef6950, 0xc30052, 0x0063b1, 0x881798, 0x018574, 0x515c6b, 0x4c4a48, 0x7e735f,
        ],
    ];
}
impl ColorPalette for FluentColorPalette {
    fn color_count(&self) -> usize {
        Self::COLORS.len()
    }
    fn shade_count(&self) -> usize {
        Self::COLORS[0].len()
    }
    fn get_color(&self, color: usize, shade: usize) -> Option<Hsla> {
        Some(gpui::rgb(*Self::COLORS.get(color)?.get(shade)?).into())
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum ColorPickerPanel {
    #[default]
    Spectrum,
    Palette,
    Channels,
}

#[derive(IntoElement)]
pub struct ColorPicker {
    palette: Option<Vec<Hsla>>,
    columns: usize,
    palette_visible: bool,
    accents: bool,
    panel: Option<ColorPickerPanel>,
    panel_changed: Option<UiEvent<ColorPickerPanel>>,
    id: ElementId,
    color: Hsla,
    limits: Limits,
    shape: ColorSpectrumShape,
    pair: ColorSpectrumComponents,
    on_change: Option<ColorCallback>,
    changed: Option<ColorChanged>,
    alpha_enabled: bool,
    color_spectrum_visible: bool,
    color_preview_visible: bool,
    color_slider_visible: bool,
    alpha_slider_visible: bool,
    color_channel_text_input_visible: bool,
    alpha_text_input_visible: bool,
    hex_input_visible: bool,
    enabled: bool,
    hsv_channels: bool,
}
impl ColorPicker {
    pub fn new(id: impl Into<ElementId>, color: Hsla) -> Self {
        Self {
            palette: None,
            columns: 6,
            palette_visible: true,
            accents: true,
            panel: None,
            panel_changed: None,
            id: id.into(),
            color,
            limits: Limits::default(),
            shape: Default::default(),
            pair: Default::default(),
            on_change: None,
            changed: None,
            alpha_enabled: false,
            color_spectrum_visible: true,
            color_preview_visible: true,
            color_slider_visible: true,
            alpha_slider_visible: true,
            color_channel_text_input_visible: true,
            alpha_text_input_visible: true,
            hex_input_visible: true,
            enabled: true,
            hsv_channels: false,
        }
    }
}
pub fn color_picker(id: impl Into<ElementId>, color: impl Into<Hsla>) -> ColorPicker {
    ColorPicker::new(id, color.into())
}
impl ColorPicker {
    pub fn on_change(mut self, f: impl Fn(Hsla, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
    pub fn on_color_changed(
        mut self,
        f: impl Fn(Hsla, Hsla, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn color_spectrum_shape(mut self, shape: ColorSpectrumShape) -> Self {
        self.shape = shape;
        self
    }
    pub fn color_spectrum_components(mut self, pair: ColorSpectrumComponents) -> Self {
        self.pair = pair;
        self
    }
    pub fn constrained_color(&self, c: Hsla) -> Hsla {
        self.limits.clamp(c)
    }
    pub fn show_alpha(self, show: bool) -> Self {
        self.alpha_enabled(show).alpha_slider_visible(show)
    }
    pub fn alpha_enabled(mut self, value: bool) -> Self {
        self.alpha_enabled = value;
        self
    }
    pub fn color_spectrum_visible(mut self, value: bool) -> Self {
        self.color_spectrum_visible = value;
        self
    }
    pub fn color_preview_visible(mut self, value: bool) -> Self {
        self.color_preview_visible = value;
        self
    }
    pub fn color_slider_visible(mut self, value: bool) -> Self {
        self.color_slider_visible = value;
        self
    }
    pub fn alpha_slider_visible(mut self, value: bool) -> Self {
        self.alpha_slider_visible = value;
        self
    }
    pub fn color_channel_text_input_visible(mut self, value: bool) -> Self {
        self.color_channel_text_input_visible = value;
        self
    }
    pub fn alpha_text_input_visible(mut self, value: bool) -> Self {
        self.alpha_text_input_visible = value;
        self
    }
    pub fn hex_input_visible(mut self, value: bool) -> Self {
        self.hex_input_visible = value;
        self
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.enabled = value;
        self
    }
    pub fn hsv_channels(mut self, value: bool) -> Self {
        self.hsv_channels = value;
        self
    }
    pub fn min_hue(mut self, value: i32) -> Self {
        let value = value.clamp(0, 359) as f32;
        self.limits.lo[0] = value;
        self.limits.hi[0] = self.limits.hi[0].max(value);
        self
    }
    pub fn max_hue(mut self, value: i32) -> Self {
        let value = value.clamp(0, 359) as f32;
        self.limits.hi[0] = value;
        self.limits.lo[0] = self.limits.lo[0].min(value);
        self
    }
    pub fn min_saturation(mut self, value: i32) -> Self {
        let value = value.clamp(0, 100) as f32;
        self.limits.lo[1] = value;
        self.limits.hi[1] = self.limits.hi[1].max(value);
        self
    }
    pub fn max_saturation(mut self, value: i32) -> Self {
        let value = value.clamp(0, 100) as f32;
        self.limits.hi[1] = value;
        self.limits.lo[1] = self.limits.lo[1].min(value);
        self
    }
    pub fn min_value(mut self, value: i32) -> Self {
        let value = value.clamp(0, 100) as f32;
        self.limits.lo[2] = value;
        self.limits.hi[2] = self.limits.hi[2].max(value);
        self
    }
    pub fn max_value(mut self, value: i32) -> Self {
        let value = value.clamp(0, 100) as f32;
        self.limits.hi[2] = value;
        self.limits.lo[2] = self.limits.lo[2].min(value);
        self
    }

    pub fn custom_palette_colors(mut self, colors: impl IntoIterator<Item = Hsla>) -> Self {
        self.palette = Some(colors.into_iter().collect());
        self
    }
    pub fn custom_palette_column_count(mut self, n: usize) -> Self {
        self.columns = n.max(1);
        self
    }
    pub fn custom_palette(mut self, palette: impl ColorPalette) -> Self {
        self.columns = palette.color_count().max(1);
        let mut colors = Vec::new();
        for j in 0..palette.shade_count() {
            for i in 0..palette.color_count() {
                if let Some(color) = palette.get_color(i, j) {
                    colors.push(color)
                }
            }
        }
        self.custom_palette_colors(colors)
    }
    pub fn is_color_palette_visible(mut self, v: bool) -> Self {
        self.palette_visible = v;
        self
    }
    pub fn show_accent_colors(mut self, v: bool) -> Self {
        self.accents = v;
        self
    }
    pub fn panel(mut self, v: ColorPickerPanel) -> Self {
        self.panel = Some(v);
        self
    }
    pub fn on_panel_changed(
        mut self,
        f: impl Fn(ColorPickerPanel, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.panel_changed = Some(Rc::new(f));
        self
    }
}
struct PanelContext {
    key: u64,
    id: String,
    current: Hsla,
    emit: ColorCallback,
}
impl PanelContext {
    fn id(&self, name: &str) -> ElementId {
        ElementId::Name(format!("{}-{name}", self.id).into())
    }
    fn palette(
        &self,
        mut colors: Option<Vec<Hsla>>,
        cols: usize,
        height: f32,
        enabled: bool,
        w: &mut Window,
        cx: &mut App,
    ) -> Div {
        let colors = colors.take().unwrap_or_else(|| {
            (0..8)
                .flat_map(|s| (0..6).map(move |c| FluentColorPalette.get_color(c, s).unwrap()))
                .collect()
        });
        let cols = cols.min(colors.len().max(1));
        let rows = colors.len().div_ceil(cols).max(1);
        let mut grid = uniform_grid().columns(cols).rows(rows).size_full();
        for (i, color) in colors.into_iter().enumerate() {
            let id = self.id(&format!("palette-{i}"));
            let key = anim_key(&id);
            let mut swatch = div()
                .id(id)
                .role(gpui::Role::Button)
                .aria_label(format_color_hex(color, true))
                .size_full()
                .rounded(px(4.))
                .bg(color);
            if enabled {
                let change = self.emit.clone();
                swatch = click_target(swatch, key, w, cx)
                    .hover(|s| {
                        s.border_1()
                            .border_color(cx.fluent_theme().colors.ctrl_stroke_secondary)
                    })
                    .on_click(move |_, w, cx| change(color, w, cx));
            }
            grid = grid.child(div().size_full().p(px(1.)).child(swatch));
        }
        div().w_full().h(px(height)).child(grid)
    }
    fn spectrum(&self, base: &ColorPicker) -> Div {
        let alpha = base.alpha_enabled && base.alpha_slider_visible;
        let axis = base.pair.axes()[2];
        let hsv = HsvColor::from(self.current);
        let width = 344. - 30. * (u8::from(base.color_slider_visible) + u8::from(alpha)) as f32;
        let mut row = div()
            .flex()
            .gap(px(12.))
            .items_center()
            .w_full()
            .h(px(width));
        if base.color_slider_visible {
            let cb = self.emit.clone();
            row = row.child(
                color_picker_slider(self.id("third"))
                    .hsv_color(hsv)
                    .color_representation(ColorRepresentation::Hsva)
                    .color_channel(
                        [
                            ColorChannel::Channel1,
                            ColorChannel::Channel2,
                            ColorChannel::Channel3,
                        ][axis],
                    )
                    .accessible_name(["Hue", "Saturation", "Value"][axis])
                    .orientation(PanelOrientation::Vertical)
                    .height(width)
                    .track_extent(18.)
                    .range(base.limits.lo[axis], base.limits.hi[axis])
                    .value([hsv.h, hsv.s, hsv.v][axis])
                    .enabled(base.enabled)
                    .on_change(move |v, w, cx| {
                        let mut c = hsv;
                        match axis {
                            0 => c.h = v,
                            1 => c.s = v,
                            _ => c.v = v,
                        }
                        cb(c.into(), w, cx)
                    }),
            );
        }
        let change = self.emit.clone();
        row = row.child(
            color_spectrum(self.id("spectrum"), self.current)
                .square(width)
                .shape(base.shape)
                .components(base.pair)
                .limits(base.limits)
                .enabled(base.enabled)
                .on_change(move |c, w, cx| change(c, w, cx)),
        );
        if alpha {
            let (cb, current) = (self.emit.clone(), self.current);
            row = row.child(
                color_picker_slider(self.id("alpha"))
                    .hsv_color(hsv)
                    .color_channel(ColorChannel::Alpha)
                    .orientation(PanelOrientation::Vertical)
                    .height(width)
                    .track_extent(18.)
                    .accessible_name("Alpha")
                    .range(0., 100.)
                    .value(hsv.a * 100.)
                    .enabled(base.enabled)
                    .on_change(move |v, w, cx| {
                        cb(
                            Hsla {
                                a: v / 100.,
                                ..current
                            },
                            w,
                            cx,
                        )
                    }),
            );
        }
        row
    }
    fn channels(&self, base: &ColorPicker, w: &mut Window, cx: &mut App) -> Div {
        let mode = w.use_keyed_state(("picker-model", self.key), cx, |_, _| {
            Cell::new(base.hsv_channels)
        });
        let hsv = mode.read(cx).get();
        let alpha = base.alpha_enabled;
        let current = self.current;
        let mut body = div().flex().flex_col().gap(px(12.)).w_full();
        // WinUI rounds each one-DIP input stroke up independently.
        let scale = w.scale_factor();
        let row_height = 32. + 2. * (scale.ceil() / scale - 1.);
        let mut row = div().flex().gap(px(24.)).items_center().child(
            ComboBox::new(self.id("model"), ["RGB", "HSV"])
                .selected(Some(hsv as usize))
                .width(120.)
                .enabled(base.enabled)
                .on_select(move |i, w, cx| {
                    mode.read(cx).set(i == 1);
                    w.refresh()
                }),
        );
        let fill = cx.fluent_theme().colors.ctrl_alt_fill_secondary;
        let prefix = |s: &'static str| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(25.))
                .h(px(32.))
                .bg(fill)
                .rounded_l(px(4.))
                .child(s)
        };
        if base.hex_input_visible {
            let text = format_color_hex(current, alpha)[1..].to_string();
            let input = w.use_keyed_state(("toolkit-hex", self.key), cx, |_, cx| {
                TextInputState::new(&text, cx)
            });
            let old = w.use_keyed_state(("toolkit-hex-model", self.key), cx, |_, _| {
                RefCell::new(text.clone())
            });
            if *old.read(cx).borrow() != text {
                old.read(cx).replace(text.clone());
                input.update(cx, |s, cx| s.set_text_silent(text.clone(), cx));
            }
            let cb = self.emit.clone();
            row = row.child(
                div().flex().child(prefix("#")).child(
                    TextBox::new(self.id("hex"), input.clone())
                        .width(175.)
                        .enabled(base.enabled)
                        .max_length(if alpha { 8 } else { 6 })
                        .on_submit(move |value, w, cx| {
                            let parsed = parse_color_hex(&value, alpha);
                            let canonical = parsed.map_or_else(
                                || text.clone(),
                                |c| format_color_hex(c, alpha)[1..].to_string(),
                            );
                            input.update(cx, |s, cx| s.set_text_silent(canonical, cx));
                            if let Some(c) = parsed {
                                cb(c, w, cx)
                            }
                        }),
                ),
            );
        }
        body = body.child(row);
        let rgb = Rgba::from(current);
        let c = HsvColor::from(current);
        let fields = if hsv {
            [
                ("H", c.h, 359.),
                ("S", c.s, 100.),
                ("V", c.v, 100.),
                ("A", c.a * 100., 100.),
            ]
        } else {
            [
                ("R", rgb.r * 255., 255.),
                ("G", rgb.g * 255., 255.),
                ("B", rgb.b * 255., 255.),
                ("A", rgb.a * 255., 255.),
            ]
        };
        for (i, (label, value, max)) in fields.into_iter().enumerate() {
            if (i == 3 && (!alpha || !base.alpha_text_input_visible))
                || (i != 3 && !base.color_channel_text_input_visible)
            {
                continue;
            }
            let channel = [
                ColorChannel::Channel1,
                ColorChannel::Channel2,
                ColorChannel::Channel3,
                ColorChannel::Alpha,
            ][i];
            let representation = if hsv {
                ColorRepresentation::Hsva
            } else {
                ColorRepresentation::Rgba
            };
            let cb = self.emit.clone();
            let incr = move |v: f32, w: &mut Window, cx: &mut App| {
                if !v.is_finite() {
                    return;
                }
                let gradient = Gradient {
                    color: c,
                    channel,
                    representation,
                    vivid: false,
                    opaque: false,
                };
                cb(
                    gradient.sample(v / if hsv && i == 0 { 360. } else { max }),
                    w,
                    cx,
                )
            };
            let numeric = incr.clone();
            let input = NumberBox::new(self.id(label), value.round() as f64)
                .width(95.)
                .enabled(base.enabled)
                .range(0., max as f64)
                .on_change(move |v, w, cx| numeric(v as f32, w, cx));
            let slider = color_picker_slider(self.id(&format!("{label}-track")))
                .width(200.)
                .track_extent(24.)
                .enabled(base.enabled)
                .accessible_name(label)
                .hsv_color(c)
                .color_channel(channel)
                .color_representation(representation)
                .range(0., max)
                .value(value.round())
                .on_change(incr);
            body = body.child(
                div()
                    .flex()
                    .h(px(row_height))
                    .gap(px(24.))
                    .items_center()
                    .child(div().flex().child(prefix(label)).child(input))
                    .child(slider),
            );
        }
        body
    }
}

impl RenderOnce for ColorPicker {
    fn render(mut self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        use ColorPickerPanel::*;
        let key = anim_key(&self.id);
        let current = self.constrained_color(self.color);
        let alpha = self.alpha_enabled;
        let (callback, changed, limits, enabled) = (
            self.on_change.take(),
            self.changed.take(),
            self.limits,
            self.enabled,
        );
        let ctx = PanelContext {
            key,
            id: self.id.to_string(),
            current,
            emit: Rc::new(move |mut color, w, cx| {
                if !enabled {
                    return;
                }
                if !alpha {
                    color.a = 1.
                }
                let color = limits.clamp(color);
                if format_color_hex(current, true) == format_color_hex(color, true) {
                    return;
                }
                if let Some(f) = &callback {
                    f(color, w, cx)
                }
                if let Some(f) = &changed {
                    f(current, color, w, cx)
                }
            }),
        };
        let mut panels = Vec::new();
        if self.color_spectrum_visible {
            panels.push(Spectrum)
        }
        if self.palette_visible {
            panels.push(Palette)
        }
        if self.color_channel_text_input_visible
            || self.hex_input_visible
            || alpha && self.alpha_text_input_visible
        {
            panels.push(Channels)
        }
        let state = w.use_keyed_state(("picker-page", key), cx, |_, _| Cell::new(Spectrum));
        let active = self.panel.unwrap_or(state.read(cx).get());
        let index = panels.iter().position(|p| *p == active).unwrap_or(0);
        let active = panels.get(index).copied();
        let mut root = div()
            .w(px(360.))
            .h(px(472.))
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .overflow_hidden();
        let mut height = 456.;
        if self.color_preview_visible {
            height -= 44.;
            let cb = ctx.emit.clone();
            let mut preview = color_previewer(ctx.id("preview"))
                .hsv_color(current.into())
                .show_accent_colors(self.accents);
            if enabled {
                preview =
                    preview.on_color_change_requested(move |color, w, cx| cb(color.into(), w, cx))
            }
            root = root.child(preview);
        }
        if panels.len() > 1 {
            height -= 44.;
            let panel_changed = self.panel_changed.take();
            let items = panels
                .iter()
                .map(|p| match p {
                    Spectrum => SegmentedItem::icon_only("color_line", "Spectrum"),
                    Palette => SegmentedItem::icon_only("color", "Palette"),
                    Channels => SegmentedItem::icon_only("options", "Channels"),
                })
                .collect();
            root = root.child(
                segmented(ctx.id("tabs"), items)
                    .item_width((345. - panels.len() as f32) / panels.len() as f32)
                    .enabled(enabled)
                    .selected(index)
                    .on_select(move |indices, w, cx| {
                        if let Some(&p) = indices.first().and_then(|&i| panels.get(i)) {
                            state.read(cx).set(p);
                            if let Some(changed) = &panel_changed {
                                changed(p, w, cx)
                            }
                            w.refresh()
                        }
                    }),
            );
        }
        match active {
            Some(Spectrum) => root.child(ctx.spectrum(&self)),
            Some(Palette) => {
                root.child(ctx.palette(self.palette, self.columns, height, enabled, w, cx))
            }
            Some(Channels) => root.child(ctx.channels(&self, w, cx)),
            None => root,
        }
    }
}

#[derive(IntoElement)]
pub struct ColorPickerButton {
    id: ElementId,
    picker: ColorPicker,
    width: f32,
    flyout_style: Option<Box<dyn FnOnce(Flyout) -> Flyout>>,
}
pub fn color_picker_button(
    id: impl Into<ElementId>,
    selected_color: impl Into<Hsla>,
) -> ColorPickerButton {
    let id = id.into();
    ColorPickerButton {
        picker: color_picker(format!("{id}-picker"), selected_color),
        id,
        width: 63.,
        flyout_style: None,
    }
}
impl ColorPickerButton {
    pub fn selected_color(mut self, color: impl Into<Hsla>) -> Self {
        self.picker.color = color.into();
        self
    }
    pub fn color_picker(&self) -> &ColorPicker {
        &self.picker
    }
    pub fn color_picker_style(mut self, style: impl FnOnce(ColorPicker) -> ColorPicker) -> Self {
        self.picker = style(self.picker);
        self
    }
    pub fn flyout_presenter_style(
        mut self,
        style: impl FnOnce(Flyout) -> Flyout + 'static,
    ) -> Self {
        self.flyout_style = Some(Box::new(style));
        self
    }
    pub fn on_change(mut self, f: impl Fn(Hsla, &mut Window, &mut App) + 'static) -> Self {
        self.picker = self.picker.on_change(f);
        self
    }
    pub fn width(mut self, v: f32) -> Self {
        self.width = v.max(63.);
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.picker = self.picker.enabled(v);
        self
    }
}
impl RenderOnce for ColorPickerButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.picker.color;
        let enabled = self.picker.enabled;
        let preview = div()
            .relative()
            .w(px(self.width - 32.))
            .h(px(24.))
            .border_1()
            .border_color(cx.fluent_theme().colors.ctrl_stroke_default)
            .rounded(px(2.))
            .overflow_hidden()
            .child(checker())
            .child(div().size_full().bg(color));
        let mut popup = Flyout::new(format!("{}-flyout", self.id), self.picker)
            .padding(0.)
            .size(362., 474.)
            .placement(PopupPlacement::BottomEdgeLeft);
        if let Some(style) = self.flyout_style {
            popup = style(popup)
        }
        DropDownButton::new(
            self.id,
            format!("Choose color {}", format_color_hex(color, true)),
        )
        .color_preview(self.width)
        .content(preview)
        .enabled(enabled)
        .flyout(popup)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn palette_order_and_bounds() {
        let p = FluentColorPalette;
        assert_eq!((p.color_count(), p.shade_count()), (6, 8));
        assert_eq!(
            format_color_hex(p.get_color(4, 2).unwrap(), false),
            "#0078D4"
        );
        assert!(p.get_color(6, 0).is_none() && p.get_color(0, 8).is_none());
    }
}

use gpui::{
    App, Corners, Edges, FontWeight, Hsla, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, Window, div, px,
};

use crate::controls::primitives::inner_border_surface_layer;
use crate::icon::font_icon;
use crate::theme::{ActiveFluentTheme, metrics, rgb_bytes};

/// WinUI 3 `PersonPicture` circular avatar control.
#[derive(IntoElement)]
pub struct PersonPicture {
    display_name: SharedString,
    initials: Option<SharedString>,
    size: f32,
    badge_number: Option<i32>,
    badge_icon: Option<SharedString>,
    accent: Option<Hsla>,
}

impl PersonPicture {
    pub fn new(display_name: impl Into<SharedString>) -> Self {
        Self {
            display_name: display_name.into(),
            initials: None,
            size: 48.0,
            badge_number: None,
            badge_icon: None,
            accent: None,
        }
    }

    pub fn initials(mut self, initials: impl Into<SharedString>) -> Self {
        self.initials = Some(initials.into());
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn badge_number(mut self, n: i32) -> Self {
        self.badge_number = Some(n);
        self
    }

    pub fn badge_icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.badge_icon = Some(icon.into());
        self
    }

    pub fn accent(mut self, color: Hsla) -> Self {
        self.accent = Some(color);
        self
    }

    fn compute_initials(&self) -> String {
        if let Some(ref custom) = self.initials {
            return custom.to_string();
        }
        let mut parts = self.display_name.split_whitespace();
        let first = parts.next().and_then(|w| w.chars().next());
        let last = parts.last().and_then(|w| w.chars().next());
        match (first, last) {
            (Some(a), Some(b)) => format!("{}{}", a.to_uppercase(), b.to_uppercase()),
            (Some(a), None) => a.to_uppercase().to_string(),
            _ => String::new(),
        }
    }

    fn deterministic_color(&self) -> Hsla {
        if let Some(c) = self.accent {
            return c;
        }
        const PALETTE: [(u8, u8, u8); 8] = [
            (0x00, 0x78, 0xD4),
            (0x03, 0x83, 0x87),
            (0x49, 0x82, 0x05),
            (0x88, 0x17, 0x98),
            (0xC2, 0x39, 0xB3),
            (0xDA, 0x3B, 0x01),
            (0x00, 0x5A, 0x9E),
            (0x74, 0x4D, 0xA9),
        ];
        let hash: usize = self.display_name.bytes().fold(0usize, |acc, b| {
            acc.wrapping_mul(31).wrapping_add(b as usize)
        });
        let (r, g, b) = PALETTE[hash % PALETTE.len()];
        rgb_bytes(r, g, b)
    }
}

impl RenderOnce for PersonPicture {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let initials = self.compute_initials();
        let bg = self.deterministic_color();
        let fg = rgb_bytes(255, 255, 255);
        let font_sz = (self.size * 0.36).clamp(11.0, 36.0);

        let mut root = div()
            .relative()
            .size(px(self.size))
            .rounded_full()
            .bg(bg)
            .border_1()
            .border_color(colors.ctrl_stroke_default)
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0();

        if initials.is_empty() {
            root = root.child(font_icon("People").size(self.size * 0.44).color(fg));
        } else {
            root = root.child(
                div()
                    .text_size(px(font_sz))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(fg)
                    .child(initials),
            );
        }

        if let Some(n) = self.badge_number {
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(-2.0))
                    .right(px(-2.0))
                    .min_w(px(18.0))
                    .h(px(18.0))
                    .px(px(4.0))
                    .rounded_full()
                    .bg(colors.accent_default)
                    .border_1()
                    .border_color(colors.solid_background)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_on_accent_primary)
                    .child(n.to_string()),
            );
        } else if let Some(icon) = self.badge_icon {
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(-2.0))
                    .right(px(-2.0))
                    .size(px(18.0))
                    .rounded_full()
                    .bg(colors.info_success.icon_bg)
                    .border_1()
                    .border_color(colors.solid_background)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        font_icon(icon)
                            .size(10.0)
                            .color(colors.info_success.icon_fg),
                    ),
            );
        }

        root
    }
}

pub fn person_picture(display_name: impl Into<SharedString>) -> PersonPicture {
    PersonPicture::new(display_name)
}

/// Image stretch mode matching `oxent::ImageStretch`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageStretch {
    None,
    Fill,
    #[default]
    Uniform,
    UniformToFill,
}

impl ImageStretch {
    pub fn label(self) -> &'static str {
        match self {
            ImageStretch::None => "None",
            ImageStretch::Fill => "Fill",
            ImageStretch::Uniform => "Uniform",
            ImageStretch::UniformToFill => "UniformToFill",
        }
    }
}

/// Pure-Rust Fluent Image surface frame (supports stretch previews and procedural/asset imagery).
#[derive(IntoElement)]
pub struct FluentImage {
    width: f32,
    height: f32,
    stretch: ImageStretch,
    caption: SharedString,
    accent_a: Hsla,
    accent_b: Hsla,
}

impl FluentImage {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            width,
            height,
            stretch: ImageStretch::Uniform,
            caption: SharedString::default(),
            accent_a: rgb_bytes(0x00, 0x78, 0xD4),
            accent_b: rgb_bytes(0x60, 0xCD, 0xFF),
        }
    }

    pub fn stretch(mut self, stretch: ImageStretch) -> Self {
        self.stretch = stretch;
        self
    }

    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = caption.into();
        self
    }

    pub fn palette(mut self, a: Hsla, b: Hsla) -> Self {
        self.accent_a = a;
        self.accent_b = b;
        self
    }
}

impl RenderOnce for FluentImage {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let (inner_w, inner_h) = match self.stretch {
            ImageStretch::None => (88.0, 64.0),
            ImageStretch::Fill => (self.width, self.height),
            ImageStretch::Uniform => {
                let scale = (self.width / 160.0).min(self.height / 100.0);
                (160.0 * scale, 100.0 * scale)
            }
            ImageStretch::UniformToFill => {
                let scale = (self.width / 160.0).max(self.height / 100.0);
                (160.0 * scale, 100.0 * scale)
            }
        };

        div()
            .w(px(self.width))
            .h(px(self.height))
            .rounded(px(metrics::CARD_CORNER_RADIUS))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .relative()
            .child(inner_border_surface_layer(
                colors.layer_alt,
                colors.card_stroke_default,
                Corners::all(px(metrics::CARD_CORNER_RADIUS)),
                Edges::all(true),
            ))
            .child(
                div()
                    .w(px(inner_w))
                    .h(px(inner_h))
                    .rounded(px(4.0))
                    .bg(self.accent_a)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .size(px(36.0))
                            .rounded_full()
                            .bg(self.accent_b)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                font_icon("SlideShow")
                                    .size(18.0)
                                    .color(rgb_bytes(255, 255, 255)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb_bytes(255, 255, 255))
                            .child(if self.caption.is_empty() {
                                SharedString::from(self.stretch.label())
                            } else {
                                self.caption
                            }),
                    ),
            )
    }
}

pub fn fluent_image(width: f32, height: f32) -> FluentImage {
    FluentImage::new(width, height)
}

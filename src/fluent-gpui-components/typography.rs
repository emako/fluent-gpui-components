use gpui::{
    App, FontWeight, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window,
    div, px,
};

use crate::theme::ActiveFluentTheme;

/// Default Fluent Design UI font family on Windows 11.
///
/// DirectWrite only exposes the weight/stretch/style family names of Segoe UI Variable
/// (`Text`, `Display`, `Small`). The bare typographic name falls back to Segoe UI Regular
/// and ignores every requested weight.
pub const UI_FONT_FAMILY: &str = "Segoe UI Variable Text";

/// WinUI 3 Type Ramp matching `vendor/oxent/oxent/examples/gallery/pages/typography.rs`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TypeStyle {
    Caption,
    #[default]
    Body,
    BodyStrong,
    BodyLarge,
    Subtitle,
    Title,
    TitleLarge,
    Display,
}

impl TypeStyle {
    pub fn font_size(self) -> f32 {
        match self {
            TypeStyle::Caption => 12.0,
            TypeStyle::Body => 14.0,
            TypeStyle::BodyStrong => 14.0,
            TypeStyle::BodyLarge => 18.0,
            TypeStyle::Subtitle => 20.0,
            TypeStyle::Title => 28.0,
            TypeStyle::TitleLarge => 40.0,
            TypeStyle::Display => 68.0,
        }
    }

    pub fn line_height(self) -> f32 {
        match self {
            TypeStyle::Caption => 16.0,
            TypeStyle::Body => 20.0,
            TypeStyle::BodyStrong => 20.0,
            TypeStyle::BodyLarge => 24.0,
            TypeStyle::Subtitle => 28.0,
            TypeStyle::Title => 36.0,
            TypeStyle::TitleLarge => 52.0,
            TypeStyle::Display => 92.0,
        }
    }

    pub fn font_weight(self) -> FontWeight {
        match self {
            TypeStyle::Caption | TypeStyle::Body | TypeStyle::BodyLarge => FontWeight::NORMAL,
            TypeStyle::BodyStrong
            | TypeStyle::Subtitle
            | TypeStyle::Title
            | TypeStyle::TitleLarge
            | TypeStyle::Display => FontWeight::SEMIBOLD,
        }
    }
}

/// Text element styled with WinUI 3 Fluent Design typography tokens.
#[derive(IntoElement)]
pub struct FluentText {
    text: SharedString,
    style: TypeStyle,
    font_size: Option<f32>,
    font_weight: Option<FontWeight>,
    font_family: Option<SharedString>,
    color: Option<Hsla>,
    secondary: bool,
    truncate: bool,
}

impl FluentText {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            style: TypeStyle::Body,
            font_size: None,
            font_weight: None,
            font_family: None,
            color: None,
            secondary: false,
            truncate: false,
        }
    }

    pub fn style(mut self, style: TypeStyle) -> Self {
        self.style = style;
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
    }

    pub fn weight(mut self, weight: FontWeight) -> Self {
        self.font_weight = Some(weight);
        self
    }

    pub fn font_family(mut self, family: impl Into<SharedString>) -> Self {
        self.font_family = Some(family.into());
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    pub fn secondary(mut self) -> Self {
        self.secondary = true;
        self
    }

    pub fn truncate(mut self) -> Self {
        self.truncate = true;
        self
    }
}

impl RenderOnce for FluentText {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = &cx.fluent_theme().colors;
        let size = self.font_size.unwrap_or_else(|| self.style.font_size());
        let line_h = if self.font_size.is_some() {
            (size * 1.4).round()
        } else {
            self.style.line_height()
        };
        let weight = self.font_weight.unwrap_or_else(|| self.style.font_weight());
        let color = self.color.unwrap_or(if self.secondary {
            colors.text_secondary
        } else {
            colors.text_primary
        });

        let mut el = div()
            .text_size(px(size))
            .line_height(px(line_h))
            .font_weight(weight)
            .text_color(color);

        if let Some(family) = self.font_family {
            el = el.font_family(family);
        }
        if self.truncate {
            el = el.overflow_hidden().whitespace_nowrap().text_ellipsis();
        }
        el.child(self.text)
    }
}

pub fn fluent_text(text: impl Into<SharedString>) -> FluentText {
    FluentText::new(text)
}

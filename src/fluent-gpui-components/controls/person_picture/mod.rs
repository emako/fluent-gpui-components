use gpui::{
    App, Corners, Edges, FontWeight, Hsla, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, Window, canvas, div, px,
};

use crate::controls::image::store::{FluentImageSource, FluentImageStore};
use crate::controls::image::{DisplayRequest, ImageStretch, NineGrid, paint_decoded_image};
use crate::controls::primitives::inner_border_surface_layer;
use crate::icon::font_icon;
use crate::theme::{ActiveFluentTheme, rgb_bytes};

/// Host-supplied contact data. No contact database access is required.
#[derive(Clone, Debug, Default)]
pub struct PersonContact {
    pub display_name: SharedString,
    pub small_image: Option<FluentImageSource>,
    pub large_image: Option<FluentImageSource>,
}

/// Exact constants from `vendor/fluxent/src/controls/data/flux_person_picture_data.h`.
pub const PERSON_PICTURE_DEFAULT_SIZE: f32 = 96.0;
pub const PERSON_PICTURE_INITIALS_RATIO: f32 = 0.42;
pub const PERSON_PICTURE_BADGE_RATIO: f32 = 0.5;
pub const PERSON_PICTURE_BADGE_FONT_RATIO: f32 = 0.6;

/// WinUI 3 `PersonPicture` circular avatar control, refactored 1:1 from
/// `vendor/fluxent/src/controls/behavior/flux_person_picture.c` and
/// `vendor/fluxent/src/controls/draw/flux_person_picture_record.c`.
#[derive(IntoElement)]
pub struct PersonPicture {
    contact: Option<PersonContact>,
    prefer_small: bool,
    display_name: SharedString,
    initials: Option<SharedString>,
    size: f32,
    image: Option<FluentImageSource>,
    is_group: bool,
    badge_number: i32,
    badge_glyph: Option<SharedString>,
    badge_image: Option<FluentImageSource>,
    badge_text: Option<SharedString>,
    accent: Option<Hsla>,
}

impl PersonPicture {
    pub fn new(display_name: impl Into<SharedString>) -> Self {
        Self {
            contact: None,
            prefer_small: false,
            display_name: display_name.into(),
            initials: None,
            size: PERSON_PICTURE_DEFAULT_SIZE,
            image: None,
            is_group: false,
            badge_number: 0,
            badge_glyph: None,
            badge_image: None,
            badge_text: None,
            accent: None,
        }
    }

    pub fn contact(mut self, contact: PersonContact) -> Self {
        if self.display_name.is_empty() {
            self.display_name = contact.display_name.clone();
        }
        self.contact = Some(contact);
        self
    }
    pub fn prefer_small_image(mut self, prefer: bool) -> Self {
        self.prefer_small = prefer;
        self
    }
    pub fn template_settings(&self) -> PersonPictureTemplateSettings {
        PersonPictureTemplateSettings {
            actual_initials: if self.is_group {
                String::new()
            } else {
                self.resolve_initials()
            },
            image_source: if self.is_group {
                None
            } else {
                self.profile_image().cloned()
            },
        }
    }
    pub fn profile_image(&self) -> Option<&FluentImageSource> {
        self.image.as_ref().or_else(|| {
            let c = self.contact.as_ref()?;
            if self.prefer_small {
                c.small_image.as_ref().or(c.large_image.as_ref())
            } else {
                c.large_image.as_ref().or(c.small_image.as_ref())
            }
        })
    }
    pub fn display_name(mut self, name: impl Into<SharedString>) -> Self {
        self.display_name = name.into();
        self
    }

    pub fn initials(mut self, initials: impl Into<SharedString>) -> Self {
        let s = initials.into();
        self.initials = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = if size > 0.0 {
            size
        } else {
            PERSON_PICTURE_DEFAULT_SIZE
        };
        self
    }

    pub fn image(mut self, source: impl Into<FluentImageSource>) -> Self {
        self.image = Some(source.into());
        self
    }

    pub fn is_group(mut self, is_group: bool) -> Self {
        self.is_group = is_group;
        self
    }

    pub fn group(mut self, is_group: bool) -> Self {
        self.is_group = is_group;
        self
    }

    pub fn badge_number(mut self, n: i32) -> Self {
        self.badge_number = n;
        self
    }

    pub fn badge_glyph(mut self, icon: impl Into<SharedString>) -> Self {
        let s = icon.into();
        self.badge_glyph = if s.is_empty() { None } else { Some(s) };
        self
    }

    /// Alias for [`Self::badge_glyph`].
    pub fn badge_icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.badge_glyph = {
            let s = icon.into();
            if s.is_empty() { None } else { Some(s) }
        };
        self
    }

    pub fn badge_image(mut self, source: impl Into<FluentImageSource>) -> Self {
        self.badge_image = Some(source.into());
        self
    }

    pub fn badge_text(mut self, text: impl Into<SharedString>) -> Self {
        let s = text.into();
        self.badge_text = if s.is_empty() { None } else { Some(s) };
        self
    }

    pub fn accent(mut self, color: Hsla) -> Self {
        self.accent = Some(color);
        self
    }

    /// Exact port of `pp_resolve_initials` (`flux_person_picture.c:62-78`).
    pub fn resolve_initials(&self) -> String {
        resolve_person_initials(self.initials.as_deref(), self.display_name.as_ref())
    }

    /// Exact port of `flux_avatar_uia_name` (`flux_person_picture.c:193-200`).
    pub fn accessible_name(&self) -> String {
        let who = if self.is_group {
            "Group"
        } else if !self.display_name.is_empty() {
            self.display_name.as_ref()
        } else if let Some(ref init) = self.initials {
            init.as_ref()
        } else {
            "Person"
        };
        let badge_unit = if let Some(ref txt) = self.badge_text {
            txt.as_ref()
        } else if self.badge_number <= 0 {
            "icon"
        } else if self.badge_number == 1 {
            "item"
        } else {
            "items"
        };
        if self.badge_number > 0 {
            format!("{who}, {} {badge_unit}", self.badge_number)
        } else if self.badge_glyph.is_some() || self.badge_image.is_some() {
            format!("{who}, {badge_unit}")
        } else {
            who.to_string()
        }
    }
}

/// Exact port of `pp_resolve_initials` (`flux_person_picture.c:32-78`).
pub fn resolve_person_initials(initials: Option<&str>, display_name: &str) -> String {
    if let Some(custom) = initials {
        if !custom.is_empty() {
            return custom.chars().take(11).collect();
        }
    }
    let mut parts = display_name.split_whitespace();
    let Some(first_word) = parts.next() else {
        return String::new();
    };
    let last_word = parts.last();
    let mut out = String::new();
    if let Some(ch) = first_word.chars().next() {
        out.push(if ch.is_ascii_lowercase() {
            ch.to_ascii_uppercase()
        } else {
            ch
        });
    }
    if let Some(lw) = last_word {
        if let Some(ch) = lw.chars().next() {
            out.push(if ch.is_ascii_lowercase() {
                ch.to_ascii_uppercase()
            } else {
                ch
            });
        }
    }
    out
}

impl RenderOnce for PersonPicture {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.fluent_theme().colors.clone();
        let d = self.size;
        let radius = d * 0.5;
        let fill = self.accent.unwrap_or(colors.ctrl_alt_fill_quarternary);
        let ink = if self.accent.is_some() {
            rgb_bytes(255, 255, 255)
        } else {
            colors.text_primary
        };

        // Load profile image if not in group mode (`flux_person_picture_record.c:93`).
        let profile_photo = if !self.is_group {
            self.profile_image()
                .and_then(|src| {
                    FluentImageStore::request_for_display(
                        src,
                        DisplayRequest::avatar(d, window.scale_factor()),
                        window,
                        cx,
                    )
                })
                .and_then(|(nat, payload, _)| match (nat, payload) {
                    (Some((nw, nh)), Some(p)) if nw > 0.0 && nh > 0.0 => Some((nw, nh, p)),
                    _ => None,
                })
        } else {
            None
        };

        let mut root = div()
            .relative()
            .size(px(d))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(inner_border_surface_layer(
                fill,
                colors.card_stroke_default,
                Corners::all(px(radius)),
                Edges::all(true),
            ));

        if let Some((nw, nh, payload)) = profile_photo {
            root = root.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        paint_decoded_image(
                            &payload,
                            nw,
                            nh,
                            bounds,
                            ImageStretch::UniformToFill,
                            NineGrid::default(),
                            Corners::all(px(radius)),
                            0,
                            None,
                            window,
                            cx,
                        );
                    },
                )
                .absolute()
                .inset_0(),
            );
        } else {
            let initials = self.resolve_initials();
            let font_sz = (d * PERSON_PICTURE_INITIALS_RATIO).max(1.0);
            if !self.is_group && !initials.is_empty() {
                root = root.child(
                    div()
                        .text_size(px(font_sz))
                        .line_height(px(font_sz * 1.15))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink)
                        .child(initials),
                );
            } else {
                // `FLUX_PP_GLYPH_GROUP = 0xe716` ("People"), `FLUX_PP_GLYPH_CONTACT = 0xe77b` ("person").
                let glyph = if self.is_group { "People" } else { "person" };
                root = root.child(font_icon(glyph).size(font_sz).color(ink));
            }
        }

        // Badge (`person_rec_badge` in `flux_person_picture_record.c:52-75`):
        // Positioned at top-right: `{x: box.x + box.w - plate + 4.0, y: box.y - 4.0, w: plate, h: plate}`.
        let has_glyph = self.badge_glyph.as_deref().is_some_and(|g| !g.is_empty());
        let show_badge = self.badge_image.is_some()
            || self.badge_number > 0
            || (self.badge_number == 0 && has_glyph);

        if show_badge {
            let plate = d * PERSON_PICTURE_BADGE_RATIO;
            let plate_r = plate * 0.5;
            let badge_font = (plate * PERSON_PICTURE_BADGE_FONT_RATIO).max(1.0);
            let badge_bg = colors.accent_default;
            let badge_fg = colors.text_on_accent_primary;

            let badge_photo = self
                .badge_image
                .as_ref()
                .and_then(|src| {
                    FluentImageStore::request_for_display(
                        src,
                        DisplayRequest::avatar(plate, window.scale_factor()),
                        window,
                        cx,
                    )
                })
                .and_then(|(nat, payload, _)| match (nat, payload) {
                    (Some((nw, nh)), Some(p)) if nw > 0.0 && nh > 0.0 => Some((nw, nh, p)),
                    _ => None,
                });

            let mut badge = div()
                .absolute()
                .top(px(-4.0))
                .right(px(-4.0))
                .size(px(plate))
                .rounded_full()
                .bg(badge_bg)
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden();

            if let Some((nw, nh, payload)) = badge_photo {
                badge = badge.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, cx| {
                            paint_decoded_image(
                                &payload,
                                nw,
                                nh,
                                bounds,
                                ImageStretch::UniformToFill,
                                NineGrid::default(),
                                Corners::all(px(plate_r)),
                                0,
                                None,
                                window,
                                cx,
                            );
                        },
                    )
                    .size_full(),
                );
            } else if self.badge_image.is_none() {
                if self.badge_number > 0 {
                    let label = if self.badge_number > 99 {
                        "99+".to_string()
                    } else {
                        self.badge_number.to_string()
                    };
                    badge = badge.child(
                        div()
                            .text_size(px(badge_font))
                            .line_height(px(badge_font))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(badge_fg)
                            .child(label),
                    );
                } else if let Some(glyph) = self.badge_glyph {
                    badge = badge.child(
                        font_icon(glyph)
                            .size(badge_font / crate::icon::ICON_OPTICAL_SCALE)
                            .color(badge_fg),
                    );
                }
            }

            root = root.child(badge);
        }

        root
    }
}

/// Construct a [`PersonPicture`] with an optional display name (`""` for placeholder).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonPictureTemplateSettings {
    pub actual_initials: String,
    pub image_source: Option<FluentImageSource>,
}

pub fn person_picture(display_name: impl Into<SharedString>) -> PersonPicture {
    PersonPicture::new(display_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_follow_c_rules() {
        assert_eq!(resolve_person_initials(None, "John Smith"), "JS");
        assert_eq!(resolve_person_initials(None, "ada"), "A");
        assert_eq!(
            resolve_person_initials(None, "  Grace   Brewster  Hopper "),
            "GH"
        );
        assert_eq!(resolve_person_initials(Some("AB"), "John Smith"), "AB");
        assert_eq!(resolve_person_initials(None, ""), "");
    }

    #[test]
    fn uia_name_matches_c_format() {
        let p = person_picture("Ada Lovelace")
            .badge_number(4)
            .badge_text("messages");
        assert_eq!(p.accessible_name(), "Ada Lovelace, 4 messages");

        let g = person_picture("Ignored").group(true);
        assert_eq!(g.accessible_name(), "Group");

        let ph = person_picture("");
        assert_eq!(ph.accessible_name(), "Person");
    }
}

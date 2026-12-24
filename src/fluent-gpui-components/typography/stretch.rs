//! Named width matching for GPUI, whose font descriptor selects a family,
//! weight, and style. Use a real width face so shaping and hit testing agree.
use gpui::{App, Global, SharedString};
use std::{cell::OnceCell, collections::HashMap};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FontStretch {
    UltraCondensed,
    ExtraCondensed,
    Condensed,
    SemiCondensed,
    #[default]
    Normal,
    SemiExpanded,
    Expanded,
    ExtraExpanded,
    UltraExpanded,
}

type Faces = HashMap<String, HashMap<FontStretch, SharedString>>;
#[derive(Default)]
struct WidthFaces {
    overrides: Faces,
    installed: OnceCell<Faces>,
}
impl Global for WidthFaces {}

impl FontStretch {
    /// Invalidate the family's width index after installing additional fonts.
    /// Explicit family registrations survive this operation.
    pub fn refresh(cx: &mut App) {
        if cx.has_global::<WidthFaces>() {
            cx.global_mut::<WidthFaces>().installed.take();
        } else {
            cx.set_global(WidthFaces::default());
        }
    }
    /// Map a font family to an installed condensed or expanded face. Useful
    /// for families whose name does not include a conventional width suffix.
    pub fn register(
        self,
        base: impl Into<SharedString>,
        face: impl Into<SharedString>,
        cx: &mut App,
    ) {
        if !cx.has_global::<WidthFaces>() {
            Self::refresh(cx);
        }
        cx.global_mut::<WidthFaces>()
            .overrides
            .entry(base.into().to_lowercase())
            .or_default()
            .insert(self, face.into());
    }
    /// Choose from installed faces on the requested side of normal. The
    /// original family remains the fallback for unavailable widths.
    pub fn resolve(self, base: SharedString, cx: &App) -> SharedString {
        let Some(data) = cx.try_global::<WidthFaces>() else {
            return base;
        };
        let key = base.to_lowercase();
        let local = data.overrides.get(&key);
        if self == Self::Normal {
            return local.and_then(|f| f.get(&self)).cloned().unwrap_or(base);
        }
        let system = data
            .installed
            .get_or_init(|| family_index(cx.text_system().all_font_names()))
            .get(&key);
        let widths = self.priority();
        widths
            .iter()
            .find_map(|w| {
                local
                    .and_then(|f| f.get(w))
                    .or_else(|| system.and_then(|f| f.get(w)))
            })
            .cloned()
            .unwrap_or(base)
    }
    fn priority(self) -> &'static [Self] {
        use FontStretch::*;
        match self {
            UltraCondensed => &[UltraCondensed, ExtraCondensed, Condensed, SemiCondensed],
            ExtraCondensed => &[ExtraCondensed, UltraCondensed, Condensed, SemiCondensed],
            Condensed => &[Condensed, ExtraCondensed, UltraCondensed, SemiCondensed],
            SemiCondensed => &[SemiCondensed, Condensed, ExtraCondensed, UltraCondensed],
            Normal => &[Normal],
            SemiExpanded => &[SemiExpanded, Expanded, ExtraExpanded, UltraExpanded],
            Expanded => &[Expanded, ExtraExpanded, UltraExpanded, SemiExpanded],
            ExtraExpanded => &[ExtraExpanded, UltraExpanded, Expanded, SemiExpanded],
            UltraExpanded => &[UltraExpanded, ExtraExpanded, Expanded, SemiExpanded],
        }
    }
}

fn family_index(names: Vec<String>) -> Faces {
    use FontStretch::*;
    let mut faces = Faces::new();
    for name in names {
        let lower = name.trim().to_lowercase();
        let Some((prefix, word)) = lower.rsplit_once([' ', '-']) else {
            continue;
        };
        let (base, width) = match word {
            "narrow" | "condensed" | "expanded" | "wide" => {
                let narrow = matches!(word, "narrow" | "condensed");
                match prefix.rsplit_once([' ', '-']) {
                    Some((stem, "ultra")) => (
                        stem,
                        if narrow {
                            UltraCondensed
                        } else {
                            UltraExpanded
                        },
                    ),
                    Some((stem, "extra")) => (
                        stem,
                        if narrow {
                            ExtraCondensed
                        } else {
                            ExtraExpanded
                        },
                    ),
                    Some((stem, "semi")) => {
                        (stem, if narrow { SemiCondensed } else { SemiExpanded })
                    }
                    _ => (prefix, if narrow { Condensed } else { Expanded }),
                }
            }
            "ultracondensed" => (prefix, UltraCondensed),
            "extracondensed" => (prefix, ExtraCondensed),
            "semicondensed" => (prefix, SemiCondensed),
            "semiexpanded" => (prefix, SemiExpanded),
            "extraexpanded" => (prefix, ExtraExpanded),
            "ultraexpanded" => (prefix, UltraExpanded),
            _ => continue,
        };
        if !base.is_empty() {
            faces
                .entry(base.to_owned())
                .or_default()
                .entry(width)
                .or_insert_with(|| name.into());
        }
    }
    faces
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installed_width_names_are_matched_on_whole_words() {
        let families = family_index(
            [
                "Example Narrow",
                "Example Semi Condensed",
                "Example ExtraExpanded",
                "Foo-Bar-Wide",
                "Narrowly",
                "Unrelated",
            ]
            .map(str::to_owned)
            .into(),
        );
        assert_eq!(families.len(), 2);
        assert_eq!(
            families["example"][&FontStretch::Condensed].as_ref(),
            "Example Narrow"
        );
        assert_eq!(
            families["example"][&FontStretch::SemiCondensed].as_ref(),
            "Example Semi Condensed"
        );
        assert_eq!(
            families["example"][&FontStretch::ExtraExpanded].as_ref(),
            "Example ExtraExpanded"
        );
        assert_eq!(
            families["foo-bar"][&FontStretch::Expanded].as_ref(),
            "Foo-Bar-Wide"
        );
    }
}

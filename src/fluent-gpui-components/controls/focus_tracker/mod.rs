//! Community Toolkit FocusTracker. GPUI focus handles do not expose XAML
//! names, so applications can supply the metadata when registering a target.
use crate::ActiveFluentTheme;
use gpui::{
    App, Div, FocusHandle, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString,
    StyleRefinement, Styled, Window, div, px,
};

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct FocusDetails {
    pub name: SharedString,
    pub control_type: SharedString,
    pub automation_name: SharedString,
    pub named_parent: SharedString,
}

#[derive(IntoElement)]
pub struct FocusTracker {
    root: Div,
    active: bool,
    targets: Vec<(FocusHandle, FocusDetails)>,
}
pub fn focus_tracker() -> FocusTracker {
    FocusTracker {
        root: div().min_w(px(220.)).p(px(16.)).border_1().rounded(px(8.)),
        active: false,
        targets: Vec::new(),
    }
}
impl FocusTracker {
    pub fn is_active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
    pub fn target(mut self, handle: &FocusHandle, details: FocusDetails) -> Self {
        self.targets.push((handle.clone(), details));
        self
    }
    pub fn focused(&self, w: &Window, cx: &App) -> Option<FocusDetails> {
        if !self.active {
            return None;
        }
        let handle = w.focused(cx)?;
        self.targets
            .iter()
            .find(|(h, _)| h.is_focused(w))
            .or_else(|| {
                self.targets
                    .iter()
                    .rev()
                    .find(|(h, _)| h.contains_focused(w, cx))
            })
            .map(|(_, info)| info.clone())
            .or_else(|| {
                Some(FocusDetails {
                    name: format!("{handle:?}").into(),
                    ..Default::default()
                })
            })
    }
}
impl Styled for FocusTracker {
    fn style(&mut self) -> &mut StyleRefinement {
        self.root.style()
    }
}
impl RenderOnce for FocusTracker {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let details = self.focused(w, cx).unwrap_or_default();
        let c = &cx.fluent_theme().colors;
        let mut panel = self
            .root
            .flex()
            .flex_col()
            .gap(px(2.))
            .bg(c.card_bg_default)
            .border_color(c.card_stroke_default)
            .text_color(c.text_primary)
            .text_size(px(12.))
            .line_height(px(16.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("FocusTracker"),
            );
        for (title, value) in [
            ("Name", details.name),
            ("Type", details.control_type),
            ("Automation.Name", details.automation_name),
            ("Parent with Name", details.named_parent),
        ] {
            panel = panel
                .child(div().mt(px(12.)).text_color(c.text_secondary).child(title))
                .child(
                    div()
                        .text_size(px(14.))
                        .h(px(18.66))
                        .line_height(px(18.66))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.accent_text_primary)
                        .child(value),
                );
        }
        panel
    }
}

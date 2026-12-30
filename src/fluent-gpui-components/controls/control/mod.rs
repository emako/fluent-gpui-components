//! Shared shell for app-defined controls and composed GPUI elements. Style
//! refinements apply to the host. Children may supply their own local styles.
mod behavior;
mod content;
use crate::controls::callbacks::UiAction;
use crate::{FluentAnimator, anim_key};
pub use behavior::*;
pub use content::*;
use gpui::{
    AnyElement, App, ElementId, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Refineable, RenderOnce, SharedString, StatefulInteractiveElement, StyleRefinement, Styled,
    Window, div,
};
use std::{cell::Cell, rc::Rc};

/// Place the visible header outside the interactive field. The description
/// and the popup anchor remain associated with the field in either layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlHeaderPlacement {
    #[default]
    Top,
    Left,
}
impl ControlHeaderPlacement {
    pub(crate) fn wrap(
        self,
        header: Option<AnyElement>,
        field: impl IntoElement,
        spacing: f32,
    ) -> AnyElement {
        let Some(header) = header else {
            return field.into_any_element();
        };
        let root = div().flex();
        match self {
            Self::Top => root.flex_col().gap(gpui::px(spacing)).child(header),
            Self::Left => root
                .items_center()
                .gap(gpui::px(8.))
                .child(div().flex_shrink_0().child(header)),
        }
        .child(field)
        .into_any_element()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlState {
    pub enabled: bool,
    pub pointer_over: bool,
    pub pressed: bool,
    pub focused: bool,
    pub keyboard_focus: bool,
    pub focus_engaged: bool,
    pub pointer_required: bool,
    pub font_stretch: crate::FontStretch,
    pub character_spacing: i32,
}
impl ControlState {
    /// Build a label that inherits the non-CSS typography options of this control.
    pub fn text(self, label: impl Into<SharedString>) -> crate::FluentText {
        crate::fluent_text(label)
            .font_stretch(self.font_stretch)
            .character_spacing(self.character_spacing)
            .disabled(!self.enabled)
    }
    pub fn pointer_state(id: impl Into<ElementId>, cx: &App) -> (bool, bool) {
        crate::controls::interaction::control_hover_press(anim_key(&id.into()), cx)
    }
}
#[derive(Clone, Default)]
pub struct ControlHandle(
    Rc<Cell<ControlState>>,
    crate::TemplateSettingsHandle<gpui::Bounds<gpui::Pixels>>,
);
impl ControlHandle {
    /// Window coordinates of the rendered content root, excluding the
    /// focus ring, outside header and disabled input shield.
    pub fn content_template_root(&self) -> Option<gpui::Bounds<gpui::Pixels>> {
        self.1.get()
    }
    pub fn state(&self) -> ControlState {
        self.0.get()
    }
    pub fn remove_focus_engagement(&self, w: &mut Window) {
        let mut s = self.state();
        s.focus_engaged = false;
        self.0.set(s);
        w.refresh()
    }
}
#[derive(Default)]
struct Styles(std::collections::HashMap<SharedString, StyleRefinement>);
impl gpui::Global for Styles {}

/// A reusable GPUI template. Each render consumes a fresh content element.
/// State and style can change without replacing the template.
#[derive(Clone)]
pub struct ControlTemplate(Rc<dyn Fn(ControlState, AnyElement) -> AnyElement>);
impl ControlTemplate {
    pub fn new<E: IntoElement>(template: impl Fn(ControlState, AnyElement) -> E + 'static) -> Self {
        Self(Rc::new(move |state, child| {
            template(state, child).into_any_element()
        }))
    }
    pub fn apply_template(&self, state: ControlState, content: impl IntoElement) -> AnyElement {
        (self.0)(state, content.into_any_element())
    }
}
type Notify = Rc<dyn Fn(bool, &mut Window, &mut App)>;
#[derive(IntoElement)]
pub struct Control {
    alignment: [Option<ContentAlignment>; 2],
    sizing: BackgroundSizing,
    nav: KeyboardNavigationMode,
    sound: ElementSoundMode,
    requires: RequiresPointer,
    pointer_requested: Option<Notify>,
    transition: Option<(ElementId, ContentTransition)>,
    font_scale: Option<f32>,
    stretch: crate::FontStretch,
    spacing: i32,
    id: ElementId,
    style: StyleRefinement,
    content: Box<dyn FnOnce(ControlState) -> AnyElement>,
    template: Option<ControlTemplate>,
    style_uri: Option<SharedString>,
    enabled: bool,
    tab: Option<isize>,
    engage: bool,
    handle: Option<ControlHandle>,
    name: Option<SharedString>,
    description: Option<SharedString>,
    role: Option<gpui::Role>,
    on_enabled: Option<Notify>,
    on_focus: Option<Notify>,
    on_engagement: Option<Notify>,
    click: Option<UiAction>,
}
impl Control {
    pub fn new(id: impl Into<ElementId>, el: impl IntoElement + 'static) -> Self {
        Self::from_template(id, move |_| el)
    }
    pub fn from_template<E: IntoElement>(
        id: impl Into<ElementId>,
        template: impl FnOnce(ControlState) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            style: Default::default(),
            alignment: [None, None],
            sizing: Default::default(),
            nav: Default::default(),
            sound: Default::default(),
            requires: Default::default(),
            pointer_requested: None,
            transition: None,
            font_scale: None,
            stretch: Default::default(),
            spacing: 0,
            content: Box::new(move |s| template(s).into_any_element()),
            template: None,
            style_uri: None,
            enabled: true,
            tab: None,
            engage: false,
            handle: None,
            name: None,
            description: None,
            role: None,
            on_enabled: None,
            on_focus: None,
            on_engagement: None,
            click: None,
        }
    }
    pub fn template(mut self, template: ControlTemplate) -> Self {
        self.template = Some(template);
        self
    }
    /// Register an application-local style. URIs are opaque keys. No XAML
    /// resource lookup, network request, or filesystem I/O is performed.
    pub fn register_style(uri: impl Into<SharedString>, style: StyleRefinement, cx: &mut App) {
        if !cx.has_global::<Styles>() {
            cx.set_global(Styles::default());
        }
        cx.global_mut::<Styles>().0.insert(uri.into(), style);
        cx.refresh_windows()
    }
    /// Apply the registered style first, then explicit GPUI style refinements.
    pub fn default_style_resource_uri(mut self, uri: impl Into<SharedString>) -> Self {
        self.style_uri = Some(uri.into());
        self
    }
    pub fn content_transition(
        mut self,
        key: impl Into<ElementId>,
        transition: ContentTransition,
    ) -> Self {
        self.transition = Some((key.into(), transition));
        self
    }
    pub fn horizontal_content_alignment(mut self, v: ContentAlignment) -> Self {
        self.alignment[0] = Some(v);
        self
    }
    pub fn vertical_content_alignment(mut self, v: ContentAlignment) -> Self {
        self.alignment[1] = Some(v);
        self
    }
    pub fn background_sizing(mut self, value: BackgroundSizing) -> Self {
        self.sizing = value;
        self
    }
    pub fn element_sound_mode(mut self, mode: ElementSoundMode) -> Self {
        self.sound = mode;
        self
    }
    pub fn tab_navigation(mut self, mode: KeyboardNavigationMode) -> Self {
        self.nav = mode;
        self
    }
    pub fn requires_pointer(mut self, value: RequiresPointer) -> Self {
        self.requires = value;
        self
    }
    pub fn on_pointer_required_changed(
        mut self,
        cb: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.pointer_requested = Some(Rc::new(cb));
        self
    }
    pub fn font_stretch(mut self, value: crate::FontStretch) -> Self {
        self.stretch = value;
        self
    }
    pub fn character_spacing(mut self, value: i32) -> Self {
        self.spacing = value;
        self
    }
    pub fn text_scale_factor(mut self, value: f32) -> Self {
        self.font_scale = Some(value.clamp(0.1, 10.));
        self
    }
    pub fn handle(mut self, handle: ControlHandle) -> Self {
        self.handle = Some(handle);
        self
    }
    pub fn enabled(mut self, yes: bool) -> Self {
        self.enabled = yes;
        self
    }
    pub fn tab_index(mut self, index: isize) -> Self {
        self.tab = Some(index);
        self
    }
    pub fn focus_engagement_enabled(mut self, value: bool) -> Self {
        self.engage = value;
        self
    }
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }
    pub fn accessible_description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }
    pub fn role(mut self, role: gpui::Role) -> Self {
        self.role = Some(role);
        self
    }
    pub fn on_enabled_changed(
        mut self,
        cb: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_enabled = Some(Rc::new(cb));
        self
    }
    pub fn on_focus_changed(mut self, cb: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_focus = Some(Rc::new(cb));
        self
    }
    pub fn on_focus_engagement_changed(
        mut self,
        cb: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_engagement = Some(Rc::new(cb));
        self
    }
    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(f));
        self
    }
}
impl Styled for Control {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}
pub fn control(id: impl Into<ElementId>, el: impl IntoElement + 'static) -> Control {
    Control::new(id, el)
}

struct Local {
    handle: ControlHandle,
    focus: FocusHandle,
    previous: Cell<Option<ControlState>>,
}
impl RenderOnce for Control {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let local = w.use_keyed_state(("control-host", key), cx, |_, cx| Local {
            handle: ControlHandle::default(),
            focus: cx.focus_handle(),
            previous: Cell::new(None),
        });
        let state = local.read(cx);
        let tab_stop = self.enabled && (self.tab.is_some() || self.click.is_some() || self.engage);
        let fh = state
            .focus
            .clone()
            .tab_stop(tab_stop)
            .tab_index(self.tab.unwrap_or(0));
        let observe_root = self.handle.is_some();
        let handle = self.handle.unwrap_or_else(|| state.handle.clone());
        let focused = self.enabled && fh.contains_focused(w, cx);
        let (over, pressed) = crate::controls::interaction::control_hover_press(key, cx);
        let engaged = focused && self.engage && handle.state().focus_engaged;
        let current = ControlState {
            font_stretch: self.stretch,
            character_spacing: self.spacing,
            enabled: self.enabled,
            pointer_over: self.enabled && over,
            pressed: self.enabled && pressed,
            focused,
            keyboard_focus: focused && w.last_input_was_keyboard(),
            focus_engaged: engaged,
            pointer_required: match self.requires {
                RequiresPointer::Never => false,
                RequiresPointer::WhenEngaged => engaged,
                RequiresPointer::WhenFocused => focused,
            },
        };
        handle.0.set(current);
        if let Some(old) = state.previous.replace(Some(current)) {
            if !old.focused && current.focused {
                w.defer(cx, move |w, cx| {
                    self.sound.request(ElementSoundKind::Focus, w, cx)
                });
            }
            for (was, next, event) in [
                (
                    old.pointer_required,
                    current.pointer_required,
                    self.pointer_requested,
                ),
                (old.enabled, current.enabled, self.on_enabled),
                (old.focused, current.focused, self.on_focus),
                (old.focus_engaged, current.focus_engaged, self.on_engagement),
            ] {
                if next != was
                    && let Some(cb) = event
                {
                    w.defer(cx, move |w, cx| cb(next, w, cx));
                }
            }
        }
        let mut base = div().relative();
        if let Some(uri) = self.style_uri
            && let Some(style) = cx.try_global::<Styles>().and_then(|db| db.0.get(&uri))
        {
            base.style().refine(style);
        }
        base.style().refine(&self.style);
        if self.stretch != crate::FontStretch::Normal {
            let family = base
                .style()
                .text
                .font_family
                .clone()
                .unwrap_or_else(|| w.text_style().font_family.clone());
            base = base.font_family(self.stretch.resolve(family, cx));
        }
        if let Some(scale) = self.font_scale.filter(|s| s.is_finite()) {
            let font = base
                .style()
                .text
                .font_size
                .unwrap_or(w.text_style().font_size);
            base = base.text_size(font.to_pixels(w.rem_size()) * scale);
        }
        if self.sizing == BackgroundSizing::InnerBorderEdge {
            let mut inner = div().absolute().inset_0();
            inner.style().background = base.style().background.take();
            inner.style().corner_radii = base.style().corner_radii.clone();
            base = base.child(inner);
        }
        let mut content = (self.content)(current);
        if let Some(template) = self.template {
            content = template.apply_template(current, content);
        }
        if let Some((id, transition)) = self.transition {
            let t = ElementId::Name(format!("content-{key}-{id}").into());
            content = transition.wrap(t, content, w, cx);
        }
        if self.alignment != [None, None] {
            base = base.flex().flex_col();
            base = match self.alignment[0].unwrap_or(ContentAlignment::Stretch) {
                ContentAlignment::Start => base.items_start(),
                ContentAlignment::Center => base.items_center(),
                ContentAlignment::End => base.items_end(),
                ContentAlignment::Stretch => base.items_stretch(),
            };
            base = match self.alignment[1].unwrap_or_default() {
                ContentAlignment::Start => base.justify_start(),
                ContentAlignment::Center => base.justify_center(),
                ContentAlignment::End => base.justify_end(),
                ContentAlignment::Stretch => {
                    content = div().size_full().child(content).into_any_element();
                    base
                }
            };
        }
        if observe_root {
            let measure = handle.1.bind(key, w);
            let slot = usize::from(self.sizing == BackgroundSizing::InnerBorderEdge);
            base = base.on_children_prepainted(move |children, _, _| {
                if let Some(b) = children.get(slot) {
                    measure.set(*b);
                }
            });
        }
        let mut host = base.id(self.id).child(content);
        if self.nav != KeyboardNavigationMode::Local {
            let scope = fh.clone();
            host = host.capture_key_down(move |ev, w, cx| {
                if ev.keystroke.key == "tab" && !ev.keystroke.modifiers.control {
                    self.nav
                        .navigate(&scope, ev.keystroke.modifiers.shift, w, cx);
                    cx.stop_propagation();
                }
            });
        }
        if let Some(name) = self.name {
            host = host.aria_label(name);
        }
        if let Some(desc) = self.description {
            host = host.aria_description(desc);
        }
        if let Some(role) = self.role {
            host = host.role(role);
        }
        if !self.enabled {
            return crate::controls::interaction::disabled_scope(host.opacity(0.5), &fh, w, cx);
        }
        if self.tab.is_some() || self.click.is_some() || self.engage {
            host = crate::controls::interaction::focus_target(host, key, Some(fh.clone()), w, cx)
                .track_focus(&fh);
        } else {
            host = host.track_focus(&fh).tab_stop(false);
        }
        if self.engage {
            host = host.capture_key_down(move |ev, w, cx| {
                let mut state = handle.state();
                match ev.keystroke.key.as_str() {
                    "enter" if !state.focus_engaged => state.focus_engaged = true,
                    "escape" if state.focus_engaged => state.focus_engaged = false,
                    _ => return,
                }
                handle.0.set(state);
                w.refresh();
                cx.stop_propagation();
            });
        }
        if let Some(cb) = self.click {
            host = host.on_click(move |_, w, cx| {
                self.sound.request(ElementSoundKind::Invoke, w, cx);
                cb(w, cx);
            });
        }
        host.on_hover(move |v, w, cx| FluentAnimator::set_hovered(key, *v, w, cx))
            .on_mouse_down(gpui::MouseButton::Left, move |_, w, cx| {
                FluentAnimator::set_pressed(key, true, w, cx)
            })
            .on_mouse_up(gpui::MouseButton::Left, move |_, w, cx| {
                FluentAnimator::set_pressed(key, false, w, cx)
            })
            .on_mouse_up_out(gpui::MouseButton::Left, move |_, w, cx| {
                FluentAnimator::set_pressed(key, false, w, cx)
            })
    }
}

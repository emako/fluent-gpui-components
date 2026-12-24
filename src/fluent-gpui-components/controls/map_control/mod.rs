//! Geographic markers, paths and application-supplied tiles. The control
//! never performs a network request or chooses a map provider for the app.
mod geo;
use super::{callbacks::UiEvent, interaction::focus_target};
use crate::{ActiveFluentTheme, TemplateSettingsHandle, anim_key, button, icon_button};
pub use geo::*;
use gpui::{
    AnyElement, App, Bounds, ElementId, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, PathBuilder, Pixels, Point, RenderOnce, Role, SharedString, Size,
    StatefulInteractiveElement, Styled, Window, canvas, container_query, div, point, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Debug, PartialEq)]
pub struct MapElementClick {
    pub layer: SharedString,
    pub element: SharedString,
    pub location: GeoPoint,
}
pub struct MapIcon {
    pub id: SharedString,
    pub location: GeoPoint,
    title: SharedString,
    icon: SharedString,
}
impl MapIcon {
    pub fn new(id: impl Into<SharedString>, location: GeoPoint) -> Self {
        Self {
            id: id.into(),
            location,
            title: "".into(),
            icon: "Location".into(),
        }
    }
    pub fn title(mut self, label: impl Into<SharedString>) -> Self {
        self.title = label.into();
        self
    }
    pub fn glyph(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = icon.into();
        self
    }
}
pub struct MapPolyline {
    points: Vec<GeoPoint>,
    stroke: Hsla,
    width: f32,
    fill: Option<Hsla>,
}
impl MapPolyline {
    pub fn new(points: impl IntoIterator<Item = GeoPoint>, stroke: impl Into<Hsla>) -> Self {
        Self {
            points: points.into_iter().collect(),
            stroke: stroke.into(),
            width: 3.,
            fill: None,
        }
    }
    pub fn width(mut self, value: f32) -> Self {
        self.width = value.max(0.);
        self
    }
    pub fn polygon(mut self, fill: impl Into<Hsla>) -> Self {
        self.fill = Some(fill.into());
        self
    }
}
pub struct MapElementsLayer {
    id: SharedString,
    markers: Vec<MapIcon>,
    paths: Vec<MapPolyline>,
    clicked: Option<UiEvent<MapElementClick>>,
    visible: bool,
}
impl MapElementsLayer {
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            markers: vec![],
            paths: vec![],
            clicked: None,
            visible: true,
        }
    }
    pub fn visible(mut self, yes: bool) -> Self {
        self.visible = yes;
        self
    }
    pub fn element(mut self, marker: MapIcon) -> Self {
        self.markers.push(marker);
        self
    }
    pub fn path(mut self, path: MapPolyline) -> Self {
        self.paths.push(path);
        self
    }
    pub fn on_map_element_click(
        mut self,
        f: impl Fn(MapElementClick, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.clicked = Some(Rc::new(f));
        self
    }
}

#[derive(Clone, Default)]
pub struct MapControlHandle {
    camera: Rc<Cell<MapCamera>>,
    bounds: TemplateSettingsHandle<Bounds<Pixels>>,
}
impl MapControlHandle {
    pub fn camera(&self) -> MapCamera {
        self.camera.get()
    }
    pub fn set_camera(&self, value: MapCamera, w: &mut Window) {
        let next = MapCamera::new(value.center, value.zoom_level);
        if self.camera.replace(next) != next {
            w.refresh()
        }
    }
    pub fn set_center(&self, center: GeoPoint, w: &mut Window) {
        self.set_camera(MapCamera::new(center, self.camera().zoom_level), w)
    }
    pub fn set_zoom_level(&self, zoom: f64, w: &mut Window) {
        self.set_camera(MapCamera::new(self.camera().center, zoom), w)
    }
    pub fn point_from_location(&self, p: GeoPoint) -> Option<Point<Pixels>> {
        let area = self.bounds.get()?;
        Some(area.origin + self.camera().project(p, area.size))
    }
    pub fn location_from_point(&self, p: Point<Pixels>) -> Option<GeoPoint> {
        let area = self.bounds.get()?;
        area.contains(&p)
            .then(|| self.camera().unproject(p - area.origin, area.size))
    }
    fn zoom(&self, delta: f64, at: Point<Pixels>, w: &mut Window) {
        if let Some(b) = self.bounds.get() {
            let old = self.camera();
            self.set_camera(
                old.zoom_at(old.zoom_level + delta, at - b.origin, b.size),
                w,
            )
        }
    }
}

type Tiles = Box<dyn Fn(MapTile, Option<&str>) -> Result<AnyElement, SharedString>>;
type Overlay = Box<dyn FnOnce(MapCamera, Size<Pixels>) -> AnyElement>;
#[derive(IntoElement)]
pub struct MapControl {
    id: ElementId,
    handle: Option<MapControlHandle>,
    center: Option<GeoPoint>,
    zoom: Option<f64>,
    interactive: bool,
    layers: Vec<MapElementsLayer>,
    height: f32,
    token: Option<SharedString>,
    tiles: Option<Tiles>,
    overlay: Option<Overlay>,
    error: Option<UiEvent<SharedString>>,
    clicked: Option<UiEvent<MapElementClick>>,
    changed: Option<UiEvent<MapCamera>>,
    background: Option<Hsla>,
}
pub fn map_control(id: impl Into<ElementId>) -> MapControl {
    MapControl {
        id: id.into(),
        handle: None,
        center: None,
        zoom: None,
        interactive: true,
        layers: vec![],
        height: 300.,
        token: None,
        tiles: None,
        overlay: None,
        clicked: None,
        changed: None,
        error: None,
        background: None,
    }
}
impl MapControl {
    pub fn handle(mut self, h: MapControlHandle) -> Self {
        self.handle = Some(h);
        self
    }
    pub fn center(mut self, center: GeoPoint) -> Self {
        self.center = Some(center);
        self
    }
    pub fn zoom_level(mut self, zoom: f64) -> Self {
        self.zoom = Some(zoom);
        self
    }
    pub fn layer(mut self, layer: MapElementsLayer) -> Self {
        self.layers.push(layer);
        self
    }
    pub fn layers(mut self, layers: impl IntoIterator<Item = MapElementsLayer>) -> Self {
        self.layers.extend(layers);
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(1.);
        self
    }
    pub fn background(mut self, color: impl Into<Hsla>) -> Self {
        self.background = Some(color.into());
        self
    }
    pub fn interactive_controls_visible(mut self, show: bool) -> Self {
        self.interactive = show;
        self
    }
    /// Passed only to the supplied tile provider. Prefer short-lived credentials.
    pub fn map_service_token(mut self, token: impl Into<SharedString>) -> Self {
        self.token = Some(token.into());
        self
    }
    /// Return a cached tile or a GPUI image element for the supplied XYZ address.
    pub fn tile_provider<E: IntoElement>(
        mut self,
        f: impl Fn(MapTile, Option<&str>) -> Result<E, SharedString> + 'static,
    ) -> Self {
        self.tiles = Some(Box::new(move |tile, token| {
            f(tile, token).map(IntoElement::into_any_element)
        }));
        self
    }
    pub fn overlay<E: IntoElement>(
        mut self,
        f: impl FnOnce(MapCamera, Size<Pixels>) -> E + 'static,
    ) -> Self {
        self.overlay = Some(Box::new(move |c, b| f(c, b).into_any_element()));
        self
    }
    pub fn on_map_element_click(
        mut self,
        f: impl Fn(MapElementClick, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.clicked = Some(Rc::new(f));
        self
    }
    pub fn on_view_changed(
        mut self,
        f: impl Fn(MapCamera, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn on_map_service_error_occurred(
        mut self,
        f: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.error = Some(Rc::new(f));
        self
    }
}
struct Mount {
    props: Cell<Option<(Option<GeoPoint>, Option<f64>)>>,
    last: Cell<Option<MapCamera>>,
    drag: Cell<Option<(Point<Pixels>, MapCamera)>>,
    error: RefCell<Option<SharedString>>,
    focus: gpui::FocusHandle,
}

impl RenderOnce for MapControl {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let handle = self.handle.unwrap_or_else(|| {
            w.use_keyed_state(("map", key), cx, |_, _| MapControlHandle::default())
                .read(cx)
                .clone()
        });
        let mount = w.use_keyed_state(("map-anchor", key), cx, |_, cx| Mount {
            props: Default::default(),
            last: Default::default(),
            drag: Default::default(),
            error: Default::default(),
            focus: cx.focus_handle().tab_stop(true),
        });
        let state = mount.read(cx);
        let focus = state.focus.clone();
        let prev = state.props.replace(Some((self.center, self.zoom)));
        let mut camera = handle.camera();
        if let Some(center) = self.center
            && prev.and_then(|p| p.0) != Some(center)
        {
            camera.center = center
        }
        if let Some(level) = self.zoom
            && prev.and_then(|p| p.1) != Some(level)
        {
            camera.zoom_level = level
        }
        let camera = MapCamera::new(camera.center, camera.zoom_level);
        handle.camera.set(camera);
        if state
            .last
            .replace(Some(camera))
            .is_some_and(|last| last != camera)
            && let Some(f) = self.changed
        {
            w.defer(cx, move |w, cx| f(camera, w, cx));
        }
        let writer = handle.bounds.bind(key, w);
        let area = div()
            .id(self.id)
            .role(Role::Group)
            .aria_label("Map")
            .relative()
            .w_full()
            .h(px(self.height));
        let (down, movement, up, out) =
            (mount.clone(), mount.clone(), mount.clone(), mount.clone());
        let (pan, zoom, pinch, keys) = (
            handle.clone(),
            handle.clone(),
            handle.clone(),
            handle.clone(),
        );
        let root = focus_target(area, key, Some(focus.clone()), w, cx)
            .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                w.focus(&focus, cx);
                down.read(cx).drag.set(Some((ev.position, camera)));
            })
            .on_mouse_move(move |ev, w, cx| {
                let drag = &movement.read(cx).drag;
                if ev.pressed_button != Some(MouseButton::Left) {
                    drag.set(None)
                } else if let Some((start, base)) = drag.get() {
                    pan.set_camera(base.pan_by(ev.position - start), w)
                }
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                up.read(cx).drag.set(None)
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                out.read(cx).drag.set(None)
            })
            .on_scroll(move |ev, w, cx| {
                if ev.touch_phase == gpui::TouchPhase::Cancelled {
                    return;
                }
                let delta = f32::from(ev.delta.pixel_delta(px(16.)).y);
                if delta != 0. {
                    zoom.zoom(f64::from(delta / 96.).clamp(-1., 1.), ev.position, w);
                    cx.stop_propagation()
                }
            })
            .on_pinch(move |ev, w, cx| {
                if ev.phase != gpui::TouchPhase::Cancelled && ev.delta.is_finite() && ev.delta > -1.
                {
                    pinch.zoom((1. + f64::from(ev.delta)).log2(), ev.position, w);
                    cx.stop_propagation()
                }
            })
            .on_key_down(move |ev, w, cx| {
                let c = keys.camera();
                let target = match ev.keystroke.key.as_str() {
                    "left" => c.pan_by(point(px(48.), px(0.))),
                    "right" => c.pan_by(point(px(-48.), px(0.))),
                    "up" => c.pan_by(point(px(0.), px(48.))),
                    "down" => c.pan_by(point(px(0.), px(-48.))),
                    "+" | "=" => MapCamera::new(c.center, c.zoom_level + 1.),
                    "-" => MapCamera::new(c.center, c.zoom_level - 1.),
                    _ => return,
                };
                keys.set_camera(target, w);
                cx.stop_propagation();
            });
        let marker_background = cx.fluent_theme().colors.ctrl_solid_fill_default;
        let fill = self
            .background
            .unwrap_or(cx.fluent_theme().colors.layer_default);
        root.child(
            div()
                .size_full()
                .relative()
                .overflow_hidden()
                .bg(fill)
                .child(
                    canvas(move |b, _, _| writer.set(b), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .child(container_query(move |size, w, cx| {
                    let mut surface = div().relative().size_full().overflow_hidden();
                    let mut failure = None;
                    if let Some(provider) = self.tiles {
                        for tile in camera.tiles(size) {
                            match provider(tile, self.token.as_deref()) {
                                Ok(child) => {
                                    let b = tile.bounds;
                                    surface = surface.child(
                                        div()
                                            .absolute()
                                            .left(b.left())
                                            .top(b.top())
                                            .w(b.size.width)
                                            .h(b.size.height)
                                            .overflow_hidden()
                                            .child(child),
                                    )
                                }
                                Err(msg) => {
                                    if failure.is_none() {
                                        failure = Some(msg)
                                    }
                                }
                            }
                        }
                    }
                    if let (Some(value), Some(secret)) = (&mut failure, self.token.as_deref())
                        && !secret.is_empty()
                        && value.contains(secret)
                    {
                        *value = value.replace(secret, "<redacted>").into();
                    }
                    if mount.read(cx).error.replace(failure.clone()) != failure
                        && let (Some(f), Some(message)) = (self.error, failure)
                    {
                        w.defer(cx, move |w, cx| f(message, w, cx));
                    }
                    if let Some(render) = self.overlay {
                        surface = surface.child(render(camera, size))
                    }
                    for layer in self.layers.into_iter().filter(|l| l.visible) {
                        if !layer.paths.is_empty() {
                            surface = surface.child(
                                canvas(
                                    |_, _, _| (),
                                    move |b, _, w, _| {
                                        for line in layer.paths {
                                            let points = line
                                                .points
                                                .iter()
                                                .map(|&p| b.origin + camera.project(p, b.size))
                                                .collect::<Vec<_>>();
                                            if points.len() < 2 {
                                                continue;
                                            }
                                            if let Some(fill) = line.fill {
                                                let mut shape = PathBuilder::fill();
                                                shape.add_polygon(&points, true);
                                                if let Ok(path) = shape.build() {
                                                    w.paint_path(path, fill)
                                                }
                                            }
                                            if line.width > 0. {
                                                let mut shape = PathBuilder::stroke(px(line.width));
                                                shape.add_polygon(&points, line.fill.is_some());
                                                if let Ok(path) = shape.build() {
                                                    w.paint_path(path, line.stroke)
                                                }
                                            }
                                        }
                                    },
                                )
                                .absolute()
                                .inset_0(),
                            );
                        }
                        for marker in layer.markers {
                            let p = camera.project(marker.location, size);
                            let width = if marker.title.is_empty() { 36. } else { 112. };
                            if p.x < px(-width / 2.)
                                || p.x > size.width + px(width / 2.)
                                || p.y < px(-16.)
                                || p.y > size.height + px(16.)
                            {
                                continue;
                            }
                            let event = MapElementClick {
                                layer: layer.id.clone(),
                                element: marker.id.clone(),
                                location: marker.location,
                            };
                            let local = layer.clicked.clone();
                            let click = self.clicked.clone();
                            let id =
                                ElementId::Name(format!("{key}-{}-{}", layer.id, marker.id).into());
                            surface = surface.child(
                                div()
                                    .absolute()
                                    .left(p.x - px(width / 2.))
                                    .top(p.y - px(16.))
                                    .bg(marker_background)
                                    .rounded(px(4.))
                                    .occlude()
                                    .child(
                                        button(id, marker.title)
                                            .icon(marker.icon)
                                            .width(width)
                                            .on_click(move |w, cx| {
                                                if let Some(cb) = &local {
                                                    cb(event.clone(), w, cx)
                                                }
                                                if let Some(cb) = &click {
                                                    cb(event.clone(), w, cx)
                                                }
                                            }),
                                    ),
                            );
                        }
                    }
                    if self.interactive {
                        let mut controls = div()
                            .absolute()
                            .top(px(12.))
                            .right(px(12.))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .occlude();
                        for (label, icon, delta) in
                            [("Zoom in", "Add", 1.), ("Zoom out", "Subtract", -1.)]
                        {
                            let change = handle.clone();
                            controls = controls.child(
                                icon_button((label, key), icon)
                                    .accessible_name(label)
                                    .width(34.)
                                    .enabled((0.0..=22.).contains(&(camera.zoom_level + delta)))
                                    .on_click(move |w, _| {
                                        change.set_zoom_level(change.camera().zoom_level + delta, w)
                                    }),
                            );
                        }
                        surface = surface.child(controls);
                    }
                    surface
                })),
        )
    }
}

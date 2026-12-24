use fluent_gpui_components::*;
use gpui::{
    Context, IntoElement, Modifiers, MouseButton, Render, TestAppContext, Window, px, size,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[test]
fn mercator_uses_shortest_dateline_delta_and_keeps_cursor_location_under_fractional_zoom() {
    let center = GeoPoint::new(20., 179.9);
    let c = MapCamera::new(center, 8.25);
    let target = GeoPoint::new(20.12, -179.96);
    let area = size(px(600.), px(400.));
    let projected = c.project(target, area);
    assert!(projected.x > px(300.) && projected.x < px(400.));
    let back = c.unproject(projected, area);
    assert!((back.latitude - target.latitude).abs() < 0.000001);
    assert!((back.longitude - target.longitude).abs() < 0.000001);
    let next = c.zoom_at(10.5, projected, area);
    let same = next.project(target, area);
    assert!((same.x - projected.x).abs() < px(0.1) && (same.y - projected.y).abs() < px(0.1));
    assert!(GeoPoint::new(90., 370.).latitude < 86.);
    assert_eq!(GeoPoint::new(0., 370.).longitude, 10.);
    let tiles = c.tiles(area);
    assert!(!tiles.is_empty());
    assert!(tiles.iter().all(|t| t.zoom == 8 && t.x < 256 && t.y < 256));
    assert!(tiles.iter().any(|t| t.x == 0) && tiles.iter().any(|t| t.x == 255));
}

#[test]
fn map_layers_report_identity_errors_once_and_pointer_pan_does_not_trigger_a_pin() {
    type Events = Rc<RefCell<Vec<String>>>;
    struct View(MapControlHandle, Events, Rc<Cell<usize>>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let all = self.1.clone();
            let local = all.clone();
            let calls = self.2.clone();
            map_control("surface")
                .height(260.)
                .handle(self.0.clone())
                .center(GeoPoint::new(42., -71.))
                .zoom_level(10.)
                .map_service_token("sample")
                .interactive_controls_visible(false)
                .tile_provider(|_tile, token| -> Result<gpui::Div, gpui::SharedString> {
                    assert_eq!(token, Some("sample"));
                    Err("offline sample".into())
                })
                .on_map_service_error_occurred(move |err, _, _| {
                    assert_eq!(err.as_ref(), "offline <redacted>");
                    calls.set(calls.get() + 1)
                })
                .layer(
                    MapElementsLayer::new("places")
                        .element(MapIcon::new("cafe", GeoPoint::new(42., -71.)).title("Cafe"))
                        .on_map_element_click(move |e, _, _| {
                            local.borrow_mut().push(format!("layer {}", e.element))
                        }),
                )
                .on_map_element_click(move |e, _, _| {
                    all.borrow_mut().push(format!("{} {}", e.layer, e.element))
                })
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = MapControlHandle::default();
    let calls = Rc::new(Cell::new(0));
    let events = Events::default();
    let (_, cx) = app.add_window_view(|_, _| View(h.clone(), events.clone(), calls.clone()));
    cx.run_until_parked();
    let point = h.point_from_location(GeoPoint::new(42., -71.)).unwrap();
    cx.simulate_click(point, Modifiers::default());
    assert_eq!(*events.borrow(), ["layer cafe", "places cafe"]);
    let p = point + gpui::point(px(-140.), px(30.));
    let end = p + gpui::point(px(84.), px(0.));
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let moved = h.point_from_location(GeoPoint::new(42., -71.)).unwrap();
    assert!((moved.x - point.x - px(84.)).abs() < px(1.));
    assert_eq!(events.borrow().len(), 2);
    assert_eq!(calls.get(), 1);
    cx.simulate_keystrokes("right up");
    assert!(h.camera().center.latitude > 42.);
}

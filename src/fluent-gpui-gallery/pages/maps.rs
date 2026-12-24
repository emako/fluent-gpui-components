//! Fictional campus geometry. It exercises geographic overlays without
//! relying on a tile service, credentials, or an external map asset.
use super::home_settings::{example_section, page_header};
use crate::state::GalleryApp;
use fluent_gpui_components::{
    ActiveFluentTheme, GeoPoint, MapCamera, MapElementsLayer, MapIcon, MapPolyline, button,
    map_control,
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, point, px, rgb, size};

pub fn render(app: &GalleryApp, cx: &mut Context<GalleryApp>) -> AnyElement {
    let view = cx.entity().clone();
    let h = app.map.clone();
    let origin = GeoPoint::new(0., 0.);
    let base = MapCamera::new(origin, 16.);
    let place = move |x: f32, y: f32| base.unproject(point(px(x), px(y)), size(px(0.), px(0.)));
    let color = |day, night| {
        rgb(if cx.fluent_theme().is_dark() {
            night
        } else {
            day
        })
    };
    let green = color(0xcde4c7, 0x254638);
    let ground = color(0xe7efe3, 0x243236);
    let roofs = color(0xcad4d7, 0x465663);
    let edges = color(0xbac8cb, 0x506171);
    let street = color(0xfefeff, 0x344650);
    let water = color(0x9bd4ea, 0x154a66);
    let route = color(0x145fc5, 0x6db2ff);
    let mut plan = MapElementsLayer::new("campus");
    let rect = |x, y, w, h| {
        [
            place(x, y),
            place(x + w, y),
            place(x + w, y + h),
            place(x, y + h),
        ]
    };
    plan = plan
        .path(MapPolyline::new(rect(-288., -122., 217., 178.), green).polygon(green))
        .path(MapPolyline::new(rect(18., 38., 198., 118.), green).polygon(green))
        .path(
            MapPolyline::new(
                [
                    place(-600., -170.),
                    place(-355., -90.),
                    place(-295., 120.),
                    place(-180., 205.),
                    place(40., 345.),
                ],
                water,
            )
            .width(56.),
        );
    for x in [-386., -240., -74., 92., 260., 410.] {
        plan = plan.path(
            MapPolyline::new([place(x - 70., -400.), place(x + 70., 400.)], street).width(14.),
        );
    }
    for y in [-155., -44., 78., 185.] {
        plan = plan.path(
            MapPolyline::new([place(-800., y + 70.), place(800., y - 70.)], street).width(18.),
        );
    }
    for (x, y, width, height) in [
        (-217., -113., 95., 54.),
        (-172., 1., 66., 40.),
        (-45., -125., 77., 55.),
        (-36., -24., 92., 67.),
        (126., -45., 72., 84.),
        (209., -50., 30., 54.),
        (132., -148., 99., 53.),
        (-29., 109., 83., 48.),
        (170., 86., 74., 56.),
        (296., -95., 85., 72.),
        (302., -4., 65., 24.),
        (319., 40., 60., 37.),
        (-431., -29., 76., 72.),
        (-455., 104., 46., 78.),
        (-171., 117., 71., 42.),
    ] {
        plan = plan.path(
            MapPolyline::new(rect(x, y, width, height), edges)
                .width(1.)
                .polygon(roofs),
        );
    }
    let stop =
        |name: &'static str, x, y, glyph| MapIcon::new(name, place(x, y)).title(name).glyph(glyph);
    let route_points = [
        place(-180., -86.),
        place(-169., -29.),
        place(-80., -37.),
        place(-70., 6.),
        origin,
        place(94., -8.),
        place(108., 68.),
        place(184., 62.),
        place(195., 106.),
    ];
    let route_layer = MapElementsLayer::new("route")
        .path(MapPolyline::new(route_points, street).width(10.))
        .path(MapPolyline::new(route_points, route).width(5.))
        .element(stop("Library", -180., -86., "library"))
        .element(stop("Studio", 0., 0., "building"))
        .element(stop("Lab", 195., 106., "Location"));
    let map = map_control("campus")
        .handle(h.clone())
        .height(378.)
        .background(ground)
        .center(origin)
        .zoom_level(16.)
        .layers([plan, route_layer])
        .on_view_changed(|_, w, _| w.refresh())
        .on_map_element_click(move |e, _, cx| {
            view.update(cx, |v, cx| {
                v.map_place = Some(e.element);
                cx.notify()
            })
        });
    let status = format!(
        "{}    ·    Zoom {:.1}",
        app.map_place.as_deref().unwrap_or("Choose a place"),
        h.camera().zoom_level
    );
    div().w_full().flex().flex_col().gap(px(14.))
        .child(page_header("MapControl","An illustrative campus plan. Drag to pan, scroll to zoom, or select a place on the route."))
        .child(example_section("Offline layers",
            button("campus-reset","Reset view").on_click(move|w,_|h.set_camera(base,w)),Some(status)))
        .child(div().w_full().rounded(px(8.)).overflow_hidden().child(map))
        .into_any_element()
}

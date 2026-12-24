use fluent_gpui_components::*;
use gpui::{
    Context, IntoElement, ParentElement, Render, StyleRefinement, Styled, TestAppContext, Window,
    div, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[test]
fn control_template_receives_live_state_and_tracks_only_its_own_content_root() {
    #[derive(Clone, Default)]
    struct View {
        handle: ControlHandle,
        log: Rc<RefCell<Vec<bool>>>,
        mounted: Rc<Cell<bool>>,
        enabled: Rc<Cell<bool>>,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.log.clone();
            div().children(self.mounted.get().then(|| {
                control("custom", "item")
                    .handle(self.handle.clone())
                    .default_style_resource_uri("app://row")
                    .horizontal_content_alignment(ContentAlignment::Stretch)
                    .vertical_content_alignment(ContentAlignment::Start)
                    .background_sizing(BackgroundSizing::InnerBorderEdge)
                    .content_transition("label", ContentTransition::default())
                    .font_stretch(FontStretch::Condensed)
                    .character_spacing(32)
                    .text_scale_factor(1.2)
                    .enabled(self.enabled.get())
                    .template(ControlTemplate::new(move |state, content| {
                        log.borrow_mut().push(state.enabled);
                        div().w_full().h(px(40.)).child(content)
                    }))
            }))
        }
    }
    let v = View::default();
    v.enabled.set(true);
    v.mounted.set(true);
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        let mut style = StyleRefinement::default();
        style.size.width = Some(px(172.).into());
        Control::register_style("app://row", style, cx);
    });
    let (_, cx) = app.add_window_view(|_, _| v.clone());
    let root = v.handle.content_template_root().unwrap();
    assert_eq!(root.size.width, px(172.));
    assert_eq!(root.size.height, px(40.));
    assert_eq!(v.log.borrow().last(), Some(&true));
    assert_eq!(v.handle.state().font_stretch, FontStretch::Condensed);
    assert_eq!(v.handle.state().character_spacing, 32);
    v.enabled.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(v.log.borrow().last(), Some(&false));
    assert_eq!(v.handle.content_template_root(), Some(root));
    v.mounted.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert!(v.handle.content_template_root().is_none());
}

#[test]
fn computed_pane_and_toggle_settings_are_readable_after_layout_and_clear_on_unmount() {
    #[derive(Default, Clone)]
    struct View {
        pane: TemplateSettingsHandle<SplitViewTemplateSettings>,
        toggle: TemplateSettingsHandle<ToggleSwitchTemplateSettings>,
        active: Rc<Cell<bool>>,
        mounted: Rc<Cell<bool>>,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut root = div();
            if self.mounted.get() {
                root = root
                    .child(
                        split_view("split")
                            .width(400.)
                            .height(100.)
                            .display_mode(SplitViewDisplayMode::CompactInline)
                            .compact_pane_length(42.)
                            .open_pane_length(204.)
                            .pane_open(self.active.get())
                            .template_settings(self.pane.clone()),
                    )
                    .child(
                        toggle_switch("toggle")
                            .on(self.active.get())
                            .template_settings(self.toggle.clone()),
                    );
            }
            root
        }
    }
    let v = View::default();
    v.mounted.set(true);
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let (_, cx) = app.add_window_view(|_, _| v.clone());
    let pane = v.pane.get().unwrap();
    assert_eq!(pane.open_pane_length, 204.);
    assert_eq!(pane.visible_pane_width, 42.);
    assert_eq!(pane.open_pane_length_minus_compact_length, 162.);
    let off = v.toggle.get().unwrap();
    assert_eq!(off.knob_current_to_off_offset, 0.);
    assert!(off.knob_current_to_on_offset > 0.);
    v.active.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    let on = v.toggle.get().unwrap();
    assert_eq!(on.knob_current_to_on_offset, 0.);
    assert_eq!(
        off.knob_current_to_on_offset,
        -on.knob_current_to_off_offset
    );
    assert_eq!(v.pane.get().unwrap().visible_pane_width, 204.);
    v.mounted.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert!(v.pane.get().is_none());
    assert!(v.toggle.get().is_none());
}

#[test]
fn progress_and_expander_settings_use_actual_rendered_geometry() {
    #[derive(Clone, Default)]
    struct View {
        ring: TemplateSettingsHandle<ProgressRingTemplateSettings>,
        bar: TemplateSettingsHandle<ProgressBarTemplateSettings>,
        expander: TemplateSettingsHandle<ExpanderTemplateSettings>,
        open: Rc<Cell<bool>>,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(420.))
                .flex()
                .flex_col()
                .items_start()
                .child(
                    progress_bar(30.)
                        .range(10., 50.)
                        .id("load")
                        .width(210.)
                        .border_width(1.)
                        .padding(gpui::Edges::all(4.))
                        .template_settings(self.bar.clone()),
                )
                .child(
                    progress_ring()
                        .id("ring")
                        .size(36.)
                        .percentage(25.)
                        .template_settings(self.ring.clone()),
                )
                .child(
                    expander("details", "Details")
                        .expanded(self.open.get())
                        .content(div().h(px(74.)))
                        .template_settings(self.expander.clone()),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let v = View::default();
    v.open.set(true);
    let (_, cx) = app.add_window_view(|_, _| v.clone());
    cx.run_until_parked();
    let bar = v.bar.get().unwrap();
    assert_eq!(bar.clip_rect.size.width, px(200.));
    assert_eq!(bar.indicator_length, 100.);
    let ring = v.ring.get().unwrap();
    assert_eq!(ring.progress, 0.25);
    assert_eq!(ring.max_side_length, 36.);
    let h = v.expander.get().unwrap().content_height;
    assert!(h >= 74.);
    assert_eq!(v.expander.get().unwrap().negative_content_height, -h);
    v.open.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert_eq!(v.expander.get().unwrap().content_height, 0.);
}

#[test]
fn template_icon_and_picture_sources_follow_the_actual_fallbacks() {
    let badge = info_badge().icon("Add").template_settings();
    assert_eq!(badge.icon_element.as_deref(), Some("Add"));
    assert_eq!(badge.corner_radius, 8.);
    let numeric = info_badge().icon("Add").value(42).template_settings();
    assert!(numeric.icon_element.is_none());
    let picture = person_picture("Ada Lovelace").template_settings();
    assert_eq!(picture.actual_initials, "AL");
    assert!(picture.image_source.is_none());
    assert!(
        !info_bar("i", "Info")
            .icon_visible(false)
            .template_settings()
            .icon_visible
    );
    let pips = pips_pager("p", 11, 6).template_settings();
    assert_eq!(pips.visible_pages, 4..9);
    assert_eq!(pips.selected_page_index, Some(6));
}
#[test]
fn repeater_panel_bounds_and_realized_container_lookup_follow_the_viewport() {
    struct View(ItemsRepeaterHandle);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(280.)).child(
                items_repeater("tiles", 1000, |i| i.to_string())
                    .height(120.)
                    .item_size(80., 40.)
                    .columns(3)
                    .handle(self.0.clone()),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(init);
    let h = ItemsRepeaterHandle::default();
    let (_, cx) = app.add_window_view(|_, _| View(h.clone()));
    cx.run_until_parked();
    assert_eq!(h.items_panel_root().unwrap().viewport.size.width, px(280.));
    assert_eq!(h.items_panel_root().unwrap().columns, 3);
    assert_eq!(h.items_panel_root().unwrap().extent_height, 13360.);
    assert_eq!(
        h.item_container_generator()
            .try_get_element(0)
            .unwrap()
            .key
            .as_ref(),
        "0"
    );
    cx.update(|w, _| h.bring_into_view(800, w));
    cx.run_until_parked();
    assert!(h.item_container_generator().try_get_element(0).is_none());
    assert_eq!(
        h.item_container_generator().index_from_key("800"),
        Some(800)
    );
}

#[test]
fn combo_and_tooltip_report_real_anchor_offsets_and_clear_popup_bounds() {
    #[derive(Default, Clone)]
    struct View {
        combo: TemplateSettingsHandle<ComboBoxTemplateSettings>,
        tip: TemplateSettingsHandle<ToolTipTemplateSettings>,
        open: Rc<Cell<bool>>,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(320.))
                .child(
                    combo_box("pick", ["Red", "Green", "Blue"])
                        .selected(Some(1))
                        .width(200.)
                        .open(self.open.get())
                        .template_settings(self.combo.clone()),
                )
                .child(
                    with_tooltip("hint", div().size(px(32.)), "Hello")
                        .open(self.open.get())
                        .horizontal_offset(3.)
                        .vertical_offset(-5.)
                        .template_settings(self.tip.clone()),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let v = View::default();
    let (_, cx) = app.add_window_view(|_, _| v.clone());
    v.open.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    let combo = v.combo.get().unwrap();
    assert_eq!(combo.drop_down_closed_height, 32.);
    assert!(combo.drop_down_opened_height > 90.);
    assert!(combo.drop_down_content_min_width >= 200.);
    let tip = v.tip.get().unwrap();
    assert_eq!(tip.from_horizontal_offset, 3.);
    assert_eq!(tip.from_vertical_offset, -5.);
    assert!(tip.bounds.size.width > px(10.));
    v.open.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert!(v.tip.get().is_none());
    assert_eq!(v.combo.get().unwrap().drop_down_opened_height, 0.);
}
#[test]
fn calendar_template_strings_and_navigation_flags_are_the_painted_month() {
    struct View(TemplateSettingsHandle<CalendarViewTemplateSettings>);
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(
                calendar_view("cal")
                    .first_day_of_week(1)
                    .day_of_week_format(["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"])
                    .min_date(CalendarDate::new(2026, 1, 1))
                    .max_date(CalendarDate::new(2026, 12, 31))
                    .display_date(CalendarDate::new(2026, 12, 15))
                    .template_settings(self.0.clone()),
            )
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let settings = TemplateSettingsHandle::default();
    let (_, cx) = app.add_window_view(|_, _| View(settings.clone()));
    cx.run_until_parked();
    let s = settings.get().unwrap();
    assert_eq!(
        s.week_days,
        ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
    );
    assert!(s.header_text.contains("2026"), "{}", s.header_text);
    assert!(s.has_more_content_before && !s.has_more_content_after);
    assert!(s.has_more_views);
    assert!(s.clip_rect.size.height > px(100.));
}
#[test]
fn template_icons_and_accelerators_use_the_selected_descriptor() {
    let mut app = TestAppContext::single();
    app.update(init);

    let (_, cx) = app.add_window_view(|_, _| MediaView);
    cx.update(|w, _| {
        let command = CommandBarItem::toggle("Bold", "Bold", true).accel("Ctrl+B");
        let menu = MenuFlyoutEntry::with_shortcut("Bold", Some("Bold"), "Ctrl+B");
        let width = command
            .template_settings(w)
            .keyboard_accelerator_text_min_width;
        assert!(width > 0.);
        assert_eq!(
            width,
            menu.template_settings(w)
                .keyboard_accelerator_text_min_width
        );
        assert_eq!(
            TabItem::new("File")
                .icon("Document")
                .template_settings()
                .icon_element
                .as_deref(),
            Some("Document")
        );
    });
    struct MediaView;
    impl Render for MediaView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }
}

#[test]
fn view_templates_use_real_pane_visibility_tree_depth_and_title_bar_icon() {
    #[derive(Default, Clone)]
    struct View {
        nav: TemplateSettingsHandle<NavigationViewTemplateSettings>,
        title: TemplateSettingsHandle<TitleBarTemplateSettings>,
        tree: TreeViewHandle,
        top: Rc<Cell<bool>>,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut root = TreeNode::new("One").children(vec![TreeNode::new("Two")]);
            root.expanded = true;
            let mode = if self.top.get() {
                NavPaneMode::Top
            } else {
                NavPaneMode::Left
            };
            div()
                .w(px(600.))
                .child(
                    title_bar("caption", "Editor")
                        .icon("Edit")
                        .template_settings(self.title.clone()),
                )
                .child(
                    div().w_full().h(px(240.)).child(
                        navigation_view("nav", vec![NavItem::item(1, None, "One")], 1)
                            .mode(mode)
                            .selection_follows_focus(true)
                            .pane_width(230.)
                            .template_settings(self.nav.clone()),
                    ),
                )
                .child(tree_view("tree", vec![root]).handle(self.tree.clone()))
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let v = View::default();
    let (_, cx) = app.add_window_view(|_, _| v.clone());
    cx.run_until_parked();
    assert_eq!(v.title.get().unwrap().icon_element.as_deref(), Some("Edit"));
    let left = v.nav.get().unwrap();
    assert!(
        left.left_pane_visible && !left.top_pane_visible && left.single_selection_follows_focus
    );
    assert_eq!(left.open_pane_length, 230.);
    v.top.set(true);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    let top = v.nav.get().unwrap();
    assert!(!top.left_pane_visible && top.top_pane_visible);
    let parent = v.tree.node_from_container(0).unwrap().template_settings();
    let child = v.tree.node_from_container(1).unwrap().template_settings();
    assert!(parent.expanded_glyph_visible && !parent.collapsed_glyph_visible);
    assert!(!child.expanded_glyph_visible && !child.collapsed_glyph_visible);
    assert!(child.indentation > parent.indentation);
}
#[test]
fn flyout_and_teaching_tip_expose_their_live_surfaces_only_while_open() {
    #[derive(Default, Clone)]
    struct View {
        popup: FlyoutHandle,
        tip: TemplateSettingsHandle<TeachingTipTemplateSettings>,
        open: Rc<Cell<bool>>,
    }
    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(
                    flyout("float", "Surface")
                        .handle(self.popup.clone())
                        .open(self.open.get()),
                )
                .child(
                    teaching_tip("tip", "Ready", "More")
                        .open(self.open.get())
                        .icon("Info")
                        .template_settings(self.tip.clone()),
                )
        }
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        init(cx);
        FluentAnimator::set_override(ReducedMotionOverride::ForceOff, cx)
    });
    let v = View::default();
    v.open.set(true);
    let (_, cx) = app.add_window_view(|_, _| v.clone());
    cx.run_until_parked();
    let root = v.popup.window_root().unwrap();
    cx.update(|w, _| {
        assert_eq!(root.window, w.window_handle());
        assert_eq!(root.size, w.viewport_size());
    });
    let s = v.tip.get().unwrap();
    assert_eq!(s.icon_element.as_deref(), Some("Info"));
    assert!(s.bounds.size.width > px(120.));
    v.open.set(false);
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    assert!(v.tip.get().is_none());
    assert!(v.popup.window_root().is_none());
}

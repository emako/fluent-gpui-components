//! GPUI media surface with poster, transport controls and a full-window overlay.
mod player;
pub use player::*;

use crate::{
    ImageStretch, MediaTransportControls, anim_key,
    controls::{
        callbacks::{UiAction, UiEvent},
        interaction::focus_target,
    },
    media_transport_controls, viewbox,
};
use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, Styled, Window, anchored, deferred, div, point, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// Video-only viewport. The player owns the playback clock and source.
#[derive(IntoElement)]
pub struct MediaPlayerPresenter {
    player: MediaPlayerHandle,
    stretch: ImageStretch,
    natural: (f32, f32),
    full: bool,
}
pub fn media_player_presenter(player: MediaPlayerHandle) -> MediaPlayerPresenter {
    MediaPlayerPresenter {
        player,
        stretch: ImageStretch::Uniform,
        natural: (16., 9.),
        full: false,
    }
}
impl MediaPlayerPresenter {
    pub fn media_player(&self) -> &MediaPlayerHandle {
        &self.player
    }
    pub fn stretch(mut self, v: ImageStretch) -> Self {
        self.stretch = v;
        self
    }
    pub fn natural_size(mut self, width: f32, height: f32) -> Self {
        self.natural = (width.max(1.), height.max(1.));
        self
    }
    pub fn is_full_window(mut self, full: bool) -> Self {
        self.full = full;
        self
    }
    fn picture(&self, state: MediaPlaybackState, poster: Option<AnyElement>) -> gpui::Div {
        let source = self.player.source();
        let content = poster
            .filter(|_| source.is_none() || (!state.playing && state.position == 0.))
            .or_else(|| source.map(|s| s.frame(state)));
        let mut picture = div()
            .relative()
            .flex_1()
            .w_full()
            .min_h_0()
            .overflow_hidden()
            .bg(gpui::black());
        if let Some(content) = content {
            let fit = if self.player.zoomed() {
                ImageStretch::UniformToFill
            } else {
                self.stretch
            };
            picture = picture
                .child(viewbox(self.natural.0, self.natural.1, move |_| content).stretch(fit))
        }
        picture
    }
}
impl RenderOnce for MediaPlayerPresenter {
    fn render(self, w: &mut Window, _: &mut App) -> impl IntoElement {
        let state = self.player.state();
        if state.playing {
            w.request_animation_frame()
        }
        let picture = self.picture(state, None);
        if self.full {
            let size = w.viewport_size();
            deferred(
                anchored()
                    .position(point(px(0.), px(0.)))
                    .child(picture.w(size.width).h(size.height).occlude()),
            )
            .with_priority(25)
            .into_any_element()
        } else {
            picture.size_full().into_any_element()
        }
    }
}

#[derive(IntoElement)]
pub struct MediaPlayerElement {
    id: ElementId,
    player: Option<MediaPlayerHandle>,
    source: Option<MediaPlaybackSource>,
    controls: Option<MediaTransportControls>,
    show_controls: bool,
    poster: Option<AnyElement>,
    stretch: ImageStretch,
    natural: (f32, f32),
    height: f32,
    full: Option<bool>,
    auto_play: bool,
    changed: Option<UiEvent<MediaPlaybackState>>,
    ended: Option<UiAction>,
    full_changed: Option<UiEvent<bool>>,
}
pub fn media_player_element(id: impl Into<ElementId>) -> MediaPlayerElement {
    MediaPlayerElement {
        id: id.into(),
        player: None,
        source: None,
        controls: None,
        poster: None,
        show_controls: false,
        stretch: ImageStretch::Uniform,
        natural: (16., 9.),
        height: 300.,
        full: None,
        auto_play: false,
        changed: None,
        ended: None,
        full_changed: None,
    }
}
impl MediaPlayerElement {
    pub fn set_media_player(mut self, player: MediaPlayerHandle) -> Self {
        self.player = Some(player);
        self
    }
    pub fn media_player(&self) -> Option<&MediaPlayerHandle> {
        self.player.as_ref()
    }
    pub fn source(mut self, source: MediaPlaybackSource) -> Self {
        self.source = Some(source);
        self
    }
    pub fn poster_source(mut self, element: impl IntoElement) -> Self {
        self.poster = Some(element.into_any_element());
        self
    }
    pub fn auto_play(mut self, auto: bool) -> Self {
        self.auto_play = auto;
        self
    }
    pub fn full_window(mut self, full: bool) -> Self {
        self.full = Some(full);
        self
    }
    pub fn stretch(mut self, stretch: ImageStretch) -> Self {
        self.stretch = stretch;
        self
    }
    pub fn natural_size(mut self, width: f32, height: f32) -> Self {
        self.natural = (width, height);
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(1.);
        self
    }
    pub fn transport_controls(mut self, controls: MediaTransportControls) -> Self {
        self.controls = Some(controls);
        self.show_controls = true;
        self
    }
    pub fn transport_controls_enabled(mut self, enabled: bool) -> Self {
        self.show_controls = enabled;
        self
    }
    pub fn on_playback_changed(
        mut self,
        f: impl Fn(MediaPlaybackState, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Rc::new(f));
        self
    }
    pub fn on_media_ended(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.ended = Some(Rc::new(f));
        self
    }
    pub fn on_full_window_changed(
        mut self,
        f: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.full_changed = Some(Rc::new(f));
        self
    }
}

struct Mount {
    source: RefCell<Option<SharedString>>,
    previous: Cell<Option<MediaPlaybackState>>,
    focus: gpui::FocusHandle,
    return_to: RefCell<Option<gpui::FocusHandle>>,
    fullscreen: Cell<bool>,
    requested: Cell<Option<bool>>,
}
impl RenderOnce for MediaPlayerElement {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let player = self
            .player
            .or_else(|| self.controls.as_ref().map(|c| c.player.clone()))
            .unwrap_or_else(|| {
                w.use_keyed_state(("media-session", key), cx, |_, _| {
                    MediaPlayerHandle::default()
                })
                .read(cx)
                .clone()
            });
        let mount = w.use_keyed_state(("media", key), cx, |_, cx| Mount {
            source: Default::default(),
            previous: Default::default(),
            focus: cx.focus_handle().tab_stop(true),
            return_to: Default::default(),
            fullscreen: Default::default(),
            requested: Default::default(),
        });
        let first = mount.read(cx).previous.get().is_none();
        let source_id = self.source.as_ref().map(|s| s.id.clone());
        let changed = mount.read(cx).source.replace(source_id.clone()) != source_id;
        if changed
            && let Some(source) = self.source
            && let Err(error) = player.set_playlist([source])
        {
            player.0.error.replace(Some(error));
        }
        if self.auto_play && (first || changed) {
            let _ = player.play(w);
        }
        if mount.read(cx).requested.replace(self.full) != self.full
            && let Some(value) = self.full
        {
            let _ = player.execute(MediaCommand::FullWindow(value), w);
        }
        let state = player.state();
        let focus = mount.read(cx).focus.clone();
        let full = player.is_full_window();
        if mount.read(cx).fullscreen.replace(full) != full {
            if full {
                mount.read(cx).return_to.replace(w.focused(cx));
                let new_focus = focus.clone();
                w.defer(cx, move |w, cx| w.focus(&new_focus, cx));
            } else if let Some(fh) = mount.read(cx).return_to.take() {
                w.defer(cx, move |w, cx| w.focus(&fh, cx));
            }
            if let Some(cb) = self.full_changed {
                w.defer(cx, move |w, cx| cb(full, w, cx))
            }
        }
        if let Some(old) = mount.read(cx).previous.replace(Some(state))
            && old != state
        {
            if old.playing
                && !state.playing
                && state.duration > 0.
                && state.position >= state.duration
                && let Some(cb) = self.ended
            {
                w.defer(cx, move |w, cx| cb(w, cx));
            }
            if let Some(cb) = self.changed {
                w.defer(cx, move |w, cx| cb(state, w, cx));
            }
        }
        if state.playing {
            w.request_animation_frame()
        }
        let picture = media_player_presenter(player.clone())
            .stretch(self.stretch)
            .natural_size(self.natural.0, self.natural.1)
            .picture(state, self.poster);
        let media = player.clone();
        let hover = player.clone();
        let mut base = focus_target(
            div().id(self.id).relative().flex().flex_col().w_full(),
            key,
            Some(focus.clone()),
            w,
            cx,
        )
        .on_mouse_move(move |_, w, _| hover.show_controls(w))
        .on_key_down(move |event, w, cx| {
            let action = match event.keystroke.key.as_str() {
                "escape" if full => MediaCommand::FullWindow(false),
                "space" if !event.is_held && focus.is_focused(w) => {
                    if state.playing {
                        MediaCommand::Pause
                    } else {
                        MediaCommand::Play
                    }
                }
                _ => return,
            };
            let _ = media.execute(action, w);
            cx.stop_propagation()
        })
        .child(picture);
        if self.show_controls {
            let mut transport = self
                .controls
                .unwrap_or_else(|| media_transport_controls(("transport", key), player.clone()));
            transport.player = player;
            base = base.child(transport);
        }
        if full {
            let size = w.viewport_size();
            let layer = base.w(size.width).h(size.height).occlude();
            div()
                .w_full()
                .h(px(self.height))
                .child(
                    deferred(anchored().position(point(px(0.), px(0.))).child(layer))
                        .with_priority(25),
                )
                .into_any_element()
        } else {
            base.h(px(self.height)).into_any_element()
        }
    }
}

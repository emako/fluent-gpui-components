//! Reusable controls for both local visual timelines and external media sessions.
use crate::{
    ActiveFluentTheme, MediaCommand, MediaPlaybackState, MediaPlayerHandle, anim_key, button,
    controls::callbacks::UiEvent, fluent_text, slider,
};
use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    StatefulInteractiveElement, Styled, Window, container_query, div, px,
};
use std::{collections::HashSet, rc::Rc, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaTransportButton {
    PlayPause,
    Stop,
    FastForward,
    FastRewind,
    SkipForward,
    SkipBackward,
    NextTrack,
    PreviousTrack,
    Volume,
    PlaybackRate,
    Repeat,
    Zoom,
    FullWindow,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FastPlayFallbackBehaviour {
    #[default]
    Skip,
    Disable,
}

#[derive(IntoElement)]
pub struct MediaTransportControls {
    id: ElementId,
    pub(crate) player: MediaPlayerHandle,
    buttons: Vec<MediaTransportButton>,
    disabled: HashSet<MediaTransportButton>,
    seek_visible: bool,
    seek_enabled: bool,
    compact: bool,
    auto: bool,
    volume_slider: bool,
    thumbnail: Option<UiEvent<f64>>,
    command: Option<UiEvent<MediaCommand>>,
    fallback: FastPlayFallbackBehaviour,
}
pub fn media_transport_controls(
    id: impl Into<ElementId>,
    player: MediaPlayerHandle,
) -> MediaTransportControls {
    use MediaTransportButton::*;
    MediaTransportControls {
        id: id.into(),
        player,
        buttons: vec![PlayPause, SkipBackward, SkipForward, Volume, FullWindow],
        disabled: Default::default(),
        seek_visible: true,
        seek_enabled: true,
        compact: false,
        auto: true,
        volume_slider: false,
        thumbnail: None,
        command: None,
        fallback: Default::default(),
    }
}
impl MediaTransportControls {
    pub fn buttons(mut self, items: impl IntoIterator<Item = MediaTransportButton>) -> Self {
        self.buttons.clear();
        for v in items {
            if !self.buttons.contains(&v) {
                self.buttons.push(v)
            }
        }
        self
    }
    pub fn button_visible(mut self, item: MediaTransportButton, visible: bool) -> Self {
        if !visible {
            self.buttons.retain(|v| *v != item)
        } else if !self.buttons.contains(&item) {
            self.buttons.push(item)
        }
        self
    }
    pub fn button_enabled(mut self, item: MediaTransportButton, enabled: bool) -> Self {
        if enabled {
            self.disabled.remove(&item);
        } else {
            self.disabled.insert(item);
        }
        self
    }
    pub fn seek_bar_visible(mut self, value: bool) -> Self {
        self.seek_visible = value;
        self
    }
    pub fn seek_enabled(mut self, value: bool) -> Self {
        self.seek_enabled = value;
        self
    }
    pub fn compact(mut self, value: bool) -> Self {
        self.compact = value;
        self
    }
    pub fn volume_slider_visible(mut self, value: bool) -> Self {
        self.volume_slider = value;
        self
    }
    pub fn fast_play_fallback_behaviour(mut self, value: FastPlayFallbackBehaviour) -> Self {
        self.fallback = value;
        self
    }
    pub fn show_and_hide_automatically(mut self, value: bool) -> Self {
        self.auto = value;
        self
    }
    pub fn show(&self, w: &mut Window) {
        self.player.show_controls(w)
    }
    pub fn hide(&self, w: &mut Window) {
        self.player.hide_controls(w)
    }
    pub fn on_thumbnail_requested(
        mut self,
        cb: impl Fn(f64, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.thumbnail = Some(Rc::new(cb));
        self
    }
    pub fn on_command(
        mut self,
        cb: impl Fn(MediaCommand, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.command = Some(Rc::new(cb));
        self
    }
}
fn time(seconds: f64) -> String {
    let s = seconds.floor() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
struct Action {
    label: &'static str,
    icon: &'static str,
    command: MediaCommand,
    enabled: bool,
}
fn action(
    item: MediaTransportButton,
    player: &MediaPlayerHandle,
    state: MediaPlaybackState,
) -> Action {
    use MediaTransportButton::*;
    let pos = state.position;
    let (label, icon, command) = match item {
        PlayPause if state.playing => ("Pause", "Pause", MediaCommand::Pause),
        PlayPause => ("Play", "Play", MediaCommand::Play),
        Stop => ("Stop", "Stop", MediaCommand::Stop),
        PreviousTrack => ("Previous track", "Previous", MediaCommand::PreviousTrack),
        NextTrack => ("Next track", "Next", MediaCommand::NextTrack),
        SkipBackward => (
            "Back 10 seconds",
            "arrow_undo",
            MediaCommand::Seek((pos - 10.).max(0.)),
        ),
        SkipForward => (
            "Forward 10 seconds",
            "arrow_redo",
            MediaCommand::Seek((pos + 10.).min(state.duration)),
        ),
        FastRewind => (
            "Rewind 30 seconds",
            "rewind",
            MediaCommand::Seek((pos - 30.).max(0.)),
        ),
        FastForward => (
            "Fast forward",
            "fast_forward",
            MediaCommand::SetPlaybackRate(if state.playback_rate >= 8. {
                1.
            } else {
                (state.playback_rate * 2.).max(2.)
            }),
        ),
        Volume if state.muted => ("Unmute", "Mute", MediaCommand::SetMuted(false)),
        Volume => ("Mute", "Volume", MediaCommand::SetMuted(true)),
        PlaybackRate => {
            let rate = [0.5, 1., 1.5, 2.]
                .into_iter()
                .find(|&v| v > state.playback_rate)
                .unwrap_or(0.5);
            ("Playback speed", "", MediaCommand::SetPlaybackRate(rate))
        }
        Repeat => (
            "Repeat",
            "arrow_repeat_all",
            MediaCommand::SetRepeat(!state.repeat),
        ),
        Zoom => (
            "Zoom",
            if player.zoomed() {
                "zoom_out"
            } else {
                "zoom_in"
            },
            MediaCommand::Zoom(!player.zoomed()),
        ),
        FullWindow => (
            "Full window",
            if player.is_full_window() {
                "full_screen_minimize"
            } else {
                "full_screen_maximize"
            },
            MediaCommand::FullWindow(!player.is_full_window()),
        ),
    };
    let enabled = match item {
        NextTrack => player.can_move(true),
        PreviousTrack => player.can_move(false),
        SkipBackward | FastRewind => pos > 0.,
        SkipForward => pos < state.duration,
        PlayPause | FastForward | Stop => state.duration > 0.,
        _ => true,
    };
    Action {
        label,
        icon,
        command,
        enabled,
    }
}
impl RenderOnce for MediaTransportControls {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let player = self.player;
        let state = player.state();
        let visible = player.controls_visible()
            && (!self.auto || !state.playing || player.idle_duration() < Duration::from_secs(3));
        if state.playing {
            w.request_animation_frame()
        }
        if !visible {
            return div().into_any_element();
        }
        let colors = &cx.fluent_theme().colors;
        let mut bar = div()
            .id(self.id)
            .role(Role::Toolbar)
            .aria_label("Media playback")
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(if self.compact { 4. } else { 9. }))
            .bg(colors.ctrl_solid_fill_default);
        let control = player.clone();
        let send: UiEvent<MediaCommand> = Rc::new(move |command, w, cx| {
            if control.execute(command, w).is_ok()
                && let Some(f) = &self.command
            {
                f(command, w, cx)
            }
        });
        if self.seek_visible {
            let seek = send.clone();
            let preview = self.thumbnail;
            bar = bar.child(
                div()
                    .w_full()
                    .h(px(32.))
                    .child(container_query(move |size, _, _| {
                        slider(("seek", key))
                            .accessible_name("Playback position")
                            .width(size.width.into())
                            .range(0., state.duration.max(0.01) as f32)
                            .value(state.position as f32)
                            .step(0.1)
                            .small_change(1.)
                            .large_change(10.)
                            .show_value(false)
                            .enabled(self.seek_enabled && state.duration > 0.)
                            .on_intermediate_value(move |n, w, cx| {
                                if let Some(f) = &preview {
                                    f(n.into(), w, cx)
                                }
                            })
                            .on_change(move |v, w, cx| seek(MediaCommand::Seek(v.into()), w, cx))
                    })),
            );
        }
        let mut actions = div().w_full().flex().flex_wrap().gap(px(4.)).items_center();
        for kind in self.buttons {
            let action = action(kind, &player, state);
            let invoke = send.clone();
            let fallback = self.fallback;
            let target = player.clone();
            let accessible = action.label;
            let enabled = action.enabled && !self.disabled.contains(&kind);
            let mut item = button((accessible, key), "")
                .accessible_name(accessible)
                .subtle()
                .enabled(enabled);
            if kind == MediaTransportButton::PlaybackRate {
                item = item
                    .content(fluent_text(format!("{}×", state.playback_rate)).size(13.))
                    .width(54.)
            } else {
                item = item.icon(action.icon).width(36.)
            }
            if kind == MediaTransportButton::Repeat {
                item = item.toggle_state(crate::CheckState::from_bool(state.repeat));
                if state.repeat {
                    item = item.accent()
                }
            }
            actions = actions.child(item.on_click(move |w, cx| {
                invoke(action.command, w, cx);
                if kind == MediaTransportButton::FastForward
                    && target.last_error().is_some()
                    && fallback == FastPlayFallbackBehaviour::Skip
                {
                    invoke(
                        MediaCommand::Seek((state.position + 30.).min(state.duration)),
                        w,
                        cx,
                    );
                }
            }));
        }
        if self.volume_slider {
            let update = send.clone();
            actions = actions.child(
                slider(("volume", key))
                    .accessible_name("Volume")
                    .width(108.)
                    .range(0., 1.)
                    .value(state.volume as f32)
                    .step(0.01)
                    .show_value(false)
                    .enabled(!self.disabled.contains(&MediaTransportButton::Volume))
                    .on_change(move |v, w, cx| update(MediaCommand::SetVolume(v.into()), w, cx)),
            );
        }
        if !self.compact {
            actions = actions.child(
                div().ml_auto().pr(px(6.)).child(
                    fluent_text(format!(
                        "{} / {}",
                        time(state.position),
                        time(state.duration)
                    ))
                    .size(13.)
                    .secondary(),
                ),
            );
        }
        bar.relative()
            .child(actions)
            .child(crate::anchor_bounds_tracker(key))
            .into_any_element()
    }
}

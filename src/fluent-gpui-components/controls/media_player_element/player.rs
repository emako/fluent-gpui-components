//! Playback control independent of a particular decoder or output device.
use gpui::{AnyElement, IntoElement, SharedString, Window};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

pub type MediaResult<T> = Result<T, SharedString>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediaPlaybackState {
    /// Times and seek targets are in seconds.
    pub duration: f64,
    pub position: f64,
    pub playing: bool,
    pub playback_rate: f64,
    pub volume: f64,
    pub muted: bool,
    pub repeat: bool,
}
impl Default for MediaPlaybackState {
    fn default() -> Self {
        Self {
            duration: 0.,
            position: 0.,
            playing: false,
            playback_rate: 1.,
            volume: 1.,
            muted: false,
            repeat: false,
        }
    }
}
impl MediaPlaybackState {
    pub fn progress(self) -> f64 {
        if self.duration > 0. {
            (self.position / self.duration).clamp(0., 1.)
        } else {
            0.
        }
    }
    fn sanitized(mut self) -> Self {
        if !self.duration.is_finite() || self.duration < 0. {
            self.duration = 0.;
        }
        self.position = if self.position.is_finite() {
            self.position.clamp(0., self.duration)
        } else {
            0.
        };
        self.volume = if self.volume.is_finite() {
            self.volume.clamp(0., 1.)
        } else {
            0.
        };
        if !self.playback_rate.is_finite() {
            self.playback_rate = 1.
        }
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaCommand {
    Play,
    Pause,
    Stop,
    Seek(f64),
    SetVolume(f64),
    SetMuted(bool),
    SetPlaybackRate(f64),
    SetRepeat(bool),
    NextTrack,
    PreviousTrack,
    Zoom(bool),
    FullWindow(bool),
}
/// Attach an app-owned playback session, including native players or streams.
/// The component never opens media URLs or chooses a system audio device.
pub trait MediaPlaybackBackend: 'static {
    fn state(&self) -> MediaPlaybackState;
    fn execute(&self, command: MediaCommand) -> MediaResult<()>;
    fn can_move(&self, _forward: bool) -> bool {
        false
    }
}

/// A timed visual source. The application supplies decoded frames or another
/// GPUI visual. A stable source ID identifies a track across rerenders.
#[derive(Clone)]
pub struct MediaPlaybackSource {
    pub id: SharedString,
    pub duration: f64,
    pub(super) frame: Rc<dyn Fn(MediaPlaybackState) -> AnyElement>,
}
impl MediaPlaybackSource {
    /// Decode an in-memory raster clip once and seek by its GIF/APNG delays.
    /// Reusing a cloned source shares the decoded frames.
    pub fn from_animated_image(id: impl Into<SharedString>, encoded: &[u8]) -> MediaResult<Self> {
        use crate::controls::image::{
            DecodedPayload, paint_decoded_image,
            store::{decode_raster_bytes, frame_index_at},
        };
        use gpui::{Styled, canvas};
        let (width, height, data) = decode_raster_bytes(encoded)
            .ok_or_else(|| SharedString::from("Cannot decode raster clip"))?;
        let DecodedPayload::Raster {
            delays,
            total_duration,
            ..
        } = &data
        else {
            return Err("Expected animated raster".into());
        };
        if delays.len() < 2 || *total_duration <= 0. {
            return Err("Media requires more than one frame".into());
        }
        let duration = *total_duration;
        let payload = Rc::new(data);
        Ok(Self::new(id, duration, move |state| {
            let media = payload.clone();
            canvas(
                |_, _, _| (),
                move |bounds, _, w, cx| {
                    let DecodedPayload::Raster { delays, .. } = media.as_ref() else {
                        return;
                    };
                    let index = if state.progress() >= 1. {
                        delays.len() - 1
                    } else {
                        frame_index_at(state.progress() * duration, delays, duration)
                    };
                    paint_decoded_image(
                        &media,
                        width,
                        height,
                        bounds,
                        crate::ImageStretch::Fill,
                        Default::default(),
                        Default::default(),
                        index,
                        None,
                        w,
                        cx,
                    );
                },
            )
            .size_full()
        }))
    }
    pub fn frame(&self, state: MediaPlaybackState) -> AnyElement {
        (self.frame)(state)
    }

    pub fn new<E: IntoElement>(
        id: impl Into<SharedString>,
        duration: f64,
        frame: impl Fn(MediaPlaybackState) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            duration,
            frame: Rc::new(move |state| frame(state).into_any_element()),
        }
    }
}

pub(super) struct Playback {
    backend: Option<Rc<dyn MediaPlaybackBackend>>,
    clock: Box<dyn Fn() -> Duration>,
    last: Cell<Duration>,
    data: Cell<MediaPlaybackState>,
    playlist: RefCell<Vec<MediaPlaybackSource>>,
    index: Cell<usize>,
    full: Cell<bool>,
    zoom: Cell<bool>,
    shown: Cell<bool>,
    activity: Cell<Duration>,
    pub(super) error: RefCell<Option<SharedString>>,
}

#[derive(Clone)]
pub struct MediaPlayerHandle(pub(super) Rc<Playback>);
impl Default for MediaPlayerHandle {
    fn default() -> Self {
        let start = Instant::now();
        Self::with_clock(move || start.elapsed())
    }
}
impl MediaPlayerHandle {
    pub fn with_clock(clock: impl Fn() -> Duration + 'static) -> Self {
        Self(Rc::new(Playback {
            backend: None,
            last: Cell::new(clock()),
            activity: Cell::new(clock()),
            clock: Box::new(clock),
            data: Default::default(),
            playlist: Default::default(),
            index: Cell::new(0),
            full: Cell::new(false),
            zoom: Cell::new(false),
            shown: Cell::new(true),
            error: Default::default(),
        }))
    }
    pub fn from_backend(backend: impl MediaPlaybackBackend) -> Self {
        let mut handle = Self::default();
        Rc::get_mut(&mut handle.0).unwrap().backend = Some(Rc::new(backend));
        handle
    }
    pub fn set_playlist(
        &self,
        tracks: impl IntoIterator<Item = MediaPlaybackSource>,
    ) -> MediaResult<()> {
        let tracks = tracks.into_iter().collect::<Vec<_>>();
        if tracks
            .iter()
            .any(|s| !s.duration.is_finite() || s.duration < 0.)
        {
            return Err("Invalid media duration".into());
        }
        let mut seen = std::collections::HashSet::new();
        if tracks.iter().any(|s| !seen.insert(&s.id)) {
            return Err("Duplicate media key".into());
        }
        self.0.playlist.replace(tracks);
        self.0.index.set(0);
        let duration = self.source().map_or(0., |s| s.duration);
        self.0.data.set(MediaPlaybackState {
            duration,
            ..Default::default()
        });
        self.0.last.set(self.now());
        Ok(())
    }
    pub fn source(&self) -> Option<MediaPlaybackSource> {
        self.0.playlist.borrow().get(self.0.index.get()).cloned()
    }
    pub fn track_index(&self) -> usize {
        self.0.index.get()
    }
    pub fn can_move(&self, forward: bool) -> bool {
        if let Some(host) = &self.0.backend {
            return host.can_move(forward);
        }
        if forward {
            self.track_index() + 1 < self.0.playlist.borrow().len()
        } else {
            self.track_index() > 0
        }
    }
    pub(crate) fn now(&self) -> Duration {
        (self.0.clock)()
    }
    pub fn state(&self) -> MediaPlaybackState {
        if let Some(host) = &self.0.backend {
            return host.state().sanitized();
        }
        let mut data = self.0.data.get();
        let now = self.now();
        let elapsed = now.saturating_sub(self.0.last.replace(now)).as_secs_f64();
        if data.playing {
            data.position += elapsed * data.playback_rate;
            if data.position >= data.duration {
                if data.repeat && data.duration > 0. {
                    data.position = data.position.rem_euclid(data.duration);
                } else {
                    data.playing = false;
                    data.position = data.duration;
                }
            }
            self.0.data.set(data);
        }
        data
    }
    pub fn last_error(&self) -> Option<SharedString> {
        self.0.error.borrow().clone()
    }
    pub fn is_full_window(&self) -> bool {
        self.0.full.get()
    }
    pub fn zoomed(&self) -> bool {
        self.0.zoom.get()
    }
    pub fn controls_visible(&self) -> bool {
        self.0.shown.get()
    }
    pub fn show_controls(&self, w: &mut Window) {
        self.0.activity.set(self.now());
        self.0.shown.set(true);
        w.refresh()
    }
    pub fn hide_controls(&self, w: &mut Window) {
        self.0.shown.set(false);
        w.refresh()
    }
    pub(crate) fn idle_duration(&self) -> Duration {
        self.now().saturating_sub(self.0.activity.get())
    }
    pub fn play(&self, w: &mut Window) -> MediaResult<()> {
        self.execute(MediaCommand::Play, w)
    }
    pub fn pause(&self, w: &mut Window) -> MediaResult<()> {
        self.execute(MediaCommand::Pause, w)
    }
    pub fn stop(&self, w: &mut Window) -> MediaResult<()> {
        self.execute(MediaCommand::Stop, w)
    }
    pub fn seek(&self, seconds: f64, w: &mut Window) -> MediaResult<()> {
        self.execute(MediaCommand::Seek(seconds), w)
    }
    pub fn set_volume(&self, value: f64, w: &mut Window) -> MediaResult<()> {
        self.execute(MediaCommand::SetVolume(value), w)
    }
    pub fn set_muted(&self, value: bool, w: &mut Window) -> MediaResult<()> {
        self.execute(MediaCommand::SetMuted(value), w)
    }
    pub fn set_repeat(&self, value: bool, w: &mut Window) -> MediaResult<()> {
        self.execute(MediaCommand::SetRepeat(value), w)
    }
    pub fn set_playback_rate(&self, value: f64, w: &mut Window) -> MediaResult<()> {
        self.execute(MediaCommand::SetPlaybackRate(value), w)
    }
    pub fn next_track(&self, w: &mut Window) -> MediaResult<()> {
        self.execute(MediaCommand::NextTrack, w)
    }
    pub fn previous_track(&self, w: &mut Window) -> MediaResult<()> {
        self.execute(MediaCommand::PreviousTrack, w)
    }
    pub fn execute(&self, command: MediaCommand, w: &mut Window) -> MediaResult<()> {
        let result = self.apply(command);
        self.0.error.replace(result.as_ref().err().cloned());
        self.show_controls(w);
        result
    }
    fn apply(&self, command: MediaCommand) -> MediaResult<()> {
        use MediaCommand::*;
        let mut state = self.state();
        let command = match command {
            Seek(t) if t.is_finite() => Seek(t.clamp(0., state.duration)),
            SetVolume(v) if v.is_finite() => SetVolume(v.clamp(0., 1.)),
            SetPlaybackRate(r) if r.is_finite() && r > 0. => SetPlaybackRate(r.clamp(0.25, 8.)),
            Seek(_) | SetVolume(_) | SetPlaybackRate(_) => return Err("Invalid media value".into()),
            Zoom(value) => {
                self.0.zoom.set(value);
                return Ok(());
            }
            FullWindow(value) => {
                self.0.full.set(value);
                return Ok(());
            }
            v => v,
        };
        if let Some(host) = &self.0.backend {
            return host.execute(command);
        }
        match command {
            Play => {
                if state.duration <= 0. {
                    return Err("No playable source".into());
                }
                if state.position >= state.duration {
                    state.position = 0.;
                }
                state.playing = true;
            }
            Pause => state.playing = false,
            Stop => {
                state.playing = false;
                state.position = 0.
            }
            Seek(t) => state.position = t,
            SetVolume(v) => state.volume = v,
            SetMuted(value) => state.muted = value,
            SetRepeat(value) => state.repeat = value,
            SetPlaybackRate(rate) => state.playback_rate = rate,
            NextTrack | PreviousTrack => {
                let forward = command == NextTrack;
                if !self.can_move(forward) {
                    return Err("End of playlist".into());
                }
                self.0.index.set(if forward {
                    self.track_index() + 1
                } else {
                    self.track_index() - 1
                });
                state.position = 0.;
                state.duration = self.source().unwrap().duration;
                if state.duration == 0. {
                    state.playing = false
                }
            }
            Zoom(_) | FullWindow(_) => unreachable!(),
        }
        self.0.data.set(state);
        Ok(())
    }
}

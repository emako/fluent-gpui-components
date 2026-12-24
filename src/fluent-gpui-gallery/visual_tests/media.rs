//! System playback smoke test. Use PCM silence in a memory stream and mute
//! the test player. No system-wide volume or default-device changes.
use crate::state::GalleryApp;
use fluent_gpui_components::{
    MediaCommand, MediaPlaybackBackend, MediaPlaybackState, MediaPlayerHandle, MediaResult,
};
use gpui::{AppContext, WindowHandle};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use windows::{
    Foundation::TimeSpan,
    Media::{
        Core::MediaSource,
        Playback::{MediaPlaybackSession, MediaPlaybackState as SystemState, MediaPlayer},
    },
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
};

struct Host(MediaPlayer, MediaPlaybackSession);
impl MediaPlaybackBackend for Host {
    fn state(&self) -> MediaPlaybackState {
        MediaPlaybackState {
            duration: self.1.NaturalDuration().unwrap().Duration as f64 / 1e7,
            position: self.1.Position().unwrap().Duration as f64 / 1e7,
            playback_rate: self.1.PlaybackRate().unwrap(),
            playing: self.1.PlaybackState().unwrap() == SystemState::Playing,
            volume: self.0.Volume().unwrap(),
            muted: self.0.IsMuted().unwrap(),
            repeat: self.0.IsLoopingEnabled().unwrap(),
        }
    }
    fn execute(&self, command: MediaCommand) -> MediaResult<()> {
        use MediaCommand::*;
        match command {
            Play => self.0.Play(),
            Pause => self.0.Pause(),
            Stop => self
                .0
                .Pause()
                .and_then(|_| self.1.SetPosition(TimeSpan { Duration: 0 })),
            Seek(pos) => self.1.SetPosition(TimeSpan {
                Duration: (pos * 1e7).round() as i64,
            }),
            SetVolume(v) => self.0.SetVolume(v),
            SetMuted(v) => self.0.SetIsMuted(v),
            SetPlaybackRate(v) => self.1.SetPlaybackRate(v),
            SetRepeat(v) => self.0.SetIsLoopingEnabled(v),
            _ => return Err("Unsupported by the single-track test player".into()),
        }
        .map_err(|err| err.to_string().into())
    }
}
fn silent_wave() -> Vec<u8> {
    const LEN: u32 = 16_000 * 2 * 4;
    let mut bytes = Vec::with_capacity(44 + LEN as usize);
    bytes.extend(b"RIFF");
    bytes.extend((LEN + 36).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    for v in [1_u16, 1] {
        bytes.extend(v.to_le_bytes())
    }
    bytes.extend(16_000u32.to_le_bytes());
    bytes.extend(32_000u32.to_le_bytes());
    for v in [2_u16, 16] {
        bytes.extend(v.to_le_bytes())
    }
    bytes.extend(b"data");
    bytes.extend(LEN.to_le_bytes());
    bytes.resize(44 + LEN as usize, 0);
    bytes
}
async fn wait_for(
    player: &MediaPlayerHandle,
    app: &gpui::AsyncApp,
    ready: impl Fn(MediaPlaybackState) -> bool,
) -> MediaPlaybackState {
    let start = Instant::now();
    loop {
        let current = player.state();
        if ready(current) {
            return current;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "MediaPlayer did not reach requested state, {current:?}"
        );
        app.background_executor()
            .timer(Duration::from_millis(16))
            .await;
    }
}
pub(super) async fn check(win: WindowHandle<GalleryApp>, out: &Path, app: &mut gpui::AsyncApp) {
    let stream = InMemoryRandomAccessStream::new().unwrap();
    let writer = DataWriter::CreateDataWriter(&stream).unwrap();
    let wav = silent_wave();
    writer.WriteBytes(&wav).unwrap();
    assert_eq!(
        writer.StoreAsync().unwrap().await.unwrap() as usize,
        wav.len()
    );
    writer.DetachStream().unwrap();
    writer.Close().unwrap();
    stream.Seek(0).unwrap();
    let source = MediaSource::CreateFromStream(&stream, &"audio/wav".into()).unwrap();
    let native = MediaPlayer::new().unwrap();
    native.SetAutoPlay(false).unwrap();
    native.SetIsMuted(true).unwrap();
    native.SetVolume(0.).unwrap();
    native.SetSource(&source).unwrap();
    let session = native.PlaybackSession().unwrap();
    let player = MediaPlayerHandle::from_backend(Host(native.clone(), session));
    let send = |cmd| {
        app.update(|cx| {
            cx.update_window(*win, |_, w, _| player.execute(cmd, w).unwrap())
                .unwrap()
        })
    };
    let opened = wait_for(&player, app, |s| s.duration > 0.).await;
    assert!((opened.duration - 4.).abs() < 0.02 && opened.muted && opened.volume == 0.);
    send(MediaCommand::Play);
    let started = wait_for(&player, app, |s| s.playing && s.position > 0.07).await;
    send(MediaCommand::Pause);
    let paused = wait_for(&player, app, |s| !s.playing).await;
    send(MediaCommand::Seek(2.));
    let sought = wait_for(&player, app, |s| (s.position - 2.).abs() < 0.04).await;
    send(MediaCommand::SetPlaybackRate(1.5));
    send(MediaCommand::SetRepeat(true));
    let configured = wait_for(&player, app, |s| {
        s.repeat && (s.playback_rate - 1.5).abs() < 0.001
    })
    .await;
    send(MediaCommand::Stop);
    let stopped = wait_for(&player, app, |s| !s.playing && s.position < 0.04).await;
    assert!(stopped.muted);
    native.Close().unwrap();
    source.Close().unwrap();
    stream.Close().unwrap();
    let details = serde_json::json!({"engine":"Windows.Media.Playback.MediaPlayer","source":"16 kHz mono PCM silence",
        "muted":opened.muted,"duration_s":opened.duration,"playing_s":started.position,"paused_s":paused.position,
        "seek_s":sought.position,"rate":configured.playback_rate,"repeat":configured.repeat,
        "stopped_s":stopped.position,"closed":true});
    std::fs::write(
        out.join("media-session.json"),
        serde_json::to_string_pretty(&details).unwrap(),
    )
    .unwrap();
    println!(
        "\nPASS Windows MediaPlayer muted 4 s PCM, advanced to {:.3} s, paused, seek {:.3} s, 1.5x, repeat, stop and close",
        started.position, sought.position
    );
}

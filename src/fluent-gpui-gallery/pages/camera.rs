//! Windows camera adapter. The page owns the only preview handle. Navigating
//! away drops it, invalidating the capture task's weak frame sink.
use super::home_settings::{example_section, page_header};
use crate::state::GalleryApp;
use fluent_gpui_components::{
    CameraPreviewHandle, CameraStatus, button, camera_preview, fluent_text,
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

#[derive(Default)]
struct Devices {
    sources: Vec<Source>,
    selected: usize,
}
struct Source {
    id: String,
    name: String,
}
impl Devices {
    fn refresh(&mut self, sources: Vec<Source>) -> Option<usize> {
        let selected = match self.sources.get(self.selected) {
            Some(previous) => sources.iter().position(|s| s.id == previous.id),
            None => (!sources.is_empty()).then_some(0),
        };
        self.sources = sources;
        self.selected = selected.unwrap_or_default();
        selected
    }
}
pub fn render(w: &mut Window, cx: &mut Context<GalleryApp>) -> AnyElement {
    let camera = w
        .use_keyed_state("gallery-camera", cx, |_, _| CameraPreviewHandle::default())
        .read(cx)
        .clone();
    let devices = w.use_keyed_state("gallery-camera-devices", cx, |_, _| Devices::default());
    let active = matches!(
        camera.status(),
        CameraStatus::Starting | CameraStatus::Streaming
    );
    let mut actions = div().flex().flex_wrap().items_center().gap(px(12.));
    if !devices.read(cx).sources.is_empty() {
        let choice = devices.clone();
        actions = actions.child(
            fluent_gpui_components::combo_box(
                "camera-choice",
                devices.read(cx).sources.iter().map(|s| s.name.clone()),
            )
            .selected(Some(devices.read(cx).selected))
            .enabled(!active)
            .on_select(move |i, _, cx| {
                choice.update(cx, |d, cx| {
                    d.selected = i;
                    cx.notify();
                })
            }),
        );
    }
    let click = camera.clone();
    actions = actions.child(
        button(
            "camera-power",
            if active {
                "Stop camera"
            } else {
                "Start camera"
            },
        )
        .on_click(move |w, cx| {
            if active {
                click.stop(w);
            } else {
                start(click.start(w), devices.clone(), cx);
            }
        }),
    );
    if let Some(frame) = camera.frame() {
        actions =
            actions.child(fluent_text(format!("{} × {}", frame.width, frame.height)).secondary());
    }
    div().flex().flex_col().gap(px(16.)).w_full()
        .child(page_header("CameraPreview","Start a live preview. Stop to switch cameras. Leaving this page stops capture. No audio or video is recorded."))
        .child(example_section("Color video",div().w_full().flex().flex_col().gap(px(12.))
            .child(camera_preview("capture",camera)).child(actions),None)).into_any_element()
}

#[cfg(not(windows))]
fn start(
    sink: fluent_gpui_components::CameraFrameSink,
    _: gpui::Entity<Devices>,
    _: &mut gpui::App,
) {
    sink.fail("This example requires a Windows camera source.");
}
#[cfg(windows)]
fn start(
    sink: fluent_gpui_components::CameraFrameSink,
    devices: gpui::Entity<Devices>,
    cx: &mut gpui::App,
) {
    let executor = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        if let Err(e) = capture(&sink, executor, |sources| {
            cx.update(|cx| {
                devices.update(cx, |d, cx| {
                    let index = d.refresh(sources);
                    cx.notify();
                    index
                })
            })
        })
        .await
        {
            sink.fail(format!("Camera unavailable. {e}"));
        }
    })
    .detach();
}

#[cfg(windows)]
async fn capture(
    sink: &fluent_gpui_components::CameraFrameSink,
    executor: gpui::BackgroundExecutor,
    choose: impl FnOnce(Vec<Source>) -> Option<usize>,
) -> windows::core::Result<()> {
    use windows::{
        Foundation::TypedEventHandler,
        Media::{
            Capture::{
                Frames::{
                    MediaFrameArrivedEventArgs, MediaFrameReader, MediaFrameReaderStartStatus,
                    MediaFrameSourceGroup, MediaFrameSourceKind,
                },
                MediaCapture, MediaCaptureInitializationSettings, MediaCaptureMemoryPreference,
                MediaCaptureSharingMode, MediaStreamType, StreamingCaptureMode,
            },
            MediaProperties::MediaEncodingSubtypes,
        },
        Storage::Streams::{Buffer, DataReader},
    };
    let groups = MediaFrameSourceGroup::FindAllAsync()?.await?;
    let mut sources = vec![];
    let mut names = vec![];
    for group in groups {
        let mut best = None;
        for info in group.SourceInfos()? {
            if info.SourceKind()? != MediaFrameSourceKind::Color {
                continue;
            }
            match info.MediaStreamType()? {
                MediaStreamType::VideoPreview => {
                    best = Some(info.Id()?);
                    break;
                }
                MediaStreamType::VideoRecord => best = Some(info.Id()?),
                _ => {}
            }
        }
        if let Some(id) = best {
            names.push(Source {
                id: group.Id()?.to_string(),
                name: group.DisplayName()?.to_string(),
            });
            sources.push((group, id));
        }
    }
    if !sink.active() {
        return Ok(());
    }
    let selected = choose(names);
    let Some((group, id)) = selected.and_then(|i| sources.get(i)) else {
        sink.fail(if sources.is_empty() {
            "No color camera found."
        } else {
            "The selected camera was disconnected. Choose a camera and try again."
        });
        return Ok(());
    };
    let settings = MediaCaptureInitializationSettings::new()?;
    settings.SetSourceGroup(group)?;
    settings.SetSharingMode(MediaCaptureSharingMode::SharedReadOnly)?;
    settings.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
    settings.SetMemoryPreference(MediaCaptureMemoryPreference::Cpu)?;
    // Close in reverse acquisition order on success, cancellation or any WinRT error.
    struct Session {
        capture: MediaCapture,
        reader: Option<MediaFrameReader>,
        token: Option<i64>,
    }
    impl Drop for Session {
        fn drop(&mut self) {
            if let Some(reader) = &self.reader {
                if let Some(token) = self.token {
                    let _ = reader.RemoveFrameArrived(token);
                }
                let _ = reader.Close();
            }
            let _ = self.capture.Close();
        }
    }
    let mut session = Session {
        capture: MediaCapture::new()?,
        reader: None,
        token: None,
    };
    let capture = &session.capture;
    capture.InitializeWithSettingsAsync(&settings)?.await?;
    if !sink.active() {
        return Ok(());
    }
    let source = capture.FrameSources()?.Lookup(id)?;
    let reader = capture
        .CreateFrameReaderWithSubtypeAsync(&source, &MediaEncodingSubtypes::Bgra8()?)?
        .await?;
    session.reader = Some(reader.clone());
    if !sink.active() {
        return Ok(());
    }
    let frames = sink.clone();
    let token = reader.FrameArrived(&TypedEventHandler::<
        MediaFrameReader,
        MediaFrameArrivedEventArgs,
    >::new(move |reader, _| {
        if !frames.active() {
            return Ok(());
        }
        let Some(reader) = reader.as_ref() else {
            return Ok(());
        };
        let Ok(frame) = reader.TryAcquireLatestFrame() else {
            return Ok(());
        };
        let result = (|| -> windows::core::Result<()> {
            let bitmap = frame.VideoMediaFrame()?.SoftwareBitmap()?;
            let (w, h) = (bitmap.PixelWidth()? as u32, bitmap.PixelHeight()? as u32);
            let Some(len) = w.checked_mul(h).and_then(|n| n.checked_mul(4)) else {
                frames.fail("Invalid camera frame size.");
                return Ok(());
            };
            let buffer = Buffer::Create(len)?;
            bitmap.CopyToBuffer(&buffer)?;
            let mut bytes = vec![0; len as usize];
            DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
            for pixel in bytes.chunks_exact_mut(4) {
                pixel[3] = 255;
            }
            frames.submit(w, h, bytes);
            Ok(())
        })();
        let _ = frame.Close();
        if let Err(e) = result {
            frames.fail(e.to_string());
        }
        Ok(())
    }))?;
    session.token = Some(token);
    if !sink.active() {
        return Ok(());
    }
    let status = reader.StartAsync()?.await?;
    if status == MediaFrameReaderStartStatus::Success {
        let started = std::time::Instant::now();
        while sink.active() {
            executor.timer(std::time::Duration::from_millis(80)).await;
            if sink.stalled(started, std::time::Duration::from_secs(8)) {
                sink.fail("No frames received. Check the camera connection.");
            }
        }
        reader.StopAsync()?.await?;
    } else {
        sink.fail(format!("Camera could not start ({status:?})."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_name_devices_keep_their_identity_and_disconnect_does_not_switch_cameras() {
        let device = |id: &str| Source {
            id: id.to_owned(),
            name: "USB camera".into(),
        };
        let mut list = Devices::default();
        assert_eq!(list.refresh(vec![device("left"), device("right")]), Some(0));
        list.selected = 1;
        assert_eq!(list.refresh(vec![device("right"), device("left")]), Some(0));
        assert_eq!(list.refresh(vec![device("left")]), None);
    }
}

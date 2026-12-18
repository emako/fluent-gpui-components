use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hasher};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{AnyWindowHandle, App, ElementId, Global, RenderImage, Task, Window};

use super::store::{
    DecodedPayload, FluentImageSource, decode_raster_at, frame_index_at, probe_dimensions,
    read_source_bytes,
};
use super::{ImageStretch, measure_image_size};
use crate::motion::FluentAnimator;

pub(super) type Dimensions = (u32, u32);
type Natural = (f32, f32);
type Lookup = (Option<Natural>, Option<Arc<DecodedPayload>>, bool);
const BUDGET: usize = 32 * 1024 * 1024;
const IDLE: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DisplayRequest {
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub stretch: ImageStretch,
    pub scale: f32,
}

impl DisplayRequest {
    const ORIGINAL: Self = Self {
        width: None,
        height: None,
        stretch: ImageStretch::None,
        scale: 1.0,
    };

    pub fn avatar(diameter: f32, scale: f32) -> Self {
        Self {
            width: Some(diameter),
            height: Some(diameter),
            stretch: ImageStretch::UniformToFill,
            scale,
        }
    }

    fn target(self, natural: Natural) -> Dimensions {
        let (nw, nh) = natural;
        let (w, h) = measure_image_size(self.width, self.height, Some(natural), self.stretch);
        let sx = f64::from(w) * f64::from(self.scale) / f64::from(nw);
        let sy = f64::from(h) * f64::from(self.scale) / f64::from(nh);
        // Fill stretches at paint time. Keep enough detail along both axes.
        let ratio = match self.stretch {
            ImageStretch::None => 1.0,
            ImageStretch::Uniform => sx.min(sy),
            ImageStretch::Fill | ImageStretch::UniformToFill => sx.max(sy),
        }
        .min(1.0);
        let pixels = |n: f32| (f64::from(n) * ratio).ceil().max(1.0) as u32;
        (pixels(nw), pixels(nh))
    }
}

fn area((w, h): Dimensions) -> u64 {
    u64::from(w) * u64::from(h)
}

struct SourceProbe {
    bytes: Arc<[u8]>,
    natural: Natural,
    svg: bool,
    file_hash: Option<u64>,
}

impl SourceProbe {
    fn read(source: &FluentImageSource) -> Option<Self> {
        let bytes = read_source_bytes(source)?;
        let natural = probe_dimensions(source, &bytes)?;
        let svg = source.is_svg_hint();
        // Only file-backed rasters reopen the path for additional variants.
        // Hash the decoder's snapshot, independent of file timestamps and size.
        let file_hash = (!svg && matches!(source, FluentImageSource::Path(_))).then(|| {
            let mut hasher = DefaultHasher::new();
            hasher.write(&bytes);
            hasher.finish()
        });
        Some(Self {
            bytes,
            natural,
            svg,
            file_hash,
        })
    }
}

#[derive(Default)]
struct SourceEntry {
    natural: Option<Natural>,
    file_hash: Option<u64>,
    svg: Option<Arc<DecodedPayload>>,
    variants: HashMap<Dimensions, Arc<DecodedPayload>>,
    // Previous frames can still reference the old file's atlas tiles.
    superseded: Vec<Arc<DecodedPayload>>,
    failed: bool,
    pending: Option<Pending>,
    last_access: Option<Instant>,
}

#[derive(Default)]
struct Pending {
    id: u64,
    // Each waiting element tree holds a clone until it leaves the frame.
    consumers: Arc<()>,
    external: bool,
    requests: Vec<DisplayRequest>,
    waiters: HashSet<AnyWindowHandle>,
}

impl SourceEntry {
    fn apply_probe(&mut self, probe: &SourceProbe) -> bool {
        let changed = self.natural.is_some()
            && (self.natural != Some(probe.natural) || self.file_hash != probe.file_hash);
        if changed {
            self.superseded
                .extend(self.variants.drain().map(|(_, payload)| payload));
        }
        self.file_hash = probe.file_hash;
        self.natural = Some(probe.natural);
        changed
    }

    fn access(
        &mut self,
        request: DisplayRequest,
        usage: &mut HashMap<usize, Usage>,
        now: Instant,
    ) -> (Lookup, bool) {
        self.last_access = Some(now);
        let (mut payload, satisfied) = self.lookup(request);
        // Original-size and nine-grid requests cannot use a thumbnail.
        if !satisfied && request.stretch == ImageStretch::None {
            payload = None;
        }
        if let Some(DecodedPayload::Raster { image, .. }) = payload.as_deref()
            && let Some(usage) = usage.get_mut(&image.id.0)
        {
            usage.last_used = now;
            usage.idle_since = Some(now);
            usage.awaiting_paint = false;
        }
        ((self.natural, payload, self.failed), satisfied)
    }

    fn lookup(&self, request: DisplayRequest) -> (Option<Arc<DecodedPayload>>, bool) {
        if let Some(svg) = &self.svg {
            return (Some(svg.clone()), true);
        }
        let Some(natural) = self.natural else {
            return (None, false);
        };
        let target = request.target(natural);
        let best = self
            .variants
            .keys()
            .copied()
            .filter(|&(w, h)| w >= target.0 && h >= target.1)
            .min_by_key(|&size| area(size));
        // Keep drawing the previous image while a better match is in flight.
        let fallback =
            best.or_else(|| self.variants.keys().copied().max_by_key(|&size| area(size)));
        (
            fallback.map(|size| self.variants[&size].clone()),
            best.is_some_and(|size| area(size) <= area(target).saturating_mul(2)),
        )
    }
}

impl Pending {
    fn active(&self) -> bool {
        self.external || Arc::strong_count(&self.consumers) > 1
    }

    fn largest_target(&self, natural: Natural) -> Option<Dimensions> {
        self.requests
            .iter()
            .map(|req| req.target(natural))
            .max_by_key(|&d| area(d))
    }
}

struct Usage {
    bytes: usize,
    last_used: Instant,
    idle_since: Option<Instant>,
    // Completion can precede the first paint by several event-loop turns.
    awaiting_paint: bool,
}

impl Usage {
    fn new(image: &RenderImage, now: Instant) -> Self {
        let bytes = (0..image.frame_count())
            .filter_map(|i| image.as_bytes(i))
            .fold(0usize, |bytes, frame| bytes.saturating_add(frame.len()));
        Self {
            bytes,
            last_used: now,
            idle_since: Some(now),
            awaiting_paint: true,
        }
    }
}

/// Counters for comparing cache behavior with process and GPU measurements.
#[derive(Default, Debug, Clone, Copy)]
pub struct ImageCacheStats {
    pub decodes: u64,
    pub hits: u64,
    pub stale_results: u64,
    pub evictions: u64,
    pub retained_bytes: usize,
    pub pending: usize,
    pub images: usize,
}

/// App-wide decoded image cache. A source shares one probe and at most one
/// in-flight decode across display sizes and windows.
#[derive(Default)]
pub struct FluentImageStore {
    entries: HashMap<String, SourceEntry>,
    usage: HashMap<usize, Usage>,
    next_request: u64,
    trim_scheduled: bool,
    idle_timer: Option<Task<()>>,
    stats: ImageCacheStats,
    playback_starts: HashMap<u64, f64>,
    reported: HashMap<u64, u8>,
}

impl Global for FluentImageStore {}

impl FluentImageStore {
    pub fn init(cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
    }

    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub fn global_mut(cx: &mut App) -> &mut Self {
        cx.global_mut::<Self>()
    }

    pub fn cache_stats(&self) -> ImageCacheStats {
        ImageCacheStats {
            retained_bytes: self.usage.values().map(|u| u.bytes).sum(),
            images: self.usage.len(),
            pending: self
                .entries
                .values()
                .filter(|e| e.pending.is_some())
                .count(),
            ..self.stats
        }
    }

    /// Preserve the original full-resolution API for external users.
    pub fn ensure_and_get(
        source: &FluentImageSource,
        window: &Window,
        cx: &mut App,
    ) -> Option<Lookup> {
        Self::request(
            source,
            DisplayRequest::ORIGINAL,
            window.window_handle(),
            None,
            cx,
        )
    }

    pub(crate) fn request_for_display(
        source: &FluentImageSource,
        request: DisplayRequest,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Lookup> {
        Self::request(source, request, window.window_handle(), Some(window), cx)
    }

    fn request(
        source: &FluentImageSource,
        request: DisplayRequest,
        handle: AnyWindowHandle,
        window: Option<&mut Window>,
        cx: &mut App,
    ) -> Option<Lookup> {
        if request.width.is_some_and(|v| v <= 0.0) || request.height.is_some_and(|v| v <= 0.0) {
            return None;
        }
        Self::init(cx);
        let key = source.cache_key();
        let store = Self::global_mut(cx);
        let entry = store.entries.entry(key.clone()).or_default();
        let (result, satisfied) = entry.access(request, &mut store.usage, Instant::now());
        if satisfied {
            store.stats.hits += 1;
        } else if !entry.failed {
            // A new subscriber can arrive before the deferred trim for the
            // previous tree. Never revive a job whose completion was discarded.
            if entry.pending.as_ref().is_some_and(|p| !p.active()) {
                entry.pending = None;
            }
            let start = entry.pending.is_none();
            let pending = entry.pending.get_or_insert_with(|| {
                store.next_request += 1;
                Pending {
                    id: store.next_request,
                    ..Pending::default()
                }
            });
            pending.waiters.insert(handle);
            if !pending.requests.contains(&request) {
                pending.requests.push(request);
            }
            let id = pending.id;
            if let Some(window) = window {
                let consumers = pending.consumers.clone();
                window.use_keyed_state(("fluent-image-request", id), cx, |_, cx| {
                    cx.on_release(|_, cx| Self::schedule_trim(cx)).detach();
                    consumers
                });
            } else {
                pending.external = true;
            }
            if start {
                let source = source.clone();
                // Let siblings register their display sizes before picking a target.
                cx.defer(move |cx| Self::load(source, key, id, cx));
            }
        }
        Some(result)
    }

    fn current(&mut self, key: &str, id: u64) -> Option<&mut SourceEntry> {
        let entry = self.entries.get_mut(key).filter(|entry| {
            entry
                .pending
                .as_ref()
                .is_some_and(|p| p.id == id && p.active())
        });
        if entry.is_none() {
            self.stats.stale_results += 1;
        }
        entry
    }

    fn load(source: FluentImageSource, key: String, id: u64, cx: &mut App) {
        if Self::global_mut(cx).current(&key, id).is_none() {
            return;
        }
        let renderer = cx.svg_renderer();
        let bg = cx.background_executor().clone();
        // App-owned work survives the first requesting window closing.
        cx.spawn(async move |cx| {
            let probe = bg.spawn(async move { SourceProbe::read(&source) }).await;
            let Some(probe) = probe else {
                cx.update(|cx| Self::finish(&key, id, None, cx));
                return;
            };
            let target = cx.update(|cx| {
                let store = Self::global_mut(cx);
                let entry = store.current(&key, id)?;
                let first = entry.natural.is_none();
                let changed = entry.apply_probe(&probe);
                let pending = entry.pending.as_ref()?;
                let target = pending.largest_target(probe.natural)?;
                let windows = first.then(|| pending.waiters.clone());
                store.stats.decodes += 1;
                if changed {
                    // Other windows may be showing a previously satisfied size.
                    cx.refresh_windows();
                    Self::schedule_trim(cx);
                } else if let Some(windows) = windows {
                    Self::refresh(windows, cx);
                }
                Some(target)
            });
            let Some(target) = target else { return };
            let SourceProbe { bytes, svg, .. } = probe;
            let decoded = bg
                .spawn(async move {
                    if svg {
                        Some(DecodedPayload::Svg {
                            parsed: Arc::new(renderer.parse_svg(&bytes).ok()?),
                            raster_cache: Mutex::new(HashMap::new()),
                        })
                    } else {
                        decode_raster_at(&bytes, Some(target)).map(|(_, _, data)| data)
                    }
                })
                .await;
            cx.update(|cx| Self::finish(&key, id, decoded.map(|p| (target, p)), cx));
        })
        .detach();
    }

    fn refresh(windows: HashSet<AnyWindowHandle>, cx: &mut App) {
        for handle in windows {
            let _ = handle.update(cx, |_, window, _| window.refresh());
        }
    }

    fn finish(key: &str, id: u64, result: Option<(Dimensions, DecodedPayload)>, cx: &mut App) {
        let store = Self::global_mut(cx);
        let Some(entry) = store.current(key, id) else {
            return;
        };
        let windows = entry.pending.take().unwrap().waiters;
        let now = Instant::now();
        entry.last_access = Some(now);
        match result {
            Some((_, svg @ DecodedPayload::Svg { .. })) => entry.svg = Some(Arc::new(svg)),
            Some((size, raster)) => {
                let DecodedPayload::Raster { image, .. } = &raster else {
                    unreachable!()
                };
                let usage = (image.id.0, Usage::new(image, now));
                entry.variants.insert(size, Arc::new(raster));
                store.usage.insert(usage.0, usage.1);
            }
            None => entry.failed = true,
        }
        Self::refresh(windows, cx);
        Self::schedule_trim(cx);
    }

    /// Hold the actual tile while it belongs to any rendered element tree.
    /// GPUI preserves element state when replaying a cached view, including
    /// windows that have not drawn since a different window changed pages.
    pub(super) fn pin(image: &Arc<RenderImage>, window: &mut Window, cx: &mut App) {
        let now = Instant::now();
        let store = Self::global_mut(cx);
        let usage = store
            .usage
            .entry(image.id.0)
            .or_insert_with(|| Usage::new(image, now));
        usage.awaiting_paint = false;
        usage.idle_since = None;
        usage.last_used = now;
        window.use_keyed_state(("fluent-image-tile", image.id.0), cx, |_, cx| {
            cx.on_release(|_, cx| Self::schedule_trim(cx)).detach();
            Self::schedule_trim(cx);
            image.clone()
        });
    }

    // Use the GPUI entity identity to isolate callbacks and playback across
    // windows and parent subtrees, even when the local element IDs match.
    pub(super) fn track_instance(key: ElementId, window: &mut Window, cx: &mut App) -> u64 {
        window
            .use_keyed_state(key, cx, |_, cx| {
                let instance = cx.entity_id().as_u64();
                cx.on_release(move |_, cx| {
                    let store = Self::global_mut(cx);
                    store.playback_starts.remove(&instance);
                    store.reported.remove(&instance);
                })
                .detach();
            })
            .entity_id()
            .as_u64()
    }

    fn schedule_trim(cx: &mut App) {
        let store = Self::global_mut(cx);
        if store.trim_scheduled {
            return;
        }
        store.trim_scheduled = true;
        // Run outside the draw/update borrow: all windows are then in App.
        cx.spawn(async |cx| {
            cx.update(|cx| {
                Self::global_mut(cx).trim_scheduled = false;
                Self::trim(None, false, cx);
            });
        })
        .detach();
    }

    /// Apply the byte budget and idle deadline without disturbing active views.
    pub fn trim_idle(window: &mut Window, cx: &mut App) {
        Self::trim(Some(window), false, cx);
    }

    /// Explicit memory-pressure hook. Active tiles remain drawable.
    pub fn clear_unused(window: &mut Window, cx: &mut App) {
        Self::trim(Some(window), true, cx);
    }

    fn trim(mut window: Option<&mut Window>, clear: bool, cx: &mut App) {
        if !cx.has_global::<Self>() {
            return;
        }
        let now = Instant::now();
        let (removed, deadline) = Self::global_mut(cx).collect_unused(now, BUDGET, clear);
        for image in removed {
            cx.drop_image(image, window.as_deref_mut());
        }
        let timer = deadline.map(|when| {
            let timer = cx
                .background_executor()
                .timer(when.saturating_duration_since(now));
            cx.spawn(async move |cx| {
                timer.await;
                cx.update(Self::schedule_trim);
            })
        });
        Self::global_mut(cx).idle_timer = timer;
    }

    fn collect_unused(
        &mut self,
        now: Instant,
        budget: usize,
        clear: bool,
    ) -> (Vec<Arc<RenderImage>>, Option<Instant>) {
        let mut total = 0usize;
        let mut candidates = Vec::new();
        let mut deadline = None;
        let mut wake_at = |when: Instant| {
            deadline = Some(deadline.map_or(when, |prev: Instant| prev.min(when)));
        };
        let mut removed = Vec::new();
        for entry in self.entries.values_mut() {
            entry.superseded.retain(|payload| {
                let DecodedPayload::Raster { image, .. } = payload.as_ref() else {
                    unreachable!()
                };
                if Arc::strong_count(payload) > 1 || Arc::strong_count(image) > 1 {
                    total = total.saturating_add(self.usage[&image.id.0].bytes);
                    wake_at(now + IDLE);
                    return true;
                }
                self.usage.remove(&image.id.0);
                removed.push(image.clone());
                false
            });
            entry.visit_images(|image, held| {
                let usage = self
                    .usage
                    .entry(image.id.0)
                    .or_insert_with(|| Usage::new(image, now));
                total = total.saturating_add(usage.bytes);
                if held || Arc::strong_count(image) > 1 {
                    usage.idle_since = None;
                    // External callers may retain a payload without an element.
                    wake_at(now + IDLE);
                    return;
                }
                let expires = *usage.idle_since.get_or_insert(now) + IDLE;
                if usage.awaiting_paint && expires > now && !clear {
                    wake_at(expires);
                } else {
                    candidates.push((usage.last_used, image.id.0, expires, usage.bytes));
                }
            });
        }
        candidates.sort_unstable();
        let mut retired = HashSet::new();
        for (_, id, expires, bytes) in candidates {
            if clear || expires <= now || total > budget {
                retired.insert(id);
                self.usage.remove(&id);
                total = total.saturating_sub(bytes);
            } else {
                wake_at(expires);
            }
        }

        self.entries.retain(|_, entry| {
            entry.remove_images(&retired, &mut removed);
            if entry.pending.as_ref().is_some_and(|p| !p.active()) {
                entry.pending = None;
            }
            if entry.pending.is_some() || !entry.variants.is_empty() || !entry.superseded.is_empty()
            {
                return true;
            }
            if let Some(svg) = &entry.svg {
                if Arc::strong_count(svg) > 1 {
                    wake_at(now + IDLE);
                    return true;
                }
                if let DecodedPayload::Svg { raster_cache, .. } = svg.as_ref() {
                    if !raster_cache.lock().unwrap().is_empty() {
                        return true;
                    }
                }
            }
            if entry.failed || entry.svg.is_some() {
                let expires = entry.last_access.unwrap_or(now) + IDLE;
                if !clear && expires > now {
                    wake_at(expires);
                    return true;
                }
            }
            false
        });
        self.stats.evictions += removed.len() as u64;
        (removed, deadline)
    }

    /// Resolve current frame index and playing status for an animated image instance,
    /// matching `flux_image_frame` & `flux_image_playing` in `vendor/fluxent/src/render/flux_image.c`.
    pub fn step_playback(
        instance_key: u64,
        payload: &DecodedPayload,
        window: &Window,
        cx: &mut App,
    ) -> usize {
        let DecodedPayload::Raster {
            image,
            delays,
            total_duration,
            plays,
        } = payload
        else {
            return 0;
        };
        let nframe = image.frame_count();
        if nframe <= 1 || *total_duration <= 0.0 {
            return 0;
        }
        let now = FluentAnimator::global(cx).now();
        let start = *Self::global_mut(cx)
            .playback_starts
            .entry(instance_key)
            .or_insert(now);
        let elapsed = (now - start).max(0.0);
        let playing = *plays == 0 || elapsed < *total_duration * (*plays as f64);
        if !playing {
            return nframe - 1;
        }
        let frame_idx = frame_index_at(elapsed, delays, *total_duration);
        FluentAnimator::schedule_frame(window, cx);
        frame_idx
    }

    /// Track one-shot `on_opened` / `on_failed` reporting per element instance.
    pub fn take_report_event(
        instance_key: u64,
        ready: bool,
        failed: bool,
        cx: &mut App,
    ) -> Option<bool> {
        if !ready && !failed {
            return None;
        }
        let store = Self::global_mut(cx);
        if store.reported.contains_key(&instance_key) {
            return None;
        }
        store
            .reported
            .insert(instance_key, if failed { 2 } else { 1 });
        Some(!failed)
    }
}

impl SourceEntry {
    fn visit_images(&self, mut visit: impl FnMut(&Arc<RenderImage>, bool)) {
        for payload in self.variants.values() {
            if let DecodedPayload::Raster { image, .. } = payload.as_ref() {
                visit(image, Arc::strong_count(payload) > 1);
            }
        }
        if let Some(DecodedPayload::Svg { raster_cache, .. }) = self.svg.as_deref() {
            for image in raster_cache.lock().unwrap().values() {
                visit(image, false);
            }
        }
    }

    fn remove_images(&mut self, retired: &HashSet<usize>, removed: &mut Vec<Arc<RenderImage>>) {
        let mut retain = |image: &Arc<RenderImage>| {
            if retired.contains(&image.id.0) {
                removed.push(image.clone());
                false
            } else {
                true
            }
        };
        self.variants.retain(|_, payload| {
            let DecodedPayload::Raster { image, .. } = payload.as_ref() else {
                unreachable!()
            };
            retain(image)
        });
        if let Some(DecodedPayload::Svg { raster_cache, .. }) = self.svg.as_deref() {
            raster_cache
                .lock()
                .unwrap()
                .retain(|_, image| retain(image));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Frame, RgbaImage};
    use smallvec::smallvec;

    fn add_image(
        store: &mut FluentImageStore,
        key: &str,
        now: Instant,
        size: Dimensions,
    ) -> Arc<RenderImage> {
        let image = Arc::new(RenderImage::new(smallvec![Frame::new(RgbaImage::new(
            size.0, size.1
        ))]));
        let entry = store.entries.entry(key.to_owned()).or_default();
        entry.natural = Some((size.0 as f32, size.1 as f32));
        entry.variants.insert(
            size,
            Arc::new(DecodedPayload::Raster {
                image: image.clone(),
                delays: vec![0.0],
                total_duration: 0.0,
                plays: 0,
            }),
        );
        let mut usage = Usage::new(&image, now);
        usage.awaiting_paint = false;
        store.usage.insert(image.id.0, usage);
        image
    }

    #[test]
    fn reprobe_replaces_all_variants_even_when_file_dimensions_match() {
        let path = std::env::temp_dir().join(format!(
            "fluent-image-{}-{}.png",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let source = FluentImageSource::from_path(&path);
        let key = source.cache_key();
        let write_and_probe = |size, red| {
            RgbaImage::from_pixel(size, size, image::Rgba([red, 0, 0, 255]))
                .save(&path)
                .unwrap();
            SourceProbe::read(&source).unwrap()
        };
        let original = write_and_probe(200, 0);
        let unchanged = SourceProbe::read(&source).unwrap();
        let recolored = write_and_probe(200, 255);
        let smaller = write_and_probe(100, 255);
        std::fs::remove_file(&path).unwrap();

        for replacement in [recolored, smaller] {
            let mut store = FluentImageStore::default();
            let now = Instant::now();
            let entry = store.entries.entry(key.clone()).or_default();
            assert!(!entry.apply_probe(&original));
            let pin = add_image(&mut store, &key, now, (120, 120));
            let idle = add_image(&mut store, &key, now, (200, 200)).id;
            let entry = store.entries.get_mut(&key).unwrap();
            assert!(!entry.apply_probe(&unchanged));
            assert!(entry.lookup(DisplayRequest::ORIGINAL).1);
            assert!(!entry.lookup(DisplayRequest::avatar(24., 1.)).1);

            assert!(entry.apply_probe(&replacement));
            assert_eq!(entry.natural, Some(replacement.natural));
            assert!(entry.lookup(DisplayRequest::ORIGINAL).0.is_none());
            assert!(entry.lookup(DisplayRequest::avatar(120., 1.)).0.is_none());
            let (removed, _) = store.collect_unused(now, BUDGET, false);
            assert_eq!(removed.len(), 1);
            assert_eq!(removed[0].id, idle);
            assert_eq!(store.cache_stats().retained_bytes, 120 * 120 * 4);

            let pinned_id = pin.id;
            drop(pin);
            let (removed, _) = store.collect_unused(now, BUDGET, false);
            assert_eq!(removed.len(), 1);
            assert_eq!(removed[0].id, pinned_id);
            assert_eq!(store.cache_stats().images, 0);
            assert_eq!(store.cache_stats().evictions, 2);
        }
    }

    #[test]
    fn original_hits_extend_idle_deadline_without_holding_the_payload() {
        let mut store = FluentImageStore::default();
        let mut now = Instant::now();
        let id = add_image(&mut store, "photo", now, (120, 120)).id;
        for _ in 0..5 {
            now += IDLE / 2;
            let entry = store.entries.get_mut("photo").unwrap();
            let ((_, payload, _), hit) =
                entry.access(DisplayRequest::ORIGINAL, &mut store.usage, now);
            assert!(hit && payload.is_some());
            drop(payload);
            let (removed, deadline) = store.collect_unused(now, BUDGET, false);
            assert!(removed.is_empty());
            assert_eq!(deadline, Some(now + IDLE));
        }
        let (removed, deadline) = store.collect_unused(now + IDLE, BUDGET, false);
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].id, id);
        assert!(deadline.is_none());
    }

    #[test]
    fn original_miss_does_not_extend_thumbnail_lifetime() {
        let mut store = FluentImageStore::default();
        let now = Instant::now();
        add_image(&mut store, "photo", now, (24, 24));
        let entry = store.entries.get_mut("photo").unwrap();
        entry.natural = Some((120., 120.));
        let ((_, payload, _), hit) =
            entry.access(DisplayRequest::ORIGINAL, &mut store.usage, now + IDLE / 2);
        assert!(!hit && payload.is_none());
        assert_eq!(store.collect_unused(now + IDLE, BUDGET, false).0.len(), 1);
    }

    #[test]
    fn target_respects_crop_dpi_and_source_limits() {
        let avatar = DisplayRequest::avatar(100., 1.);
        let wide = (4000., 1000.);
        assert_eq!(avatar.target(wide), (400, 100));
        assert_eq!(avatar.target((1000., 4000.)), (100, 400));
        assert_eq!(
            DisplayRequest {
                stretch: ImageStretch::Uniform,
                ..avatar
            }
            .target(wide),
            (100, 25)
        );
        assert_eq!(
            DisplayRequest {
                stretch: ImageStretch::Fill,
                ..avatar
            }
            .target(wide),
            (400, 100)
        );
        assert_eq!(
            DisplayRequest {
                stretch: ImageStretch::None,
                ..avatar
            }
            .target(wide),
            (4000, 1000)
        );
        assert_eq!(
            DisplayRequest::avatar(100., 2.).target((48., 48.)),
            (48, 48)
        );
        assert_eq!(
            DisplayRequest {
                height: None,
                scale: 1.5,
                ..avatar
            }
            .target(wide),
            (150, 38)
        );
    }

    #[test]
    fn gallery_wallpaper_uses_one_variant_across_stretches() {
        let mut store = FluentImageStore::default();
        let _pin = add_image(&mut store, "wallpaper", Instant::now(), (270, 169));
        let entry = store.entries.get_mut("wallpaper").unwrap();
        let natural = (3840., 2400.);
        let mut pending = Pending::default();
        entry.natural = Some(natural);
        for stretch in [
            ImageStretch::Uniform,
            ImageStretch::Fill,
            ImageStretch::UniformToFill,
        ] {
            let request = DisplayRequest {
                width: Some(180.),
                height: Some(110.),
                stretch,
                scale: 1.5,
            };
            pending.requests.push(request);
            assert!(entry.lookup(request).1);
        }
        assert_eq!(pending.largest_target(natural), Some((270, 169)));
        assert_eq!(store.cache_stats().retained_bytes, 270 * 169 * 4);
    }

    #[test]
    fn visible_set_can_exceed_budget_without_decode_churn() {
        let mut store = FluentImageStore::default();
        let now = Instant::now();
        let a = add_image(&mut store, "a", now, (2560, 2048));
        let b = add_image(&mut store, "b", now, (2560, 2048));
        for _ in 0..100 {
            for (key, expected) in [("a", &a), ("b", &b)] {
                assert!(store.collect_unused(now, BUDGET, false).0.is_empty());
                let (payload, hit) = store.entries[key].lookup(DisplayRequest::ORIGINAL);
                assert!(hit);
                let Some(DecodedPayload::Raster { image, .. }) = payload.as_deref() else {
                    panic!()
                };
                assert!(Arc::ptr_eq(image, expected));
            }
        }
        assert_eq!(store.cache_stats().retained_bytes, 40 * 1024 * 1024);
        let b_id = b.id;
        drop(b);
        let (removed, _) = store.collect_unused(now, BUDGET, false);
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].id, b_id);
        assert_eq!(store.cache_stats().retained_bytes, 20 * 1024 * 1024);
        assert!(store.collect_unused(now, 0, true).0.is_empty());
        drop(a);
        assert_eq!(store.collect_unused(now, 0, true).0.len(), 1);
    }

    #[test]
    fn lru_and_idle_release_only_unreferenced_variants() {
        let mut store = FluentImageStore::default();
        let now = Instant::now();
        let later = now + Duration::from_secs(1);
        let first = add_image(&mut store, "bytes:avatar", now, (100, 100)).id;
        let second = add_image(&mut store, "bytes:avatar@100x100", later, (100, 100)).id;
        let (retired, deadline) = store.collect_unused(later, 40000, false);
        assert_eq!(retired[0].id, first);
        assert_eq!(deadline, Some(later + IDLE));
        let (retired, deadline) = store.collect_unused(later + IDLE, BUDGET, false);
        assert_eq!(retired[0].id, second);
        assert!(deadline.is_none());
        assert!(store.entries.is_empty());
    }

    #[test]
    fn late_completion_cannot_mutate_replacement() {
        let mut store = FluentImageStore::default();
        let old = Pending {
            id: 1,
            ..Pending::default()
        };
        let consumer = old.consumers.clone();
        store.entries.entry("source".into()).or_default().pending = Some(old);
        assert!(store.current("source", 1).is_some());
        drop(consumer);
        store.collect_unused(Instant::now(), BUDGET, true);
        assert!(store.entries.is_empty());
        store.entries.entry("source".into()).or_default().pending = Some(Pending {
            id: 2,
            external: true,
            ..Pending::default()
        });
        assert!(store.current("source", 1).is_none());
        assert!(store.current("source", 2).is_some());
        assert_eq!(store.cache_stats().stale_results, 1);
    }

    #[test]
    fn svg_tiles_are_counted_and_retired_individually() {
        let renderer = gpui::SvgRenderer::new(Arc::new(()));
        let parsed = Arc::new(renderer.parse_svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16"/></svg>"#).unwrap());
        let raster_cache = Mutex::new(HashMap::new());
        let active =
            super::super::store::rasterize_svg_at(&parsed, &raster_cache, 16, 16, &renderer)
                .unwrap();
        let idle = super::super::store::rasterize_svg_at(&parsed, &raster_cache, 32, 32, &renderer)
            .unwrap()
            .id;
        let mut store = FluentImageStore::default();
        store.entries.entry("logo".into()).or_default().svg = Some(Arc::new(DecodedPayload::Svg {
            parsed,
            raster_cache,
        }));
        let now = Instant::now();
        store.collect_unused(now, BUDGET, false);
        assert_eq!(store.cache_stats().retained_bytes, 4 * (16 * 16 + 32 * 32));
        let (removed, _) = store.collect_unused(now, BUDGET, true);
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].id, idle);
        assert_eq!(store.cache_stats().retained_bytes, 4 * 16 * 16);
        drop(active);
        assert_eq!(store.collect_unused(now, BUDGET, true).0.len(), 1);
        assert!(store.entries.is_empty());
    }
}

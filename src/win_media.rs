//! Native Windows Media Foundation importer with instant streaming video playback.
//!
//! Opening a video clip decodes only the first frame (~50–150 ms regardless of
//! clip length), decodes audio in the background, and streams video frames on
//! demand with a background lookahead prefetcher, preview-resolution subsampling,
//! and an LRU frame cache for smooth real-time playback.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Condvar, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

use image::{Rgba, RgbaImage};
use windows::{
    core::{Interface, GUID, HSTRING, PROPVARIANT},
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        Media::MediaFoundation::{
            IMF2DBuffer, IMFAttributes, IMFMediaBuffer, IMFMediaType, IMFSample, IMFSourceReader,
            MFAudioFormat_Float, MFCreateAttributes, MFCreateMediaType,
            MFCreateSourceReaderFromURL, MFMediaType_Audio, MFMediaType_Video, MFShutdown,
            MFStartup, MFVideoFormat_RGB32, MFSTARTUP_NOSOCKET, MF_E_INVALIDSTREAMNUMBER,
            MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS,
            MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
            MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_MT_VIDEO_ROTATION,
            MF_PD_DURATION, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
            MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
            MF_SOURCE_READERF_ERROR, MF_SOURCE_READER_ALL_STREAMS,
            MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_MEDIASOURCE, MF_VERSION,
        },
        System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
    },
};

use crate::{audio::Audio, media::Media, project::Source};

const MAX_OUTPUT_EDGE: u32 = 4096;
const MAX_AUDIO_FRAMES: usize = 96 * 1024 * 1024;
const AUDIO_DECODE_TIME_LIMIT: Duration = Duration::from_secs(180);
const INITIAL_AUDIO_WAIT: Duration = Duration::from_millis(150);
const WORKER_IDLE_TIMEOUT: Duration = Duration::from_secs(8);
const FRAME_CACHE_BUDGET_BYTES: usize = 192 * 1024 * 1024;
const MIN_CACHED_FRAMES: usize = 6;
const PREFETCH_FRAMES: usize = 20;
const PREFETCH_LOW_WATER: usize = 8;

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(format!("Could not initialize Windows COM: {hr}"))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

struct MfGuard;

impl MfGuard {
    fn start() -> Result<Self, String> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) }
            .map_err(|error| format!("Could not start Windows Media Foundation: {error}"))?;
        Ok(Self)
    }
}

impl Drop for MfGuard {
    fn drop(&mut self) {
        let _ = unsafe { MFShutdown() };
    }
}

#[derive(Clone, Copy)]
struct VideoFormat {
    width: u32,
    height: u32,
    stride: i32,
    fps: f64,
    turn: u8,
}

#[derive(Clone, Copy)]
struct AudioFormat {
    sample_rate: u32,
    channels: u32,
    bits_per_sample: u32,
}

struct CachedFrame {
    start: f32,
    end: f32,
    edge: u32,
    bytes: usize,
    image: Arc<RgbaImage>,
}

struct FrameCache {
    entries: VecDeque<CachedFrame>,
    bytes: usize,
}

impl FrameCache {
    fn new() -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
        }
    }

    fn lookup(&mut self, time: f32, half_step: f32, min_edge: u32) -> Option<Arc<RgbaImage>> {
        let pos = self.entries.iter().rposition(|entry| {
            entry.edge >= min_edge && time >= entry.start - half_step && time <= entry.end + 0.0005
        })?;
        if let Some(entry) = self.entries.remove(pos) {
            let image = Arc::clone(&entry.image);
            self.entries.push_back(entry);
            Some(image)
        } else {
            None
        }
    }

    fn count_ahead(&self, time: f32, min_edge: u32) -> usize {
        self.entries
            .iter()
            .filter(|e| e.edge >= min_edge && e.start > time)
            .count()
    }

    fn insert(&mut self, start: f32, end: f32, image: Arc<RgbaImage>) {
        let edge = image.width().max(image.height());
        let bytes = image.as_raw().len();
        // Close any tiny gap with the immediately preceding cached frame so VFR/fps-mismatch never misses.
        for existing in self.entries.iter_mut().rev().take(4) {
            if existing.start < start && existing.end < start && (start - existing.end) < 0.06 {
                existing.end = start;
            }
        }
        // Replace an overlapping lower-res entry at the same timestamp if present.
        if let Some(pos) = self
            .entries
            .iter()
            .position(|e| (e.start - start).abs() < 0.002 && e.edge <= edge)
        {
            if let Some(old) = self.entries.remove(pos) {
                self.bytes = self.bytes.saturating_sub(old.bytes);
            }
        }
        self.bytes = self.bytes.saturating_add(bytes);
        self.entries.push_back(CachedFrame {
            start,
            end,
            edge,
            bytes,
            image,
        });
        while self.entries.len() > MIN_CACHED_FRAMES && self.bytes > FRAME_CACHE_BUDGET_BYTES {
            if let Some(evicted) = self.entries.pop_front() {
                self.bytes = self.bytes.saturating_sub(evicted.bytes);
            }
        }
    }
}

enum WorkerMsg {
    Decode {
        target_sec: f32,
        max_edge: u32,
        reply: mpsc::SyncSender<Option<(f32, f32, Arc<RgbaImage>)>>,
    },
    Prefetch {
        from_sec: f32,
        max_edge: u32,
    },
}

/// On-demand streaming video backed by Windows Media Foundation `IMFSourceReader`
/// with asynchronous lookahead prefetching and resolution-aware caching.
pub struct VideoStream {
    path: PathBuf,
    video_idx: u32,
    use_hardware: bool,
    base_pts: f64,
    fps: f64,
    native_edge: u32,
    duration: f32,
    first_frame: Arc<RgbaImage>,
    first_frame_end: f32,
    cache: Arc<Mutex<FrameCache>>,
    worker: Mutex<Option<mpsc::Sender<WorkerMsg>>>,
    sound: Arc<OnceLock<Option<Arc<Audio>>>>,
    sound_done: Arc<(Mutex<bool>, Condvar)>,
    sound_notified: AtomicBool,
}

impl VideoStream {
    pub fn duration(&self) -> f32 {
        self.duration
    }

    pub fn first_frame(&self) -> Arc<RgbaImage> {
        Arc::clone(&self.first_frame)
    }

    /// Non-blocking audio accessor for UI waveforms and live playback.
    pub fn sound(&self) -> Option<&Arc<Audio>> {
        self.sound.get().and_then(|opt| opt.as_ref())
    }

    /// Waits for background audio decoding to finish (used for exports and tests).
    pub fn sound_blocking(&self) -> Option<&Arc<Audio>> {
        let (lock, cvar) = &*self.sound_done;
        let mut done = lock.lock().unwrap();
        while !*done {
            done = cvar.wait(done).unwrap();
        }
        self.sound()
    }

    /// Returns `true` once when background audio finishes loading so the UI can sync audio.
    pub fn take_sound_ready(&self) -> bool {
        if self.sound.get().is_some() && !self.sound_notified.swap(true, Ordering::AcqRel) {
            true
        } else {
            false
        }
    }

    /// Returns the full-resolution video frame at `source_time` (used for exports & stills).
    pub fn frame(&self, source_time: f32) -> Arc<RgbaImage> {
        self.frame_with_edge(source_time, MAX_OUTPUT_EDGE)
    }

    /// Returns a video frame sized for live preview (`max_edge`) with background lookahead prefetching.
    pub fn frame_for_preview(&self, source_time: f32, max_edge: u32) -> Arc<RgbaImage> {
        self.frame_with_edge(source_time, max_edge.clamp(320, MAX_OUTPUT_EDGE))
    }

    fn frame_with_edge(&self, source_time: f32, max_edge: u32) -> Arc<RgbaImage> {
        let target = source_time.clamp(0.0, self.duration.max(0.0));
        if target <= self.first_frame_end {
            // Prime background prefetch right away when playback begins near t=0.
            if self.duration > self.first_frame_end + 0.05 {
                let min_edge = effective_min_edge(self.native_edge, max_edge);
                let ahead = self
                    .cache
                    .lock()
                    .map(|c| c.count_ahead(target, min_edge))
                    .unwrap_or(0);
                if ahead < PREFETCH_LOW_WATER {
                    self.send_prefetch(target, max_edge);
                }
            }
            return Arc::clone(&self.first_frame);
        }

        let min_edge = effective_min_edge(self.native_edge, max_edge);
        let half_step = (0.45 / self.fps.max(1.0)) as f32;
        if let Ok(mut cache) = self.cache.lock() {
            if let Some(hit) = cache.lookup(target, half_step, min_edge) {
                let ahead = cache.count_ahead(target, min_edge);
                drop(cache);
                if ahead < PREFETCH_LOW_WATER && target + 0.05 < self.duration {
                    self.send_prefetch(target, max_edge);
                }
                return hit;
            }
        }

        if let Some((start, end, image)) = self.request_decode(target, max_edge) {
            if let Ok(mut cache) = self.cache.lock() {
                cache.insert(start, end, Arc::clone(&image));
            }
            return image;
        }

        if let Ok(cache) = self.cache.lock() {
            if let Some(last) = cache.entries.back() {
                return Arc::clone(&last.image);
            }
        }
        Arc::clone(&self.first_frame)
    }

    fn send_prefetch(&self, from_sec: f32, max_edge: u32) {
        let Ok(mut guard) = self.worker.try_lock() else {
            return;
        };
        let sender = guard.get_or_insert_with(|| {
            spawn_video_worker(
                self.path.clone(),
                self.video_idx,
                self.use_hardware,
                self.base_pts,
                self.fps,
                Arc::clone(&self.cache),
            )
        });
        if sender
            .send(WorkerMsg::Prefetch { from_sec, max_edge })
            .is_err()
        {
            *guard = None;
        }
    }

    fn request_decode(
        &self,
        target_sec: f32,
        max_edge: u32,
    ) -> Option<(f32, f32, Arc<RgbaImage>)> {
        let mut guard = self.worker.lock().unwrap();
        for _ in 0..2 {
            let sender = guard.get_or_insert_with(|| {
                spawn_video_worker(
                    self.path.clone(),
                    self.video_idx,
                    self.use_hardware,
                    self.base_pts,
                    self.fps,
                    Arc::clone(&self.cache),
                )
            });
            let (reply_tx, reply_rx) = mpsc::sync_channel(1);
            if sender
                .send(WorkerMsg::Decode {
                    target_sec,
                    max_edge,
                    reply: reply_tx,
                })
                .is_ok()
            {
                if let Ok(result) = reply_rx.recv_timeout(Duration::from_secs(15)) {
                    return result;
                }
                return None;
            }
            *guard = None;
        }
        None
    }
}

/// Computes the minimum acceptable cached image edge for a given native & requested edge.
fn effective_min_edge(native_edge: u32, requested_max_edge: u32) -> u32 {
    let step = subsample_step(native_edge, requested_max_edge);
    (native_edge / step).max(2).min(native_edge)
}

#[inline]
fn subsample_step(native_edge: u32, requested_max_edge: u32) -> u32 {
    if requested_max_edge >= native_edge || requested_max_edge == 0 {
        1
    } else {
        (native_edge / requested_max_edge).max(1)
    }
}

pub fn import(path: &Path) -> Result<(Source, Media), String> {
    std::panic::catch_unwind(|| open_with_mf(path))
        .map_err(|_| "Windows Media Foundation encountered invalid media data.".to_string())?
}

fn open_with_mf(path: &Path) -> Result<(Source, Media), String> {
    let abs_path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());

    match probe_media(&abs_path, true) {
        Ok(result) => Ok(result),
        Err(hw_err) => probe_media(&abs_path, false).map_err(|sw_err| {
            if sw_err == hw_err {
                sw_err
            } else {
                format!("{sw_err} (hardware decode: {hw_err})")
            }
        }),
    }
}

fn probe_media(path: &Path, hardware: bool) -> Result<(Source, Media), String> {
    let _com = ComGuard::init()?;
    let _mf = MfGuard::start()?;

    let reader = create_reader(path, hardware)?;
    let (video_stream, audio_stream) = discover_streams(&reader)?;
    if video_stream.is_none() && audio_stream.is_none() {
        return Err("This file contains no supported video or audio streams.".into());
    }

    if video_stream.is_none() {
        let a_idx = audio_stream.unwrap();
        let audio = decode_audio_from_reader(&reader, a_idx)?
            .ok_or("No audio samples could be decoded from this file.")?;
        return Ok((
            Source::Audio(path.to_path_buf()),
            Media::Sound(Arc::new(audio)),
        ));
    }

    let v_idx = video_stream.unwrap();
    unsafe {
        reader
            .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
            .map_err(|e| format!("Could not configure media streams: {e}"))?;
    }

    let mut fmt = configure_video_stream(&reader, v_idx)?;
    unsafe {
        reader
            .SetStreamSelection(v_idx, true)
            .map_err(|e| format!("Could not select video stream: {e}"))?;
    }

    let container_duration = presentation_duration(&reader);

    let mut first_frame: Option<(f64, f64, RgbaImage)> = None;
    for _ in 0..128 {
        let mut flags: u32 = 0;
        let mut timestamp: i64 = 0;
        let mut sample: Option<IMFSample> = None;
        unsafe {
            reader.ReadSample(
                v_idx,
                0,
                None,
                Some(&mut flags),
                Some(&mut timestamp),
                Some(&mut sample),
            )
        }
        .map_err(|e| format!("Could not decode first video frame: {e}"))?;

        if (flags & MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
            return Err("A decoding error occurred while reading the video stream.".into());
        }
        if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0 {
            if let Ok(cur) = unsafe { reader.GetCurrentMediaType(v_idx) } {
                if let Ok(mut updated) = read_video_format(&cur, fmt.turn) {
                    if updated.turn == 0 {
                        updated.turn = fmt.turn;
                    }
                    fmt = updated;
                }
            }
        }
        if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
            break;
        }
        if let Some(sample) = sample {
            let dur = unsafe { sample.GetSampleDuration() }
                .ok()
                .filter(|&d| d > 0)
                .map_or(1.0 / fmt.fps, |d| d as f64 / 10_000_000.0);
            let pts = timestamp as f64 / 10_000_000.0;
            let image = extract_and_cap_frame(&sample, fmt, MAX_OUTPUT_EDGE)?;
            first_frame = Some((pts, dur, image));
            break;
        }
    }

    drop(reader);

    let (base_pts, first_dur, first_img) =
        first_frame.ok_or("No video frames could be decoded from this file.")?;
    let native_edge = first_img.width().max(first_img.height());

    let sound = Arc::new(OnceLock::new());
    let sound_done = Arc::new((Mutex::new(false), Condvar::new()));

    if let Some(a_idx) = audio_stream {
        let audio_path = path.to_path_buf();
        let sound_slot = Arc::clone(&sound);
        let done_pair = Arc::clone(&sound_done);
        std::thread::spawn(move || {
            let decoded = std::panic::catch_unwind(|| decode_audio_track(&audio_path, a_idx))
                .ok()
                .and_then(Result::ok)
                .flatten()
                .map(Arc::new);
            let _ = sound_slot.set(decoded);
            let (lock, cvar) = &*done_pair;
            *lock.lock().unwrap() = true;
            cvar.notify_all();
        });

        let (lock, cvar) = &*sound_done;
        let guard = lock.lock().unwrap();
        if !*guard {
            let _ = cvar.wait_timeout(guard, INITIAL_AUDIO_WAIT);
        }
    } else {
        let _ = sound.set(None);
        *sound_done.0.lock().unwrap() = true;
    }

    let duration = container_duration
        .map(|d| d as f32)
        .or_else(|| sound.get().and_then(|o| o.as_ref()).map(|a| a.duration()))
        .unwrap_or(first_dur as f32)
        .max(first_dur as f32)
        .max(1.0 / 60.0);

    let already_ready = sound.get().is_some();
    let stream = VideoStream {
        path: path.to_path_buf(),
        video_idx: v_idx,
        use_hardware: hardware,
        base_pts,
        fps: fmt.fps,
        native_edge,
        duration,
        first_frame: Arc::new(first_img),
        first_frame_end: (first_dur as f32).max(0.001),
        cache: Arc::new(Mutex::new(FrameCache::new())),
        worker: Mutex::new(None),
        sound,
        sound_done,
        sound_notified: AtomicBool::new(already_ready),
    };

    Ok((
        Source::File(path.to_path_buf()),
        Media::Stream(Arc::new(stream)),
    ))
}

fn spawn_video_worker(
    path: PathBuf,
    video_idx: u32,
    use_hardware: bool,
    base_pts: f64,
    initial_fps: f64,
    cache: Arc<Mutex<FrameCache>>,
) -> mpsc::Sender<WorkerMsg> {
    let (tx, rx) = mpsc::channel::<WorkerMsg>();
    std::thread::spawn(move || {
        let Ok(_com) = ComGuard::init() else { return };
        let Ok(_mf) = MfGuard::start() else { return };
        let reader = match create_reader(&path, use_hardware)
            .or_else(|_| create_reader(&path, !use_hardware))
        {
            Ok(r) => r,
            Err(_) => return,
        };
        if unsafe { reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false) }
            .is_err()
        {
            return;
        }
        let Ok(mut fmt) = configure_video_stream(&reader, video_idx) else {
            return;
        };
        if unsafe { reader.SetStreamSelection(video_idx, true) }.is_err() {
            return;
        }

        let mut cursor_pts: Option<f64> = None;
        let mut last_decoded: Option<(f32, f32, u32, Arc<RgbaImage>)> = None;
        let mut prefetch_budget: usize = 0;
        let mut prefetch_max_edge: u32 = 960;
        let mut eof = false;

        loop {
            // If we have prefetch budget left, poll non-blockingly first so new user requests always win.
            let msg = if prefetch_budget > 0 && !eof {
                match rx.try_recv() {
                    Ok(m) => Some(m),
                    Err(mpsc::TryRecvError::Empty) => {
                        // Decode 1 lookahead frame into the shared FrameCache!
                        if prefetch_one_frame(
                            &reader,
                            video_idx,
                            &mut fmt,
                            base_pts,
                            initial_fps,
                            prefetch_max_edge,
                            &mut cursor_pts,
                            &mut last_decoded,
                            &cache,
                        ) {
                            prefetch_budget -= 1;
                        } else {
                            eof = true;
                            prefetch_budget = 0;
                        }
                        continue;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => break,
                }
            } else {
                match rx.recv_timeout(WORKER_IDLE_TIMEOUT) {
                    Ok(m) => Some(m),
                    Err(_) => break,
                }
            };

            let Some(msg) = msg else { continue };
            match msg {
                WorkerMsg::Decode {
                    target_sec,
                    max_edge,
                    reply,
                } => {
                    eof = false;
                    let result = decode_frame_at(
                        &reader,
                        video_idx,
                        &mut fmt,
                        base_pts,
                        initial_fps,
                        target_sec,
                        max_edge,
                        &mut cursor_pts,
                        &mut last_decoded,
                    );
                    let _ = reply.send(result);
                    // Only prefetch ahead during preview playback (not full-res single-frame probes).
                    if max_edge < MAX_OUTPUT_EDGE {
                        prefetch_max_edge = max_edge;
                        prefetch_budget = PREFETCH_FRAMES;
                    } else {
                        prefetch_budget = 0;
                    }
                }
                WorkerMsg::Prefetch { from_sec, max_edge } => {
                    // Drain any stacked redundant prefetch hints, stopping if a Decode request is waiting.
                    let mut latest_from = from_sec;
                    let mut latest_edge = max_edge;
                    let mut pending_decode = None;
                    while let Ok(next) = rx.try_recv() {
                        match next {
                            WorkerMsg::Prefetch { from_sec, max_edge } => {
                                latest_from = from_sec;
                                latest_edge = max_edge;
                            }
                            other => {
                                pending_decode = Some(other);
                                break;
                            }
                        }
                    }
                    if let Some(WorkerMsg::Decode {
                        target_sec,
                        max_edge,
                        reply,
                    }) = pending_decode
                    {
                        eof = false;
                        let result = decode_frame_at(
                            &reader,
                            video_idx,
                            &mut fmt,
                            base_pts,
                            initial_fps,
                            target_sec,
                            max_edge,
                            &mut cursor_pts,
                            &mut last_decoded,
                        );
                        let _ = reply.send(result);
                        prefetch_max_edge = max_edge;
                        prefetch_budget = if max_edge < MAX_OUTPUT_EDGE {
                            PREFETCH_FRAMES
                        } else {
                            0
                        };
                        continue;
                    }
                    // Ensure reader cursor is near `latest_from` before prefetching ahead.
                    let target_pts = base_pts + f64::from(latest_from);
                    let far = match cursor_pts {
                        Some(c) => target_pts < c - 1.5 || target_pts > c + 2.0,
                        None => latest_from > 0.5,
                    };
                    if far {
                        let seek_ticks = (target_pts.max(0.0) * 10_000_000.0) as i64;
                        let pos = PROPVARIANT::from(seek_ticks);
                        if unsafe { reader.SetCurrentPosition(&GUID::zeroed(), &pos) }.is_ok() {
                            cursor_pts = None;
                            eof = false;
                        }
                    }
                    prefetch_max_edge = latest_edge;
                    prefetch_budget = PREFETCH_FRAMES;
                }
            }
        }
    });
    tx
}

#[allow(clippy::too_many_arguments)]
fn prefetch_one_frame(
    reader: &IMFSourceReader,
    video_idx: u32,
    fmt: &mut VideoFormat,
    base_pts: f64,
    initial_fps: f64,
    max_edge: u32,
    cursor_pts: &mut Option<f64>,
    last_decoded: &mut Option<(f32, f32, u32, Arc<RgbaImage>)>,
    cache: &Arc<Mutex<FrameCache>>,
) -> bool {
    let fps = fmt.fps.max(initial_fps).max(1.0);
    let frame_step = 1.0 / fps;
    for _ in 0..8 {
        let mut flags: u32 = 0;
        let mut timestamp: i64 = 0;
        let mut sample: Option<IMFSample> = None;
        if unsafe {
            reader.ReadSample(
                video_idx,
                0,
                None,
                Some(&mut flags),
                Some(&mut timestamp),
                Some(&mut sample),
            )
        }
        .is_err()
        {
            return false;
        }
        if (flags & (MF_SOURCE_READERF_ERROR.0 as u32 | MF_SOURCE_READERF_ENDOFSTREAM.0 as u32))
            != 0
        {
            return false;
        }
        if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0 {
            if let Ok(cur) = unsafe { reader.GetCurrentMediaType(video_idx) } {
                if let Ok(mut updated) = read_video_format(&cur, fmt.turn) {
                    if updated.turn == 0 {
                        updated.turn = fmt.turn;
                    }
                    *fmt = updated;
                }
            }
        }
        if let Some(sample) = sample {
            let pts = timestamp as f64 / 10_000_000.0;
            let dur = unsafe { sample.GetSampleDuration() }
                .ok()
                .filter(|&d| d > 0)
                .map_or(frame_step, |d| d as f64 / 10_000_000.0);
            *cursor_pts = Some(pts);
            if let Ok(img) = extract_and_cap_frame(&sample, *fmt, max_edge) {
                let start = (pts - base_pts).max(0.0) as f32;
                let end = (start + dur.max(0.001) as f32).max(start + 0.001);
                let edge = img.width().max(img.height());
                let arc = Arc::new(img);
                *last_decoded = Some((start, end, edge, Arc::clone(&arc)));
                if let Ok(mut guard) = cache.lock() {
                    guard.insert(start, end, arc);
                }
                return true;
            }
            return false;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn decode_frame_at(
    reader: &IMFSourceReader,
    video_idx: u32,
    fmt: &mut VideoFormat,
    base_pts: f64,
    initial_fps: f64,
    target_sec: f32,
    max_edge: u32,
    cursor_pts: &mut Option<f64>,
    last_decoded: &mut Option<(f32, f32, u32, Arc<RgbaImage>)>,
) -> Option<(f32, f32, Arc<RgbaImage>)> {
    let fps = fmt.fps.max(initial_fps).max(1.0);
    let frame_step = 1.0 / fps;
    let target_pts = base_pts + f64::from(target_sec);
    let native_edge = fmt.width.max(fmt.height);
    let min_edge = effective_min_edge(native_edge, max_edge);

    if let Some((start, end, edge, img)) = last_decoded.as_ref() {
        if *edge >= min_edge
            && target_sec >= *start - (frame_step as f32 * 0.45)
            && target_sec <= *end + 0.0005
        {
            return Some((*start, *end, Arc::clone(img)));
        }
    }

    // Avoid costly GOP keyframe seeks for tiny fps-rounding jitter during forward playback!
    let need_seek = match *cursor_pts {
        Some(cursor) => target_pts < cursor - 0.12 || target_pts > cursor + 2.0,
        None => target_sec > 0.5,
    };

    if !need_seek {
        if let (Some(cursor), Some((start, end, edge, img))) = (*cursor_pts, last_decoded.as_ref()) {
            if *edge >= min_edge && target_pts <= cursor + 0.0005 {
                return Some((*start, *end, Arc::clone(img)));
            }
        }
    }

    if need_seek {
        let seek_ticks = (target_pts.max(0.0) * 10_000_000.0) as i64;
        let pos = PROPVARIANT::from(seek_ticks);
        if unsafe { reader.SetCurrentPosition(&GUID::zeroed(), &pos) }.is_ok() {
            *cursor_pts = None;
        }
    }

    let mut pending: Option<(f64, f64, IMFSample)> = None;
    let mut steps = 0usize;
    let max_steps = 600usize;

    while steps < max_steps {
        steps += 1;
        let mut flags: u32 = 0;
        let mut timestamp: i64 = 0;
        let mut sample: Option<IMFSample> = None;

        if unsafe {
            reader.ReadSample(
                video_idx,
                0,
                None,
                Some(&mut flags),
                Some(&mut timestamp),
                Some(&mut sample),
            )
        }
        .is_err()
        {
            break;
        }

        if (flags & MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
            break;
        }
        if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0 {
            if let Ok(cur) = unsafe { reader.GetCurrentMediaType(video_idx) } {
                if let Ok(mut updated) = read_video_format(&cur, fmt.turn) {
                    if updated.turn == 0 {
                        updated.turn = fmt.turn;
                    }
                    *fmt = updated;
                }
            }
        }
        if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
            break;
        }

        let Some(sample) = sample else {
            continue;
        };

        let pts = timestamp as f64 / 10_000_000.0;
        let dur = unsafe { sample.GetSampleDuration() }
            .ok()
            .filter(|&d| d > 0)
            .map_or(frame_step, |d| d as f64 / 10_000_000.0);
        *cursor_pts = Some(pts);

        if pts + dur <= target_pts + 0.0005 {
            pending = Some((pts, dur, sample));
            continue;
        }

        let chosen = if pts > target_pts + frame_step * 0.5 {
            if let Some((p_pts, p_dur, p_sample)) = pending.take() {
                (p_pts, (pts - p_pts).max(p_dur), p_sample)
            } else {
                (pts, dur, sample)
            }
        } else {
            (pts, dur, sample)
        };

        if let Ok(img) = extract_and_cap_frame(&chosen.2, *fmt, max_edge) {
            let start = (chosen.0 - base_pts).max(0.0) as f32;
            let end = (start + chosen.1.max(0.001) as f32).max(start + 0.001);
            let edge = img.width().max(img.height());
            let arc = Arc::new(img);
            *last_decoded = Some((start, end, edge, Arc::clone(&arc)));
            return Some((start, end, arc));
        }
        break;
    }

    if let Some((p_pts, p_dur, p_sample)) = pending.take() {
        if let Ok(img) = extract_and_cap_frame(&p_sample, *fmt, max_edge) {
            let start = (p_pts - base_pts).max(0.0) as f32;
            let end = (start + p_dur.max(0.001) as f32).max(start + 0.001);
            let edge = img.width().max(img.height());
            let arc = Arc::new(img);
            *last_decoded = Some((start, end, edge, Arc::clone(&arc)));
            return Some((start, end, arc));
        }
    }

    last_decoded
        .as_ref()
        .map(|(s, e, _, i)| (*s, *e, Arc::clone(i)))
}

fn decode_audio_track(path: &Path, audio_idx: u32) -> Result<Option<Audio>, String> {
    let _com = ComGuard::init()?;
    let _mf = MfGuard::start()?;
    let reader = create_reader(path, false)?;
    decode_audio_from_reader(&reader, audio_idx)
}

fn decode_audio_from_reader(
    reader: &IMFSourceReader,
    audio_idx: u32,
) -> Result<Option<Audio>, String> {
    let started = Instant::now();
    unsafe {
        reader
            .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
            .map_err(|e| format!("Could not configure audio stream: {e}"))?;
    }
    let mut fmt = configure_audio_stream(reader, audio_idx)?;
    unsafe {
        reader
            .SetStreamSelection(audio_idx, true)
            .map_err(|e| format!("Could not select audio stream: {e}"))?;
    }

    let mut samples: Vec<[f32; 2]> = Vec::new();
    let mut sample_rate = fmt.sample_rate;

    loop {
        if started.elapsed() > AUDIO_DECODE_TIME_LIMIT || samples.len() >= MAX_AUDIO_FRAMES {
            break;
        }
        let mut flags: u32 = 0;
        let mut sample: Option<IMFSample> = None;
        unsafe {
            reader.ReadSample(
                audio_idx,
                0,
                None,
                Some(&mut flags),
                None,
                Some(&mut sample),
            )
        }
        .map_err(|e| format!("Could not decode audio sample: {e}"))?;

        if (flags & MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
            break;
        }
        if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0 {
            if let Ok(cur) = unsafe { reader.GetCurrentMediaType(audio_idx) } {
                if let Ok(updated) = read_audio_format(&cur) {
                    fmt = updated;
                    if samples.is_empty() {
                        sample_rate = updated.sample_rate;
                    }
                }
            }
        }
        if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
            break;
        }
        if let Some(sample) = sample {
            extract_audio_samples(&sample, fmt, &mut samples, MAX_AUDIO_FRAMES)?;
        }
    }

    Ok((!samples.is_empty() && sample_rate > 0).then(|| Audio::new(samples, sample_rate)))
}

fn create_reader(path: &Path, hardware: bool) -> Result<IMFSourceReader, String> {
    let mut attrs: Option<IMFAttributes> = None;
    unsafe { MFCreateAttributes(&mut attrs, 2) }
        .map_err(|e| format!("Could not create Media Foundation attributes: {e}"))?;
    let attrs = attrs.ok_or("Media Foundation returned empty attributes.")?;
    unsafe {
        attrs
            .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
            .map_err(|e| format!("Could not enable video processing: {e}"))?;
        if hardware {
            let _ = attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
        }
    }
    let url = HSTRING::from(path.as_os_str());
    unsafe { MFCreateSourceReaderFromURL(&url, &attrs) }
        .map_err(|e| format!("Windows Media Foundation could not open this file: {e}"))
}

fn discover_streams(reader: &IMFSourceReader) -> Result<(Option<u32>, Option<u32>), String> {
    let mut video = None;
    let mut audio = None;
    for idx in 0..64u32 {
        match unsafe { reader.GetNativeMediaType(idx, 0) } {
            Ok(mt) => {
                if let Ok(major) = unsafe { mt.GetGUID(&MF_MT_MAJOR_TYPE) } {
                    if major == MFMediaType_Video && video.is_none() {
                        video = Some(idx);
                    } else if major == MFMediaType_Audio && audio.is_none() {
                        audio = Some(idx);
                    }
                }
            }
            Err(err) if err.code() == MF_E_INVALIDSTREAMNUMBER => break,
            Err(_) => continue,
        }
    }
    Ok((video, audio))
}

fn configure_video_stream(reader: &IMFSourceReader, idx: u32) -> Result<VideoFormat, String> {
    let native_turn = unsafe { reader.GetNativeMediaType(idx, 0) }
        .ok()
        .and_then(|mt| unsafe { mt.GetUINT32(&MF_MT_VIDEO_ROTATION) }.ok())
        .map_or(0, rotation_to_turn);

    let out_type = unsafe { MFCreateMediaType() }
        .map_err(|e| format!("Could not create video media type: {e}"))?;
    unsafe {
        out_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| format!("Could not configure video type: {e}"))?;
        out_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(|e| format!("Could not request RGB32 video output: {e}"))?;
        reader
            .SetCurrentMediaType(idx, None, &out_type)
            .map_err(|e| {
                format!(
                    "No Windows codec is available to decode this video stream ({e}). \
                     If this is HEVC/H.265 or AV1, install the Microsoft codec extension or re-encode as H.264 MP4."
                )
            })?;
    }
    let current = unsafe { reader.GetCurrentMediaType(idx) }
        .map_err(|e| format!("Could not read resolved video format: {e}"))?;
    read_video_format(&current, native_turn)
}

fn read_video_format(mt: &IMFMediaType, fallback_turn: u8) -> Result<VideoFormat, String> {
    let packed_size = unsafe { mt.GetUINT64(&MF_MT_FRAME_SIZE) }
        .map_err(|e| format!("Could not read video dimensions: {e}"))?;
    let width = (packed_size >> 32) as u32;
    let height = (packed_size & 0xFFFF_FFFF) as u32;
    if width == 0 || height == 0 || width > 16_384 || height > 16_384 {
        return Err(format!("Unsupported video dimensions ({width}×{height})."));
    }
    let stride = unsafe { mt.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
        .map(|v| v as i32)
        .unwrap_or((width * 4) as i32);
    let fps = unsafe { mt.GetUINT64(&MF_MT_FRAME_RATE) }
        .ok()
        .and_then(|packed| {
            let num = (packed >> 32) as u32;
            let den = (packed & 0xFFFF_FFFF) as u32;
            (num > 0 && den > 0).then(|| (f64::from(num) / f64::from(den)).clamp(1.0, 240.0))
        })
        .unwrap_or(30.0);
    let turn = unsafe { mt.GetUINT32(&MF_MT_VIDEO_ROTATION) }
        .map(rotation_to_turn)
        .unwrap_or(fallback_turn);
    Ok(VideoFormat {
        width,
        height,
        stride,
        fps,
        turn,
    })
}

fn rotation_to_turn(degrees: u32) -> u8 {
    match degrees % 360 {
        90 => 1,
        180 => 2,
        270 => 3,
        _ => 0,
    }
}

fn configure_audio_stream(reader: &IMFSourceReader, idx: u32) -> Result<AudioFormat, String> {
    let out_type = unsafe { MFCreateMediaType() }
        .map_err(|e| format!("Could not create audio media type: {e}"))?;
    unsafe {
        out_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
            .map_err(|e| format!("Could not configure audio type: {e}"))?;
        out_type
            .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)
            .map_err(|e| format!("Could not request float audio output: {e}"))?;
        let _ = out_type.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 32);
        reader
            .SetCurrentMediaType(idx, None, &out_type)
            .map_err(|e| format!("Could not decode the audio stream: {e}"))?;
    }
    let current = unsafe { reader.GetCurrentMediaType(idx) }
        .map_err(|e| format!("Could not read resolved audio format: {e}"))?;
    read_audio_format(&current)
}

fn read_audio_format(mt: &IMFMediaType) -> Result<AudioFormat, String> {
    let sample_rate = unsafe { mt.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND) }
        .map_err(|e| format!("Could not read audio sample rate: {e}"))?;
    let channels = unsafe { mt.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS) }
        .map_err(|e| format!("Could not read audio channel count: {e}"))?;
    let bits_per_sample = unsafe { mt.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE) }.unwrap_or(32);
    if sample_rate == 0 || channels == 0 || channels > 32 {
        return Err("Unsupported audio stream parameters.".into());
    }
    Ok(AudioFormat {
        sample_rate,
        channels,
        bits_per_sample,
    })
}

fn presentation_duration(reader: &IMFSourceReader) -> Option<f64> {
    let prop = unsafe {
        reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
    }
    .ok()?;
    let ticks = i64::try_from(&prop)
        .ok()
        .or_else(|| u64::try_from(&prop).ok().map(|v| v as i64))?;
    (ticks > 0).then(|| ticks as f64 / 10_000_000.0)
}

fn extract_and_cap_frame(
    sample: &IMFSample,
    fmt: VideoFormat,
    max_edge: u32,
) -> Result<RgbaImage, String> {
    let step = subsample_step(fmt.width.max(fmt.height), max_edge);
    let mut image = extract_video_frame(sample, fmt, step)?;
    let out_edge = image.width().max(image.height());
    if out_edge > MAX_OUTPUT_EDGE {
        let scale = f64::from(MAX_OUTPUT_EDGE) / f64::from(out_edge);
        let target_w = ((f64::from(image.width()) * scale).round() as u32).max(2);
        let target_h = ((f64::from(image.height()) * scale).round() as u32).max(2);
        image = image::imageops::resize(
            &image,
            target_w,
            target_h,
            image::imageops::FilterType::Triangle,
        );
    }
    Ok(image)
}

fn extract_video_frame(sample: &IMFSample, fmt: VideoFormat, step: u32) -> Result<RgbaImage, String> {
    if let Ok(first_buf) = unsafe { sample.GetBufferByIndex(0) } {
        if let Ok(buf2d) = first_buf.cast::<IMF2DBuffer>() {
            let mut scanline0: *mut u8 = std::ptr::null_mut();
            let mut pitch: i32 = 0;
            if unsafe { buf2d.Lock2D(&mut scanline0, &mut pitch) }.is_ok() {
                let result = if scanline0.is_null() || pitch == 0 {
                    Err("Decoded 2D video buffer was empty.".into())
                } else {
                    Ok(unsafe {
                        copy_bgrx_2d(scanline0, pitch, fmt.width, fmt.height, fmt.turn, step)
                    })
                };
                let _ = unsafe { buf2d.Unlock2D() };
                return result;
            }
        }
    }

    let buffer: IMFMediaBuffer = unsafe { sample.ConvertToContiguousBuffer() }
        .map_err(|e| format!("Could not access decoded video buffer: {e}"))?;

    let mut ptr: *mut u8 = std::ptr::null_mut();
    let mut current_len: u32 = 0;
    unsafe { buffer.Lock(&mut ptr, None, Some(&mut current_len)) }
        .map_err(|e| format!("Could not lock decoded video buffer: {e}"))?;

    let result = if ptr.is_null() || current_len == 0 {
        Err("Decoded video buffer was empty.".into())
    } else {
        let row_bytes = (fmt.width as usize).saturating_mul(4);
        let declared_abs = (fmt.stride.unsigned_abs() as usize).max(row_bytes);
        let declared_needed = declared_abs.saturating_mul(fmt.height as usize);
        let tight_needed = row_bytes.saturating_mul(fmt.height as usize);
        let effective_abs_stride = if (current_len as usize) >= declared_needed {
            declared_abs
        } else if (current_len as usize) >= tight_needed {
            row_bytes
        } else {
            0
        };
        if effective_abs_stride == 0 {
            Err("Decoded video frame buffer was shorter than expected.".into())
        } else {
            let effective_stride = if fmt.stride < 0 {
                -(effective_abs_stride as i32)
            } else {
                effective_abs_stride as i32
            };
            let slice = unsafe { std::slice::from_raw_parts(ptr, current_len as usize) };
            Ok(copy_bgrx_contiguous(
                slice,
                effective_stride,
                fmt.width,
                fmt.height,
                fmt.turn,
                step,
            ))
        }
    };

    let _ = unsafe { buffer.Unlock() };
    result
}

unsafe fn copy_bgrx_2d(
    scanline0: *const u8,
    pitch: i32,
    width: u32,
    height: u32,
    turn: u8,
    step: u32,
) -> RgbaImage {
    let step = step.max(1);
    let pitch = pitch as isize;
    if turn == 0 {
        let out_w = (width / step).max(1);
        let out_h = (height / step).max(1);
        let mut out = RgbaImage::new(out_w, out_h);
        let dst = out.as_mut();
        let row_out_bytes = out_w as usize * 4;
        if step == 1 {
            for y in 0..out_h as usize {
                let src_row =
                    std::slice::from_raw_parts(scanline0.offset(y as isize * pitch), row_out_bytes);
                let dst_row = &mut dst[y * row_out_bytes..(y + 1) * row_out_bytes];
                for (s, d) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                    d[0] = s[2];
                    d[1] = s[1];
                    d[2] = s[0];
                    d[3] = 255;
                }
            }
        } else {
            let step_u = step as usize;
            let row_src_bytes = width as usize * 4;
            for y in 0..out_h as usize {
                let src_row = std::slice::from_raw_parts(
                    scanline0.offset((y * step_u) as isize * pitch),
                    row_src_bytes,
                );
                let dst_row = &mut dst[y * row_out_bytes..(y + 1) * row_out_bytes];
                for (x, d) in dst_row.chunks_exact_mut(4).enumerate() {
                    let o = x * step_u * 4;
                    d[0] = src_row[o + 2];
                    d[1] = src_row[o + 1];
                    d[2] = src_row[o];
                    d[3] = 255;
                }
            }
        }
        return out;
    }
    let (raw_out_w, raw_out_h) = if turn % 2 == 0 {
        (width, height)
    } else {
        (height, width)
    };
    let out_w = (raw_out_w / step).max(1);
    let out_h = (raw_out_h / step).max(1);
    let mut out = RgbaImage::new(out_w, out_h);
    for out_y in 0..out_h {
        for out_x in 0..out_w {
            let (sx, sy) = map_rotation(out_x * step, out_y * step, width, height, turn);
            let px = scanline0.offset(sy as isize * pitch + sx as isize * 4);
            out.put_pixel(out_x, out_y, Rgba([*px.add(2), *px.add(1), *px, 255]));
        }
    }
    out
}

fn copy_bgrx_contiguous(
    slice: &[u8],
    stride: i32,
    width: u32,
    height: u32,
    turn: u8,
    step: u32,
) -> RgbaImage {
    let step = step.max(1);
    let abs_stride = stride.unsigned_abs().max(width * 4) as usize;
    let bottom_up = stride < 0;
    if turn == 0 {
        let out_w = (width / step).max(1);
        let out_h = (height / step).max(1);
        let mut out = RgbaImage::new(out_w, out_h);
        let dst = out.as_mut();
        let row_out_bytes = out_w as usize * 4;
        if step == 1 {
            for y in 0..out_h as usize {
                let src_y = if bottom_up {
                    height as usize - 1 - y
                } else {
                    y
                };
                let src_row = &slice[src_y * abs_stride..src_y * abs_stride + row_out_bytes];
                let dst_row = &mut dst[y * row_out_bytes..(y + 1) * row_out_bytes];
                for (s, d) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                    d[0] = s[2];
                    d[1] = s[1];
                    d[2] = s[0];
                    d[3] = 255;
                }
            }
        } else {
            let step_u = step as usize;
            let row_src_bytes = width as usize * 4;
            for y in 0..out_h as usize {
                let sy = y * step_u;
                let src_y = if bottom_up {
                    height as usize - 1 - sy
                } else {
                    sy
                };
                let src_row = &slice[src_y * abs_stride..src_y * abs_stride + row_src_bytes];
                let dst_row = &mut dst[y * row_out_bytes..(y + 1) * row_out_bytes];
                for (x, d) in dst_row.chunks_exact_mut(4).enumerate() {
                    let o = x * step_u * 4;
                    d[0] = src_row[o + 2];
                    d[1] = src_row[o + 1];
                    d[2] = src_row[o];
                    d[3] = 255;
                }
            }
        }
        return out;
    }
    let (raw_out_w, raw_out_h) = if turn % 2 == 0 {
        (width, height)
    } else {
        (height, width)
    };
    let out_w = (raw_out_w / step).max(1);
    let out_h = (raw_out_h / step).max(1);
    let mut out = RgbaImage::new(out_w, out_h);
    for out_y in 0..out_h {
        for out_x in 0..out_w {
            let (sx, sy) = map_rotation(out_x * step, out_y * step, width, height, turn);
            let row = if bottom_up {
                (height - 1 - sy) as usize
            } else {
                sy as usize
            };
            let idx = row * abs_stride + sx as usize * 4;
            out.put_pixel(
                out_x,
                out_y,
                Rgba([slice[idx + 2], slice[idx + 1], slice[idx], 255]),
            );
        }
    }
    out
}

#[inline]
fn map_rotation(out_x: u32, out_y: u32, width: u32, height: u32, turn: u8) -> (u32, u32) {
    match turn {
        1 => (out_y, height - 1 - out_x),
        2 => (width - 1 - out_x, height - 1 - out_y),
        3 => (width - 1 - out_y, out_x),
        _ => (out_x, out_y),
    }
}

fn extract_audio_samples(
    sample: &IMFSample,
    fmt: AudioFormat,
    out: &mut Vec<[f32; 2]>,
    limit: usize,
) -> Result<(), String> {
    let buffer: IMFMediaBuffer = unsafe { sample.ConvertToContiguousBuffer() }
        .map_err(|e| format!("Could not access decoded audio buffer: {e}"))?;
    let mut ptr: *mut u8 = std::ptr::null_mut();
    let mut current_len: u32 = 0;
    unsafe { buffer.Lock(&mut ptr, None, Some(&mut current_len)) }
        .map_err(|e| format!("Could not lock decoded audio buffer: {e}"))?;

    if !ptr.is_null() && current_len > 0 {
        let bytes = unsafe { std::slice::from_raw_parts(ptr, current_len as usize) };
        let channels = fmt.channels as usize;
        if fmt.bits_per_sample == 32 {
            let frame_bytes = channels * 4;
            if frame_bytes > 0 {
                for chunk in bytes.chunks_exact(frame_bytes) {
                    if out.len() >= limit {
                        break;
                    }
                    let ch = |i: usize| -> f32 {
                        let o = i * 4;
                        let v = f32::from_le_bytes([
                            chunk[o],
                            chunk[o + 1],
                            chunk[o + 2],
                            chunk[o + 3],
                        ]);
                        if v.is_finite() {
                            v
                        } else {
                            0.0
                        }
                    };
                    out.push(downmix_stereo(channels, ch));
                }
            }
        } else if fmt.bits_per_sample == 16 {
            let frame_bytes = channels * 2;
            if frame_bytes > 0 {
                for chunk in bytes.chunks_exact(frame_bytes) {
                    if out.len() >= limit {
                        break;
                    }
                    let ch = |i: usize| -> f32 {
                        let o = i * 2;
                        i16::from_le_bytes([chunk[o], chunk[o + 1]]) as f32 / 32768.0
                    };
                    out.push(downmix_stereo(channels, ch));
                }
            }
        }
    }

    let _ = unsafe { buffer.Unlock() };
    Ok(())
}

#[inline]
fn downmix_stereo(channels: usize, ch: impl Fn(usize) -> f32) -> [f32; 2] {
    let (l, r) = match channels {
        1 => {
            let m = ch(0);
            (m, m)
        }
        2 => (ch(0), ch(1)),
        6 => {
            let c = ch(2) * 0.7071;
            let l = ch(0) + c + ch(4) * 0.7071;
            let r = ch(1) + c + ch(5) * 0.7071;
            (l, r)
        }
        _ => (ch(0), ch(1)),
    };
    [l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{avi, media};

    #[test]
    fn mf_streams_avi_instantly_and_seeks_accurately() {
        let dir = std::env::temp_dir().join("lumaform_mf_stream_test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("animated.avi");

        let (w, h) = (160u32, 120u32);
        let mut writer = avi::AviWriter::create_with_audio(&path, w, h, 24).expect("create avi");
        for idx in 0..24 {
            let is_second_half = idx >= 12;
            let frame = RgbaImage::from_fn(w, h, |x, y| match (x < w / 2, y < h / 2) {
                (true, true) => {
                    if is_second_half {
                        Rgba([20, 20, 240, 255])
                    } else {
                        Rgba([240, 20, 20, 255])
                    }
                }
                (false, true) => Rgba([20, 240, 20, 255]),
                (true, false) => Rgba([20, 20, 240, 255]),
                (false, false) => Rgba([240, 240, 240, 255]),
            });
            writer.write_frame(&frame).expect("write frame");
        }
        let mut pcm = Vec::with_capacity(48_000 * 2);
        for i in 0..48_000 {
            let s = ((i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 8_000.0) as i16;
            pcm.push(s);
            pcm.push(s);
        }
        writer.write_audio(&pcm).expect("write audio");
        writer.finish().expect("finish avi");

        let started = Instant::now();
        let (source, loaded) = import(&path).expect("Media Foundation should open test AVI");
        let open_ms = started.elapsed().as_millis();
        assert!(open_ms < 2000, "instant open should be fast, took {open_ms}ms");
        assert!(matches!(source, Source::File(_)));

        let Media::Stream(stream) = loaded else {
            panic!("expected Media::Stream");
        };
        assert!(stream.duration() > 0.8, "duration = {}", stream.duration());

        let f0 = stream.frame(0.0);
        assert_eq!((f0.width(), f0.height()), (w, h));
        let tl0 = f0.get_pixel(w / 4, h / 4);
        let tr0 = f0.get_pixel(3 * w / 4, h / 4);
        assert!(tl0[0] > 180 && tl0[2] < 80, "t=0 top-left should be red, got {tl0:?}");
        assert!(tr0[1] > 180 && tr0[0] < 80, "t=0 top-right should be green, got {tr0:?}");

        let f1 = stream.frame(0.75);
        let tl1 = f1.get_pixel(w / 4, h / 4);
        assert!(tl1[2] > 180 && tl1[0] < 80, "t=0.75 top-left should be blue, got {tl1:?}");

        let f2 = stream.frame(0.1);
        let tl2 = f2.get_pixel(w / 4, h / 4);
        assert!(tl2[0] > 180 && tl2[2] < 80, "t=0.1 seek back should be red, got {tl2:?}");

        let audio = stream.sound_blocking().expect("expected decoded audio");
        assert!(audio.duration() > 0.8, "audio duration = {}", audio.duration());

        let (_, via_media) = media::import(&path).expect("media::import should succeed");
        assert_eq!(via_media.label(), "VIDEO");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn mf_imports_audio_only_file() {
        let dir = std::env::temp_dir().join("lumaform_mf_stream_test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("tone.wav");

        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).expect("create wav");
        for i in 0..24_000 {
            let s = ((i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 12_000.0) as i16;
            writer.write_sample(s).unwrap();
            writer.write_sample(s).unwrap();
        }
        writer.finalize().unwrap();

        let (source, loaded) = import(&path).expect("Media Foundation should decode test WAV");
        assert!(matches!(source, Source::Audio(_)));
        match loaded {
            Media::Sound(audio) => {
                assert!(
                    (audio.duration() - 0.5).abs() < 0.05,
                    "expected ~0.5s audio, got {}",
                    audio.duration()
                );
            }
            _ => panic!("expected Media::Sound"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn bgrx_bottom_up_and_rotation_preserve_orientation() {
        let bottom_row = [255, 0, 0, 0, 255, 255, 255, 0];
        let top_row = [0, 0, 255, 0, 0, 255, 0, 0];
        let mut buf = Vec::new();
        buf.extend_from_slice(&bottom_row);
        buf.extend_from_slice(&top_row);

        let img = copy_bgrx_contiguous(&buf, -8, 2, 2, 0, 1);
        assert_eq!(*img.get_pixel(0, 0), Rgba([255, 0, 0, 255]));
        assert_eq!(*img.get_pixel(1, 0), Rgba([0, 255, 0, 255]));
        assert_eq!(*img.get_pixel(0, 1), Rgba([0, 0, 255, 255]));
        assert_eq!(*img.get_pixel(1, 1), Rgba([255, 255, 255, 255]));

        let rot = copy_bgrx_contiguous(&buf, -8, 2, 2, 1, 1);
        assert_eq!(*rot.get_pixel(0, 0), Rgba([0, 0, 255, 255]));
        assert_eq!(*rot.get_pixel(1, 0), Rgba([255, 0, 0, 255]));
    }
}

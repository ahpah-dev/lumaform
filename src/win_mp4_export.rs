//! Native Windows Media Foundation H.264 + AAC MP4 exporter (`IMFSinkWriter`).
//!
//! Encodes rendered RGBA frames as NV12 -> H.264 (Main profile, progressive) and
//! stereo 48 kHz PCM -> 192 kbps AAC-LC inside a standard MPEG-4 container,
//! using hardware acceleration when available with automatic software fallback.

use std::path::Path;

use image::RgbaImage;
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        Media::MediaFoundation::{
            IMFAttributes, IMFSinkWriter, MFAudioFormat_AAC, MFAudioFormat_PCM,
            MFCreateAttributes, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
            MFCreateSinkWriterFromURL, MFMediaType_Audio, MFMediaType_Video, MFShutdown, MFStartup,
            MFTranscodeContainerType_MPEG4, MFVideoFormat_H264, MFVideoFormat_NV12,
            MFVideoInterlace_Progressive, MFSTARTUP_NOSOCKET, MF_MT_AAC_PAYLOAD_TYPE,
            MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_AUDIO_BITS_PER_SAMPLE,
            MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS,
            MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE,
            MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
            MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
            MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_SINK_WRITER_DISABLE_THROTTLING,
            MF_TRANSCODE_CONTAINERTYPE, MF_VERSION,
        },
        System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
    },
};

const AUDIO_RATE: u32 = 48_000;
const AUDIO_CHANNELS: u32 = 2;
const H264_PROFILE_MAIN: u32 = 77;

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
            .map_err(|e| format!("Could not start Windows Media Foundation: {e}"))?;
        Ok(Self)
    }
}

impl Drop for MfGuard {
    fn drop(&mut self) {
        let _ = unsafe { MFShutdown() };
    }
}

/// Rounds dimensions to even H.264-compatible bounds (16..=4096).
pub fn encode_dimensions([width, height]: [u32; 2]) -> [u32; 2] {
    let even = |v: u32| ((v.clamp(16, 4096) + 1) & !1).min(4096);
    [even(width), even(height)]
}

pub struct Mp4Writer {
    _com: ComGuard,
    _mf: MfGuard,
    writer: IMFSinkWriter,
    video_stream: u32,
    audio_stream: Option<u32>,
    width: u32,
    height: u32,
    fps: u32,
    frame_index: u64,
    audio_sample_index: u64,
    nv12: Vec<u8>,
}

impl Mp4Writer {
    pub fn create(
        path: &Path,
        width: u32,
        height: u32,
        fps: u32,
        with_audio: bool,
    ) -> Result<Self, String> {
        let [width, height] = encode_dimensions([width, height]);
        let fps = fps.clamp(1, 120);
        // Try hardware H.264 encoder first, falling back to software if unavailable.
        Self::open(path, width, height, fps, with_audio, true)
            .or_else(|_| Self::open(path, width, height, fps, with_audio, false))
    }

    fn open(
        path: &Path,
        width: u32,
        height: u32,
        fps: u32,
        with_audio: bool,
        hardware: bool,
    ) -> Result<Self, String> {
        let com = ComGuard::init()?;
        let mf = MfGuard::start()?;

        let mut attrs: Option<IMFAttributes> = None;
        unsafe { MFCreateAttributes(&mut attrs, 3) }
            .map_err(|e| format!("Could not create MP4 sink attributes: {e}"))?;
        let attrs = attrs.ok_or("Media Foundation returned empty sink attributes.")?;
        unsafe {
            attrs
                .SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)
                .map_err(|e| format!("Could not select MPEG-4 container: {e}"))?;
            let _ = attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1);
            if hardware {
                let _ = attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
            }
        }

        let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let url = HSTRING::from(abs.as_os_str());
        let writer = unsafe { MFCreateSinkWriterFromURL(&url, None, &attrs) }
            .map_err(|e| format!("Could not create MP4 writer: {e}"))?;

        let frame_size = (u64::from(width) << 32) | u64::from(height);
        let frame_rate = (u64::from(fps) << 32) | 1;
        let aspect = (1u64 << 32) | 1;
        let pixels_per_sec = u64::from(width) * u64::from(height) * u64::from(fps);
        let bitrate = (pixels_per_sec / 6).clamp(2_000_000, 35_000_000) as u32;

        // Output video stream: H.264 Main progressive
        let out_video = unsafe { MFCreateMediaType() }
            .map_err(|e| format!("Could not create H.264 output type: {e}"))?;
        unsafe {
            out_video
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| e.to_string())?;
            out_video
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
                .map_err(|e| e.to_string())?;
            out_video
                .SetUINT32(&MF_MT_AVG_BITRATE, bitrate)
                .map_err(|e| e.to_string())?;
            out_video
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(|e| e.to_string())?;
            out_video
                .SetUINT64(&MF_MT_FRAME_SIZE, frame_size)
                .map_err(|e| e.to_string())?;
            out_video
                .SetUINT64(&MF_MT_FRAME_RATE, frame_rate)
                .map_err(|e| e.to_string())?;
            out_video
                .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, aspect)
                .map_err(|e| e.to_string())?;
            let _ = out_video.SetUINT32(&MF_MT_MPEG2_PROFILE, H264_PROFILE_MAIN);
        }
        let video_stream = unsafe { writer.AddStream(&out_video) }
            .map_err(|e| format!("Could not add H.264 video stream: {e}"))?;

        // Input video stream: NV12 (always top-down, native to every H.264 encoder)
        let in_video = unsafe { MFCreateMediaType() }
            .map_err(|e| format!("Could not create NV12 input type: {e}"))?;
        unsafe {
            in_video
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| e.to_string())?;
            in_video
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)
                .map_err(|e| e.to_string())?;
            in_video
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(|e| e.to_string())?;
            in_video
                .SetUINT64(&MF_MT_FRAME_SIZE, frame_size)
                .map_err(|e| e.to_string())?;
            in_video
                .SetUINT64(&MF_MT_FRAME_RATE, frame_rate)
                .map_err(|e| e.to_string())?;
            in_video
                .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, aspect)
                .map_err(|e| e.to_string())?;
            let _ = in_video.SetUINT32(&MF_MT_DEFAULT_STRIDE, width);
        }
        unsafe { writer.SetInputMediaType(video_stream, &in_video, None) }
            .map_err(|e| format!("Could not configure NV12 video input: {e}"))?;

        // Optional AAC-LC audio stream (48 kHz stereo 192 kbps)
        let audio_stream = if with_audio {
            let out_audio = unsafe { MFCreateMediaType() }
                .map_err(|e| format!("Could not create AAC output type: {e}"))?;
            unsafe {
                out_audio
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                    .map_err(|e| e.to_string())?;
                out_audio
                    .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)
                    .map_err(|e| e.to_string())?;
                out_audio
                    .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
                    .map_err(|e| e.to_string())?;
                out_audio
                    .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_RATE)
                    .map_err(|e| e.to_string())?;
                out_audio
                    .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AUDIO_CHANNELS)
                    .map_err(|e| e.to_string())?;
                out_audio
                    .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)
                    .map_err(|e| e.to_string())?;
                let _ = out_audio.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0);
            }
            let stream_id = unsafe { writer.AddStream(&out_audio) }
                .map_err(|e| format!("Could not add AAC audio stream: {e}"))?;

            let in_audio = unsafe { MFCreateMediaType() }
                .map_err(|e| format!("Could not create PCM input type: {e}"))?;
            unsafe {
                in_audio
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                    .map_err(|e| e.to_string())?;
                in_audio
                    .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
                    .map_err(|e| e.to_string())?;
                in_audio
                    .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
                    .map_err(|e| e.to_string())?;
                in_audio
                    .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_RATE)
                    .map_err(|e| e.to_string())?;
                in_audio
                    .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AUDIO_CHANNELS)
                    .map_err(|e| e.to_string())?;
                in_audio
                    .SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, AUDIO_CHANNELS * 2)
                    .map_err(|e| e.to_string())?;
                in_audio
                    .SetUINT32(
                        &MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
                        AUDIO_RATE * AUDIO_CHANNELS * 2,
                    )
                    .map_err(|e| e.to_string())?;
            }
            unsafe { writer.SetInputMediaType(stream_id, &in_audio, None) }
                .map_err(|e| format!("Could not configure PCM audio input: {e}"))?;
            Some(stream_id)
        } else {
            None
        };

        unsafe { writer.BeginWriting() }
            .map_err(|e| format!("Could not start MP4 encoding: {e}"))?;

        let nv12_len = (width as usize) * (height as usize) * 3 / 2;
        Ok(Self {
            _com: com,
            _mf: mf,
            writer,
            video_stream,
            audio_stream,
            width,
            height,
            fps,
            frame_index: 0,
            audio_sample_index: 0,
            nv12: vec![0u8; nv12_len],
        })
    }

    pub fn write_frame(&mut self, frame: &RgbaImage) -> Result<(), String> {
        if frame.dimensions() != (self.width, self.height) {
            return Err("Rendered frame dimensions did not match MP4 export size.".into());
        }
        rgba_to_nv12(frame.as_raw(), self.width as usize, self.height as usize, &mut self.nv12);

        let len = self.nv12.len() as u32;
        let buffer = unsafe { MFCreateMemoryBuffer(len) }
            .map_err(|e| format!("Could not allocate video sample buffer: {e}"))?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        unsafe { buffer.Lock(&mut ptr, None, None) }
            .map_err(|e| format!("Could not lock video sample buffer: {e}"))?;
        unsafe {
            std::ptr::copy_nonoverlapping(self.nv12.as_ptr(), ptr, self.nv12.len());
            buffer.Unlock().map_err(|e| e.to_string())?;
            buffer.SetCurrentLength(len).map_err(|e| e.to_string())?;
        }

        let start_ts = (self.frame_index * 10_000_000) / u64::from(self.fps);
        let end_ts = ((self.frame_index + 1) * 10_000_000) / u64::from(self.fps);
        let duration = (end_ts - start_ts).max(1) as i64;
        self.frame_index += 1;

        let sample = unsafe { MFCreateSample() }
            .map_err(|e| format!("Could not create video sample: {e}"))?;
        unsafe {
            sample.AddBuffer(&buffer).map_err(|e| e.to_string())?;
            sample.SetSampleTime(start_ts as i64).map_err(|e| e.to_string())?;
            sample.SetSampleDuration(duration).map_err(|e| e.to_string())?;
            self.writer
                .WriteSample(self.video_stream, &sample)
                .map_err(|e| format!("Failed to encode video frame: {e}"))?;
        }
        Ok(())
    }

    pub fn write_audio(&mut self, interleaved_stereo: &[i16]) -> Result<(), String> {
        let Some(stream_id) = self.audio_stream else {
            return Ok(());
        };
        if interleaved_stereo.is_empty() {
            return Ok(());
        }
        let frames = (interleaved_stereo.len() / 2) as u64;
        let byte_len = (interleaved_stereo.len() * 2) as u32;
        let buffer = unsafe { MFCreateMemoryBuffer(byte_len) }
            .map_err(|e| format!("Could not allocate audio sample buffer: {e}"))?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        unsafe { buffer.Lock(&mut ptr, None, None) }
            .map_err(|e| format!("Could not lock audio sample buffer: {e}"))?;
        unsafe {
            let out = std::slice::from_raw_parts_mut(ptr, byte_len as usize);
            for (dst, &sample) in out.chunks_exact_mut(2).zip(interleaved_stereo) {
                dst.copy_from_slice(&sample.to_le_bytes());
            }
            buffer.Unlock().map_err(|e| e.to_string())?;
            buffer.SetCurrentLength(byte_len).map_err(|e| e.to_string())?;
        }

        let start_ts = (self.audio_sample_index * 10_000_000) / u64::from(AUDIO_RATE);
        let end_ts = ((self.audio_sample_index + frames) * 10_000_000) / u64::from(AUDIO_RATE);
        let duration = (end_ts - start_ts).max(1) as i64;
        self.audio_sample_index += frames;

        let sample = unsafe { MFCreateSample() }
            .map_err(|e| format!("Could not create audio sample: {e}"))?;
        unsafe {
            sample.AddBuffer(&buffer).map_err(|e| e.to_string())?;
            sample.SetSampleTime(start_ts as i64).map_err(|e| e.to_string())?;
            sample.SetSampleDuration(duration).map_err(|e| e.to_string())?;
            self.writer
                .WriteSample(stream_id, &sample)
                .map_err(|e| format!("Failed to encode audio sample: {e}"))?;
        }
        Ok(())
    }

    pub fn finish(self) -> Result<(), String> {
        unsafe { self.writer.Finalize() }
            .map_err(|e| format!("Could not finalize MP4 file: {e}"))
    }
}

/// Fast integer RGBA -> NV12 (limited-range BT.709 for HD, BT.601 for SD).
fn rgba_to_nv12(rgba: &[u8], width: usize, height: usize, nv12: &mut [u8]) {
    let y_size = width * height;
    let (y_plane, uv_plane) = nv12.split_at_mut(y_size);
    let hd = width >= 1280 || height > 576;
    let (yr, yg, yb, ur, ug, ub, vr, vg, vb): (i32, i32, i32, i32, i32, i32, i32, i32, i32) = if hd {
        (47, 157, 16, -26, -87, 112, 112, -102, -10)
    } else {
        (66, 129, 25, -38, -74, 112, 112, -94, -18)
    };
    let row_bytes = width * 4;

    for row in (0..height).step_by(2) {
        let r0 = &rgba[row * row_bytes..(row + 1) * row_bytes];
        let r1 = &rgba[(row + 1) * row_bytes..(row + 2) * row_bytes];
        let (y0, y1) = y_plane[row * width..(row + 2) * width].split_at_mut(width);
        let uv = &mut uv_plane[(row / 2) * width..(row / 2 + 1) * width];

        for col in (0..width).step_by(2) {
            let i0 = col * 4;
            let i1 = (col + 1) * 4;

            let (r00, g00, b00) = (i32::from(r0[i0]), i32::from(r0[i0 + 1]), i32::from(r0[i0 + 2]));
            let (r01, g01, b01) = (i32::from(r0[i1]), i32::from(r0[i1 + 1]), i32::from(r0[i1 + 2]));
            let (r10, g10, b10) = (i32::from(r1[i0]), i32::from(r1[i0 + 1]), i32::from(r1[i0 + 2]));
            let (r11, g11, b11) = (i32::from(r1[i1]), i32::from(r1[i1 + 1]), i32::from(r1[i1 + 2]));

            y0[col] = (((yr * r00 + yg * g00 + yb * b00 + 128) >> 8) + 16).clamp(16, 235) as u8;
            y0[col + 1] = (((yr * r01 + yg * g01 + yb * b01 + 128) >> 8) + 16).clamp(16, 235) as u8;
            y1[col] = (((yr * r10 + yg * g10 + yb * b10 + 128) >> 8) + 16).clamp(16, 235) as u8;
            y1[col + 1] = (((yr * r11 + yg * g11 + yb * b11 + 128) >> 8) + 16).clamp(16, 235) as u8;

            let ar = (r00 + r01 + r10 + r11 + 2) >> 2;
            let ag = (g00 + g01 + g10 + g11 + 2) >> 2;
            let ab = (b00 + b01 + b10 + b11 + 2) >> 2;
            uv[col] = (((ur * ar + ug * ag + ub * ab + 128) >> 8) + 128).clamp(16, 240) as u8;
            uv[col + 1] = (((vr * ar + vg * ag + vb * ab + 128) >> 8) + 128).clamp(16, 240) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media;
    use image::Rgba;

    #[test]
    fn mp4_export_round_trips_video_and_audio_with_correct_colors() {
        let dir = std::env::temp_dir().join("lumaform_mp4_export_test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("roundtrip.mp4");
        let _ = std::fs::remove_file(&path);

        let (w, h, fps) = (320u32, 240u32, 24u32);
        let mut writer = Mp4Writer::create(&path, w, h, fps, true).expect("create mp4 writer");
        let frame = RgbaImage::from_fn(w, h, |x, y| match (x < w / 2, y < h / 2) {
            (true, true) => Rgba([235, 25, 25, 255]),    // Top-left Red
            (false, true) => Rgba([25, 235, 25, 255]),   // Top-right Green
            (true, false) => Rgba([25, 25, 235, 255]),   // Bottom-left Blue
            (false, false) => Rgba([235, 235, 235, 255]), // Bottom-right White
        });
        let mut samples = Vec::new();
        for idx in 0..fps {
            writer.write_frame(&frame).expect("write video frame");
            let start = u64::from(idx) * 48_000 / u64::from(fps);
            let end = u64::from(idx + 1) * 48_000 / u64::from(fps);
            samples.clear();
            for s in start..end {
                let v = ((s as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 10_000.0)
                    as i16;
                samples.push(v);
                samples.push(v);
            }
            writer.write_audio(&samples).expect("write audio slice");
        }
        writer.finish().expect("finalize mp4");

        let meta = std::fs::metadata(&path).expect("mp4 file exists");
        assert!(meta.len() > 2048, "mp4 too small: {} bytes", meta.len());

        // Re-import via Lumaform's media::import and verify orientation, colors, duration, and audio!
        let (_, loaded) = media::import(&path).expect("re-import exported mp4");
        assert_eq!(loaded.label(), "VIDEO");
        assert!(
            loaded.duration().unwrap_or(0.0) > 0.7,
            "unexpected duration {:?}",
            loaded.duration()
        );
        let img = loaded.frame(0.25).expect("decoded frame");
        assert_eq!((img.width(), img.height()), (w, h));
        let tl = img.get_pixel(w / 4, h / 4);
        let tr = img.get_pixel(3 * w / 4, h / 4);
        let bl = img.get_pixel(w / 4, 3 * h / 4);
        assert!(tl[0] > 180 && tl[1] < 80 && tl[2] < 80, "top-left red failed: {tl:?}");
        assert!(tr[1] > 180 && tr[0] < 80 && tr[2] < 80, "top-right green failed: {tr:?}");
        assert!(bl[2] > 180 && bl[0] < 80 && bl[1] < 80, "bottom-left blue failed: {bl:?}");
        let audio = loaded.sound_blocking().expect("exported mp4 should have AAC audio");
        assert!(audio.duration() > 0.7, "audio duration = {}", audio.duration());

        let _ = std::fs::remove_file(&path);
    }
}

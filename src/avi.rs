//! RIFF AVI I/O for Motion JPEG video and signed 16-bit PCM audio.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufReader, BufWriter, Cursor, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use image::{
    codecs::jpeg::{JpegDecoder, JpegEncoder},
    DynamicImage, ExtendedColorType, ImageDecoder, RgbaImage,
};

const MAX_DIMENSION: u32 = 8192;
const MAX_FRAME_BYTES: u64 = 64 * 1024 * 1024;
const MAX_DECODED_BYTES: u64 = 1536 * 1024 * 1024;
const MAX_DECODED_AUDIO_FRAMES: usize = 32 * 1024 * 1024;
const MAX_FRAMES: usize = 30_000;
const MAX_AVI_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const VIDEO_CHUNK: &[u8; 4] = b"00dc";
const AUDIO_CHUNK: &[u8; 4] = b"01wb";
const AUDIO_RATE: u32 = 48_000;
const AUDIO_BLOCK: u32 = 4;
const AUDIO_BYTES_PER_SECOND: u32 = AUDIO_RATE * AUDIO_BLOCK;

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn le_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn le_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
}

struct Chunk {
    tag: [u8; 4],
    data: u64,
    end: u64,
    next: u64,
}

impl Chunk {
    fn read(reader: &mut BufReader<File>, limit: u64) -> io::Result<Option<Self>> {
        let position = reader.stream_position()?;
        if position == limit {
            return Ok(None);
        }
        if limit.saturating_sub(position) < 8 {
            return Err(invalid("The AVI contains an incomplete RIFF header."));
        }
        let mut header = [0; 8];
        reader.read_exact(&mut header)?;
        let data = position + 8;
        let size = u64::from(le_u32(&header, 4));
        let end = data + size;
        let next = end + size % 2;
        if next > limit {
            return Err(invalid(
                "An AVI chunk extends past the end of its container.",
            ));
        }

        Ok(Some(Self {
            tag: header[..4].try_into().unwrap(),
            data,
            end,
            next,
        }))
    }

    fn len(&self) -> u64 {
        self.end - self.data
    }

    fn list_kind(&self, reader: &mut BufReader<File>) -> io::Result<[u8; 4]> {
        if self.len() < 4 {
            return Err(invalid("The AVI contains an incomplete RIFF list."));
        }
        let mut kind = [0; 4];
        reader.read_exact(&mut kind)?;
        Ok(kind)
    }
}

struct VideoStream {
    id: [u8; 2],
    fps: f32,
}

struct AudioStream {
    id: [u8; 2],
    sample_rate: u32,
    channels: u16,
}

#[derive(Default)]
struct Streams {
    video: Option<VideoStream>,
    audio: Option<AudioStream>,
}

fn is_mjpeg(tag: [u8; 4]) -> bool {
    let upper = tag.map(|character| character.to_ascii_uppercase());
    matches!(&upper, b"MJPG" | b"JPEG" | b"IJPG" | b"DMB1")
}

fn read_stream(
    streams: &mut Streams,
    reader: &mut BufReader<File>,
    end: u64,
    id: [u8; 2],
) -> io::Result<()> {
    let mut stream_header = None;
    let mut format = [0; 20];
    let mut format_size = 0;

    while let Some(chunk) = Chunk::read(reader, end)? {
        match &chunk.tag {
            b"strh" if chunk.len() >= 32 => {
                let mut header = [0; 32];
                reader.read_exact(&mut header)?;
                stream_header = Some(header);
            }
            b"strf" => {
                format_size = chunk.len().min(format.len() as u64) as usize;
                reader.read_exact(&mut format[..format_size])?;
            }
            _ => {}
        }
        reader.seek(SeekFrom::Start(chunk.next))?;
    }

    let Some(header) = stream_header else {
        return Ok(());
    };
    match &header[..4] {
        b"vids" if streams.video.is_none() => {
            let handler = header[4..8].try_into().unwrap();
            let mjpeg = is_mjpeg(handler)
                || (format_size == 20 && is_mjpeg(format[16..20].try_into().unwrap()));
            if mjpeg {
                streams.video = Some(VideoStream {
                    id,
                    fps: le_u32(&header, 24) as f32 / le_u32(&header, 20) as f32,
                });
            }
        }
        b"auds" if streams.audio.is_none() && format_size >= 16 => {
            let channels = le_u16(&format, 2);
            let sample_rate = le_u32(&format, 4);
            let block_size = le_u16(&format, 12);
            if le_u16(&format, 0) == 1
                && matches!(channels, 1 | 2)
                && (1..=384_000).contains(&sample_rate)
                && block_size == channels * 2
                && le_u16(&format, 14) == 16
            {
                streams.audio = Some(AudioStream {
                    id,
                    sample_rate,
                    channels,
                });
            }
        }
        _ => {}
    }
    Ok(())
}

fn read_header(reader: &mut BufReader<File>, end: u64) -> io::Result<Streams> {
    let mut streams = Streams::default();
    let mut stream_index: u8 = 0;
    let mut default_fps = 0.0;

    while let Some(chunk) = Chunk::read(reader, end)? {
        if &chunk.tag == b"avih" && chunk.len() >= 4 {
            let mut period = [0; 4];
            reader.read_exact(&mut period)?;
            default_fps = 1_000_000.0 / u32::from_le_bytes(period) as f32;
        } else if &chunk.tag == b"LIST" && &chunk.list_kind(reader)? == b"strl" {
            if stream_index < 100 {
                let id = [b'0' + stream_index / 10, b'0' + stream_index % 10];
                read_stream(&mut streams, reader, chunk.end, id)?;
            }
            stream_index = stream_index.saturating_add(1);
        }
        reader.seek(SeekFrom::Start(chunk.next))?;
    }

    match &mut streams.video {
        Some(video) if !(0.001..=1000.0).contains(&video.fps) => video.fps = default_fps,
        _ => {}
    }
    Ok(streams)
}

#[derive(Default)]
struct DecodedFrames {
    frames: Vec<RgbaImage>,
    bytes: u64,
}

impl DecodedFrames {
    fn check_size(&self, width: u32, height: u32) -> io::Result<u64> {
        let bytes = u64::from(width) * u64::from(height) * 4;
        if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
            return Err(invalid(
                "The AVI contains a frame with unsupported dimensions.",
            ));
        }
        if self.bytes + bytes > MAX_DECODED_BYTES || self.frames.len() >= MAX_FRAMES {
            return Err(invalid(
                "This AVI is too large to decode into memory. Try a shorter or lower-resolution clip.",
            ));
        }
        Ok(bytes)
    }

    fn push_frame(&mut self, compressed: &[u8]) -> io::Result<()> {
        if compressed.is_empty() {
            if let Some(last) = self.frames.last() {
                self.bytes += self.check_size(last.width(), last.height())?;
                self.frames.push(last.clone());
            }
            return Ok(());
        }
        let frame_number = self.frames.len() + 1;
        let frame_error = |error| {
            invalid(format!(
                "Could not decode Motion JPEG frame {frame_number}: {error}"
            ))
        };
        let decoder = JpegDecoder::new(Cursor::new(compressed)).map_err(frame_error)?;
        let (width, height) = decoder.dimensions();
        let bytes = self.check_size(width, height)?;
        let image = DynamicImage::from_decoder(decoder).map_err(frame_error)?;
        self.frames.push(image.into_rgba8());
        self.bytes += bytes;
        Ok(())
    }
}

pub fn decode(path: &Path) -> Result<(f32, Vec<RgbaImage>), String> {
    decode_video_file(path).map_err(|error| error.to_string())
}

fn decode_video_file(path: &Path) -> io::Result<(f32, Vec<RgbaImage>)> {
    let mut decoded = DecodedFrames::default();
    let streams = visit_avi(path, |reader, end, streams| {
        let video = streams
            .video
            .as_ref()
            .ok_or_else(|| invalid("This AVI has no Motion JPEG video stream."))?;
        if !(0.001..=1000.0).contains(&video.fps) {
            return Err(invalid("The Motion JPEG stream has an invalid frame rate."));
        }
        visit_packets(reader, end, video.id, &[*b"dc", *b"db"], 0, &mut |packet| {
            decoded.push_frame(packet)
        })
    })?;
    if decoded.frames.is_empty() {
        return Err(invalid("The AVI contains no Motion JPEG frames."));
    }
    Ok((streams.video.unwrap().fps, decoded.frames))
}

pub type PcmAudio = (u32, Vec<[f32; 2]>);

pub fn decode_audio(path: &Path) -> Result<Option<PcmAudio>, String> {
    decode_audio_file(path).map_err(|error| error.to_string())
}

fn decode_audio_file(path: &Path) -> io::Result<Option<PcmAudio>> {
    let mut samples = Vec::new();
    let streams = visit_avi(path, |reader, end, streams| {
        let Some(audio) = &streams.audio else {
            return Ok(());
        };
        let block_size = usize::from(audio.channels) * 2;
        visit_packets(reader, end, audio.id, &[*b"wb"], 0, &mut |bytes| {
            if !bytes.len().is_multiple_of(block_size) {
                return Err(invalid("The AVI contains an incomplete PCM audio sample."));
            }
            if samples.len() + bytes.len() / block_size > MAX_DECODED_AUDIO_FRAMES {
                return Err(invalid(
                    "This AVI soundtrack is too large to decode into memory.",
                ));
            }
            let read_sample = |bytes: &[u8], offset| le_u16(bytes, offset) as i16 as f32 / 32768.0;
            samples.extend(bytes.chunks_exact(block_size).map(|frame| {
                let left = read_sample(frame, 0);
                let right = if audio.channels == 2 {
                    read_sample(frame, 2)
                } else {
                    left
                };
                [left, right]
            }));
            Ok(())
        })
    })?;
    if samples.is_empty() {
        return Ok(None);
    }
    Ok(streams.audio.map(|audio| (audio.sample_rate, samples)))
}

fn visit_packets(
    reader: &mut BufReader<File>,
    end: u64,
    stream: [u8; 2],
    suffixes: &[[u8; 2]],
    depth: u8,
    handle: &mut impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<()> {
    if depth > 8 {
        return Err(invalid("The AVI contains too many nested stream lists."));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = Chunk::read(reader, end)? {
        if &chunk.tag == b"LIST" && &chunk.list_kind(reader)? == b"rec " {
            visit_packets(reader, chunk.end, stream, suffixes, depth + 1, handle)?;
        } else if chunk.tag[..2] == stream
            && suffixes.iter().any(|suffix| suffix == &chunk.tag[2..])
        {
            if chunk.len() > MAX_FRAME_BYTES {
                return Err(invalid("The AVI contains an oversized stream packet."));
            }
            bytes.resize(chunk.len() as usize, 0);
            reader.read_exact(&mut bytes)?;
            handle(&bytes)?;
        }
        reader.seek(SeekFrom::Start(chunk.next))?;
    }
    Ok(())
}

fn visit_avi(
    path: &Path,
    mut visit_movie: impl FnMut(&mut BufReader<File>, u64, &Streams) -> io::Result<()>,
) -> io::Result<Streams> {
    let file = File::open(path)?;
    let file_length = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    let mut streams = None;

    while let Some(riff) = Chunk::read(&mut reader, file_length)? {
        if &riff.tag != b"RIFF" {
            return Err(invalid("This file is not a RIFF AVI."));
        }
        let form = riff.list_kind(&mut reader)?;
        if &form != b"AVI " && !(&form == b"AVIX" && streams.is_some()) {
            return Err(invalid("This file is not a RIFF AVI."));
        }

        while let Some(chunk) = Chunk::read(&mut reader, riff.end)? {
            if &chunk.tag == b"LIST" {
                match &chunk.list_kind(&mut reader)? {
                    b"hdrl" if streams.is_none() => {
                        streams = Some(read_header(&mut reader, chunk.end)?);
                    }
                    b"movi" => {
                        let streams = streams
                            .as_ref()
                            .ok_or_else(|| invalid("The AVI is missing its stream headers."))?;
                        visit_movie(&mut reader, chunk.end, streams)?;
                    }
                    _ => {}
                }
            }
            reader.seek(SeekFrom::Start(chunk.next))?;
        }
        reader.seek(SeekFrom::Start(riff.next))?;
    }

    streams.ok_or_else(|| invalid("The AVI is missing its stream headers."))
}

struct HeaderOffsets {
    main_header: u64,
    stream_header: u64,
    audio_header: Option<u64>,
    movi: u64,
}

fn write_numbers(writer: &mut impl Write, values: &[u32]) -> io::Result<()> {
    for value in values {
        writer.write_all(&value.to_le_bytes())?;
    }
    Ok(())
}

fn begin_list(header: &mut Vec<u8>, name: &[u8; 4]) -> usize {
    header.extend_from_slice(b"LIST");
    let size_offset = header.len();
    header.extend_from_slice(&[0; 4]);
    header.extend_from_slice(name);
    size_offset
}

fn close_list(header: &mut [u8], offset: usize) {
    let size = (header.len() - offset - 4) as u32;
    header[offset..offset + 4].copy_from_slice(&size.to_le_bytes());
}

fn write_header(
    writer: &mut BufWriter<File>,
    width: u32,
    height: u32,
    fps: u32,
    audio: bool,
) -> io::Result<HeaderOffsets> {
    let mut header = b"RIFF\0\0\0\0AVI ".to_vec();
    let hdrl = begin_list(&mut header, b"hdrl");

    header.extend_from_slice(b"avih");
    write_numbers(&mut header, &[56])?;
    let main_header = header.len() as u64;
    let period = (1_000_000 + fps / 2) / fps;
    // Timing, index flag, stream count, dimensions, and reserved fields.
    write_numbers(
        &mut header,
        &[
            period,
            0,
            0,
            0x10,
            0,
            0,
            1 + u32::from(audio),
            0,
            width,
            height,
            0,
            0,
            0,
            0,
        ],
    )?;

    let strl = begin_list(&mut header, b"strl");
    header.extend_from_slice(b"strh");
    write_numbers(&mut header, &[56])?;
    let stream_header = header.len() as u64;
    header.extend_from_slice(b"vidsMJPG");
    // A one-unit time scale means the stream rate directly represents frames per second.
    write_numbers(&mut header, &[0, 0, 0, 1, fps, 0, 0, 0, u32::MAX, 0])?;
    for edge in [0, 0, width as i16, height as i16] {
        header.extend_from_slice(&edge.to_le_bytes());
    }

    header.extend_from_slice(b"strf");
    write_numbers(&mut header, &[40, 40, width, height])?;
    header.extend_from_slice(&1_u16.to_le_bytes());
    header.extend_from_slice(&24_u16.to_le_bytes());
    header.extend_from_slice(b"MJPG");
    write_numbers(&mut header, &[width * height * 3, 0, 0, 0, 0])?;

    close_list(&mut header, strl);
    let audio_header = if audio {
        let strl = begin_list(&mut header, b"strl");
        header.extend_from_slice(b"strh");
        write_numbers(&mut header, &[56])?;
        let position = header.len() as u64;
        header.extend_from_slice(b"auds\0\0\0\0");
        // PCM uses byte units for scale and rate, with a sample size of one stereo pair.
        write_numbers(
            &mut header,
            &[
                0,
                0,
                0,
                AUDIO_BLOCK,
                AUDIO_BYTES_PER_SECOND,
                0,
                0,
                0,
                u32::MAX,
                AUDIO_BLOCK,
                0,
                0,
            ],
        )?;
        header.extend_from_slice(b"strf");
        write_numbers(&mut header, &[16])?;
        header.extend_from_slice(&1_u16.to_le_bytes()); // PCM
        header.extend_from_slice(&2_u16.to_le_bytes()); // Stereo
        write_numbers(&mut header, &[AUDIO_RATE, AUDIO_BYTES_PER_SECOND])?;
        header.extend_from_slice(&(AUDIO_BLOCK as u16).to_le_bytes());
        header.extend_from_slice(&16_u16.to_le_bytes());
        close_list(&mut header, strl);
        Some(position)
    } else {
        None
    };
    close_list(&mut header, hdrl);
    let movi_size = begin_list(&mut header, b"movi");
    writer.write_all(&header)?;

    Ok(HeaderOffsets {
        main_header,
        stream_header,
        audio_header,
        movi: movi_size as u64 + 4,
    })
}

pub struct AviWriter {
    destination: PathBuf,
    temporary: Option<PathBuf>,
    writer: Option<BufWriter<File>>,
    offsets: HeaderOffsets,
    width: u32,
    height: u32,
    fps: u32,
    index: Vec<IndexEntry>,
    frames: u32,
    largest_frame: u32,
    audio_frames: u32,
    largest_audio_chunk: u32,
    rgb: Vec<u8>,
    jpeg: Vec<u8>,
    pcm: Vec<u8>,
}

struct IndexEntry {
    tag: &'static [u8; 4],
    offset: u32,
    size: u32,
}

impl AviWriter {
    pub fn create(path: &Path, width: u32, height: u32, fps: u32) -> Result<Self, String> {
        Self::open(path, width, height, fps, false)
    }

    pub fn create_with_audio(
        path: &Path,
        width: u32,
        height: u32,
        fps: u32,
    ) -> Result<Self, String> {
        Self::open(path, width, height, fps, true)
    }

    fn open(path: &Path, width: u32, height: u32, fps: u32, audio: bool) -> Result<Self, String> {
        if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
            return Err("AVI export requires dimensions between 1 and 8192 pixels.".into());
        }
        if !(1..=1000).contains(&fps) {
            return Err("AVI export requires a frame rate between 1 and 1000 fps.".into());
        }

        let (file, temporary) = temporary_file(path).map_err(|error| error.to_string())?;
        let mut writer = BufWriter::new(file);
        let offsets = match write_header(&mut writer, width, height, fps, audio) {
            Ok(offsets) => offsets,
            Err(error) => {
                drop(writer);
                let _ = fs::remove_file(&temporary);
                return Err(error.to_string());
            }
        };

        Ok(Self {
            destination: path.to_owned(),
            temporary: Some(temporary),
            writer: Some(writer),
            offsets,
            width,
            height,
            fps,
            index: Vec::new(),
            frames: 0,
            largest_frame: 0,
            audio_frames: 0,
            largest_audio_chunk: 0,
            rgb: Vec::new(),
            jpeg: Vec::new(),
            pcm: Vec::new(),
        })
    }

    pub fn write_frame(&mut self, frame: &RgbaImage) -> Result<(), String> {
        if frame.dimensions() != (self.width, self.height) {
            return Err("Every AVI frame must match the export dimensions.".into());
        }

        self.rgb.clear();
        for pixel in frame.as_raw().chunks_exact(4) {
            self.rgb.extend_from_slice(&pixel[..3]);
        }
        self.jpeg.clear();
        JpegEncoder::new_with_quality(&mut self.jpeg, 88)
            .encode(&self.rgb, self.width, self.height, ExtendedColorType::Rgb8)
            .map_err(|error| error.to_string())?;
        let size = self.record_packet(VIDEO_CHUNK)?;
        self.frames += 1;
        self.largest_frame = self.largest_frame.max(size);
        Ok(())
    }

    pub fn write_audio(&mut self, interleaved_stereo: &[i16]) -> Result<(), String> {
        if self.offsets.audio_header.is_none() {
            return Err("An AVI audio stream must be enabled when the export starts.".into());
        }
        if !interleaved_stereo.len().is_multiple_of(2) {
            return Err("AVI audio requires paired left and right channel samples.".into());
        }
        if interleaved_stereo.is_empty() {
            return Ok(());
        }
        if interleaved_stereo.len() as u64 * 2 > MAX_FRAME_BYTES {
            return Err(
                "This AVI audio chunk exceeds 64 MiB. Write the audio in smaller chunks.".into(),
            );
        }

        self.pcm.clear();
        for sample in interleaved_stereo {
            self.pcm.extend_from_slice(&sample.to_le_bytes());
        }
        let size = self.record_packet(AUDIO_CHUNK)?;
        self.audio_frames += size / AUDIO_BLOCK;
        self.largest_audio_chunk = self.largest_audio_chunk.max(size);
        Ok(())
    }

    fn record_packet(&mut self, tag: &'static [u8; 4]) -> Result<u32, String> {
        let writer = self
            .writer
            .as_mut()
            .ok_or("The AVI export stopped after a write error.")?;
        let data = if tag == VIDEO_CHUNK {
            &self.jpeg
        } else {
            &self.pcm
        };
        let index_size = 8 + (self.index.len() as u64 + 1) * 16;
        match write_packet(writer, tag, data, self.offsets.movi, index_size) {
            Ok(entry) => {
                let size = entry.size;
                self.index.push(entry);
                Ok(size)
            }
            Err(error) => {
                drop(self.writer.take());
                Err(error.to_string())
            }
        }
    }

    pub fn finish(mut self) -> Result<(), String> {
        if self.frames == 0 {
            return Err("An AVI export needs at least one frame.".into());
        }
        self.write_index_and_lengths()
            .map_err(|error| error.to_string())?;
        drop(self.writer.take());
        fs::rename(self.temporary.as_ref().unwrap(), &self.destination)
            .map_err(|error| error.to_string())?;
        self.temporary = None;
        Ok(())
    }

    fn write_index_and_lengths(&mut self) -> io::Result<()> {
        let writer = self
            .writer
            .as_mut()
            .ok_or_else(|| invalid("The AVI export stopped after a write error."))?;
        let movi_end = writer.stream_position()?;
        writer.write_all(b"idx1")?;
        write_numbers(writer, &[self.index.len() as u32 * 16])?;
        for entry in &self.index {
            writer.write_all(entry.tag)?;
            write_numbers(writer, &[0x10, entry.offset, entry.size])?;
        }

        let end = writer.stream_position()?;
        patch_number(writer, 4, (end - 8) as u32)?;
        patch_number(
            writer,
            self.offsets.movi - 4,
            (movi_end - self.offsets.movi) as u32,
        )?;
        let mut rate = self
            .largest_frame
            .saturating_add(8)
            .saturating_mul(self.fps);
        if let Some(offset) = self.offsets.audio_header {
            patch_number(writer, offset + 32, self.audio_frames)?;
            patch_number(writer, offset + 36, self.largest_audio_chunk)?;
            rate = rate.saturating_add(AUDIO_BYTES_PER_SECOND);
        }
        patch_number(writer, self.offsets.main_header + 4, rate)?;
        patch_number(writer, self.offsets.main_header + 16, self.frames)?;
        patch_number(
            writer,
            self.offsets.main_header + 28,
            self.largest_frame.max(self.largest_audio_chunk),
        )?;
        patch_number(writer, self.offsets.stream_header + 32, self.frames)?;
        patch_number(writer, self.offsets.stream_header + 36, self.largest_frame)?;
        writer.flush()
    }
}

fn write_packet(
    writer: &mut BufWriter<File>,
    tag: &'static [u8; 4],
    data: &[u8],
    movi_offset: u64,
    index_size: u64,
) -> io::Result<IndexEntry> {
    let position = writer.stream_position()?;
    let packet_size = data.len() as u64;
    if position + 8 + packet_size + packet_size % 2 + index_size > MAX_AVI_BYTES {
        return Err(invalid("This AVI export exceeds the 2 GiB file limit."));
    }
    let size = packet_size as u32;
    writer.write_all(tag)?;
    write_numbers(writer, &[size])?;
    writer.write_all(data)?;
    if !size.is_multiple_of(2) {
        writer.write_all(&[0])?;
    }
    // AVI 1.0 index offsets are measured from the four-byte 'movi' list type.
    Ok(IndexEntry {
        tag,
        offset: (position - movi_offset) as u32,
        size,
    })
}

impl Drop for AviWriter {
    fn drop(&mut self) {
        drop(self.writer.take());
        if let Some(path) = &self.temporary {
            let _ = fs::remove_file(path);
        }
    }
}

fn patch_number(writer: &mut BufWriter<File>, offset: u64, value: u32) -> io::Result<()> {
    writer.seek(SeekFrom::Start(offset))?;
    write_numbers(writer, &[value])
}

fn temporary_file(destination: &Path) -> io::Result<(File, PathBuf)> {
    static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    loop {
        let serial = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".lumaform-{}-{serial}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, path)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

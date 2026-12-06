use std::{
    sync::{atomic::{AtomicU64, Ordering}, mpsc::sync_channel, Mutex},
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
    time::{Duration, Instant},
};

use image::{Rgba, RgbaImage};
use mp4::{Mp4Reader, Mp4Track};
use rust_h264::{
    decoder::{Frame, OrderedDecoder},
    nal::parse_avcc,
};

const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const MAX_METADATA_BYTES: u64 = 16 * 1024 * 1024;
const MAX_FRAME_BYTES: u32 = 32 * 1024 * 1024;
/// Longer or larger clips are scaled down to fit this memory budget instead of rejected.
pub(crate) fn decoded_budget() -> u64 {
    const GIB: u64 = 1024 * 1024 * 1024;
    (physical_memory().unwrap_or(4 * GIB * 2) / 4).clamp(GIB * 3 / 2, 6 * GIB)
}

#[cfg(windows)]
fn physical_memory() -> Option<u64> {
    #[repr(C)]
    struct Status {
        length: u32,
        load: u32,
        total_physical: u64,
        rest: [u64; 5],
    }
    extern "system" {
        fn GlobalMemoryStatusEx(status: *mut Status) -> i32;
    }
    let mut status = Status { length: std::mem::size_of::<Status>() as u32, load: 0, total_physical: 0, rest: [0; 5] };
    // SAFETY: `status` matches MEMORYSTATUSEX and has its length field set.
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status.total_physical)
}

#[cfg(not(windows))]
fn physical_memory() -> Option<u64> {
    None
}
/// Below this scale the proxy would be too soft to edit with.
const MIN_SCALE: f64 = 0.15;
const DECODER_MEMORY_BYTES: usize = 512 * 1024 * 1024;
const MAX_FRAMES: u32 = 216_000;
const MIN_SEGMENT: usize = 24;
const MAX_DIMENSION: u32 = 4096;
const IMPORT_TIME_LIMIT: Duration = Duration::from_secs(600);

pub fn decode(path: &Path) -> Result<Vec<(f32, RgbaImage)>, String> {
    // Parallel decoding assumes closed keyframe groups; fall back to one pass if a file breaks that.
    std::panic::catch_unwind(|| decode_file(path, true).or_else(|_| decode_file(path, false)))
        .map_err(|_| "The MP4 contains invalid container or video data.".to_string())?
}

fn decode_file(path: &Path, split: bool) -> Result<Vec<(f32, RgbaImage)>, String> {
    let started = Instant::now();
    let file = File::open(path).map_err(|error| error.to_string())?;
    let file_size = file.metadata().map_err(|error| error.to_string())?.len();
    if file_size > MAX_FILE_BYTES {
        return Err("This MP4 exceeds the 16 GiB import limit.".into());
    }
    let mut file = BufReader::new(file);
    validate_container(&mut file, file_size).map_err(|error| error.to_string())?;
    let mut reader = Mp4Reader::read_header(file, file_size)
        .map_err(|error| {
            let detail = error.to_string();
            if detail.contains("moov") {
                "This MP4 is incomplete: it has no index (moov) box, usually from an interrupted download or export. Re-export or re-download it.".to_string()
            } else {
                format!("Could not read the MP4 container: {detail}")
            }
        })?;
    let track = reader
        .tracks()
        .values()
        .filter(|track| track.trak.mdia.minf.stbl.stsd.avc1.is_some())
        .min_by_key(|track| track.track_id())
        .ok_or("This MP4 contains no supported H.264 video track.")?;
    validate_track(track, file_size)?;

    let id = track.track_id();
    let count = track.sample_count();
    let full_bytes = frame_bytes(u32::from(track.width()), u32::from(track.height()))?;
    let budget_for_scale = decoded_budget();
    let scale = (budget_for_scale as f64 / (full_bytes as f64 * f64::from(count)))
        .sqrt()
        .min(1.0);
    if scale < MIN_SCALE {
        return Err("This MP4 is too long to edit in memory even at reduced size. Trim it into shorter clips first.".into());
    }
    let timescale = track.timescale();
    let avc = track.trak.mdia.minf.stbl.stsd.avc1.as_ref().unwrap();
    let config = &avc.avcc;
    let nalu_size = usize::from(config.length_size_minus_one & 3) + 1;
    let matrix = &track.trak.tkhd.matrix;
    let turn = match (
        matrix.a.signum(),
        matrix.b.signum(),
        matrix.c.signum(),
        matrix.d.signum(),
    ) {
        (0, 1, -1, 0) => 1,
        (-1, 0, 0, -1) => 2,
        (0, -1, 1, 0) => 3,
        _ => 0,
    };

    if config.sequence_parameter_sets.is_empty() || config.picture_parameter_sets.is_empty() {
        return Err("The H.264 video is missing its decoder configuration.".into());
    }
    let params: Vec<Vec<u8>> = config
        .sequence_parameter_sets
        .iter()
        .chain(&config.picture_parameter_sets)
        .map(|params| params.bytes.to_vec())
        .collect();
    let mut timing = Vec::with_capacity(count as usize);
    let budget = decoded_budget();
    let picture_bytes = AtomicU64::new(0);
    let workers = if split {
        std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 12)
    } else {
        1
    };
    let results: Mutex<Vec<Option<Result<Vec<RgbaImage>, String>>>> = Mutex::new(Vec::new());
    let (sender, receiver) = sync_channel::<(usize, Vec<Packet>)>(workers);
    let receiver = Mutex::new(receiver);

    // Each keyframe-led group of pictures decodes independently, so groups decode in parallel.
    let read = std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let Ok((index, packets)) = receiver.lock().unwrap().recv() else { break };
                let decoded = decode_segment(&params, &packets, nalu_size, turn, scale, budget, &picture_bytes, started);
                let mut results = results.lock().unwrap();
                if results.len() <= index {
                    results.resize_with(index + 1, || None);
                }
                results[index] = Some(decoded);
            });
        }
        let read = (|| {
            let (mut current, mut segment) = (Vec::new(), 0);
            for number in 1..=count {
                if started.elapsed() > IMPORT_TIME_LIMIT {
                    return Err("Decoding this MP4 exceeded 10 minutes. Try a shorter clip.".to_string());
                }
                let sample = reader
                    .read_sample(id, number)
                    .map_err(|error| format!("Could not read MP4 sample {number}: {error}"))?
                    .ok_or_else(|| format!("MP4 sample {number} is missing."))?;
                let start = sample.start_time as i64 + i64::from(sample.rendering_offset);
                timing.push((start, sample.duration));
                if split && sample.is_sync && current.len() >= MIN_SEGMENT {
                    let packets = std::mem::take(&mut current);
                    sender.send((segment, packets)).map_err(|_| "Decoding stopped unexpectedly.".to_string())?;
                    segment += 1;
                }
                current.push(Packet { bytes: sample.bytes.to_vec() });
            }
            sender.send((segment, current)).map_err(|_| "Decoding stopped unexpectedly.".to_string())
        })();
        drop(sender); // lets the workers finish
        read
    });
    read?;
    let mut pictures = Vec::with_capacity(count as usize);
    for segment in results.into_inner().unwrap() {
        pictures.extend(segment.ok_or("A video segment was not decoded.")??);
    }
    if pictures.is_empty() {
        return Err("The MP4 has no decodable H.264 frames.".into());
    }
    display_frames(pictures, timing, timescale)
}

struct Packet {
    bytes: Vec<u8>,
}

#[allow(clippy::too_many_arguments)]
fn decode_segment(
    params: &[Vec<u8>],
    packets: &[Packet],
    nalu_size: usize,
    turn: u8,
    scale: f64,
    budget: u64,
    picture_bytes: &AtomicU64,
    started: Instant,
) -> Result<Vec<RgbaImage>, String> {
    let mut decoder = OrderedDecoder::with_limits(16, DECODER_MEMORY_BYTES);
    for params in params {
        let mut packet = (params.len() as u32).to_be_bytes().to_vec();
        packet.extend_from_slice(params);
        feed(&mut decoder, &packet, 4, |_| Ok(()))?;
    }
    let mut pictures = Vec::with_capacity(packets.len());
    let mut push_picture = |frame: Frame| {
        frame_bytes(frame.width, frame.height)?;
        let mut image = to_rgba(frame, turn)?;
        if scale < 1.0 {
            let width = ((f64::from(image.width()) * scale).round() as u32).max(2);
            let height = ((f64::from(image.height()) * scale).round() as u32).max(2);
            image = image::imageops::resize(&image, width, height, image::imageops::FilterType::Triangle);
        }
        let total = picture_bytes.fetch_add(u64::from(image.width()) * u64::from(image.height()) * 4, Ordering::Relaxed);
        if total > budget + budget / 20 {
            return Err("This MP4 has more frames than its header declares.".to_string());
        }
        pictures.push(image);
        Ok(())
    };
    for packet in packets {
        if started.elapsed() > IMPORT_TIME_LIMIT {
            return Err("Decoding this MP4 exceeded 10 minutes. Try a shorter clip.".into());
        }
        feed(&mut decoder, &packet.bytes, nalu_size, &mut push_picture)?;
    }
    for frame in decoder.flush() {
        push_picture(frame)?;
    }
    if pictures.is_empty() && decoder.dropped_incomplete_pictures() > 0 {
        return Err("The MP4 has incomplete H.264 frames or inconsistent sample timing.".into());
    }
    Ok(pictures)
}

fn invalid(message: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, message)
}

fn validate_container(file: &mut BufReader<File>, size: u64) -> std::io::Result<()> {
    let mut offset = 0;
    let mut atoms = 0;
    let mut metadata = 0;
    while offset < size {
        atoms += 1;
        if atoms > 4096 {
            return Err(invalid("This MP4 contains too many top-level boxes."));
        }
        let mut header = [0; 8];
        file.read_exact(&mut header)?;
        let kind = &header[4..8];
        let size_32 = u32::from_be_bytes(header[..4].try_into().unwrap());
        let length = match size_32 {
            0 => size - offset,
            1 => {
                let mut large = [0; 8];
                file.read_exact(&mut large)?;
                u64::from_be_bytes(large)
            }
            length => u64::from(length),
        };
        let minimum = if size_32 == 1 { 16 } else { 8 };
        if length < minimum || length > size - offset {
            return Err(invalid("An MP4 box extends beyond its container."));
        }
        if kind == b"moof" {
            return Err(invalid(
                "This MP4 is fragmented. Import a standard H.264 MP4 file.",
            ));
        }
        if matches!(kind, b"ftyp" | b"moov" | b"emsg") {
            metadata += length;
            if metadata > MAX_METADATA_BYTES {
                return Err(invalid("This MP4 contains too much metadata."));
            }
        }
        offset += length;
        file.seek(SeekFrom::Start(offset))?;
    }
    file.rewind()
}

fn validate_track(track: &Mp4Track, file_size: u64) -> Result<(), String> {
    let count = track.sample_count();
    if count == 0 || count > MAX_FRAMES {
        return Err("The MP4 is empty or exceeds the one-hour import frame limit.".into());
    }
    frame_bytes(u32::from(track.width()), u32::from(track.height()))?;

    let table = &track.trak.mdia.minf.stbl;
    let sizes = &table.stsz;
    let valid_size = |size| size > 0 && size <= MAX_FRAME_BYTES;
    let source_bytes = if sizes.sample_size > 0 && valid_size(sizes.sample_size) {
        u64::from(sizes.sample_size) * u64::from(count)
    } else if sizes.sample_size == 0
        && sizes.sample_sizes.len() == count as usize
        && sizes.sample_sizes.iter().copied().all(valid_size)
    {
        sizes.sample_sizes.iter().copied().map(u64::from).sum()
    } else {
        return Err("The MP4 contains a missing or oversized video sample.".into());
    };
    if source_bytes > file_size {
        return Err("MP4 video sample sizes exceed the file length.".into());
    }

    let valid_chunks = if let Some(offsets) = &table.stco {
        !offsets.entries.is_empty()
            && offsets
                .entries
                .iter()
                .all(|offset| u64::from(*offset) < file_size)
    } else if let Some(offsets) = &table.co64 {
        !offsets.entries.is_empty() && offsets.entries.iter().all(|offset| *offset < file_size)
    } else {
        false
    };
    let chunks = &table.stsc.entries;
    if !valid_chunks
        || chunks.first().is_none_or(|chunk| chunk.first_chunk != 1)
        || chunks
            .iter()
            .any(|chunk| chunk.samples_per_chunk == 0 || chunk.sample_description_index == 0)
    {
        return Err("The MP4 has an invalid video chunk table.".into());
    }

    let timing = &table.stts.entries;
    let timed_frames: u64 = timing
        .iter()
        .map(|entry| u64::from(entry.sample_count))
        .sum();
    if track.timescale() == 0 || timed_frames != u64::from(count) {
        return Err("The MP4 has invalid video sample timing.".into());
    }
    Ok(())
}

fn feed(
    decoder: &mut OrderedDecoder,
    packet: &[u8],
    length_size: usize,
    mut use_picture: impl FnMut(Frame) -> Result<(), String>,
) -> Result<(), String> {
    // Bound the number of NAL units before the parser allocates a list for them.
    let mut remaining = packet;
    let mut count = 0;
    while !remaining.is_empty() {
        if remaining.len() < length_size || count >= 1024 {
            return Err("The MP4 contains an invalid H.264 packet.".into());
        }
        let mut field = [0; 4];
        field[4 - length_size..].copy_from_slice(&remaining[..length_size]);
        let size = u32::from_be_bytes(field) as usize;
        if size > remaining.len() - length_size {
            return Err("The MP4 contains a truncated H.264 NAL unit.".into());
        }
        remaining = &remaining[length_size + size..];
        count += 1;
    }

    for nal in parse_avcc(packet, length_size) {
        for frame in decoder
            .decode_nal(&nal)
            .map_err(|error| format!("Could not decode the H.264 video: {error}"))?
        {
            use_picture(frame)?;
        }
    }
    Ok(())
}

fn frame_bytes(width: u32, height: u32) -> Result<u64, String> {
    if !(2..=MAX_DIMENSION).contains(&width) || !(2..=MAX_DIMENSION).contains(&height) {
        return Err("The MP4 resolution exceeds the 4096-pixel import limit.".into());
    }
    Ok(u64::from(width) * u64::from(height) * 4)
}

fn display_frames(
    pictures: Vec<RgbaImage>,
    mut timing: Vec<(i64, u32)>,
    timescale: u32,
) -> Result<Vec<(f32, RgbaImage)>, String> {
    if pictures.is_empty() || timing.is_empty() {
        return Err("The MP4 contains no displayable frames.".into());
    }
    timing.sort_by_key(|&(start, _)| start);
    let base = timing[0].0;
    let fallback_step = if timing.len() >= 2 {
        ((timing.last().unwrap().0 - base) as f64 / (timing.len() - 1) as f64 / f64::from(timescale))
            .max(1.0 / 120.0) as f32
    } else {
        (f64::from(timing[0].1.max(1)) / f64::from(timescale)).max(1.0 / 120.0) as f32
    };
    let mut previous_end = 0.0_f32;
    Ok(pictures
        .into_iter()
        .enumerate()
        .map(|(index, picture)| {
            let end = if let Some(&(start, span)) = timing.get(index) {
                let raw_end = if let Some(next) = timing.get(index + 1) {
                    next.0
                } else if span == 0 && index > 0 {
                    start + (start - timing[index - 1].0)
                } else {
                    start + i64::from(span)
                };
                ((raw_end - base) as f64 / f64::from(timescale)) as f32
            } else {
                previous_end + fallback_step
            };
            let end = end.max(previous_end + 0.001);
            previous_end = end;
            (end, picture)
        })
        .collect())
}

fn to_rgba(frame: Frame, turn: u8) -> Result<RgbaImage, String> {
    let Frame {
        width,
        height,
        y,
        u,
        v,
        ..
    } = frame;
    let luma_size = width as usize * height as usize;
    if !width.is_multiple_of(2)
        || !height.is_multiple_of(2)
        || y.len() != luma_size
        || u.len() != luma_size / 4
        || v.len() != luma_size / 4
    {
        return Err("The MP4 video uses an unsupported H.264 pixel layout.".into());
    }

    // Integer limited-range YCbCr coefficients, scaled by 256.
    let (red_cr, green_cb, green_cr, blue_cb) = if width >= 1280 || height > 576 {
        (459, 55, 136, 541) // BT.709
    } else {
        (409, 100, 208, 516) // BT.601
    };
    let (output_width, output_height) = if turn.is_multiple_of(2) {
        (width, height)
    } else {
        (height, width)
    };
    Ok(RgbaImage::from_fn(
        output_width,
        output_height,
        |out_x, out_y| {
            let (x, row) = match turn {
                1 => (out_y, height - 1 - out_x),
                2 => (width - 1 - out_x, height - 1 - out_y),
                3 => (width - 1 - out_y, out_x),
                _ => (out_x, out_y),
            };
            let luma = 298 * (i32::from(y[(row * width + x) as usize]) - 16);
            let chroma_index = ((row / 2) * (width / 2) + x / 2) as usize;
            let cb = i32::from(u[chroma_index]) - 128;
            let cr = i32::from(v[chroma_index]) - 128;
            let channel = |value: i32| ((value + 128) >> 8).clamp(0, 255) as u8;
            Rgba([
                channel(luma + red_cr * cr),
                channel(luma - green_cb * cb - green_cr * cr),
                channel(luma + blue_cb * cb),
                255,
            ])
        },
    ))
}

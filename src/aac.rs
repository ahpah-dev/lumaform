use std::{
    fs::File,
    path::Path,
    time::{Duration, Instant},
};

use mp4::{Mp4Track, SampleFreqIndex};
use symphonia::{
    core::{
        audio::{AudioBufferRef, Signal},
        codecs::{CodecParameters, DecoderOptions, CODEC_TYPE_AAC},
        errors::Error as CodecError,
        formats::Packet,
    },
    default::get_codecs,
};

const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const MAX_PACKET_BYTES: u32 = 1024 * 1024;
const MAX_PACKETS: u32 = 1_000_000;
const MAX_SAMPLE_FRAMES: usize = 96 * 1024 * 1024;

pub type Soundtrack = (u32, Vec<[f32; 2]>);

pub fn decode(path: &Path) -> Result<Option<Soundtrack>, String> {
    std::panic::catch_unwind(|| decode_file(path))
        .map_err(|_| "The MP4 soundtrack contains invalid AAC data.".to_string())?
}

fn decode_file(path: &Path) -> Result<Option<Soundtrack>, String> {
    let started = Instant::now();
    let file = File::open(path).map_err(|error| error.to_string())?;
    let bytes = file.metadata().map_err(|error| error.to_string())?.len();
    if bytes > MAX_FILE_BYTES {
        return Err("This MP4 exceeds the 16 GiB import limit.".into());
    }
    let mut reader = mp4::read_mp4(file)
        .map_err(|error| format!("Could not read the MP4 soundtrack: {error}"))?;
    if reader.is_fragmented() {
        return Ok(None);
    }

    let Some((track, config, sample_rate)) = reader
        .tracks()
        .values()
        .filter_map(|track| {
            let audio = track.trak.mdia.minf.stbl.stsd.mp4a.as_ref()?;
            let config = &audio.esds.as_ref()?.es_desc.dec_config;
            let specific = &config.dec_specific;
            if !matches!(config.object_type_indication, 0x40 | 0x67)
                || specific.profile != 2
                || !matches!(specific.chan_conf, 1 | 2)
            {
                return None;
            }
            let rate = SampleFreqIndex::try_from(specific.freq_index).ok()?.freq();
            Some((track, specific, rate))
        })
        .min_by_key(|(track, _, _)| track.track_id())
    else {
        return Ok(None);
    };

    let count = track.sample_count();
    if count == 0 {
        return Ok(None);
    }
    validate_track(track, bytes)?;
    let track_id = track.track_id();
    let media_scale = track.timescale();
    let movie_scale = reader.timescale();
    if movie_scale == 0 {
        return Err("The MP4 soundtrack has an invalid movie time scale.".into());
    }

    let Some(audio_edit) = primary_edit(track) else {
        return Ok(None);
    };
    let video_delay = reader
        .tracks()
        .values()
        .filter(|track| track.trak.mdia.minf.stbl.stsd.avc1.is_some())
        .min_by_key(|track| track.track_id())
        .and_then(primary_edit)
        .map_or(0, |edit| edit.lead);

    // Edit lists are measured in movie ticks, while media_time is in audio-track ticks.
    let lead = to_frames(audio_edit.lead, movie_scale, sample_rate)
        - to_frames(video_delay, movie_scale, sample_rate);
    let trim = to_frames(audio_edit.media_start, media_scale, sample_rate);
    let edit_end = audio_edit
        .duration
        .map(|duration| lead + to_frames(duration, movie_scale, sample_rate))
        .unwrap_or(i128::MAX);

    let channel_count = config.chan_conf;
    let extra_data = Box::new([
        (config.profile << 3) | (config.freq_index >> 1),
        ((config.freq_index & 1) << 7) | (channel_count << 3),
    ]);
    let mut params = CodecParameters::new();
    params
        .for_codec(CODEC_TYPE_AAC)
        .with_sample_rate(sample_rate)
        .with_extra_data(extra_data);
    let mut decoder = match get_codecs().make(&params, &DecoderOptions::default()) {
        Ok(decoder) => decoder,
        Err(CodecError::Unsupported(_)) => return Ok(None),
        Err(error) => return Err(format!("Could not open the AAC soundtrack: {error}")),
    };

    let mut samples = Vec::new();
    for number in 1..=count {
        if started.elapsed() > Duration::from_secs(120) {
            break;
        }
        let sample = reader
            .read_sample(track_id, number)
            .map_err(|error| format!("Could not read AAC sample {number}: {error}"))?
            .ok_or_else(|| format!("AAC sample {number} is missing."))?;

        let source_start = to_frames(sample.start_time, media_scale, sample_rate);
        let source_end = to_frames(
            sample.start_time + u64::from(sample.duration),
            media_scale,
            sample_rate,
        );
        let start = source_start + lead - trim;
        if start >= edit_end {
            break;
        }

        // Decode preroll packets even when an edit trims them away, for AAC's overlap state.
        let packet = Packet::new_from_slice(
            track_id,
            sample.start_time,
            u64::from(sample.duration),
            &sample.bytes,
        );
        let audio = match decoder.decode(&packet) {
            Ok(AudioBufferRef::F32(audio)) => audio,
            Ok(_) | Err(CodecError::Unsupported(_)) => return Ok(None),
            Err(error) => return Err(format!("Could not decode AAC sample {number}: {error}")),
        };
        let visible_start = start.max(lead).max(samples.len() as i128);
        let visible_end =
            (start + (source_end - source_start).min(audio.frames() as i128)).min(edit_end);
        if visible_end <= visible_start {
            continue;
        }
        if visible_end > MAX_SAMPLE_FRAMES as i128 {
            break;
        }

        samples.resize(visible_start as usize, [0.0; 2]);
        let from = (visible_start - start) as usize;
        let to = ((visible_end - start) as usize).min(audio.chan(0).len());
        if to <= from {
            continue;
        }
        let left = &audio.chan(0)[from..to];
        let right = if channel_count == 1 || audio.spec().channels.count() < 2 {
            left
        } else {
            let chan1 = audio.chan(1);
            if to <= chan1.len() {
                &chan1[from..to]
            } else {
                left
            }
        };
        samples.extend(
            left.iter()
                .zip(right)
                .map(|(&left, &right)| [normalize(left), normalize(right)]),
        );
    }
    Ok((!samples.is_empty()).then_some((sample_rate, samples)))
}

fn normalize(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

fn to_frames(ticks: u64, timescale: u32, rate: u32) -> i128 {
    let numerator = i128::from(ticks) * i128::from(rate);
    let denominator = i128::from(timescale);
    (numerator + denominator / 2) / denominator
}

#[derive(Default)]
struct Edit {
    lead: u64,
    media_start: u64,
    duration: Option<u64>,
}

fn primary_edit(track: &Mp4Track) -> Option<Edit> {
    let Some(list) = track.trak.edts.as_ref().and_then(|edts| edts.elst.as_ref()) else {
        return Some(Edit::default());
    };
    let empty = if list.version == 1 {
        u64::MAX
    } else {
        u64::from(u32::MAX)
    };
    let mut edit = Edit::default();
    for entry in &list.entries {
        if entry.media_rate != 1 || entry.media_rate_fraction != 0 {
            return None;
        }
        if entry.media_time == empty {
            if edit.duration.is_none() {
                edit.lead = edit.lead.checked_add(entry.segment_duration)?;
            }
        } else {
            if edit.duration.is_some() {
                return None;
            }
            edit.media_start = entry.media_time;
            edit.duration = Some(entry.segment_duration);
        }
    }
    if list.entries.is_empty() || edit.duration.is_some() {
        Some(edit)
    } else {
        None
    }
}

fn validate_track(track: &Mp4Track, file_bytes: u64) -> Result<(), String> {
    let table = &track.trak.mdia.minf.stbl;
    let count = track.sample_count();
    if count > MAX_PACKETS {
        return Err("The MP4 soundtrack contains too many AAC packets.".into());
    }

    let sizes = &table.stsz;
    let valid_sample = |size| (1..=MAX_PACKET_BYTES).contains(&size);
    let audio_bytes = if sizes.sample_size == 0
        && sizes.sample_sizes.len() == count as usize
        && sizes.sample_sizes.iter().copied().all(valid_sample)
    {
        sizes.sample_sizes.iter().copied().map(u64::from).sum()
    } else if valid_sample(sizes.sample_size) {
        u64::from(sizes.sample_size) * u64::from(count)
    } else {
        return Err("The MP4 has an invalid AAC packet size.".into());
    };
    if audio_bytes > file_bytes {
        return Err("The MP4's AAC packets exceed the file length.".into());
    }

    let chunks = &table.stsc.entries;
    let bad_offsets = table.stco.as_ref().is_some_and(|box_| {
        box_.entries
            .iter()
            .any(|offset| u64::from(*offset) >= file_bytes)
    }) || table
        .co64
        .as_ref()
        .is_some_and(|box_| box_.entries.iter().any(|offset| *offset >= file_bytes));
    if chunks.first().is_none_or(|chunk| chunk.first_chunk != 1)
        || chunks
            .iter()
            .any(|chunk| chunk.samples_per_chunk == 0 || chunk.sample_description_index != 1)
        || bad_offsets
    {
        return Err("The MP4 has an invalid AAC chunk table.".into());
    }

    let timed_frames: u64 = table
        .stts
        .entries
        .iter()
        .map(|entry| u64::from(entry.sample_count))
        .sum();
    if track.timescale() == 0 || timed_frames != u64::from(count) {
        return Err("The MP4 has invalid AAC packet timing.".into());
    }
    Ok(())
}

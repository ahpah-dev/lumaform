use crate::project::{Project, Source};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

const MAX_BYTES: u64 = 4 * 1024 * 1024;
const MAX_CUES: usize = 10_000;
const MAX_TEXT_CHARS: usize = 2_000;

#[derive(Debug, PartialEq, Eq)]
pub struct Cue {
    pub start_ms: u32,
    pub end_ms: u32,
    pub text: String,
}

pub fn open(path: &Path) -> Result<Vec<Cue>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|error| error.to_string())?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Subtitle files must be 4 MB or smaller.".into());
    }
    let source = if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let little = bytes[0] == 0xff;
        if bytes.len() % 2 != 0 {
            return Err("This UTF-16 subtitle file ends in an incomplete character.".into());
        }
        let units: Vec<_> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| {
                if little {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            })
            .collect();
        String::from_utf16(&units).map_err(|_| "This subtitle file contains invalid UTF-16.")?
    } else {
        String::from_utf8(bytes)
            .map_err(|_| "Save the subtitle file as UTF-8, or UTF-16 with a byte-order mark.")?
    };
    parse(&source)
}

fn parse(source: &str) -> Result<Vec<Cue>, String> {
    let content = source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let vtt = content.lines().next().is_some_and(|line| {
        line == "WEBVTT" || line.starts_with("WEBVTT ") || line.starts_with("WEBVTT\t")
    });
    let mut blocks = Vec::new();
    let mut block = Vec::new();
    for line in content.lines().chain(std::iter::once("")) {
        if line.trim().is_empty() {
            if !block.is_empty() {
                blocks.push(std::mem::take(&mut block));
            }
        } else {
            block.push(line);
        }
    }
    let mut cues = Vec::new();
    for (index, block) in blocks.into_iter().enumerate() {
        let first = block[0].trim();
        if vtt
            && (index == 0
                || first == "NOTE"
                || first.starts_with("NOTE ")
                || first.starts_with("NOTE\t")
                || matches!(first, "STYLE" | "REGION"))
        {
            continue;
        }
        let cue_error = |reason: &str| format!("Subtitle block {} — {reason}", index + 1);
        let time_row = if first.contains("-->") { 0 } else { 1 };
        let (start, end) = block
            .get(time_row)
            .and_then(|line| line.split_once("-->"))
            .ok_or_else(|| cue_error("expected a start and end timestamp."))?;
        let start_ms =
            timestamp(start.trim()).ok_or_else(|| cue_error("invalid start timestamp."))?;
        let end_ms = end
            .split_whitespace()
            .next()
            .and_then(timestamp)
            .ok_or_else(|| cue_error("invalid end timestamp."))?;
        if end_ms <= start_ms {
            return Err(cue_error("the end must follow the start."));
        }
        let text = strip_markup(&block[time_row + 1..].join("\n"));
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        if text.chars().count() > MAX_TEXT_CHARS {
            return Err(cue_error("a caption can contain up to 2,000 characters."));
        }
        cues.push(Cue {
            start_ms,
            end_ms,
            text: text.to_owned(),
        });
        if cues.len() > MAX_CUES {
            return Err("Subtitle files can contain up to 10,000 cues.".into());
        }
    }
    if cues.is_empty() {
        return Err("The subtitle file has no timed captions.".into());
    }
    cues.sort_by_key(|cue| (cue.start_ms, cue.end_ms));
    Ok(cues)
}

fn timestamp(value: &str) -> Option<u32> {
    let (clock, fraction) = value.split_once([',', '.'])?;
    if fraction.len() != 3 || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let (prior, seconds) = clock.rsplit_once(':')?;
    let (hours, minutes) = prior.split_once(':').unwrap_or(("0", prior));
    if [hours, minutes, seconds]
        .iter()
        .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let hours = hours.parse::<u32>().ok()?;
    let minutes = minutes.parse::<u32>().ok()?;
    let seconds = seconds.parse::<u32>().ok()?;
    if hours >= 24 || minutes >= 60 || seconds >= 60 {
        return None;
    }
    Some(((hours * 60 + minutes) * 60 + seconds) * 1000 + fraction.parse::<u32>().ok()?)
}

fn strip_markup(value: &str) -> String {
    let mut rest = value;
    let mut rendered = String::with_capacity(value.len());
    while !rest.is_empty() {
        if let Some(tag) = rest.strip_prefix('<').and_then(|tail| tail.split_once('>')) {
            let flag = tag
                .0
                .trim_start_matches('/')
                .split(|ch: char| ch == '.' || ch.is_whitespace())
                .next()
                .unwrap_or("");
            if matches!(
                flag,
                "b" | "i" | "u" | "c" | "v" | "lang" | "ruby" | "rt" | "font" | "br"
            ) || timestamp(tag.0).is_some()
            {
                if flag == "br" {
                    rendered.push('\n');
                }
                rest = tag.1;
                continue;
            }
        }
        if rest.starts_with('&') {
            let known = [
                ("&amp;", '&'),
                ("&lt;", '<'),
                ("&gt;", '>'),
                ("&nbsp;", '\u{a0}'),
                ("&lrm;", '\u{200e}'),
                ("&rlm;", '\u{200f}'),
            ];
            if let Some((replacement, tail)) = known
                .into_iter()
                .find_map(|(entity, ch)| rest.strip_prefix(entity).map(|tail| (ch, tail)))
            {
                rendered.push(replacement);
                rest = tail;
                continue;
            }
        }
        let ch = rest.chars().next().unwrap();
        rendered.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    rendered
}

pub fn has_captions(project: &Project) -> bool {
    project.tracks.iter().any(|track| {
        track.visible
            && track.captions
            && track.clips.iter().any(|clip| {
                clip.start < project.duration
                    && matches!(&clip.source, Source::Text { text, .. } if !text.trim().is_empty())
            })
    })
}

pub fn write_srt(project: &Project, mut writer: impl Write) -> Result<(), String> {
    let mut cues: Vec<_> = project
        .tracks
        .iter()
        .filter(|track| track.visible && track.captions)
        .flat_map(|track| &track.clips)
        .filter_map(|clip| {
            let Source::Text { text, .. } = &clip.source else {
                return None;
            };
            let start = (clip.start * 1000.0).round() as u32;
            let end = (clip.end().min(project.duration) * 1000.0).round() as u32;
            let clean = text
                .lines()
                .map(str::trim_end)
                .filter(|line| !line.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\r\n");
            (start < end && !clean.is_empty()).then_some((start, end, clean))
        })
        .collect();
    if cues.is_empty() {
        return Err("Add a caption to a visible Captions track before exporting subtitles.".into());
    }
    cues.sort_by_key(|cue| (cue.0, cue.1));
    for (index, (start, end, text)) in cues.into_iter().enumerate() {
        write!(
            writer,
            "{}\r\n{} --> {}\r\n{}\r\n\r\n",
            index + 1,
            format_time(start),
            format_time(end),
            text
        )
        .map_err(|error| error.to_string())?;
    }
    writer.flush().map_err(|error| error.to_string())
}

fn format_time(ms: u32) -> String {
    let seconds = ms / 1000;
    format!(
        "{:02}:{:02}:{:02},{:03}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        ms % 1000
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Clip, Track, TrackKind};

    #[test]
    fn sorts_vtt_and_reads_markup_without_losing_caption_text() {
        let cues = parse("WEBVTT\r\n\r\nNOTE a comment\r\nskip\r\n\r\nlate\r\n00:02.000 --> 00:03.001 align:start\r\n<v Someone>Second &amp; last\r\n\r\n00:00.050 --> 00:01.000\r\n<c.blue>Line one</c>\r\nLine two").unwrap();
        assert_eq!(
            cues[0],
            Cue {
                start_ms: 50,
                end_ms: 1000,
                text: "Line one\nLine two".into()
            }
        );
        assert_eq!(
            cues[1],
            Cue {
                start_ms: 2000,
                end_ms: 3001,
                text: "Second & last".into()
            }
        );
        assert!(parse("1\n00:00:04,000 --> 00:00:02,000\nWrong direction").is_err());
    }

    #[test]
    fn srt_round_trip_preserves_text_times_and_skips_other_titles() {
        let mut project = Project::new();
        project.duration = 5.0;
        let mut captions = Track::new("Captions", TrackKind::Graphics);
        captions.captions = true;
        captions.clips.push(Clip::new(
            1,
            "Caption",
            Source::Text {
                text: "First line\n\nFish & chips <3".into(),
                color: [255; 4],
            },
            2.005,
            4.0,
        ));
        project.tracks.push(captions);
        project.tracks[0].clips.push(Clip::new(
            2,
            "Other title",
            Source::Text {
                text: "Ignore this".into(),
                color: [255; 4],
            },
            0.0,
            1.0,
        ));
        let mut output = Vec::new();
        write_srt(&project, &mut output).unwrap();
        let cues = parse(std::str::from_utf8(&output).unwrap()).unwrap();
        assert_eq!(
            cues,
            vec![Cue {
                start_ms: 2005,
                end_ms: 5000,
                text: "First line\nFish & chips <3".into()
            }]
        );
    }
}

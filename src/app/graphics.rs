use super::{Bin, Inspector, Studio, Workspace};
use crate::{
    captions,
    project::{Clip, Track, TrackKind},
    titles::Preset,
};
use std::path::Path;

pub(super) const MAX_DURATION: f32 = 3600.0;
pub(super) const MAX_TRACKS: usize = 32;

impl Studio {
    pub(super) fn add_title(&mut self, preset: Preset) {
        self.insert_clip(preset.source(None), Some(preset));
    }

    pub(super) fn choose_captions(&mut self) {
        self.set_playing(false);
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("SubRip and WebVTT subtitles", &["srt", "vtt"])
            .pick_file()
        {
            self.import_captions(&path);
        }
    }

    pub(super) fn import_captions(&mut self, path: &Path) {
        if self.project.tracks.len() >= MAX_TRACKS {
            self.error("A subtitle file needs a free track. This project already has 32 tracks.");
            return;
        }
        let cues = match captions::open(path) {
            Ok(cues) => cues,
            Err(error) => {
                self.error(error);
                return;
            }
        };
        let duration = cues.iter().map(|cue| cue.end_ms).max().unwrap() as f32 / 1000.0;
        if duration > MAX_DURATION {
            self.error("The subtitle file runs past the one-hour composition limit.");
            return;
        }
        let next_id = self.project.next_id();
        if next_id.checked_add(cues.len() as u64).is_none() {
            self.error("The project has no remaining clip identifiers.");
            return;
        }
        let snapshot = self.snapshot();
        let count = cues.len();
        let index = self.add_caption_track();
        let label = Preset::Caption.title();
        self.project.tracks[index].clips = cues
            .into_iter()
            .enumerate()
            .map(|(index, cue)| {
                let start = cue.start_ms as f32 / 1000.0;
                let end = cue.end_ms as f32 / 1000.0;
                let name: String = cue
                    .text
                    .lines()
                    .next()
                    .unwrap_or(label)
                    .chars()
                    .take(64)
                    .collect();
                let mut clip = Clip::new(
                    next_id + index as u64,
                    name,
                    Preset::Caption.source(Some(cue.text)),
                    start,
                    end - start,
                );
                Preset::Caption.apply(&mut clip, self.project.width, self.project.height);
                clip
            })
            .collect();
        let start = self.project.tracks[index].clips[0].start;
        self.selected = Some(next_id);
        self.project.duration = self.project.duration.max(duration);
        self.set_playing(false);
        self.set_workspace(Workspace::Text);
        self.bin = Bin::Titles;
        self.inspector = Inspector::Text;
        let fps = self.project.fps as f32;
        self.seek((start * fps).ceil() / fps);
        self.commit(snapshot);
        self.status(format!(
            "Imported {count} caption{}",
            if count == 1 { "" } else { "s" }
        ));
    }

    pub(super) fn add_caption_track(&mut self) -> usize {
        let count = self
            .project
            .tracks
            .iter()
            .filter(|track| track.captions)
            .count();
        let name = if count == 0 {
            "Captions".into()
        } else {
            format!("Captions {}", count + 1)
        };
        let mut track = Track::new(name, TrackKind::Graphics);
        track.captions = true;
        self.project.tracks.insert(0, track);
        0
    }
}

pub(super) fn is_caption_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("srt") || extension.eq_ignore_ascii_case("vtt")
        })
}

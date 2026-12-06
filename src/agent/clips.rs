use super::*;
use crate::{
    captions, media,
    project::Track,
    shapes::{Shape, ShapeKind},
    titles::Preset,
};
use serde_json::{json, Value};
use std::path::Path;

/// Index of the first unlocked, non-caption track of `kind`, adding one if none exists.
fn track_for(project: &mut Project, kind: TrackKind, wanted: Option<usize>) -> Result<usize, String> {
    if let Some(index) = wanted {
        let track = project.tracks.get(index).ok_or_else(|| format!("No track {index}."))?;
        if track.locked {
            return Err(format!("Track {index} is locked."));
        }
        return Ok(index);
    }
    if let Some(index) = project
        .tracks
        .iter()
        .position(|t| t.kind == kind && !t.captions && !t.locked)
    {
        return Ok(index);
    }
    if project.tracks.len() >= MAX_TRACKS {
        return Err("All tracks are locked or incompatible and the project is at 32 tracks.".into());
    }
    project.tracks.push(Track::new(format!("{kind:?}"), kind));
    Ok(project.tracks.len() - 1)
}

fn place(project: &mut Project, track: usize, clip: Clip) -> Result<Value, String> {
    if clip.end() > MAX_DURATION {
        return Err("Clips cannot run past one hour.".into());
    }
    project.duration = project.duration.max(clip.end());
    let summary = json!({"id": clip.id, "track": track, "start": clip.start, "duration": clip.duration, "end": clip.end()});
    project.tracks[track].clips.push(clip);
    Ok(summary)
}

pub fn add_media(agent: &mut Agent, args: &Value) -> ToolResult {
    let file = text(args, "file").ok_or("`file` is required.")?;
    // Project files store relative paths against the project folder, so anchor to the caller's directory first.
    let file = std::path::absolute(file).map_err(|e| e.to_string())?;
    let (source, loaded) = media::import(&file)?;
    agent.edit(args, |project| {
        let kind = track_kind(&source);
        let track = track_for(project, kind, index(args, "track"))?;
        let start = float(args, "start").unwrap_or_else(|| {
            project.tracks[track].clips.iter().map(Clip::end).fold(0.0, f32::max)
        });
        let duration = float(args, "duration").or(loaded.duration()).unwrap_or(5.0).max(1.0 / project.fps as f32);
        let name = text(args, "name").map_or_else(|| media::source_name(&source), str::to_owned);
        let mut clip = Clip::new(project.next_id(), name, source.clone(), start, duration);
        clip.offset = float(args, "offset").unwrap_or(0.0);
        place(project, track, clip)
    })
}

fn preset(name: &str) -> Result<Preset, String> {
    let wanted = name.to_lowercase().replace(['_', '-'], " ");
    Preset::ALL
        .into_iter()
        .find(|p| p.title().to_lowercase() == wanted)
        .ok_or_else(|| "Unknown preset. Use main title, editorial, lower third, caption, typewriter or end card.".into())
}

pub fn add_layer(agent: &mut Agent, args: &Value) -> ToolResult {
    agent.edit(args, |project| {
        let tint = |key: &str| args.get(key).map(color).transpose();
        let mut chosen = None;
        let (default_name, source) = match text(args, "kind") {
            Some("text") => {
                let body = text(args, "text").unwrap_or("New text");
                if let Some(name) = text(args, "preset") {
                    let p = preset(name)?;
                    chosen = Some(p);
                    (p.title().to_owned(), p.source(Some(body.to_owned())))
                } else {
                    ("Text".into(), Source::Text { text: body.into(), color: tint("color")?.unwrap_or([248, 249, 255, 255]) })
                }
            }
            Some("solid") => ("Color matte".into(), Source::Solid(tint("color")?.unwrap_or([78, 110, 133, 255]))),
            Some("shape") => {
                let kind = match text(args, "shape").unwrap_or("Rectangle") {
                    "Rectangle" => ShapeKind::Rectangle,
                    "Ellipse" => ShapeKind::Ellipse,
                    "Polygon" => ShapeKind::Polygon,
                    "Star" => ShapeKind::Star,
                    "Line" => ShapeKind::Line,
                    "Arrow" => ShapeKind::Arrow,
                    other => return Err(format!("Unknown shape `{other}`.")),
                };
                let mut shape = Shape::new(kind);
                if let Some(v) = args.get("width").and_then(Value::as_u64) {
                    shape.width = v.min(u16::MAX as u64) as u16;
                }
                if let Some(v) = args.get("height").and_then(Value::as_u64) {
                    shape.height = v.min(u16::MAX as u64) as u16;
                }
                if let Some(c) = tint("fill")? {
                    shape.fill = c;
                    shape.fill_enabled = true;
                }
                if let Some(c) = tint("stroke")? {
                    shape.stroke = c;
                    if shape.stroke_width == 0 {
                        shape.stroke_width = 3;
                    }
                }
                (kind.title().to_owned(), Source::Shape(shape))
            }
            Some("null") => ("Null".into(), Source::Null),
            Some("adjustment") => ("Adjustment layer".into(), Source::Adjustment),
            _ => return Err("`kind` must be text, solid, shape, null or adjustment.".into()),
        };
        let track = track_for(project, track_kind(&source), index(args, "track"))?;
        let start = float(args, "start").unwrap_or(0.0);
        let duration = float(args, "duration").or_else(|| chosen.map(Preset::duration)).unwrap_or(5.0);
        let name = text(args, "name").map_or(default_name, str::to_owned);
        let mut clip = Clip::new(project.next_id(), name, source, start, duration);
        if let Some(p) = chosen {
            p.apply(&mut clip, project.width, project.height);
        }
        if let (Some(size), Source::Text { .. }) = (float(args, "size"), &clip.source) {
            clip.typography.size = size;
        }
        clip.transform.x = float(args, "x").unwrap_or(clip.transform.x);
        clip.transform.y = float(args, "y").unwrap_or(clip.transform.y);
        place(project, track, clip)
    })
}

pub fn add_subtitles(agent: &mut Agent, args: &Value) -> ToolResult {
    let cues = captions::open(Path::new(text(args, "file").ok_or("`file` is required.")?))?;
    agent.edit(args, |project| {
        let last = cues.iter().map(|cue| cue.end_ms).max().ok_or("The subtitle file has no cues.")?;
        if last as f32 / 1000.0 > MAX_DURATION || project.tracks.len() >= MAX_TRACKS {
            return Err("The subtitles are too long or the project has no free track.".into());
        }
        let first_id = project.next_id();
        let count = cues.len();
        let (width, height) = (project.width, project.height);
        let clips = cues.into_iter().enumerate().map(|(i, cue)| {
            let name: String = cue.text.lines().next().unwrap_or("Caption").chars().take(64).collect();
            let start = cue.start_ms as f32 / 1000.0;
            let mut clip = Clip::new(first_id + i as u64, name, Preset::Caption.source(Some(cue.text)), start, cue.end_ms as f32 / 1000.0 - start);
            Preset::Caption.apply(&mut clip, width, height);
            clip
        });
        let mut track = Track::new("Captions", TrackKind::Graphics);
        track.captions = true;
        track.clips = clips.collect();
        project.tracks.insert(0, track);
        project.duration = project.duration.max(last as f32 / 1000.0);
        Ok(json!({"captions": count, "first_id": first_id, "track": 0}))
    })
}

fn locked(project: &Project, id: u64) -> bool {
    project.tracks.iter().any(|t| t.locked && t.clips.iter().any(|c| c.id == id))
}

pub fn update_clip(agent: &mut Agent, args: &Value) -> ToolResult {
    agent.edit(args, |project| {
        let id = clip_id(args, "id")?;
        let existing = project.clip(id).ok_or_else(|| format!("No clip with id {id}."))?;
        if locked(project, id) {
            return Err("That clip's track is locked.".into());
        }
        if let Some(patch) = args.get("patch") {
            let mut value = serde_json::to_value(existing).map_err(|e| e.to_string())?;
            deep_merge(&mut value, patch);
            value["id"] = json!(id);
            let updated: Clip = serde_json::from_value(value).map_err(|e| format!("Invalid patch: {e}"))?;
            project.duration = project.duration.max(updated.end());
            *project.clip_mut(id).ok_or("Clip vanished.")? = updated;
        }
        if let Some(track) = index(args, "track") {
            if !project.move_clip_to_track(id, track) {
                return Err("Cannot move there: the track is missing, locked or an incompatible kind.".into());
            }
        }
        Ok(clip_summary(project.clip(id).ok_or("Clip vanished.")?))
    })
}

pub fn split_clip(agent: &mut Agent, args: &Value) -> ToolResult {
    agent.edit(args, |project| {
        let id = clip_id(args, "id")?;
        let time = float(args, "time").ok_or("`time` is required.")?;
        let new = project
            .split_clip(id, time)
            .ok_or("`time` must fall inside the clip, and its track must be unlocked.")?;
        Ok(json!({"first": id, "second": new}))
    })
}

pub fn delete_clip(agent: &mut Agent, args: &Value) -> ToolResult {
    agent.edit(args, |project| {
        let id = clip_id(args, "id")?;
        let removed = if flag(args, "ripple") { project.ripple_delete_clip(id) } else { project.remove_clip(id) };
        removed.map(|clip| json!({"deleted": clip.name})).ok_or_else(|| format!("No clip {id}, or its track is locked."))
    })
}

pub fn duplicate_clip(agent: &mut Agent, args: &Value) -> ToolResult {
    agent.edit(args, |project| {
        let id = clip_id(args, "id")?;
        let track = project
            .tracks
            .iter()
            .position(|t| t.clips.iter().any(|c| c.id == id))
            .ok_or_else(|| format!("No clip with id {id}."))?;
        if project.tracks[track].locked {
            return Err("That clip's track is locked.".into());
        }
        let mut clip = project.clip(id).cloned().ok_or("Clip vanished.")?;
        clip.id = project.next_id();
        clip.start = float(args, "start").unwrap_or(clip.end());
        place(project, track, clip)
    })
}

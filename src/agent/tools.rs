use super::{clips, output, *};
use crate::project::Track;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required },
    })
}

pub fn list() -> Vec<Value> {
    let project = json!({"type": "string", "description": "Path to the .luma project. Optional after new_project/open_project."});
    let id = json!({"type": "integer", "description": "Clip id from get_project."});
    let time = json!({"type": "number", "description": "Seconds."});
    let color = json!({"description": "\"#rrggbb\", \"#rrggbbaa\" or [r,g,b,a]."});
    vec![
        tool("reference", "READ FIRST. Explains the clip JSON, enum values, units and workflow for editing video with Lumaform.", json!({}), &[]),
        tool("new_project", "Create an empty .luma project (default 1280x720, 24 fps, 12 s; tracks Graphics, Footage, Audio) and make it current.", json!({
            "project": {"type": "string", "description": "Where to write the .luma file."},
            "title": {"type": "string"}, "width": {"type": "integer"}, "height": {"type": "integer"},
            "fps": {"type": "integer"}, "duration": time, "overwrite": {"type": "boolean"}}), &["project"]),
        tool("open_project", "Make an existing .luma project current and summarize it.", json!({"project": project}), &["project"]),
        tool("get_project", "Project settings, tracks (index 0 is frontmost), clips and markers. Pass clip_id for one clip's full JSON.", json!({"project": project, "clip_id": id}), &[]),
        tool("update_project", "Change title, width, height, fps, duration, work_in or work_out.", json!({"project": project, "patch": {"type": "object"}}), &["patch"]),
        tool("add_media", "Add an image, GIF, H.264 MP4, Motion JPEG AVI or WAV file as a clip. Appends after the track's last clip unless start is given. Duration defaults to the file length (5 s for stills).", json!({
            "project": project, "file": {"type": "string"}, "track": {"type": "integer"}, "start": time,
            "duration": time, "offset": {"type": "number", "description": "In-point inside the source, seconds."}, "name": {"type": "string"}}), &["file"]),
        tool("add_layer", "Add a text, solid, shape, null or adjustment layer. Fine-tune it afterwards with update_clip.", json!({
            "project": project, "kind": {"type": "string", "enum": ["text", "solid", "shape", "null", "adjustment"]},
            "text": {"type": "string"}, "preset": {"type": "string", "description": "Text only: main title, editorial, lower third, caption, typewriter, end card."},
            "size": {"type": "number", "description": "Text font size in px."}, "color": color, "fill": color, "stroke": color,
            "shape": {"type": "string", "enum": ["Rectangle", "Ellipse", "Polygon", "Star", "Line", "Arrow"]},
            "width": {"type": "integer"}, "height": {"type": "integer"},
            "x": {"type": "number", "description": "Offset from canvas centre in px."}, "y": {"type": "number"},
            "start": time, "duration": time, "track": {"type": "integer"}, "name": {"type": "string"}}), &["kind"]),
        tool("add_subtitles", "Import an .srt or .vtt file as editable caption clips on a new top track.", json!({"project": project, "file": {"type": "string"}}), &["file"]),
        tool("update_clip", "Deep-merge `patch` into the clip's JSON (see reference). Optionally move it to another track. Arrays such as keyframes are replaced whole.", json!({
            "project": project, "id": id, "patch": {"type": "object"}, "track": {"type": "integer"}}), &["id"]),
        tool("split_clip", "Cut a clip in two at `time`. Returns the id of the second half.", json!({"project": project, "id": id, "time": time}), &["id", "time"]),
        tool("delete_clip", "Remove a clip. ripple=true also closes the gap on its track.", json!({"project": project, "id": id, "ripple": {"type": "boolean"}}), &["id"]),
        tool("duplicate_clip", "Copy a clip to `start` (default: right after it).", json!({"project": project, "id": id, "start": time}), &["id"]),
        tool("add_track", "Add a track. kind: Video, Graphics or Audio.", json!({"project": project, "kind": {"type": "string", "enum": ["Video", "Graphics", "Audio"]}, "name": {"type": "string"}, "index": {"type": "integer", "description": "Position; 0 is frontmost."}}), &["kind"]),
        tool("delete_track", "Delete a track and its clips.", json!({"project": project, "index": {"type": "integer"}}), &["index"]),
        tool("add_marker", "Add a named timeline marker.", json!({"project": project, "time": time, "name": {"type": "string"}, "color": color}), &["time"]),
        tool("render_frame", "Render one frame to see the result. Returns a PNG.", json!({"project": project, "time": time, "max_edge": {"type": "integer", "description": "Longest side in px, default 960."}, "output": {"type": "string", "description": "Optional PNG path to save."}}), &[]),
        tool("export", "Render the project to a file; format comes from the extension: avi (Motion JPEG + audio), gif, png, jpg (single frame at `time`), srt. Long projects take a while.", json!({"project": project, "output": {"type": "string"}, "time": time}), &["output"]),
    ]
}

pub fn call(agent: &mut Agent, name: &str, args: &Value) -> ToolResult {
    match name {
        "reference" => Ok(output::reference().into()),
        "new_project" => new_project(agent, args),
        "open_project" => {
            let path = agent.path(args)?;
            Project::load(&path)?;
            get_project(agent, args)
        }
        "get_project" => get_project(agent, args),
        "update_project" => update_project(agent, args),
        "add_media" => clips::add_media(agent, args),
        "add_layer" => clips::add_layer(agent, args),
        "add_subtitles" => clips::add_subtitles(agent, args),
        "update_clip" => clips::update_clip(agent, args),
        "split_clip" => clips::split_clip(agent, args),
        "delete_clip" => clips::delete_clip(agent, args),
        "duplicate_clip" => clips::duplicate_clip(agent, args),
        "add_track" => add_track(agent, args),
        "delete_track" => agent.edit(args, |project| {
            let index = index(args, "index").ok_or("`index` is required.")?;
            if !project.delete_track(index) {
                return Err("No such track, or it is the last track.".into());
            }
            Ok(json!({"deleted_track": index}))
        }),
        "add_marker" => agent.edit(args, |project| {
            let time = float(args, "time").ok_or("`time` is required.")?;
            let rgb = match args.get("color") {
                Some(value) => {
                    let c = color(value)?;
                    [c[0], c[1], c[2]]
                }
                None => [113, 227, 232],
            };
            project.add_marker(time, text(args, "name").unwrap_or("Marker"), rgb);
            Ok(json!({"markers": project.markers.len()}))
        }),
        "render_frame" => output::render_frame(agent, args),
        "export" => output::export(agent, args),
        _ => Err(format!("Unknown tool `{name}`.")),
    }
}

fn new_project(agent: &mut Agent, args: &Value) -> ToolResult {
    let mut path = PathBuf::from(text(args, "project").ok_or("`project` is required.")?);
    if path.extension().is_none() {
        path.set_extension("luma");
    }
    if path.exists() && !flag(args, "overwrite") {
        return Err(format!("{} already exists. Use open_project, or pass overwrite=true.", path.display()));
    }
    let mut project = Project::new();
    if let Some(title) = text(args, "title") {
        project.title = title.into();
    }
    if let Some(value) = args.get("width").and_then(Value::as_u64) {
        project.width = value as u32;
    }
    if let Some(value) = args.get("height").and_then(Value::as_u64) {
        project.height = value as u32;
    }
    if let Some(value) = args.get("fps").and_then(Value::as_u64) {
        project.fps = value as u32;
    }
    if let Some(value) = float(args, "duration") {
        project.duration = value;
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    project.save(&path)?;
    agent.current = Some(path);
    Ok(summary(&project, agent.current.as_deref()).into())
}

pub(crate) fn summary(project: &Project, path: Option<&Path>) -> Value {
    json!({
        "project": path.map(|p| p.display().to_string()),
        "title": project.title, "width": project.width, "height": project.height,
        "fps": project.fps, "duration": project.duration,
        "work_in": project.work_in, "work_out": project.work_out,
        "tracks": project.tracks.iter().enumerate().map(|(index, track)| json!({
            "index": index, "name": track.name, "kind": format!("{:?}", track.kind),
            "visible": track.visible, "locked": track.locked, "captions": track.captions,
            "clips": track.clips.iter().map(clip_summary).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "markers": project.markers.iter().map(|m| json!({"time": m.time, "name": m.name})).collect::<Vec<_>>(),
    })
}

fn get_project(agent: &mut Agent, args: &Value) -> ToolResult {
    let path = agent.path(args)?;
    let project = Project::load(&path)?;
    if args.get("clip_id").is_some() {
        let id = clip_id(args, "clip_id")?;
        let clip = project.clip(id).ok_or_else(|| format!("No clip with id {id}."))?;
        return serde_json::to_value(clip).map(Into::into).map_err(|e| e.to_string());
    }
    Ok(summary(&project, Some(&path)).into())
}

fn update_project(agent: &mut Agent, args: &Value) -> ToolResult {
    agent.edit(args, |project| {
        let patch = args.get("patch").and_then(Value::as_object).ok_or("`patch` must be an object.")?;
        for (key, value) in patch {
            match key.as_str() {
                "title" => project.title = value.as_str().ok_or("title must be a string")?.into(),
                "width" => project.width = value.as_u64().ok_or("width must be an integer")? as u32,
                "height" => project.height = value.as_u64().ok_or("height must be an integer")? as u32,
                "fps" => project.fps = value.as_u64().ok_or("fps must be an integer")? as u32,
                "duration" => project.duration = value.as_f64().ok_or("duration must be a number")? as f32,
                "work_in" => project.work_in = value.as_f64().map(|v| v as f32),
                "work_out" => project.work_out = value.as_f64().map(|v| v as f32),
                other => return Err(format!("Cannot patch `{other}` here. Allowed: title, width, height, fps, duration, work_in, work_out.")),
            }
        }
        Ok(summary(project, None))
    })
}

fn add_track(agent: &mut Agent, args: &Value) -> ToolResult {
    agent.edit(args, |project| {
        if project.tracks.len() >= MAX_TRACKS {
            return Err("A project can have at most 32 tracks.".into());
        }
        let kind = match text(args, "kind") {
            Some("Video") => TrackKind::Video,
            Some("Graphics") => TrackKind::Graphics,
            Some("Audio") => TrackKind::Audio,
            _ => return Err("`kind` must be Video, Graphics or Audio.".into()),
        };
        let name = text(args, "name").map_or_else(|| format!("{kind:?}"), str::to_owned);
        let at = index(args, "index").unwrap_or(project.tracks.len()).min(project.tracks.len());
        project.tracks.insert(at, Track::new(name, kind));
        Ok(json!({"track": at}))
    })
}

use super::*;
use crate::{
    audio::Audio,
    deliver::{self, Export, Format},
    easing::Ease,
    effects::BlendMode,
    media::{self, Media},
    shapes::ShapeKind,
    typography::TextEntrance,
};
use ab_glyph::FontArc;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
};

fn names<T: serde::Serialize>(items: &[T]) -> Vec<Value> {
    items.iter().filter_map(|item| serde_json::to_value(item).ok()).collect()
}

pub fn reference() -> Value {
    let sample = Clip::new(1, "example", Source::Text { text: "Hello".into(), color: [248, 249, 255, 255] }, 0.0, 3.0);
    json!({
        "workflow": [
            "new_project (or open_project), then add_media / add_layer / add_subtitles to build the timeline.",
            "get_project to see track and clip ids; get_project with clip_id shows one clip's full JSON.",
            "update_clip merges a JSON patch into the clip: transform, effects, typography, transition, keyframes, volume, speed...",
            "render_frame at a few times to check your work visually, then export.",
            "If the Lumaform editor has the same .luma file open it reloads the changes automatically (unless it has unsaved edits)."
        ],
        "units": "Times are seconds. Transform x/y are pixels from canvas centre (+y is down), scale 1.0 = 100%, rotation degrees, opacity 0..1. Track 0 is frontmost. Clips on one track may overlap; touching clips can cross-dissolve via transition.",
        "clip_json_example": serde_json::to_value(&sample).unwrap_or(Value::Null),
        "patch_examples": {
            "fade in + out": {"transition": {"entrance": {"style": "Dissolve", "anchor": 0.0, "duration": 0.5, "ease": "Smooth"}, "exit": {"style": "Dissolve", "anchor": 3.0, "duration": 0.5, "ease": "Smooth"}}},
            "slow push-in (keyframes, time is clip-local)": {"keyframes": [
                {"time": 0.0, "transform": {"scale": 1.0}, "ease": "Smooth"},
                {"time": 3.0, "transform": {"scale": 1.15}, "ease": "Smooth"}]},
            "colour grade": {"effects": {"contrast": 0.1, "saturation": 0.15, "temperature": -0.05, "vignette": 0.2}},
            "change text": {"source": {"Text": {"text": "New words"}}},
            "text style": {"typography": {"size": 96.0, "weight": 800.0, "entrance": "Rise", "entrance_duration": 0.6}},
            "speed": {"speed": 2.0}, "volume 0..1": {"volume": 0.5}
        },
        "note_anchor": "For a transition, entrance.anchor is the clip-local time the effect starts from (0 for entrance, the clip duration for exit).",
        "transition_styles": ["None", "Dissolve", "Zoom", "SlideLeft", "SlideRight", "SlideUp", "SlideDown", "Grow", "Spin", "WipeLeft", "WipeRight", "WipeUp", "WipeDown", "WipeDiagonal", "BarnDoor", "ClockWipe", "Iris"],
        "ease": names(&Ease::ALL),
        "blend_modes (layer_effects.blend)": names(&BlendMode::ALL),
        "shape_kinds": names(&ShapeKind::ALL),
        "text_entrances": names(&TextEntrance::ALL),
        "limits": "Up to 8192 px per side, 1-120 fps, 32 tracks, clips up to one hour. Media: MP4/MOV/MKV/WebM/AVI/WMV, WAV/MP3/M4A/FLAC, PNG/JPEG/WebP/BMP/TIFF/GIF. Export: mp4, avi, gif, png, jpg, srt.",
    })
}

/// Decode every source the project uses, the way the editor does.
fn load_media(project: &Project) -> Result<HashMap<Source, Media>, String> {
    let mut map = HashMap::new();
    for clip in project.tracks.iter().flat_map(|t| &t.clips) {
        let source = &clip.source;
        if map.contains_key(source) {
            continue;
        }
        let loaded = match source {
            Source::Sample => Media::bundled(media::COAST),
            Source::SampleDetail => Media::bundled(media::BASALT),
            Source::SampleAudio => Media::Sound(Arc::new(Audio::ocean())),
            Source::Sfx(sfx) => Media::Sound(Arc::new(sfx.synthesize())),
            Source::File(path) | Source::Audio(path) => {
                media::import(path).map_err(|e| format!("{}: {e}", path.display()))?.1
            }
            _ => continue,
        };
        map.insert(source.clone(), loaded);
    }
    Ok(map)
}

fn font() -> Result<FontArc, String> {
    FontArc::try_from_slice(media::FONT).map_err(|e| e.to_string())
}

pub fn render_frame(agent: &mut Agent, args: &Value) -> ToolResult {
    let project = agent.read(args, |p| Ok(p.clone()))?;
    let loaded = load_media(&project)?;
    let time = float(args, "time").unwrap_or(0.0).clamp(0.0, project.duration);
    let edge = args.get("max_edge").and_then(Value::as_u64).unwrap_or(960).clamp(16, 4096) as u32;
    let size = deliver::fit_dimensions([project.width, project.height], edge);
    let frame = crate::project::render(&project, time, size, Some(&font()?), |source, local| {
        loaded.get(source).and_then(|m| m.frame(local))
    });
    let mut png = std::io::Cursor::new(Vec::new());
    frame.write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let png = png.into_inner();
    let path = match text(args, "output") {
        Some(path) => Some(PathBuf::from(path)),
        None if !agent.inline_images => Some(std::env::temp_dir().join(format!("lumaform-frame-{}.png", std::process::id()))),
        None => None,
    };
    if let Some(path) = &path {
        std::fs::write(path, &png).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    }
    Ok(Reply {
        value: json!({"time": time, "width": size[0], "height": size[1], "path": path.map(|p| p.display().to_string())}),
        image: Some(png),
    })
}

pub fn export(agent: &mut Agent, args: &Value) -> ToolResult {
    let project = agent.read(args, |p| Ok(p.clone()))?;
    let path = PathBuf::from(text(args, "output").ok_or("`output` is required.")?);
    let format = match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("mp4") => Format::Mp4,
        Some("avi") => Format::Avi,
        Some("gif") => Format::Gif,
        Some("png") => Format::Png,
        Some("jpg" | "jpeg") => Format::Jpeg,
        Some("srt") => Format::Srt,
        _ => return Err("Output must end in .mp4, .avi, .gif, .png, .jpg or .srt.".into()),
    };
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let loaded = load_media(&project)?;
    let export = Export {
        position: float(args, "time").unwrap_or(0.0).clamp(0.0, project.duration),
        font: font()?,
        voices: deliver::voices_blocking(&project, &loaded),
        media: loaded,
        project,
        format,
        path: path.clone(),
    };
    export.write(&AtomicBool::new(false), |_| {})?;
    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    Ok(json!({"output": absolute(&path), "bytes": bytes}).into())
}

fn absolute(path: &Path) -> String {
    std::path::absolute(path).unwrap_or_else(|_| path.to_owned()).display().to_string()
}

//! Headless editing tools for AI agents. The same tools back the MCP server
//! (`lumaform-agent mcp`) and the CLI (`lumaform-agent call <tool> '<json>'`).
//! Every tool loads the `.luma` project file, edits it and saves it again, so the
//! running editor can pick the change up from disk.

pub mod serve;
pub mod setup;
mod clips;
mod output;
mod tools;

use crate::project::{Clip, Project, Source, TrackKind};
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct Reply {
    pub value: Value,
    /// PNG bytes for tools that produce a picture.
    pub image: Option<Vec<u8>>,
}

impl From<Value> for Reply {
    fn from(value: Value) -> Self {
        Self { value, image: None }
    }
}

pub type ToolResult = Result<Reply, String>;

/// Per-process state: the project later calls default to.
#[derive(Default)]
pub struct Agent {
    pub current: Option<PathBuf>,
    /// MCP returns pictures inline; the CLI writes them to disk instead.
    pub inline_images: bool,
}

impl Agent {
    pub fn call(&mut self, name: &str, args: &Value) -> ToolResult {
        tools::call(self, name, args)
    }

    pub fn tool_list() -> Vec<Value> {
        tools::list()
    }

    pub(crate) fn path(&mut self, args: &Value) -> Result<PathBuf, String> {
        if let Some(path) = text(args, "project") {
            let path = PathBuf::from(path);
            self.current = Some(path.clone());
            return Ok(path);
        }
        self.current
            .clone()
            .or_else(|| std::env::var_os("LUMAFORM_PROJECT").map(PathBuf::from))
            .ok_or_else(|| {
                "No project is open. Call new_project or open_project, or pass `project` (path to a .luma file)."
                    .into()
            })
    }

    /// Load the project, run `edit`, save it. A failed edit or validation leaves the file untouched.
    pub(crate) fn edit(
        &mut self,
        args: &Value,
        edit: impl FnOnce(&mut Project) -> Result<Value, String>,
    ) -> ToolResult {
        let path = self.path(args)?;
        let mut project = Project::load(&path)?;
        let value = edit(&mut project)?;
        project.save(&path)?;
        Ok(value.into())
    }

    pub(crate) fn read<T>(
        &mut self,
        args: &Value,
        read: impl FnOnce(&Project) -> Result<T, String>,
    ) -> Result<T, String> {
        let path = self.path(args)?;
        read(&Project::load(&path)?)
    }
}

pub(crate) fn text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

pub(crate) fn float(args: &Value, key: &str) -> Option<f32> {
    args.get(key).and_then(Value::as_f64).map(|value| value as f32)
}

pub(crate) fn flag(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub(crate) fn index(args: &Value, key: &str) -> Option<usize> {
    args.get(key).and_then(Value::as_u64).map(|value| value as usize)
}

pub(crate) fn clip_id(args: &Value, key: &str) -> Result<u64, String> {
    match args.get(key) {
        Some(Value::Number(number)) => number.as_u64(),
        Some(Value::String(value)) => value.parse().ok(),
        _ => None,
    }
    .ok_or_else(|| format!("`{key}` must be a clip id (see get_project)."))
}

/// "#rrggbb", "#rrggbbaa" or [r, g, b(, a)].
pub(crate) fn color(value: &Value) -> Result<[u8; 4], String> {
    let bad = || format!("Invalid color {value}. Use \"#rrggbb\", \"#rrggbbaa\" or [r,g,b,a].");
    match value {
        Value::String(hex) => {
            let hex = hex.trim_start_matches('#');
            if !(hex.len() == 6 || hex.len() == 8) || !hex.is_ascii() {
                return Err(bad());
            }
            let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| bad());
            Ok([channel(0)?, channel(2)?, channel(4)?, if hex.len() == 8 { channel(6)? } else { 255 }])
        }
        Value::Array(items) if items.len() == 3 || items.len() == 4 => {
            let mut out = [255u8; 4];
            for (slot, item) in out.iter_mut().zip(items) {
                *slot = item.as_u64().filter(|v| *v <= 255).ok_or_else(bad)? as u8;
            }
            Ok(out)
        }
        _ => Err(bad()),
    }
}

/// Objects merge key by key; anything else (including arrays) replaces.
pub(crate) fn deep_merge(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(target), Value::Object(patch)) => {
            for (key, value) in patch {
                deep_merge(target.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (target, patch) => *target = patch.clone(),
    }
}

pub(crate) fn track_kind(source: &Source) -> TrackKind {
    match source {
        Source::SampleAudio | Source::Audio(_) | Source::Sfx(_) => TrackKind::Audio,
        Source::Text { .. }
        | Source::Solid(_)
        | Source::Shape(_)
        | Source::Path(_)
        | Source::Drawing(_)
        | Source::Null
        | Source::Adjustment => TrackKind::Graphics,
        _ => TrackKind::Video,
    }
}

pub(crate) fn describe(source: &Source) -> String {
    match source {
        Source::Sample => "sample:coast".into(),
        Source::SampleDetail => "sample:basalt".into(),
        Source::SampleAudio => "sample:ocean-audio".into(),
        Source::Sfx(sfx) => format!("sfx:{sfx:?}"),
        Source::File(path) => format!("file:{}", path.display()),
        Source::Audio(path) => format!("audio:{}", path.display()),
        Source::Text { text, .. } => format!("text:{text:?}"),
        Source::Solid(_) => "solid".into(),
        Source::Shape(shape) => format!("shape:{:?}", shape.kind),
        Source::Path(_) => "vector-path".into(),
        Source::Drawing(_) => "cel-drawing".into(),
        Source::Null => "null".into(),
        Source::Adjustment => "adjustment".into(),
    }
}

pub(crate) fn clip_summary(clip: &Clip) -> Value {
    json!({
        "id": clip.id, "name": clip.name, "source": describe(&clip.source),
        "start": clip.start, "duration": clip.duration, "end": clip.end(),
    })
}

pub(crate) const MAX_TRACKS: usize = 32;
pub(crate) const MAX_DURATION: f32 = 3600.0;

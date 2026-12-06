//! One-click registration of `lumaform-agent` with coding agents.
//! Claude Code, Codex, Antigravity, Cursor and OpenCode get an MCP server entry in
//! their own config file. Pi has no MCP support by design, so it gets a skill that
//! teaches it the `lumaform-agent call` CLI.

use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Claude,
    Codex,
    Antigravity,
    Cursor,
    OpenCode,
    Pi,
}

impl Target {
    pub const ALL: [Self; 6] = [
        Self::Claude,
        Self::Codex,
        Self::Antigravity,
        Self::Cursor,
        Self::OpenCode,
        Self::Pi,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
            Self::Cursor => "Cursor",
            Self::OpenCode => "OpenCode",
            Self::Pi => "Pi",
        }
    }

    pub fn method(self) -> &'static str {
        if self == Self::Pi {
            "Skill (Pi has no MCP)"
        } else {
            "MCP server"
        }
    }
}

pub fn home() -> Result<PathBuf, String> {
    ["USERPROFILE", "HOME"]
        .into_iter()
        .find_map(|key| std::env::var_os(key).filter(|v| !v.is_empty()))
        .map(PathBuf::from)
        .ok_or_else(|| "Could not find your home folder.".into())
}

/// `lumaform-agent` sits next to the editor executable.
pub fn agent_exe() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let name = if cfg!(windows) { "lumaform-agent.exe" } else { "lumaform-agent" };
    let agent = exe.with_file_name(name);
    if agent.is_file() {
        Ok(agent)
    } else {
        Err(format!("{} was not found next to the editor. Build it with `cargo build --release`.", agent.display()))
    }
}

pub fn install(target: Target, exe: &Path) -> Result<String, String> {
    install_in(target, exe, &home()?)
}

pub fn is_installed(target: Target) -> bool {
    home().is_ok_and(|home| is_installed_in(target, &home))
}

/// Does the agent look present on this computer? Used only for the badge in the UI.
pub fn is_detected(target: Target) -> bool {
    let Ok(home) = home() else { return false };
    let marker = match target {
        Target::Claude => home.join(".claude"),
        Target::Codex => codex_home(&home),
        Target::Antigravity => home.join(".gemini"),
        Target::Cursor => home.join(".cursor"),
        Target::OpenCode => opencode_dir(&home),
        Target::Pi => home.join(".pi"),
    };
    marker.exists() || (target == Target::Claude && home.join(".claude.json").exists())
}

fn codex_home(home: &Path) -> PathBuf {
    std::env::var_os("CODEX_HOME").map_or_else(|| home.join(".codex"), PathBuf::from)
}

fn opencode_dir(home: &Path) -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map_or_else(|| home.join(".config"), PathBuf::from)
        .join("opencode")
}

fn antigravity_config(home: &Path) -> PathBuf {
    let current = home.join(".gemini/config/mcp_config.json");
    let older = home.join(".gemini/antigravity/mcp_config.json");
    if !current.exists() && older.exists() {
        older
    } else {
        current
    }
}

fn pi_skill(home: &Path) -> PathBuf {
    home.join(".pi/agent/skills/lumaform/SKILL.md")
}

fn json_config(target: Target, home: &Path) -> Option<PathBuf> {
    Some(match target {
        Target::Claude => home.join(".claude.json"),
        Target::Antigravity => antigravity_config(home),
        Target::Cursor => home.join(".cursor/mcp.json"),
        Target::OpenCode => opencode_dir(home).join("opencode.json"),
        Target::Codex | Target::Pi => return None,
    })
}

fn is_installed_in(target: Target, home: &Path) -> bool {
    match target {
        Target::Pi => pi_skill(home).is_file(),
        Target::Codex => fs::read_to_string(codex_home(home).join("config.toml"))
            .is_ok_and(|text| text.contains("[mcp_servers.lumaform]")),
        _ => json_config(target, home)
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .is_some_and(|config| {
                let key = if target == Target::OpenCode { "mcp" } else { "mcpServers" };
                config.get(key).and_then(|servers| servers.get("lumaform")).is_some()
            }),
    }
}

pub fn install_in(target: Target, exe: &Path, home: &Path) -> Result<String, String> {
    let exe_text = exe.to_str().ok_or("The editor path is not valid UTF-8.")?;
    let written = match target {
        Target::Pi => {
            let path = pi_skill(home);
            write_file(&path, &pi_skill_text(exe_text))?;
            path
        }
        Target::Codex => {
            if exe_text.contains('\'') {
                return Err("The install path contains an apostrophe, which Codex's config cannot hold. Move Lumaform to another folder.".into());
            }
            let path = codex_home(home).join("config.toml");
            let existing = fs::read_to_string(&path).unwrap_or_default();
            let block = format!("[mcp_servers.lumaform]\ncommand = '{exe_text}'\nargs = [\"mcp\"]\n");
            write_file(&path, &upsert_toml_table(&existing, "mcp_servers.lumaform", &block))?;
            path
        }
        _ => {
            let path = json_config(target, home).ok_or("No config path.")?;
            let entry = match target {
                Target::OpenCode => json!({"type": "local", "command": [exe_text, "mcp"], "enabled": true}),
                Target::Claude => json!({"type": "stdio", "command": exe_text, "args": ["mcp"], "env": {}}),
                _ => json!({"command": exe_text, "args": ["mcp"]}),
            };
            let key = if target == Target::OpenCode { "mcp" } else { "mcpServers" };
            let text = match fs::read_to_string(&path) {
                Ok(text) if !text.trim().is_empty() => text,
                _ => "{}".into(),
            };
            let mut config: Value = serde_json::from_str(&text).map_err(|e| {
                format!("{} is not plain JSON ({e}). Add the server by hand instead.", path.display())
            })?;
            let object = config.as_object_mut().ok_or_else(|| format!("{} is not a JSON object.", path.display()))?;
            if target == Target::OpenCode {
                object.entry("$schema").or_insert(json!("https://opencode.ai/config.json"));
            }
            let servers = object.entry(key).or_insert_with(|| json!({}));
            servers
                .as_object_mut()
                .ok_or_else(|| format!("`{key}` in {} is not an object.", path.display()))?
                .insert("lumaform".into(), entry);
            write_file(&path, &serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?)?;
            path
        }
    };
    Ok(format!("Wrote {}. Restart {} to pick it up.", written.display(), target.name()))
}

/// Replace (or append) the `[table]` block and any `[table.*]` sub-tables.
fn upsert_toml_table(existing: &str, table: &str, block: &str) -> String {
    let header = format!("[{table}]");
    let prefix = format!("[{table}.");
    let mut kept = Vec::new();
    let mut skipping = false;
    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            skipping = trimmed == header || trimmed.starts_with(&prefix);
        }
        if !skipping {
            kept.push(line);
        }
    }
    let mut out = kept.join("\n");
    while out.ends_with('\n') {
        out.pop();
    }
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(block);
    out
}

/// Back up an existing file once, then replace it atomically.
fn write_file(path: &Path, contents: &str) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Could not write {}: {e}", path.display());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(fail)?;
    }
    if path.is_file() {
        let backup = PathBuf::from(format!("{}.lumaform.bak", path.display()));
        if !backup.exists() {
            fs::copy(path, backup).map_err(fail)?;
        }
    }
    let temp = PathBuf::from(format!("{}.lumaform.tmp", path.display()));
    fs::write(&temp, contents).map_err(fail)?;
    fs::rename(&temp, path).map_err(|e| {
        let _ = fs::remove_file(&temp);
        fail(e)
    })
}

fn pi_skill_text(exe: &str) -> String {
    format!(
        "---\nname: lumaform\ndescription: Edit video projects (.luma) in Lumaform: add clips, titles, shapes, subtitles, transitions and effects, preview frames and export. Use when the user asks to make or edit a video with Lumaform.\n---\n\n\
# Lumaform video editing\n\n\
Run every tool through the CLI (quote the path):\n\n\
    \"{exe}\" call <tool> '<json arguments>'\n\n\
Start with `\"{exe}\" call reference` for the clip JSON, units and enum values, and `\"{exe}\" tools` for every tool and its arguments.\n\n\
Every tool edits a `.luma` project file, so pass `\"project\": \"<path>\"` each time (or set `LUMAFORM_PROJECT`).\n\n\
Typical flow:\n\n\
1. `call new_project '{{\"project\":\"demo.luma\",\"width\":1920,\"height\":1080}}'`\n\
2. `call add_media '{{\"project\":\"demo.luma\",\"file\":\"clip.mp4\"}}'`, `call add_layer '{{\"project\":\"demo.luma\",\"kind\":\"text\",\"text\":\"Hello\",\"preset\":\"main title\"}}'`\n\
3. `call update_clip '{{\"project\":\"demo.luma\",\"id\":2,\"patch\":{{\"effects\":{{\"contrast\":0.1}}}}}}'`\n\
4. `call render_frame '{{\"project\":\"demo.luma\",\"time\":1,\"output\":\"frame.png\"}}'` and look at the PNG to check the result\n\
5. `call export '{{\"project\":\"demo.luma\",\"output\":\"final.avi\"}}'`\n\n\
If the Lumaform editor has the project open it reloads the changes automatically.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lumaform-setup-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn registers_with_every_agent_and_keeps_existing_settings() {
        let home = temp_home("all");
        let exe = Path::new("C:/Apps/Lumaform/lumaform-agent.exe");
        fs::write(home.join(".claude.json"), r#"{"theme":"dark","mcpServers":{"other":{"command":"x"}}}"#).unwrap();
        fs::create_dir_all(home.join(".codex")).unwrap();
        fs::write(home.join(".codex/config.toml"), "model = \"gpt\"\n\n[mcp_servers.lumaform]\ncommand = 'old'\n\n[tools]\nweb = true\n").unwrap();
        for target in Target::ALL {
            assert!(!is_installed_in(target, &home) || target == Target::Codex);
            install_in(target, exe, &home).unwrap();
            assert!(is_installed_in(target, &home), "{target:?}");
        }
        let claude: Value = serde_json::from_str(&fs::read_to_string(home.join(".claude.json")).unwrap()).unwrap();
        assert_eq!(claude["theme"], "dark");
        assert!(claude["mcpServers"]["other"].is_object());
        let codex = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
        assert!(codex.contains("model = \"gpt\"") && codex.contains("[tools]") && !codex.contains("'old'"));
        assert_eq!(codex.matches("[mcp_servers.lumaform]").count(), 1);
        assert!(home.join(".claude.json.lumaform.bak").is_file());
        // Running again must not duplicate anything.
        install_in(Target::Codex, exe, &home).unwrap();
        assert_eq!(fs::read_to_string(home.join(".codex/config.toml")).unwrap().matches("[mcp_servers.lumaform]").count(), 1);
        fs::remove_dir_all(home).ok();
    }

    #[test]
    fn refuses_to_overwrite_config_it_cannot_parse() {
        let home = temp_home("bad");
        fs::create_dir_all(home.join(".cursor")).unwrap();
        fs::write(home.join(".cursor/mcp.json"), "{ // comment\n}").unwrap();
        assert!(install_in(Target::Cursor, Path::new("x"), &home).is_err());
        assert_eq!(fs::read_to_string(home.join(".cursor/mcp.json")).unwrap(), "{ // comment\n}");
        fs::remove_dir_all(home).ok();
    }
}

//! Entry point of the `lumaform-agent` binary: an MCP server on stdio, plus a CLI
//! for agents without MCP (`lumaform-agent call <tool> '<json>'`).

use super::{Agent, Reply};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const USAGE: &str = "lumaform-agent: let AI agents edit Lumaform video projects\n\n\
  lumaform-agent mcp                   run as an MCP server on stdio (default)\n\
  lumaform-agent tools                 list tools as JSON\n\
  lumaform-agent call <tool> [json|-]  run one tool; json is its arguments ('-' reads stdin)\n\n\
Start with `lumaform-agent call reference`. Pass \"project\": \"<file.luma>\" in the arguments\n\
or set LUMAFORM_PROJECT.\n";

pub fn run(args: Vec<String>) -> i32 {
    match args.first().map(String::as_str) {
        None | Some("mcp") => {
            mcp();
            0
        }
        Some("tools") => {
            println!("{}", serde_json::to_string_pretty(&Agent::tool_list()).unwrap_or_default());
            0
        }
        Some("call") => cli(&args[1..]),
        Some("-h" | "--help" | "help") => {
            print!("{USAGE}");
            0
        }
        Some(other) => {
            eprintln!("Unknown command `{other}`.\n\n{USAGE}");
            2
        }
    }
}

fn cli(args: &[String]) -> i32 {
    let Some(tool) = args.first() else {
        eprintln!("{USAGE}");
        return 2;
    };
    let raw = match args.get(1).map(String::as_str) {
        None => "{}".to_owned(),
        Some("-") => std::io::read_to_string(std::io::stdin()).unwrap_or_default(),
        Some(json) => json.to_owned(),
    };
    let arguments: Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("Arguments are not valid JSON: {error}");
            return 2;
        }
    };
    match Agent::default().call(tool, &arguments) {
        Ok(reply) => {
            println!("{}", serde_json::to_string_pretty(&reply.value).unwrap_or_default());
            0
        }
        Err(error) => {
            eprintln!("Error: {error}");
            1
        }
    }
}

fn mcp() {
    let mut agent = Agent { inline_images: true, ..Agent::default() };
    let stdout = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Some(response) = handle(&mut agent, &line) else { continue };
        let mut out = stdout.lock();
        if writeln!(out, "{response}").and_then(|()| out.flush()).is_err() {
            break;
        }
    }
}

fn handle(agent: &mut Agent, line: &str) -> Option<Value> {
    let message: Value = match serde_json::from_str(line) {
        Ok(message) => message,
        Err(_) => return Some(error(Value::Null, -32700, "Parse error")),
    };
    let id = message.get("id").cloned()?; // notifications get no reply
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let result = match message.get("method").and_then(Value::as_str) {
        Some("initialize") => json!({
            "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "lumaform", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Edit Lumaform video projects (.luma). Call the `reference` tool first, then new_project or open_project, build the timeline, check it with render_frame, and export.",
        }),
        Some("ping") => json!({}),
        Some("tools/list") => json!({"tools": Agent::tool_list()}),
        Some("tools/call") => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
            let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            tool_result(agent.call(name, &arguments))
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn tool_result(result: Result<Reply, String>) -> Value {
    match result {
        Ok(reply) => {
            let mut content = vec![json!({"type": "text", "text": serde_json::to_string_pretty(&reply.value).unwrap_or_default()})];
            if let Some(png) = reply.image {
                content.push(json!({"type": "image", "data": base64(&png), "mimeType": "image/png"}));
            }
            json!({"content": content, "isError": false})
        }
        Err(message) => json!({"content": [{"type": "text", "text": message}], "isError": true}),
    }
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn edits_a_project_end_to_end() {
        let dir = std::env::temp_dir().join(format!("lumaform-agent-test-{}", std::process::id()));
        let path = dir.join("t.luma");
        let mut agent = Agent::default();
        let path_arg = json!({"project": path.display().to_string()});
        agent.call("new_project", &path_arg).unwrap();
        let added = agent.call("add_layer", &json!({"kind": "text", "text": "Hi", "duration": 2})).unwrap().value;
        let id = added["id"].as_u64().unwrap();
        agent.call("update_clip", &json!({"id": id, "patch": {"transform": {"y": -50.0}}})).unwrap();
        let split = agent.call("split_clip", &json!({"id": id, "time": 1.0})).unwrap().value;
        assert_eq!(split["first"], id);
        assert!(agent.call("update_clip", &json!({"id": id, "patch": {"volume": 7}})).is_err());
        let frame = agent.call("render_frame", &json!({"time": 0.5, "max_edge": 64})).unwrap();
        assert!(frame.image.is_some());
        std::fs::remove_dir_all(dir).ok();
    }
}

# Lumaform

[![License: Unlicense](https://img.shields.io/badge/license-Unlicense-71e3e8.svg)](https://unlicense.org/)
[![Website](https://img.shields.io/badge/website-ahpah--dev.github.io%2Flumaform-b89fe9.svg)](https://ahpah-dev.github.io/lumaform/)

Lumaform is a native Rust creative studio for video editing, vector design, cel animation, motion graphics, color grading, and photo editing—with built-in AI agent (MCP) integration and zero FFmpeg runtime dependency. The Windows build opens directly to the North Coast sample project.

**[Explore the live landing page →](https://ahpah-dev.github.io/lumaform/)**

## Run from source

From this folder, build and start the app with Cargo.

```powershell
cargo run --release
```

The editor, compositor, audio mixer, and media codecs run in Rust. The application uses native operating-system graphics, window, and audio APIs. FFmpeg is not required at runtime.

## Workspaces

| Workspace | Controls |
| --- | --- |
| Edit | Premiere-style NLE editing: import and arrange media, drag clips across compatible tracks, slice with the Razor/Blade tool (`C`), ripple delete (`Shift+Del`), close gaps, solo tracks (`S`), adjust speed & reverse playback, set In/Out work areas (`I`/`Shift+O`), and drop timeline markers (`M`). |
| Design | Illustrator-style vector tools on the live canvas: Pen / Bezier Path tool (`P`), Direct Select anchor & handle editing (`A`), interactive Rectangle (`R`), Ellipse (`O`), Star (`Y`), Polygon, Line & Arrow (`L`) creation, Convert Shape to Editable Path, dashed strokes, Align & Distribute, Z-order arrangement, and Design Grid (`G`). |
| Animate | Adobe Animate-style frame-by-frame cel drawing: Brush (`B`) and Eraser (`E`) directly on the canvas, cel keyframe dots on the timeline, Insert Keyframe (`F6`), Insert Blank Keyframe (`F7`), Clear Frame, and real-time cyan/emerald Onion Skinning. |
| Motion | After Effects-style compositing & motion: interactive canvas transform box (move, uniform/non-uniform scale, rotate, anchor point crosshair), layer parenting, Null Objects, Adjustment Layers, motion path visualization, easing curve graph, Drop Shadow, 10 blend modes, draggable timeline keyframes, and procedural expressions (`Wiggle`, `LoopOut: Cycle / Ping-Pong`, `Spin`, `Float`). |
| Text | Start from six templates, including a lower third, caption, typewriter title, and end card. Edit font, weight (100–900 on Inter and Playfair), alignment, size, letter spacing, line spacing, outline, shadow, and background. Animate an entrance with Fade, Rise, Pop, Typewriter, Slide, Drop, Zoom, Letter cascade, or Wave. |
| Color | Grade with exposure, contrast, saturation, temperature, shadows, highlights, and tint. Apply bloom, sharpen, grain, pixelation, posterization, RGB split, blur, drop shadow, and vignette. Shape color with hue, vibrance, black and white points, gamma, a five-point tone curve, and shadow, midtone, and highlight tints. Use a creative look or copy and paste settings between clips. |
| Photo | Crop and transform images in the Clip inspector, compare effects with the eye button, and export the current frame. |

Dropping a file onto the app adds it at the playhead. Double-click a media card to use it again. The Layers tab adds text, color mattes, and vector shapes (rectangle, ellipse, polygon, star with gradient fill and stroke) or creates tracks. Text and shapes are drawn at their final size, so scaling them never softens the edges. Project settings control composition size, frame rate, and duration. Save projects as `.luma` files and keep the original media with them.

Select a clip and open **Effects** to choose a blend mode or apply an adjustable rectangle or ellipse mask with feathering. The eye button compares the composition with effects bypassed in Color and Photo. For audio clips, **Clip** has volume and independent fade-in and fade-out.

In **Text**, choose **Subtitles** to import an SRT or WebVTT file. Cues keep their file timestamps and appear as editable text clips on a dedicated track. Visible captions render into video and still exports. Choose **SubRip subtitles** in Export to write the text and timings from visible caption tracks as a separate `.srt` file. WebVTT formatting and placement are converted to Lumaform's editable caption style.

## Selecting several clips

Drag on empty timeline space to draw a selection box; every clip it touches is selected. Hold Shift or Ctrl while dragging or clicking to add to (or toggle) the selection. Selected clips move together when you drag one, and Delete, Shift+Delete, Duplicate, Copy, Cut and Paste act on all of them. Scrub by dragging on the ruler.

## AI agents

**File > Connect AI Agents…** (or Ctrl+K, "Connect AI Agents") registers Lumaform with Claude Code, Codex, Antigravity, Cursor, OpenCode, and Pi in one click. Agents then edit `.luma` projects through `lumaform-agent`, which is built next to the editor (`cargo build --release`): add media, titles, shapes and subtitles, patch any clip property, split, delete, render preview frames, and export. If the editor has the same project open it reloads the agent's changes automatically (Ctrl+Z undoes them).

| Agent | What gets written |
| --- | --- |
| Claude Code | `mcpServers.lumaform` in `~/.claude.json` |
| Codex | `[mcp_servers.lumaform]` in `~/.codex/config.toml` |
| Antigravity | `mcpServers.lumaform` in `~/.gemini/config/mcp_config.json` (or the older `~/.gemini/antigravity/` file if that is the one present) |
| Cursor | `mcpServers.lumaform` in `~/.cursor/mcp.json` |
| OpenCode | `mcp.lumaform` in `~/.config/opencode/opencode.json` |
| Pi | A skill at `~/.pi/agent/skills/lumaform/SKILL.md` (Pi does not support MCP) |

Existing config is preserved and backed up once as `*.lumaform.bak`. Files that are not plain JSON (for example with comments) are left alone. Without the editor: `lumaform-agent call reference`, `lumaform-agent tools`, `lumaform-agent call <tool> '<json>'`, or `lumaform-agent mcp`.

## Formats

- **Import** video (MP4, M4V, MOV, MKV, WebM, AVI, WMV, MPEG/TS, 3GP — H.264, HEVC, VP9, AV1 via native Windows Media Foundation with instant on-demand streaming and background audio decoding), audio (WAV, MP3, M4A, AAC, FLAC, OGG, WMA), animated GIF, PNG, JPEG, WebP, BMP, TIFF, SubRip SRT, and WebVTT.
- **Export** hardware-accelerated H.264 + AAC **MP4**, Motion JPEG AVI with optional 48 kHz stereo PCM, animated GIF, PNG, JPEG, and SubRip SRT. GIF export uses up to 15 fps and a 640-pixel maximum edge.
- Video streams on demand with a 20-frame lookahead buffer, off-thread preview rendering, and multi-threaded compositing for smooth scrubbing and playback.

## License

Released into the public domain under [The Unlicense](LICENSE). Bundled fonts (`assets/*.ttf`) retain their respective SIL Open Font Licenses.

## Shortcuts

| Shortcut | Action |
| --- | --- |
| Space / J | Play or pause / Reverse shuttle |
| Left / Right | Step one frame |
| Home / End | Go to composition start / end |
| V / A / C | Select / Direct Select (Bezier) / Razor Blade |
| P / B / E | Pen Path / Animate Brush / Eraser |
| R / O / Y / L / T / H | Rectangle / Ellipse / Star / Line-Arrow / Type / Hand Pan |
| S | Split the selected clip at the playhead |
| K | Add or remove transform keyframe at the playhead |
| F6 / F7 | Insert cel keyframe / Insert blank cel keyframe |
| M | Add timeline marker at playhead |
| I / Shift+O | Set work area In / Out point |
| G | Toggle design grid |
| Delete / Shift+Delete | Delete / Ripple delete selected clip |
| Ctrl+C / Ctrl+X / Ctrl+V / Ctrl+D | Copy / Cut / Paste / Duplicate clip |
| Ctrl+] / Ctrl+[ | Bring forward / Send backward |
| Ctrl+Z / Ctrl+Shift+Z | Undo / redo |
| Ctrl+I | Import media |
| Ctrl+N / Ctrl+O | Create / open a project |
| Ctrl+S / Ctrl+Shift+S | Save / save as |

## Sample artwork

The two photographs were created with the built-in ImageGen tool. The bundled fonts each include their own license. [Inter](assets/Inter-OFL.txt) · [Playfair Display](assets/PlayfairDisplay-OFL.txt) · [IBM Plex Mono](assets/IBMPlexMono-OFL.txt)

- [Atlantic Breakers](assets/coast.png) was prompted as “Photorealistic cinematic drone still for the composition monitor of a minimalist creative editing application. An aerial three-quarter view over an immense black-sand Icelandic beach. A turquoise Atlantic swell meets deep volcanic gravel in S-shaped sweeping lines, white sea foam atomized like fine lace. Foreground bottom-left dark cliffs and beach, right and center striking teal breakers, a tiny quiet headland on top left, distant hazy horizon at upper quarter. Cold overcast light, bold but natural blue-green palette, high-end film grading, very subtle film grain, graphic sense of scale, dramatic real textures. 16:9 landscape, clean full-bleed composition with a visually memorable elegant arc of white foam from lower center toward middle right. No people, text, watermarks, frames, or graphic elements.”
- [Basalt Cliffs](assets/basalt.png) was prompted as “Cinematic photorealistic close aerial drone shot of angular Icelandic black basalt sea cliffs on the right, side-lit by dim violet twilight, coarse rock striations descending to a cold slate-blue Atlantic at lower left, and fine lines of light lavender white sea foam; no sky, tight top-down framing, contrasting cool amethyst stone and stormy water, realistic footage color grade matching a North Atlantic coast short film, natural shape, 16:9 landscape, full bleed, no text, people, logos or graphic elements.”

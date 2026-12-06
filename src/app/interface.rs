use super::{
    audio_panel, creative_panel, fx_browser,
    graphics::{is_caption_file, MAX_DURATION},
    Bin, Inspector, Snapshot, Studio, Switch, Tool, Workspace,
};
use crate::{
    audio,
    captions,
    deliver::{self, Format},
    drawing::DrawingLayer,
    media::{self, Media},
    project::{AlignOp, Source, TrackKind, ZOrder},
    shapes::{Shape, ShapeKind},
    theme::*,
    timeline::{NewLayerKind, TimelineAction, TimelineContext},
    transitions::Style as TransitionStyle,
    vector::VectorPath,
};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Button, Color32, Context, FontId, Frame, Id, Key, Layout,
    Margin, Rect, ResizeDirection, Sense, Stroke, StrokeKind, Ui, UiBuilder, ViewportCommand,
};
use std::sync::atomic::Ordering;

impl eframe::App for Studio {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.pump_io(ctx);
        self.poll_external_changes(ctx);
        self.tick(ctx);
        if !ctx.input(|input| input.pointer.any_down()) {
            self.continuous_edit = false;
        }
        if ctx.input(|input| input.viewport().close_requested())
            && !self.quitting
            && (self.dirty || self.export_job.is_some())
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.request_switch(ctx, Switch::Quit);
        }
        self.shortcuts(ctx);
        // Window is undecorated; the title still names the project in the taskbar and Alt+Tab.
        let title = format!(
            "{}{} — Lumaform",
            self.project.title,
            if self.dirty { " •" } else { "" }
        );
        if title != self.window_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
        egui::TopBottomPanel::top("studio_chrome")
            .exact_height(52.0)
            .frame(
                Frame::new()
                    .fill(HEADER)
                    .inner_margin(Margin::symmetric(15, 0)),
            )
            .show(ctx, |ui| self.chrome(ui));
        egui::TopBottomPanel::bottom("studio_footer")
            .exact_height(25.0)
            .frame(
                Frame::new()
                    .fill(HEADER)
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ctx, |ui| self.footer(ui));
        egui::CentralPanel::default()
            .frame(Frame::new().fill(ROOT))
            .show(ctx, |ui| self.workspace(ui));
        // Floating transition drag ghost across the entire window + clear on mouse release
        if let Some(style) = self.dragging_transition {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos())) {
                let layer = egui::LayerId::new(egui::Order::Tooltip, Id::new("transition_drag_ghost"));
                let painter = ctx.layer_painter(layer);
                let label = format!("⇄ {} — drop on cut or clip edge", style.label());
                let font = FontId::proportional(11.5);
                let galley = painter.layout_no_wrap(label, font, Color32::WHITE);
                let pill = Rect::from_min_size(
                    pos + vec2(14.0, -14.0),
                    galley.size() + vec2(18.0, 10.0),
                );
                painter.rect(
                    pill,
                    6.0,
                    Color32::from_rgba_unmultiplied(30, 42, 52, 240),
                    Stroke::new(1.5_f32, ACCENT),
                    StrokeKind::Inside,
                );
                painter.galley(pill.min + vec2(9.0, 5.0), galley, Color32::WHITE);
            }
            if !ctx.input(|i| i.pointer.primary_down()) {
                self.dragging_transition = None;
            }
        }
        // Floating media drag ghost across the entire window + clear on mouse release
        if let Some(source) = self.dragging_media.clone() {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos())) {
                let layer = egui::LayerId::new(egui::Order::Tooltip, Id::new("media_drag_ghost"));
                let painter = ctx.layer_painter(layer);
                let label = format!("+ {} — drop on timeline", media::source_name(&source));
                let font = FontId::proportional(11.5);
                let galley = painter.layout_no_wrap(label, font, Color32::WHITE);
                let pill = Rect::from_min_size(
                    pos + vec2(14.0, -14.0),
                    galley.size() + vec2(18.0, 10.0),
                );
                painter.rect(
                    pill,
                    6.0,
                    Color32::from_rgba_unmultiplied(24, 34, 44, 242),
                    Stroke::new(1.5_f32, ACCENT),
                    StrokeKind::Inside,
                );
                painter.galley(pill.min + vec2(9.0, 5.0), galley, Color32::WHITE);
            }
            if !ctx.input(|i| i.pointer.primary_down()) {
                self.dragging_media = None;
            }
        }
        // Full-window drop overlay when dragging files from Explorer over Lumaform
        self.file_drop_overlay(ctx);
        // Floating toast banner for errors & confirmations (click to dismiss)
        self.toast_banner(ctx);
        self.dialogs(ctx);
        for ux_act in self.ux.show_modals(ctx) {
            self.handle_ux_action(ctx, ux_act);
        }
        self.dropped_files(ctx);
        resize_border(ctx);
    }
}

impl Studio {
    fn agent_dialog_ui(&mut self, ctx: &Context) {
        let Some(rows) = &self.agent_dialog else { return };
        let mut setup = Vec::new();
        let mut close = false;
        let modal = egui::Modal::new(Id::new("connect_agents")).show(ctx, |ui| {
            ui.set_width(470.0);
            ui.label(text("Connect AI agents", 18.0, TEXT).strong());
            ui.add_space(3.0);
            label(
                ui,
                "One click lets a coding agent edit your videos: add clips, titles and effects, preview frames and export. Changes appear here automatically.",
                11.5,
                SECONDARY,
            );
            ui.add_space(8.0);
            for row in rows {
                ui.horizontal(|ui| {
                    ui.add_sized([112.0, 24.0], egui::Label::new(text(row.target.name(), 13.0, TEXT)));
                    label(ui, row.target.method(), 10.5, MUTED);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let caption = if row.installed { "Reconnect" } else { "Set up" };
                        if ui.button(text(caption, 12.0, ACCENT)).clicked() {
                            setup.push(row.target);
                        }
                        if row.installed {
                            label(ui, "Connected", 10.5, ACCENT);
                        } else if row.detected {
                            label(ui, "Detected", 10.5, MUTED);
                        }
                    });
                });
                if let Some((message, failed)) = &row.message {
                    let tint = if *failed { Color32::from_rgb(248, 178, 142) } else { MUTED };
                    ui.add(egui::Label::new(text(message, 10.0, tint)).wrap());
                }
                ui.add_space(2.0);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(text("Set up all", 12.0, ACCENT)).clicked() {
                    setup.extend(rows.iter().map(|row| row.target));
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
        if modal.should_close() {
            close = true;
        }
        for target in setup {
            self.setup_agent(target);
        }
        if close {
            self.agent_dialog = None;
        }
    }

    fn view_menu(&mut self, ui: &mut Ui) {
        if ui.button("Zoom to Fit & Reset Pan").clicked() {
            ui.close_menu();
            self.preview_scale = 1.0;
            self.pan = [0.0, 0.0];
        }
        ui.separator();
        ui.checkbox(&mut self.guides, "Safe Margins");
        ui.checkbox(&mut self.show_grid, "Design Grid   G");
        ui.checkbox(&mut self.show_thirds, "Rule of Thirds");
        ui.checkbox(&mut self.show_motion_path, "Motion Paths");
        if ui.checkbox(&mut self.onion_skin.enabled, "Onion Skinning").changed() {
            self.preview_key = None;
        }
        if ui.checkbox(&mut self.before, "Bypass Effects (Before)").changed() {
            self.preview_key = None;
        }
    }

    fn chrome(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        ui.allocate_exact_size(vec2(rect.width(), 52.0), Sense::hover());
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 1.0,
            Stroke::new(1.0_f32, EDGE),
        );
        let wide = rect.width() >= 1180.0;
        let ctx = ui.ctx().clone();

        section(
            ui,
            "chrome-left",
            Rect::from_min_max(
                rect.min,
                pos2(
                    rect.left() + if wide { 515.0 } else { 365.0 },
                    rect.bottom(),
                ),
            ),
            |ui| {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let (mark, _) = ui.allocate_exact_size(vec2(25.0, 25.0), Sense::hover());
                    brand(ui.painter(), mark);
                    ui.add_space(1.0);
                    ui.label(text("Lumaform", 15.5, TEXT).strong());
                    ui.add_space(5.0);
                    divider(ui, 19.0);
                    ui.menu_button(text("File", 12.0, SECONDARY), |ui| {
                        for (title, action) in [
                            ("New project   Ctrl+N", Switch::New),
                            ("Open project…   Ctrl+O", Switch::Open),
                            ("Open North Coast sample", Switch::Demo),
                        ] {
                            if ui.button(title).clicked() {
                                ui.close_menu();
                                self.request_switch(&ctx, action);
                            }
                        }
                        if ui.button("Starter Templates & Presets…").clicked() {
                            ui.close_menu();
                            self.ux.open_templates();
                        }
                        if ui.button("Command Palette…   Ctrl+K").clicked() {
                            ui.close_menu();
                            self.ux.open_palette();
                        }
                        if ui.button("Keyboard Shortcuts   F1").clicked() {
                            ui.close_menu();
                            self.ux.open_shortcuts();
                        }
                        if ui.button("Connect AI Agents…").clicked() {
                            ui.close_menu();
                            self.open_agent_dialog();
                        }
                        ui.separator();
                        if ui.button("Save project   Ctrl+S").clicked() {
                            ui.close_menu();
                            self.save(false);
                        }
                        if ui.button("Save project as…   Ctrl+Shift+S").clicked() {
                            ui.close_menu();
                            self.save(true);
                        }
                        if ui.button("Project settings…").clicked() {
                            ui.close_menu();
                            self.set_playing(false);
                            self.settings = Some(self.project.clone());
                        }
                        ui.separator();
                        if ui.button("Import media…   Ctrl+I").clicked() {
                            ui.close_menu();
                            self.choose_import(&ctx);
                        }
                        if ui.button("Import subtitles…").clicked() {
                            ui.close_menu();
                            self.choose_captions();
                        }
                        if ui.button("Export…").clicked() {
                            ui.close_menu();
                            self.choose_export();
                        }
                    });
                    ui.menu_button(text("Edit", 12.0, SECONDARY), |ui| {
                        if ui.add_enabled(!self.history.is_empty(), Button::new("Undo   Ctrl+Z")).clicked() {
                            ui.close_menu();
                            self.undo();
                        }
                        if ui.add_enabled(!self.future.is_empty(), Button::new("Redo   Ctrl+Shift+Z")).clicked() {
                            ui.close_menu();
                            self.redo();
                        }
                        ui.separator();
                        if ui.add_enabled(self.selected.is_some(), Button::new("Cut Clip   Ctrl+X")).clicked() {
                            ui.close_menu();
                            self.cut_clip();
                        }
                        if ui.add_enabled(self.selected.is_some(), Button::new("Copy Clip   Ctrl+C")).clicked() {
                            ui.close_menu();
                            self.copy_clip();
                        }
                        if ui.add_enabled(!self.copied_clip.is_empty(), Button::new("Paste Clip   Ctrl+V")).clicked() {
                            ui.close_menu();
                            self.paste_clip_at(self.playhead);
                        }
                        if ui.add_enabled(self.selected.is_some(), Button::new("Duplicate   Ctrl+D")).clicked() {
                            ui.close_menu();
                            self.duplicate_clip();
                        }
                        ui.separator();
                        if ui.add_enabled(self.selected.is_some(), Button::new("Split at Playhead   S")).clicked() {
                            ui.close_menu();
                            self.split();
                        }
                        if ui.add_enabled(self.selected.is_some(), Button::new("Delete Clip   Del")).clicked() {
                            ui.close_menu();
                            self.delete_clip();
                        }
                        if ui.add_enabled(self.selected.is_some(), Button::new("Ripple Delete   Shift+Del")).clicked() {
                            ui.close_menu();
                            self.ripple_delete_clip();
                        }
                        ui.separator();
                        if ui.button("Trim Comp Duration to Clips").clicked() {
                            ui.close_menu();
                            self.trim_comp_to_clips();
                        }
                        if !wide {
                            // The top-level View menu needs a wide window; keep it reachable.
                            ui.separator();
                            ui.menu_button("View", |ui| self.view_menu(ui));
                        }
                    });
                    ui.menu_button(text("Layer", 12.0, SECONDARY), |ui| {
                        if ui.button("New Text Layer").clicked() {
                            ui.close_menu();
                            self.new_clip(Source::Text {
                                text: "New text".into(),
                                color: [248, 249, 255, 255],
                            });
                        }
                        ui.menu_button("New Vector Shape (Illustrator)", |ui| {
                            for kind in ShapeKind::ALL {
                                if ui.button(kind.title()).clicked() {
                                    ui.close_menu();
                                    self.new_clip(Source::Shape(Shape::new(kind)));
                                }
                            }
                        });
                        ui.menu_button("New Bezier Path (Illustrator)", |ui| {
                            if ui.button("Organic Shape").clicked() {
                                ui.close_menu();
                                self.insert_vector_path(VectorPath::default(), "Vector Path");
                                self.tool = Tool::DirectSelect;
                            }
                            if ui.button("Wave Path").clicked() {
                                ui.close_menu();
                                self.insert_vector_path(VectorPath::wave_preset(), "Wave Path");
                                self.tool = Tool::DirectSelect;
                            }
                            if ui.button("Speech Bubble").clicked() {
                                ui.close_menu();
                                self.insert_vector_path(VectorPath::speech_bubble_preset(), "Speech Bubble");
                                self.tool = Tool::DirectSelect;
                            }
                            if ui.button("Heart").clicked() {
                                ui.close_menu();
                                self.insert_vector_path(VectorPath::heart_preset(), "Heart");
                                self.tool = Tool::DirectSelect;
                            }
                        });
                        if ui.button("New Cel Animation Layer (Animate)").clicked() {
                            ui.close_menu();
                            self.insert_special_layer(Source::Drawing(DrawingLayer::new()), "Cel Animation");
                            self.tool = Tool::Brush;
                            self.onion_skin.enabled = true;
                        }
                        if ui.button("New Null Object (After Effects)").clicked() {
                            ui.close_menu();
                            self.insert_special_layer(Source::Null, "Null 1");
                        }
                        if ui.button("New Adjustment Layer (After Effects)").clicked() {
                            ui.close_menu();
                            self.insert_special_layer(Source::Adjustment, "Adjustment Layer");
                            self.inspector = Inspector::Effects;
                        }
                        if ui.button("New Color Matte").clicked() {
                            ui.close_menu();
                            self.new_clip(Source::Solid([78, 110, 133, 255]));
                        }
                        ui.separator();
                        if ui.add_enabled(self.selected.is_some(), Button::new("Bring Forward   Ctrl+]")).clicked() {
                            ui.close_menu();
                            self.arrange_selected(ZOrder::BringForward);
                        }
                        if ui.add_enabled(self.selected.is_some(), Button::new("Send Backward   Ctrl+[")).clicked() {
                            ui.close_menu();
                            self.arrange_selected(ZOrder::SendBackward);
                        }
                        if ui.add_enabled(self.selected.is_some(), Button::new("Center on Canvas")).clicked() {
                            ui.close_menu();
                            self.align_selected(AlignOp::CenterBoth);
                        }
                        if ui.add_enabled(self.selected.is_some(), Button::new("Fit to Canvas")).clicked() {
                            ui.close_menu();
                            self.align_selected(AlignOp::FitCanvas);
                        }
                    });
                    ui.menu_button(text("Animate", 12.0, SECONDARY), |ui| {
                        if ui.button("Apply Cross Dissolve   Shift+D").clicked() {
                            ui.close_menu();
                            self.apply_transition_smart(TransitionStyle::Dissolve);
                        }
                        if ui.button("Open Transitions Library").clicked() {
                            ui.close_menu();
                            self.bin = Bin::Transitions;
                        }
                        ui.separator();
                        if ui.button("Add / Toggle Keyframe   K").clicked() {
                            ui.close_menu();
                            self.toggle_keyframe_at_playhead();
                        }
                        ui.separator();
                        if ui.button("Insert Cel Keyframe   F6").clicked() {
                            ui.close_menu();
                            self.insert_cel_keyframe(false);
                        }
                        if ui.button("Insert Blank Cel Keyframe   F7").clicked() {
                            ui.close_menu();
                            self.insert_cel_keyframe(true);
                        }
                        if ui.button("Clear Current Cel Frame").clicked() {
                            ui.close_menu();
                            self.clear_cel_frame();
                        }
                        ui.separator();
                        if ui.checkbox(&mut self.onion_skin.enabled, "Onion Skinning").changed() {
                            self.preview_key = None;
                        }
                        ui.checkbox(&mut self.show_motion_path, "Show Motion Paths (AE)");
                        ui.separator();
                        if ui.button("Add Timeline Marker   M").clicked() {
                            ui.close_menu();
                            self.add_marker_at(self.playhead);
                        }
                        if ui.button("Set Work Area In   I").clicked() {
                            ui.close_menu();
                            self.set_work_in(self.playhead);
                        }
                        if ui.button("Set Work Area Out   Shift+O").clicked() {
                            ui.close_menu();
                            self.set_work_out(self.playhead);
                        }
                        if ui.button("Clear Work Area").clicked() {
                            ui.close_menu();
                            self.clear_work_area();
                        }
                    });
                    if wide {
                        ui.menu_button(text("View", 12.0, SECONDARY), |ui| self.view_menu(ui));
                    }
                    divider(ui, 19.0);
                    let title = ui.add_sized(
                        [if wide { 118.0 } else { 78.0 }, 25.0],
                        egui::Label::new(text(&self.project.title, 12.0, TEXT))
                            .truncate()
                            .halign(Align::Min)
                            .sense(Sense::click_and_drag()),
                    );
                    if title.drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    if title.double_clicked() {
                        toggle_maximize(&ctx);
                    }
                    if self.dirty {
                        let (dot, _) = ui.allocate_exact_size(vec2(7.0, 18.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 2.6, ACCENT);
                    }
                });
            },
        );

        let tabs = [
            ("Edit", Workspace::Edit, "Edit workspace — assemble clips, trim, split & mix audio"),
            ("Design", Workspace::Design, "Design workspace — vector shapes, Bezier pen & layout"),
            ("Animate", Workspace::Animate, "Animate workspace — frame-by-frame cel drawing & onion skinning"),
            ("Motion", Workspace::Motion, "Motion workspace — keyframes, easing curves & transitions"),
            ("Text", Workspace::Text, "Text workspace — animated titles, lower thirds & subtitles"),
            ("Color", Workspace::Color, "Color workspace — grading, tone curves, LUTs & looks"),
            ("Photo", Workspace::Photo, "Photo workspace — crop, color grade & export stills"),
        ];
        let tab_width = if wide { 58.0 } else { 44.0 };
        let x = if wide {
            rect.center().x + 42.0
        } else {
            rect.center().x + 28.0
        };
        let tab_area = Rect::from_center_size(
            pos2(x, rect.center().y),
            vec2(tab_width * tabs.len() as f32 + 8.0, 34.0),
        );
        ui.painter().rect(
            tab_area,
            7.0,
            ROOT,
            Stroke::new(1.0_f32, EDGE),
            StrokeKind::Inside,
        );
        section(ui, "workspaces", tab_area.shrink2(vec2(4.0, 3.0)), |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (name, mode, tip) in tabs {
                    let response = tab(ui, name, self.workspace == mode, tab_width)
                        .on_hover_text(tip);
                    if response.clicked() {
                        self.set_workspace(mode);
                    }
                }
            });
        });
        let zone_left = tab_area.right() + 8.0;
        let mut right_left = rect.right() - if wide { 420.0 } else { 312.0 };
        // Wide windows have free space beside the tabs for a labelled button; otherwise use a compact one.
        let roomy = right_left - zone_left >= 120.0;
        let agent_hint = "Connect AI agents: Claude Code, Codex, Antigravity, Cursor, OpenCode, Pi";
        let mut drag_left = zone_left;
        if roomy {
            let spot = Rect::from_min_size(
                pos2(zone_left, rect.center().y - 13.0),
                vec2(92.0, 26.0),
            );
            if ui
                .put(spot, Button::new(text("AI Agents", 11.0, ACCENT)).fill(TINT))
                .on_hover_text(agent_hint)
                .clicked()
            {
                self.open_agent_dialog();
            }
            drag_left = spot.right() + 6.0;
        } else {
            right_left -= 32.0;
        }
        if right_left > drag_left + 12.0 {
            let drag_rect = Rect::from_min_max(
                pos2(drag_left, rect.top() + 5.0),
                pos2(right_left, rect.bottom() - 5.0),
            );
            let drag = ui.interact(drag_rect, Id::new("window_drag"), Sense::click_and_drag());
            if drag.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if drag.double_clicked() {
                toggle_maximize(&ctx);
            }
        }
        section(
            ui,
            "chrome-right",
            Rect::from_min_max(pos2(right_left, rect.top()), rect.max),
            |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if button(ui, Icon::Close, "Close Lumaform", false).clicked() {
                        self.request_switch(&ctx, Switch::Quit);
                    }
                    if button(ui, Icon::Maximize, "Maximize or restore", false).clicked() {
                        toggle_maximize(&ctx);
                    }
                    if button(ui, Icon::Minus, "Minimize", false).clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                    divider(ui, 19.0);
                    ui.add_space(4.0);
                    let label = if self.export_job.is_some() {
                        "Rendering"
                    } else {
                        "Export"
                    };
                    if action(ui, Icon::Export, label, true).clicked() {
                        self.choose_export();
                    }
                    if ui
                        .add(
                            Button::new(text("?", 11.5, SECONDARY))
                                .fill(FIELD)
                                .min_size(vec2(24.0, 26.0)),
                        )
                        .on_hover_text("Shortcuts & Quick Guide (F1)")
                        .clicked()
                    {
                        self.ux.open_shortcuts();
                    }
                    if !roomy
                        && ui
                            .add(
                                Button::new(text("AI", 11.0, ACCENT))
                                    .fill(TINT)
                                    .min_size(vec2(28.0, 26.0)),
                            )
                            .on_hover_text(agent_hint)
                            .clicked()
                    {
                        self.open_agent_dialog();
                    }
                    if wide {
                        if ui
                            .add(
                                Button::new(text("Templates", 11.0, TEXT))
                                    .fill(FIELD)
                                    .min_size(vec2(64.0, 26.0)),
                            )
                            .on_hover_text("Starter projects & social aspect-ratio presets")
                            .clicked()
                        {
                            self.ux.open_templates();
                        }
                        if ui
                            .add(
                                Button::new(text("⌘K", 11.0, ACCENT))
                                    .fill(TINT)
                                    .min_size(vec2(34.0, 26.0)),
                            )
                            .on_hover_text("Command Palette — search any tool or action (Ctrl+K)")
                            .clicked()
                        {
                            self.ux.open_palette();
                        }
                        ui.add_space(2.0);
                    }
                    if rect.width() >= 920.0 {
                        if ui
                            .add_enabled_ui(!self.future.is_empty(), |ui| {
                                button(ui, Icon::Redo, "Redo  Ctrl+Shift+Z", false)
                            })
                            .inner
                            .clicked()
                        {
                            self.redo();
                        }
                        if ui
                            .add_enabled_ui(!self.history.is_empty(), |ui| {
                                button(ui, Icon::Undo, "Undo  Ctrl+Z", false)
                            })
                            .inner
                            .clicked()
                        {
                            self.undo();
                        }
                    }
                });
            },
        );
    }

    fn workspace(&mut self, ui: &mut Ui) {
        let (full, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let seam = 4.0;
        let max_top = (full.height() - 180.0).max(260.0);
        let min_top = (full.height() * 0.36).clamp(240.0, max_top);
        let top = (full.height() * (1.0 - self.timeline_ratio)).clamp(min_top, max_top);

        let default_left = (full.width() * 0.185).clamp(210.0, 268.0);
        let default_right = (full.width() * 0.215).clamp(250.0, 312.0);
        let max_side = ((full.width() - 360.0) * 0.5).max(190.0);
        let left_width = self
            .left_panel_width
            .unwrap_or(default_left)
            .clamp(190.0, max_side.min(420.0));
        let right_width = self
            .right_panel_width
            .unwrap_or(default_right)
            .clamp(220.0, max_side.min(440.0));

        let left = Rect::from_min_size(full.min, vec2(left_width, top));
        let right = Rect::from_min_size(
            pos2(full.right() - right_width, full.top()),
            vec2(right_width, top),
        );
        let center = Rect::from_min_max(
            pos2(left.right() + seam, full.top()),
            pos2(right.left() - seam, full.top() + top),
        );
        let bottom = Rect::from_min_max(pos2(full.left(), full.top() + top + seam), full.max);

        // Interactive draggable panel splitters (double-click to reset)
        let left_split = Rect::from_min_max(pos2(left.right(), full.top()), pos2(center.left(), left.bottom()));
        let left_resp = ui
            .interact(left_split, Id::new("split_left"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
            .on_hover_text("Drag to resize Media panel · Double-click to reset");
        if left_resp.dragged() {
            self.left_panel_width = Some((left_width + left_resp.drag_delta().x).clamp(190.0, max_side.min(420.0)));
        }
        if left_resp.double_clicked() {
            self.left_panel_width = None;
        }

        let right_split = Rect::from_min_max(pos2(center.right(), full.top()), pos2(right.left(), right.bottom()));
        let right_resp = ui
            .interact(right_split, Id::new("split_right"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
            .on_hover_text("Drag to resize Inspector panel · Double-click to reset");
        if right_resp.dragged() {
            self.right_panel_width = Some((right_width - right_resp.drag_delta().x).clamp(220.0, max_side.min(440.0)));
        }
        if right_resp.double_clicked() {
            self.right_panel_width = None;
        }

        let h_split = Rect::from_min_max(pos2(full.left(), left.bottom()), pos2(full.right(), bottom.top()));
        let h_resp = ui
            .interact(h_split, Id::new("split_timeline"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::ResizeVertical)
            .on_hover_text("Drag to resize Timeline height · Double-click to reset");
        if h_resp.dragged() && full.height() > 1.0 {
            let new_top = (top + h_resp.drag_delta().y).clamp(min_top, max_top);
            self.timeline_ratio = (1.0 - new_top / full.height()).clamp(0.18, 0.62);
        }
        if h_resp.double_clicked() {
            self.timeline_ratio = 0.35;
        }

        ui.painter().rect_filled(left, 0, PANEL);
        ui.painter().rect_filled(right, 0, PANEL);
        ui.painter().rect_filled(center, 0, ROOT);
        for (split_rect, active) in [
            (left_split, left_resp.hovered() || left_resp.dragged()),
            (right_split, right_resp.hovered() || right_resp.dragged()),
            (h_split, h_resp.hovered() || h_resp.dragged()),
        ] {
            ui.painter().rect_filled(
                split_rect,
                0,
                if active { ACCENT.gamma_multiply(0.55) } else { Color32::from_rgb(16, 18, 24) },
            );
        }
        section(ui, "media_bin", left.shrink2(vec2(12.0, 0.0)), |ui| {
            self.media_panel(ui)
        });
        section(ui, "program_monitor", center, |ui| self.monitor(ui));
        section(ui, "properties", right.shrink2(vec2(14.0, 0.0)), |ui| {
            self.show_inspector(ui)
        });
        section(ui, "timelinePanel", bottom, |ui| {
            let selection_before = self.selected;
            let dragging_media = self.dragging_media.as_ref().map(|source| {
                let kind = match source {
                    Source::SampleAudio | Source::Audio(_) | Source::Sfx(_) => TrackKind::Audio,
                    Source::Text { .. }
                    | Source::Solid(_)
                    | Source::Shape(_)
                    | Source::Path(_)
                    | Source::Drawing(_)
                    | Source::Null
                    | Source::Adjustment => TrackKind::Graphics,
                    _ => TrackKind::Video,
                };
                let dur = self
                    .media
                    .get(source)
                    .and_then(Media::duration)
                    .unwrap_or(5.0);
                (kind, dur)
            });
            let ctx_flags = TimelineContext {
                razor_mode: self.tool == Tool::Razor,
                has_clipboard_clip: !self.copied_clip.is_empty(),
                has_clipboard_effects: self.copied_effects.is_some(),
                has_clipboard_transform: self.copied_transform.is_some(),
                dragging_transition: self.dragging_transition,
                dragging_media,
                default_transition_duration: self.default_transition_duration,
            };
            let result = self.timeline.show(
                ui,
                &mut self.project,
                &mut self.selected,
                &mut self.playhead,
                ctx_flags,
                |clip| {
                    self.thumbnails
                        .get(&clip.source)
                        .map(|texture| texture.id())
                },
                |clip| {
                    self.media
                        .get(&clip.source)
                        .and_then(Media::sound)
                        .map(|sound| sound.peaks.as_slice())
                },
                |clip| self.media.get(&clip.source).and_then(Media::duration),
            );
            if let Some(project) = result.before {
                self.remember(Snapshot {
                    project,
                    selected: selection_before,
                });
            }
            if result.changed {
                self.changed();
            }
            if result.scrubbed {
                self.set_playing(false);
                self.seek(self.playhead);
            }
            if result.split {
                self.split();
            }
            for act in result.actions {
                self.handle_timeline_action(act);
            }
        });
    }

    fn media_panel(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(
                text(
                    match self.bin {
                        Bin::Titles => "Titles",
                        Bin::Transitions => "Transitions",
                        Bin::Fx => "FX & LUTs",
                        Bin::Design => "Design",
                        Bin::Sfx => "Audio & SFX",
                        Bin::Layers => "Layers",
                        Bin::Assets => "Media",
                    },
                    15.0,
                    TEXT,
                )
                .strong(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.bin == Bin::Titles {
                    if action(ui, Icon::Plus, "Subtitles", false)
                        .on_hover_text("Import SRT or WebVTT subtitles")
                        .clicked()
                    {
                        self.choose_captions();
                    }
                } else if self.bin == Bin::Transitions {
                    ui.add(
                        egui::DragValue::new(&mut self.default_transition_duration)
                            .range(0.1..=5.0)
                            .speed(0.05)
                            .max_decimals(2)
                            .suffix(" s"),
                    )
                    .on_hover_text("Default duration for dragged transitions");
                } else {
                    let has_user_media = self
                        .media_order
                        .iter()
                        .any(|s| matches!(s, Source::File(_) | Source::Audio(_)));
                    if action(ui, Icon::Plus, "Import", !has_user_media)
                        .on_hover_text("Import video, audio, or images  Ctrl+I")
                        .clicked()
                    {
                        self.choose_import(&ctx);
                    }
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let w3 = (ui.available_width() - 2.0 * ui.spacing().item_spacing.x) / 3.0;
            for (title, bin, tip) in [
                ("Media", Bin::Assets, "Imported videos, photos & audio — drag onto timeline or click +"),
                ("Transitions", Bin::Transitions, "Cross dissolves, slides & wipes — drag onto cuts"),
                ("FX & LUTs", Bin::Fx, "Color looks, green screen, stylize & motion presets"),
            ] {
                if tab(ui, title, self.bin == bin, w3).on_hover_text(tip).clicked() {
                    self.bin = bin;
                }
            }
        });
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let w4 = (ui.available_width() - 3.0 * ui.spacing().item_spacing.x) / 4.0;
            for (title, bin, tip) in [
                ("Design", Bin::Design, "Vector shapes, stamps, color palettes & cel presets"),
                ("SFX", Bin::Sfx, "Built-in sound effects & live audio mixer"),
                ("Titles", Bin::Titles, "Animated title templates & subtitle import"),
                ("Layers", Bin::Layers, "All composition layers & track manager"),
            ] {
                if tab(ui, title, self.bin == bin, w4).on_hover_text(tip).clicked() {
                    self.bin = bin;
                }
            }
        });
        ui.add_space(5.0);
        let well_height = if matches!(self.bin, Bin::Assets | Bin::Titles) {
            66.0
        } else {
            0.0
        };
        let list_height = (ui.available_height()
            - well_height
            - if well_height > 0.0 { 12.0 } else { 6.0 })
        .max(57.0);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), list_height),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                match self.bin {
                    Bin::Assets => self.assets(ui),
                    Bin::Transitions => self.transitions_bin(ui),
                    Bin::Fx => {
                        let acts = fx_browser::show_fx_browser(
                            ui,
                            &mut self.fx_search,
                            self.selected.is_some(),
                        );
                        for act in acts {
                            self.handle_fx_action(act);
                        }
                    }
                    Bin::Design => {
                        let acts = creative_panel::show_design_library(
                            ui,
                            &mut self.design_search,
                            self.brush_color,
                        );
                        for act in acts {
                            self.handle_creative_action(act);
                        }
                    }
                    Bin::Sfx => {
                        let meter = audio::meter_level(&self.cached_voices, self.playhead);
                        let mut acts = audio_panel::show_sfx_library(ui, &mut self.sfx_search);
                        ui.add_space(4.0);
                        ui.separator();
                        acts.extend(audio_panel::show_audio_mixer(
                            ui,
                            &self.project.tracks,
                            self.selected,
                            meter,
                        ));
                        for act in acts {
                            self.handle_audio_action(act);
                        }
                    }
                    Bin::Titles => self.title_gallery(ui),
                    Bin::Layers => self.layers(ui),
                }
            },
        );
        if well_height > 0.0 {
            ui.add_space(6.0);
            self.drop_well(ui, &ctx, well_height);
        }
    }

    fn transitions_bin(&mut self, ui: &mut Ui) {
        let (search_rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 29.0), Sense::hover());
        ui.painter().rect(
            search_rect,
            5.0,
            FIELD,
            Stroke::new(1.0_f32, EDGE),
            StrokeKind::Inside,
        );
        draw_icon(
            ui.painter(),
            Icon::Search,
            pos2(search_rect.left() + 14.0, search_rect.center().y),
            12.5,
            MUTED,
        );
        ui.put(
            search_rect
                .shrink2(vec2(7.0, 0.0))
                .with_min_x(search_rect.left() + 26.0),
            egui::TextEdit::singleline(&mut self.transition_search)
                .hint_text("Search transitions")
                .font(FontId::proportional(11.5))
                .frame(false),
        );
        ui.add_space(4.0);
        label(
            ui,
            "Drag onto any cut or clip edge · Double-click to apply",
            9.8,
            MUTED,
        );
        ui.add_space(4.0);
        if ui
            .add_sized(
                [ui.available_width(), 24.0],
                Button::new(text("⇄  Apply Cross Dissolve (Shift+D)", 10.8, ACCENT)).fill(TINT),
            )
            .clicked()
        {
            self.apply_transition_smart(TransitionStyle::Dissolve);
        }
        ui.add_space(5.0);

        let query = self.transition_search.to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("transitions_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = ((ui.available_width() - 6.0) * 0.5).floor().max(64.0);
                for (category, styles) in TransitionStyle::LIBRARY {
                    let matching: Vec<TransitionStyle> = styles
                        .iter()
                        .copied()
                        .filter(|s| s.label().to_lowercase().contains(&query))
                        .collect();
                    if matching.is_empty() {
                        continue;
                    }
                    label(ui, category, 9.5, MUTED);
                    ui.add_space(2.0);
                    let mut idx = 0;
                    while idx < matching.len() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for _ in 0..2 {
                                if let Some(&style) = matching.get(idx) {
                                    self.transition_card(ui, style, width);
                                    idx += 1;
                                }
                            }
                        });
                        ui.add_space(4.0);
                    }
                    ui.add_space(3.0);
                }
            });
    }

    fn transition_card(&mut self, ui: &mut Ui, style: TransitionStyle, width: f32) {
        let preview_h = 34.0;
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, preview_h + 22.0), Sense::click_and_drag());
        let dragging_this = self.dragging_transition == Some(style);
        let p = ui.painter().with_clip_rect(rect);
        let fill = if dragging_this {
            TINT
        } else if response.hovered() {
            HOVER
        } else {
            FIELD
        };
        let border = if dragging_this || response.hovered() {
            ACCENT
        } else {
            EDGE
        };
        p.rect(rect, 5.0, fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);
        let art = Rect::from_min_max(
            rect.min + vec2(3.0, 3.0),
            pos2(rect.right() - 3.0, rect.top() + preview_h),
        );
        paint_transition_preview(&p, art, style);
        p.text(
            pos2(rect.center().x, art.bottom() + 10.5),
            Align2::CENTER_CENTER,
            ellipsis(style.short_label(), 13),
            FontId::proportional(10.2),
            TEXT,
        );

        let response = response
            .on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text(format!(
                "{}\nDrag onto any cut or clip edge on the timeline\nDouble-click to apply · Right-click for options",
                style.label()
            ));
        if response.drag_started_by(egui::PointerButton::Primary) {
            self.dragging_transition = Some(style);
        }
        if response.double_clicked() {
            self.apply_transition_smart(style);
        }
        let dur = self.default_transition_duration;
        response.context_menu(|ui| {
            ui.set_min_width(195.0);
            label(ui, style.label().to_uppercase(), 9.5, ACCENT);
            if ui.button("Apply to Cut / Clip In").clicked() {
                self.apply_transition_smart(style);
                ui.close_menu();
            }
            if let Some(id) = self.selected {
                if ui.button("Apply to Selected Clip Out").clicked() {
                    self.apply_transition(id, false, style, dur);
                    ui.close_menu();
                }
                if ui.button("Apply to Both In & Out").clicked() {
                    self.apply_transition(id, true, style, dur);
                    self.apply_transition(id, false, style, dur);
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button("Apply to All Cuts on Track").clicked() {
                self.apply_transition_all_cuts(style);
                ui.close_menu();
            }
        });
    }

    fn assets(&mut self, ui: &mut Ui) {
        let (search_rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 31.0), Sense::hover());
        ui.painter().rect(
            search_rect,
            5.0,
            FIELD,
            Stroke::new(1.0_f32, EDGE),
            StrokeKind::Inside,
        );
        draw_icon(
            ui.painter(),
            Icon::Search,
            pos2(search_rect.left() + 14.0, search_rect.center().y),
            13.0,
            MUTED,
        );
        ui.put(
            search_rect
                .shrink2(vec2(7.0, 0.0))
                .with_min_x(search_rect.left() + 26.0),
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Search assets")
                .font(FontId::proportional(12.0))
                .frame(false),
        );
        ui.add_space(8.0);
        let search = self.search.to_lowercase();
        let assets: Vec<_> = self
            .media_order
            .iter()
            .filter(|source| media::source_name(source).to_lowercase().contains(&search))
            .cloned()
            .collect();
        let title_asset = "text layer".contains(&search);
        ui.horizontal(|ui| {
            label(ui, "PROJECT ASSETS", 10.0, MUTED);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                mono(ui, format!("{:02}", assets.len()), 10.0, MUTED);
            });
        });
        ui.add_space(1.0);
        egui::ScrollArea::vertical()
            .id_salt("assets_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = ((ui.available_width() - 8.0) * 0.5).floor();
                let mut index = 0;
                let count = assets.len() + usize::from(title_asset);
                if count == 0 {
                    label(ui, "No matching assets", 12.0, MUTED);
                }
                while index < count {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for _ in 0..2 {
                            if index < count {
                                self.asset_card(ui, assets.get(index), width);
                                index += 1;
                            }
                        }
                    });
                    ui.add_space(2.0);
                }
            });
    }

    fn asset_card(&mut self, ui: &mut Ui, source: Option<&Source>, width: f32) {
        let title = source
            .map(media::source_name)
            .unwrap_or_else(|| "Text Layer".into());
        let thumbnail_height = width * 0.61;
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, thumbnail_height + 41.0), Sense::click_and_drag());
        let selected = source.is_some() && self.asset_focus.as_ref() == source;
        let p = ui.painter().with_clip_rect(rect);
        let fill = if response.hovered() || selected {
            HOVER
        } else {
            FIELD
        };
        p.rect(
            rect,
            6.0,
            fill,
            Stroke::new(1.0_f32, if selected { ACCENT } else { EDGE }),
            StrokeKind::Inside,
        );
        let art = Rect::from_min_max(
            rect.min + vec2(2.0, 2.0),
            pos2(rect.right() - 2.0, rect.top() + thumbnail_height),
        );
        let media = source.and_then(|source| self.media.get(source));
        let (tag, icon, hue) = match media.map(Media::label) {
            Some("VIDEO") => ("VIDEO", Icon::Film, ACCENT),
            Some("IMAGE") => ("IMAGE", Icon::Image, ACCENT),
            Some("AUDIO") => ("AUDIO", Icon::Sound, PURPLE),
            _ => ("GRAPHIC", Icon::Text, PURPLE),
        };
        if let Some(texture) = source.and_then(|source| self.thumbnails.get(source)) {
            let dimensions = texture.size_vec2();
            let aspect = art.aspect_ratio() / (dimensions.x / dimensions.y);
            let uv = if aspect < 1.0 {
                Rect::from_center_size(pos2(0.5, 0.5), vec2(aspect, 1.0))
            } else {
                Rect::from_center_size(pos2(0.5, 0.5), vec2(1.0, 1.0 / aspect))
            };
            p.image(texture.id(), art, uv, Color32::WHITE);
        } else if let Some(sound) = media.and_then(Media::sound) {
            p.rect_filled(art, 4.0, Color32::from_rgb(32, 27, 50));
            let bars = (art.width() as usize / 3).max(1);
            for i in 0..bars {
                let start = i * sound.peaks.len() / bars;
                let end = ((i + 1) * sound.peaks.len() / bars)
                    .max(start + 1)
                    .min(sound.peaks.len());
                let amplitude = sound
                    .peaks
                    .get(start..end)
                    .unwrap_or_default()
                    .iter()
                    .copied()
                    .fold(0.0_f32, f32::max);
                let x = art.left() + (i as f32 + 0.5) * art.width() / bars as f32;
                let half = 2.0 + amplitude * art.height() * 0.24;
                p.vline(
                    x,
                    art.center().y - half..=art.center().y + half,
                    Stroke::new(1.25_f32, PURPLE.gamma_multiply(0.82)),
                );
            }
        } else {
            p.rect_filled(art, 4.0, Color32::from_rgb(35, 30, 51));
            p.rect_stroke(
                art.shrink(11.0),
                2.0,
                Stroke::new(1.0_f32, Color32::from_rgb(69, 58, 98)),
                StrokeKind::Inside,
            );
            p.text(
                art.center(),
                Align2::CENTER_CENTER,
                "Aa",
                FontId::proportional(24.0),
                PURPLE,
            );
        }
        p.text(
            pos2(rect.left() + 7.0, art.bottom() + 6.0),
            Align2::LEFT_TOP,
            ellipsis(&title, (width / 6.3) as usize),
            FontId::proportional(11.4),
            TEXT,
        );
        let tag_y = rect.bottom() - 11.0;
        draw_icon(&p, icon, pos2(rect.left() + 12.0, tag_y), 9.5, hue);
        p.text(
            pos2(rect.left() + 21.0, tag_y),
            Align2::LEFT_CENTER,
            tag,
            FontId::proportional(8.5),
            MUTED,
        );
        if let Some(dur) = media.and_then(Media::duration) {
            let total_s = dur.round() as u32;
            let dur_label = if total_s >= 3600 {
                format!("{}:{:02}:{:02}", total_s / 3600, (total_s / 60) % 60, total_s % 60)
            } else {
                format!("{}:{:02}", total_s / 60, total_s % 60)
            };
            p.text(
                pos2(rect.right() - 6.0, tag_y),
                Align2::RIGHT_CENTER,
                dur_label,
                FontId::monospace(8.5),
                SECONDARY,
            );
        }
        // Subtle hover "+" quick-add button in the top-right corner of the thumbnail
        let plus_rect = Rect::from_min_size(pos2(art.right() - 22.0, art.top() + 4.0), vec2(18.0, 18.0));
        let hover_pos = ui.input(|i| i.pointer.hover_pos());
        let card_hovered = response.hovered() || hover_pos.is_some_and(|hp| rect.contains(hp));
        let plus_hovered = hover_pos.is_some_and(|hp| plus_rect.contains(hp));
        if card_hovered {
            p.rect(
                plus_rect,
                4.0,
                if plus_hovered {
                    ACCENT
                } else {
                    Color32::from_rgba_unmultiplied(16, 19, 26, 210)
                },
                Stroke::new(1.0_f32, ACCENT),
                StrokeKind::Inside,
            );
            p.text(
                plus_rect.center(),
                Align2::CENTER_CENTER,
                "+",
                FontId::proportional(13.0),
                if plus_hovered { ROOT } else { Color32::WHITE },
            );
        }
        if let Some(source) = source {
            let source = source.clone();
            if response.drag_started() {
                self.asset_focus = Some(source.clone());
                self.dragging_media = Some(source.clone());
            }
            if response.clicked() {
                self.asset_focus = Some(source.clone());
                if plus_hovered {
                    self.new_clip(source.clone());
                }
            }
            if response.double_clicked() {
                self.new_clip(source.clone());
            }
            response.context_menu(|ui| {
                if ui.button("Add at playhead").clicked() {
                    ui.close_menu();
                    self.new_clip(source.clone());
                }
                if ui.button("Add at composition start").clicked() {
                    ui.close_menu();
                    self.seek(0.0);
                    self.new_clip(source.clone());
                }
                if matches!(source, Source::File(_) | Source::Audio(_)) {
                    ui.separator();
                    if ui.button("Remove from Media Bin").clicked() {
                        ui.close_menu();
                        self.media_order.retain(|s| s != &source);
                        self.thumbnails.remove(&source);
                        if self.asset_focus.as_ref() == Some(&source) {
                            self.asset_focus = None;
                        }
                    }
                }
            });
            response.on_hover_text(format!(
                "{title}\nDrag onto timeline · Click + or double-click to add at playhead"
            ));
        } else {
            if response.clicked() {
                self.new_clip(Source::Text {
                    text: "New text".into(),
                    color: [248, 249, 255, 255],
                });
            }
            response.on_hover_text("Click to add a text layer at the playhead");
        }
    }

    fn layers(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            label(ui, "COMPOSITION LAYERS", 10.0, MUTED);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button(text("+ Add", 11.0, ACCENT), |ui| {
                    if ui.button("Text layer").clicked() {
                        ui.close_menu();
                        self.new_clip(Source::Text {
                            text: "New text".into(),
                            color: [248, 249, 255, 255],
                        });
                    }
                    if ui.button("Color matte").clicked() {
                        ui.close_menu();
                        self.new_clip(Source::Solid([78, 110, 133, 255]));
                    }
                    ui.menu_button("Vector Shapes (Illustrator)", |ui| {
                        for kind in ShapeKind::ALL {
                            if ui.button(kind.title()).clicked() {
                                ui.close_menu();
                                self.new_clip(Source::Shape(Shape::new(kind)));
                            }
                        }
                    });
                    if ui.button("Bezier Path (Illustrator)").clicked() {
                        ui.close_menu();
                        self.insert_vector_path(VectorPath::default(), "Vector Path");
                        self.tool = Tool::DirectSelect;
                    }
                    if ui.button("Cel Animation (Animate)").clicked() {
                        ui.close_menu();
                        self.insert_special_layer(Source::Drawing(DrawingLayer::new()), "Cel Animation");
                        self.tool = Tool::Brush;
                        self.onion_skin.enabled = true;
                    }
                    if ui.button("Null Object (AE)").clicked() {
                        ui.close_menu();
                        self.insert_special_layer(Source::Null, "Null 1");
                    }
                    if ui.button("Adjustment Layer (AE)").clicked() {
                        ui.close_menu();
                        self.insert_special_layer(Source::Adjustment, "Adjustment Layer");
                        self.inspector = Inspector::Effects;
                    }
                    ui.separator();
                    for (title, track) in [
                        ("Video track", TrackKind::Video),
                        ("Graphics track", TrackKind::Graphics),
                        ("Audio track", TrackKind::Audio),
                    ] {
                        if ui.button(title).clicked() {
                            ui.close_menu();
                            self.add_track(track);
                        }
                    }
                });
            });
        });
        egui::ScrollArea::vertical()
            .id_salt("layers_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut choose = None;
                let mut layer_action: Option<TimelineAction> = None;
                let mut toggle_enable: Option<u64> = None;
                for track in &self.project.tracks {
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(16.0, 17.0), Sense::hover());
                        draw_icon(
                            ui.painter(),
                            track_icon(track.kind),
                            icon_rect.center(),
                            12.0,
                            MUTED,
                        );
                        label(ui, &track.name, 11.0, SECONDARY);
                    });
                    for clip in &track.clips {
                        let current = self.selected == Some(clip.id);
                        let prefix = if !clip.enabled {
                            "⊘ "
                        } else if clip.parent_id.is_some() {
                            "↳ "
                        } else {
                            ""
                        };
                        let button = Button::new(text(
                            ellipsis(&format!("{prefix}{}", clip.name), 22),
                            11.5,
                            if current {
                                ACCENT
                            } else if clip.enabled {
                                TEXT
                            } else {
                                MUTED
                            },
                        ))
                        .fill(if current { TINT } else { FIELD });
                        let resp = ui.add_sized([ui.available_width(), 27.0], button);
                        if resp.clicked() {
                            choose = Some((clip.id, clip.start));
                        }
                        let cid = clip.id;
                        let is_enabled = clip.enabled;
                        let is_shape = matches!(clip.source, Source::Shape(_));
                        resp.context_menu(|ui| {
                            if ui.button("Select & Jump to Start").clicked() {
                                choose = Some((cid, clip.start));
                                ui.close_menu();
                            }
                            if ui.button("Duplicate   Ctrl+D").clicked() {
                                layer_action = Some(TimelineAction::DuplicateClip(cid));
                                ui.close_menu();
                            }
                            if ui
                                .button(if is_enabled { "Disable Layer" } else { "Enable Layer" })
                                .clicked()
                            {
                                toggle_enable = Some(cid);
                                ui.close_menu();
                            }
                            if is_shape && ui.button("Convert to Editable Path").clicked() {
                                layer_action = Some(TimelineAction::ConvertShapeToPath(cid));
                                ui.close_menu();
                            }
                            ui.menu_button("Arrange", |ui| {
                                for (lbl, order) in [
                                    ("Bring to Front", ZOrder::BringToFront),
                                    ("Bring Forward", ZOrder::BringForward),
                                    ("Send Backward", ZOrder::SendBackward),
                                    ("Send to Back", ZOrder::SendToBack),
                                ] {
                                    if ui.button(lbl).clicked() {
                                        layer_action = Some(TimelineAction::ArrangeClip(cid, order));
                                        ui.close_menu();
                                    }
                                }
                            });
                            ui.separator();
                            if ui.button("Delete   Del").clicked() {
                                layer_action = Some(TimelineAction::DeleteClip(cid));
                                ui.close_menu();
                            }
                            if ui.button("Ripple Delete   Shift+Del").clicked() {
                                layer_action = Some(TimelineAction::RippleDeleteClip(cid));
                                ui.close_menu();
                            }
                        });
                    }
                }
                if let Some((id, time)) = choose {
                    self.selected = Some(id);
                    self.set_playing(false);
                    self.seek(time);
                }
                if let Some(cid) = toggle_enable {
                    self.toggle_clip_enabled(cid);
                }
                if let Some(act) = layer_action {
                    self.handle_timeline_action(act);
                }
            });
    }

    fn drop_well(&mut self, ui: &mut Ui, ctx: &Context, height: f32) {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), height.max(1.0)), Sense::click());
        let over = ctx.input(|input| !input.raw.hovered_files.is_empty()) || response.hovered();
        ui.painter().rect(
            rect,
            6.0,
            if over {
                TINT
            } else {
                Color32::from_rgb(21, 23, 29)
            },
            Stroke::new(1.0_f32, if over { ACCENT } else { EDGE }),
            StrokeKind::Inside,
        );
        draw_icon(
            ui.painter(),
            Icon::Upload,
            pos2(rect.center().x, rect.top() + 17.0),
            15.0,
            if over { ACCENT } else { MUTED },
        );
        ui.painter().text(
            pos2(rect.center().x, rect.top() + 38.0),
            Align2::CENTER_CENTER,
            "Drop media here",
            FontId::proportional(12.0),
            SECONDARY,
        );
        ui.painter().text(
            pos2(rect.center().x, rect.top() + 55.0),
            Align2::CENTER_CENTER,
            if self.bin == Bin::Titles {
                "SubRip .srt or WebVTT .vtt"
            } else {
                "MP4, MOV, MKV, WebM, AVI, Audio, Images"
            },
            FontId::proportional(9.5),
            MUTED,
        );
        if response.clicked() {
            if self.bin == Bin::Titles {
                self.choose_captions();
            } else {
                self.choose_import(ctx);
            }
        }
    }

    fn handle_timeline_action(&mut self, action: TimelineAction) {
        match action {
            TimelineAction::SplitSelected => self.split(),
            TimelineAction::SplitClipAt(id, time) => {
                let snapshot = self.snapshot();
                if let Some(new_id) = self.project.split_clip(id, time) {
                    self.selected = Some(new_id);
                    self.commit(snapshot);
                    self.status("Sliced clip with Razor tool");
                }
            }
            TimelineAction::DeleteClip(id) => {
                if id != 0 {
                    self.selected = Some(id);
                }
                self.delete_clip();
            }
            TimelineAction::RippleDeleteClip(id) => {
                if id != 0 {
                    self.selected = Some(id);
                }
                self.ripple_delete_clip();
            }
            TimelineAction::DuplicateClip(id) => {
                if id != 0 {
                    self.selected = Some(id);
                }
                self.duplicate_clip();
            }
            TimelineAction::CopyClip(id) => {
                self.selected = Some(id);
                self.copy_clip();
            }
            TimelineAction::CutClip(id) => {
                self.selected = Some(id);
                self.cut_clip();
            }
            TimelineAction::PasteAt(time) => self.paste_clip_at(time),
            TimelineAction::CopyEffects(id) => {
                if let Some(c) = self.project.clip(id) {
                    self.copied_effects = Some((c.effects, c.layer_effects));
                    self.status("Copied clip effects");
                }
            }
            TimelineAction::PasteEffects(id) => {
                if let Some((fx, lfx)) = self.copied_effects {
                    let snap = self.snapshot();
                    if let Some(c) = self.project.clip_mut(id) {
                        c.effects = fx;
                        c.layer_effects = lfx;
                        self.commit(snap);
                        self.status("Pasted clip effects");
                    }
                }
            }
            TimelineAction::CopyTransform(id) => {
                if let Some(c) = self.project.clip(id) {
                    let local = (self.playhead - c.start).clamp(0.0, c.duration);
                    self.copied_transform = Some(c.transform_at(local));
                    self.status("Copied clip transform");
                }
            }
            TimelineAction::PasteTransform(id) => {
                if let Some(t) = self.copied_transform {
                    let snap = self.snapshot();
                    let playhead = self.playhead;
                    if let Some(c) = self.project.clip_mut(id) {
                        let local = (playhead - c.start).clamp(0.0, c.duration);
                        c.transform = t;
                        if !c.keyframes.is_empty() {
                            c.set_keyframe(local);
                        }
                        self.commit(snap);
                        self.status("Pasted clip transform");
                    }
                }
            }
            TimelineAction::AddMarker(time) => self.add_marker_at(time),
            TimelineAction::SetWorkIn(time) => self.set_work_in(time),
            TimelineAction::SetWorkOut(time) => self.set_work_out(time),
            TimelineAction::ClearWorkArea => self.clear_work_area(),
            TimelineAction::TrimCompToClips => self.trim_comp_to_clips(),
            TimelineAction::AddTrack(kind) => self.add_track(kind),
            TimelineAction::AddLayerAt(kind, time) => {
                self.seek(time);
                match kind {
                    NewLayerKind::Text => self.new_clip(Source::Text {
                        text: "New text".into(),
                        color: [248, 249, 255, 255],
                    }),
                    NewLayerKind::Shape(s) => self.new_clip(Source::Shape(Shape::new(s))),
                    NewLayerKind::VectorPath => {
                        self.insert_vector_path(VectorPath::default(), "Vector Path");
                        self.tool = Tool::DirectSelect;
                    }
                    NewLayerKind::CelDrawing => {
                        self.insert_special_layer(Source::Drawing(DrawingLayer::new()), "Cel Animation");
                        self.tool = Tool::Brush;
                        self.onion_skin.enabled = true;
                    }
                    NewLayerKind::Solid => self.new_clip(Source::Solid(self.draw_fill)),
                    NewLayerKind::Null => self.insert_special_layer(Source::Null, "Null 1"),
                    NewLayerKind::Adjustment => {
                        self.insert_special_layer(Source::Adjustment, "Adjustment Layer");
                        self.inspector = Inspector::Effects;
                    }
                }
            }
            TimelineAction::ConvertShapeToPath(id) => {
                self.selected = Some(id);
                self.convert_selected_shape_to_path();
            }
            TimelineAction::InsertCelKeyframe(id, blank) => {
                self.selected = Some(id);
                self.insert_cel_keyframe(blank);
            }
            TimelineAction::ClearCelFrame(id) => {
                self.selected = Some(id);
                self.clear_cel_frame();
            }
            TimelineAction::SetRazorTool(on) => {
                self.tool = if on { Tool::Razor } else { Tool::Select };
            }
            TimelineAction::ArrangeClip(id, order) => {
                self.selected = Some(id);
                self.arrange_selected(order);
            }
            TimelineAction::ToggleKeyAtPlayhead(id) => {
                self.selected = Some(id);
                self.toggle_keyframe_at_playhead();
            }
            TimelineAction::DropTransition {
                clip_id,
                is_entrance,
                style,
            } => {
                let dur = self.default_transition_duration;
                self.apply_transition(clip_id, is_entrance, style, dur);
                self.dragging_transition = None;
            }
            TimelineAction::ApplyTransitionAllCuts { track_index, style } => {
                let dur = self.default_transition_duration;
                let snap = self.snapshot();
                let count = self.project.apply_transition_to_all_cuts(track_index, style, dur);
                if count > 0 {
                    self.commit(snap);
                    self.status(format!(
                        "Applied {} to {count} cut{}",
                        style.label(),
                        if count == 1 { "" } else { "s" }
                    ));
                } else {
                    self.error("No touching clip cuts on this track.");
                }
            }
            TimelineAction::FocusTransitions(clip_id) => {
                self.selected = Some(clip_id);
                self.inspector = Inspector::Motion;
            }
            TimelineAction::DropMedia { track_index, time } => {
                if let Some(source) = self.dragging_media.take() {
                    self.insert_clip_at(source, track_index, time);
                }
            }
            TimelineAction::FocusClip(clip_id) => {
                self.selected = Some(clip_id);
                if let Some(clip) = self.project.clip(clip_id) {
                    let is_text = matches!(clip.source, Source::Text { .. });
                    let start = clip.start;
                    let end = clip.end();
                    self.inspector = if is_text {
                        Inspector::Text
                    } else {
                        Inspector::Clip
                    };
                    if self.playhead < start || self.playhead > end {
                        self.set_playing(false);
                        self.seek(start);
                    }
                }
            }
        }
    }

    fn monitor(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let head = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 44.0));
        let options_strip = Rect::from_min_max(
            pos2(rect.left(), head.bottom()),
            pos2(rect.right(), head.bottom() + 28.0),
        );
        let controls = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 48.0), rect.max);
        let cel_info = self.selected.and_then(|id| {
            let clip = self.project.clip(id)?;
            if let Source::Drawing(drawing) = &clip.source {
                let fps = self.project.fps.max(1) as f32;
                let cur = ((self.playhead - clip.start).max(0.0) * fps).floor() as u32;
                let total = (clip.duration * fps).ceil().max(1.0) as u32;
                Some((drawing.clone(), cur, total))
            } else {
                None
            }
        });
        let cel_strip_h = if cel_info.is_some() { 58.0 } else { 0.0 };
        let cel_strip = Rect::from_min_max(
            pos2(rect.left(), controls.top() - cel_strip_h),
            pos2(rect.right(), controls.top()),
        );
        let tool_rail_w = 38.0;
        let tool_rail = Rect::from_min_max(
            pos2(rect.left(), options_strip.bottom()),
            pos2(rect.left() + tool_rail_w, cel_strip.top()),
        );
        let display = Rect::from_min_max(
            pos2(tool_rail.right(), options_strip.bottom()),
            pos2(rect.right(), cel_strip.top()),
        );
        let p = ui.painter();
        p.rect_filled(head, 0, PANEL);
        p.rect_filled(controls, 0, PANEL);
        p.hline(rect.x_range(), head.bottom(), Stroke::new(1.0_f32, EDGE));
        p.hline(rect.x_range(), controls.top(), Stroke::new(1.0_f32, EDGE));
        if let Some((drawing, cur_frame, total_frames)) = cel_info {
            p.rect_filled(cel_strip, 0, Color32::from_rgb(20, 22, 28));
            p.hline(cel_strip.x_range(), cel_strip.top(), Stroke::new(1.0_f32, EDGE));
            let acts = section(ui, "cel_filmstrip", cel_strip.shrink2(vec2(8.0, 2.0)), |ui| {
                creative_panel::show_cel_filmstrip(ui, &drawing, cur_frame, total_frames)
            });
            for act in acts {
                self.handle_creative_action(act);
            }
        }

        self.draw_tool_rail(ui, tool_rail);
        self.draw_tool_options_strip(ui, options_strip);

        let field = display.shrink2(vec2(14.0, 13.0));
        let matte = Color32::from_rgb(12, 14, 18);
        let image_aspect = self.project.width as f32 / self.project.height as f32;
        let width = field.width().min(field.height() * image_aspect);
        let fitted = Rect::from_center_size(
            field.center() + vec2(self.pan[0], self.pan[1]),
            vec2(width, width / image_aspect) * self.preview_scale,
        );
        // Snap to physical pixels so the texture maps 1:1 and stays sharp.
        let pixels = ui.ctx().pixels_per_point();
        let snap = |value: f32| (value * pixels).round() / pixels;
        let fitted = Rect::from_min_size(
            pos2(snap(fitted.min.x), snap(fitted.min.y)),
            vec2(snap(fitted.width()), snap(fitted.height())),
        );
        self.monitor_px = [
            (fitted.width() * pixels).round().max(1.0) as u32,
            (fitted.height() * pixels).round().max(1.0) as u32,
        ];
        let painter = ui.painter().with_clip_rect(display.shrink(1.0));
        painter.rect_filled(display, 0, matte);
        let ctx = ui.ctx().clone();
        let id = self.frame_texture(&ctx).map(|texture| texture.id());
        if let Some(id) = id {
            painter.rect_stroke(
                fitted.expand(1.0),
                1.0,
                Stroke::new(1.0_f32, EDGE),
                StrokeKind::Inside,
            );
            painter.image(
                id,
                fitted,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        self.interact_and_paint_canvas(ui, &painter, display, fitted);

        section(ui, "monitor_title", head.shrink2(vec2(13.0, 0.0)), |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.label(text("Program", 14.5, TEXT).strong());
                ui.add_space(5.0);
                ui.add_sized(
                    [110.0, 23.0],
                    egui::Label::new(text(&self.project.title, 11.0, MUTED)).truncate(),
                );
            });
        });
        section(
            ui,
            "monitor_settings",
            head.shrink2(vec2(10.0, 0.0)),
            |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, Icon::Target, "Toggle safe-area guides", self.guides).clicked() {
                        self.guides = !self.guides;
                    }
                    if button(ui, Icon::Grid, "Toggle design grid (G)", self.show_grid).clicked() {
                        self.show_grid = !self.show_grid;
                    }
                    if button(
                        ui,
                        Icon::Onion,
                        "Toggle Animate onion skinning",
                        self.onion_skin.enabled,
                    )
                    .clicked()
                    {
                        self.onion_skin.enabled = !self.onion_skin.enabled;
                        self.preview_key = None;
                    }
                    ui.menu_button(
                        text(
                            if self.preview_scale == 1.0 && self.pan == [0.0, 0.0] {
                                "Fit".into()
                            } else {
                                format!("{:.0}%", self.preview_scale * 100.0)
                            },
                            11.0,
                            SECONDARY,
                        ),
                        |ui| {
                            for (label, scale) in [
                                ("Fit & Center", 1.0),
                                ("50%", 0.5),
                                ("75%", 0.75),
                                ("125%", 1.25),
                                ("150%", 1.5),
                                ("200%", 2.0),
                            ] {
                                if ui
                                    .selectable_label(self.preview_scale == scale, label)
                                    .clicked()
                                {
                                    self.preview_scale = scale;
                                    if scale == 1.0 {
                                        self.pan = [0.0, 0.0];
                                    }
                                    ui.close_menu();
                                }
                            }
                        },
                    );
                    if button(ui, Icon::Eye, "Compare with effects bypassed", self.before)
                        .clicked()
                    {
                        self.before = !self.before;
                        self.preview_key = None;
                    }
                });
            },
        );
        self.transport(ui, controls);
    }

    fn transport(&mut self, ui: &mut Ui, rect: Rect) {
        section(
            ui,
            "transport-time",
            Rect::from_min_size(
                rect.min + vec2(14.0, 0.0),
                vec2(
                    if rect.width() > 565.0 { 193.0 } else { 106.0 },
                    rect.height(),
                ),
            ),
            |ui| {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    mono(ui, timecode(self.playhead, self.project.fps), 13.5, ACCENT);
                    if rect.width() > 565.0 {
                        mono(
                            ui,
                            format!("/ {}", timecode(self.project.duration, self.project.fps)),
                            10.5,
                            MUTED,
                        );
                    }
                });
            },
        );
        let slim = rect.width() < 600.0;
        let controls = Rect::from_center_size(
            rect.center(),
            vec2(if slim { 101.0 } else { 198.0 }, rect.height()),
        );
        section(ui, "transport_buttons", controls, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if !slim && button(ui, Icon::Back, "Go to start  Home", false).clicked() {
                    self.set_playing(false);
                    self.seek(0.0);
                }
                if button(ui, Icon::StepBack, "Previous frame  Left arrow", false).clicked() {
                    self.step(-1.0);
                }
                if button(
                    ui,
                    if self.playing {
                        Icon::Pause
                    } else {
                        Icon::Play
                    },
                    "Play or pause  Space",
                    true,
                )
                .clicked()
                {
                    self.set_playing(!self.playing);
                }
                if button(ui, Icon::StepNext, "Next frame  Right arrow", false).clicked() {
                    self.step(1.0);
                }
                if !slim && button(ui, Icon::Next, "Go to end  End", false).clicked() {
                    self.set_playing(false);
                    self.seek(self.project.duration);
                }
                if !slim && button(ui, Icon::Loop, "Loop playback", self.looping).clicked() {
                    self.looping = !self.looping;
                }
            });
        });
        section(
            ui,
            "transport_quality",
            Rect::from_min_max(
                pos2(rect.right() - 236.0, rect.top()),
                rect.max - vec2(12.0, 0.0),
            ),
            |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = if self.quality < 700 {
                        "Draft"
                    } else if self.quality > 1000 {
                        "Full"
                    } else {
                        "Auto"
                    };
                    ui.menu_button(text(label, 11.0, SECONDARY), |ui| {
                        // Always reachable: the transport Loop button hides in narrow windows.
                        ui.checkbox(&mut self.looping, "Loop playback");
                        ui.separator();
                        for (label, quality) in [("Draft", 480), ("Auto", super::AUTO_QUALITY), ("Full", 2048)] {
                            if ui
                                .selectable_label(self.quality == quality, label)
                                .clicked()
                            {
                                self.quality = quality;
                                ui.close_menu();
                            }
                        }
                    });
                    if rect.width() > 540.0 {
                        let level = if self.playing {
                            audio::meter_level(&self.cached_voices, self.playhead)
                        } else {
                            let s = audio::meter_level(&self.cached_voices, self.playhead);
                            [s[0] * 0.45, s[1] * 0.45]
                        };
                        audio_panel::show_mini_vu_meter(ui, level);
                    }
                    if rect.width() > 420.0 {
                        mono(
                            ui,
                            format!("{} × {}", self.project.width, self.project.height),
                            11.0,
                            MUTED,
                        );
                    }
                });
            },
        );
    }

    fn footer(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        ui.allocate_exact_size(vec2(rect.width(), 25.0), Sense::hover());
        ui.painter()
            .hline(rect.x_range(), rect.top(), Stroke::new(1.0_f32, EDGE));
        section(ui, "footer_status", rect, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(8.0, 15.0), Sense::hover());
                ui.painter().circle_filled(
                    dot.center(),
                    2.6,
                    if self.status.1 {
                        Color32::from_rgb(248, 161, 120)
                    } else {
                        ACCENT
                    },
                );
                let width = (rect.width() - 315.0).max(120.0);
                let color = if self.status.1 {
                    Color32::from_rgb(248, 178, 142)
                } else {
                    MUTED
                };
                ui.add_sized(
                    [width, 25.0],
                    egui::Label::new(text(&self.status.0, 10.5, color))
                        .truncate()
                        .halign(Align::Min),
                )
                .on_hover_text(&self.status.0);
            });
        });
        section(
            ui,
            "footer_right",
            Rect::from_min_max(pos2(rect.right() - 307.0, rect.top()), rect.max),
            |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(job) = &self.export_job {
                        if ui.button(text("Cancel", 10.0, SECONDARY)).clicked() {
                            job.cancelled.store(true, Ordering::Relaxed);
                        }
                        ui.add(
                            egui::ProgressBar::new(job.progress)
                                .desired_width(120.0)
                                .fill(ACCENT)
                                .show_percentage(),
                        );
                    } else if let Some(job) = &self.import_job {
                        ui.spinner();
                        label(
                            ui,
                            format!("Importing {}/{}…", job.loaded + job.failures.len(), job.count),
                            10.2,
                            ACCENT,
                        );
                    } else {
                        label(
                            ui,
                            "Ctrl+K Commands  ·  Right-click anywhere  ·  Shift+D Cross Dissolve  ·  F1 Help",
                            10.2,
                            MUTED,
                        );
                        divider(ui, 12.0);
                        mono(ui, format!("{} FPS", self.project.fps), 10.0, MUTED);
                    }
                });
            },
        );
    }

    fn dialogs(&mut self, ctx: &Context) {
        self.agent_dialog_ui(ctx);
        if let Some(choice) = self.switch {
            egui::Modal::new(Id::new("switch_project")).show(ctx, |ui| {
                ui.set_width(346.0);
                ui.label(text("Save project before continuing?", 17.0, TEXT).strong());
                if self.export_job.is_some() && matches!(choice, Switch::Quit) {
                    label(
                        ui,
                        "An export is in progress. You can cancel it in the status bar.",
                        12.0,
                        SECONDARY,
                    );
                    if ui.button("Keep editing").clicked() {
                        self.switch = None;
                    }
                } else {
                    label(
                        ui,
                        format!("{} has unsaved edits.", self.project.title),
                        12.0,
                        SECONDARY,
                    );
                    ui.add_space(9.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            self.switch = None;
                        }
                        if ui.button("Discard edits").clicked() {
                            self.switch = None;
                            self.switch_project(ctx, choice);
                        }
                        if ui.button(text("Save and continue", 12.0, ACCENT)).clicked()
                            && self.save(false)
                        {
                            self.switch = None;
                            self.switch_project(ctx, choice);
                        }
                    });
                }
            });
        }
        if self.export_dialog {
            egui::Modal::new(Id::new("export_composition")).show(ctx, |ui| {
                ui.set_width(353.0);
                ui.label(text("Export composition", 18.0, TEXT).strong());
                ui.add_space(4.0);
                label(ui, &self.project.title, 12.0, SECONDARY);
                for format in [
                    Format::Mp4,
                    Format::Avi,
                    Format::Gif,
                    Format::Png,
                    Format::Jpeg,
                    Format::Srt,
                ] {
                    let enabled = format != Format::Srt || captions::has_captions(&self.project);
                    ui.add_enabled_ui(enabled, |ui| {
                        ui.radio_value(
                            &mut self.format,
                            format,
                            format!("{}   .{}", format.title(), format.extension()),
                        )
                    })
                    .inner
                    .on_disabled_hover_text("Add or import a caption first");
                }
                ui.add_space(6.0);
                let detail = match self.format {
                    Format::Mp4 => format!(
                        "{} × {}  ·  {} fps  ·  {:.1} s  ·  H.264 + AAC",
                        self.project.width,
                        self.project.height,
                        self.project.fps,
                        self.project.duration
                    ),
                    Format::Avi => format!(
                        "{} × {}  ·  {} fps  ·  {:.1} s",
                        self.project.width,
                        self.project.height,
                        self.project.fps,
                        self.project.duration
                    ),
                    Format::Gif => {
                        let [width, height] =
                            deliver::fit_dimensions([self.project.width, self.project.height], 640);
                        format!(
                            "{width} × {height}  ·  {} fps  ·  looping animation",
                            self.project.fps.min(15)
                        )
                    }
                    Format::Png | Format::Jpeg => format!(
                        "{} × {}  ·  frame {}",
                        self.project.width,
                        self.project.height,
                        timecode(self.playhead, self.project.fps)
                    ),
                    Format::Srt => "Timing and text from visible caption tracks".into(),
                };
                mono(ui, detail, 11.0, MUTED);
                ui.add_space(9.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.export_dialog = false;
                    }
                    if action(ui, Icon::Export, "Choose file", true).clicked() {
                        self.start_export(ctx);
                    }
                });
            });
        }
        if let Some(mut settings) = self.settings.take() {
            let mut keep = true;
            egui::Modal::new(Id::new("composition_settings")).show(ctx, |ui| {
                ui.set_width(350.0);
                ui.label(text("Project settings", 18.0, TEXT).strong());
                ui.add_space(8.0);
                egui::Grid::new("composition_settings_controls")
                    .num_columns(2)
                    .spacing(vec2(14.0, 7.0))
                    .show(ui, |ui| {
                        label(ui, "Name", 12.0, SECONDARY);
                        ui.add(
                            egui::TextEdit::singleline(&mut settings.title)
                                .desired_width(215.0)
                                .char_limit(128),
                        );
                        ui.end_row();
                        label(ui, "Frame size", 12.0, SECONDARY);
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut settings.width).range(16..=4096));
                            label(ui, "×", 12.0, MUTED);
                            ui.add(egui::DragValue::new(&mut settings.height).range(16..=4096));
                        });
                        ui.end_row();
                        label(ui, "Frame rate", 12.0, SECONDARY);
                        ui.add(
                            egui::DragValue::new(&mut settings.fps)
                                .range(1..=60)
                                .suffix(" fps"),
                        );
                        ui.end_row();
                        label(ui, "Duration", 12.0, SECONDARY);
                        ui.add(
                            egui::DragValue::new(&mut settings.duration)
                                .range(0.1..=MAX_DURATION)
                                .speed(0.15)
                                .suffix(" s"),
                        );
                        ui.end_row();
                    });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                    if ui.button(text("Apply changes", 12.0, ACCENT)).clicked() {
                        let snapshot = self.snapshot();
                        let title = settings.title.trim();
                        self.project.title = if title.is_empty() {
                            "Untitled Project".into()
                        } else {
                            title.into()
                        };
                        self.project.width = settings.width;
                        self.project.height = settings.height;
                        self.project.duration = settings.duration.max(1.0 / settings.fps as f32);
                        self.project.fps = settings.fps;
                        self.seek(self.playhead);
                        self.commit(snapshot);
                        keep = false;
                    }
                });
            });
            if keep {
                self.settings = Some(settings);
            }
        }
    }

    fn shortcuts(&mut self, ctx: &Context) {
        if self.switch.is_some() || self.export_dialog || self.settings.is_some() {
            return;
        }
        // Global Command Palette (Ctrl+K) & Shortcuts Guide (F1) work anywhere!
        let (open_palette, open_help) = ctx.input(|input| {
            (
                input.modifiers.command && input.key_pressed(Key::K),
                input.key_pressed(Key::F1),
            )
        });
        if open_palette {
            if self.ux.palette_open {
                self.ux.close_all();
            } else {
                self.ux.open_palette();
            }
            return;
        }
        if open_help {
            if self.ux.shortcuts_open {
                self.ux.close_all();
            } else {
                self.ux.open_shortcuts();
            }
            return;
        }
        if self.ux.any_open() || ctx.wants_keyboard_input() {
            return;
        }
        enum Command {
            New,
            Open,
            Save,
            SaveAs,
            Import,
            Undo,
            Redo,
            Copy,
            Cut,
            Paste,
            Duplicate,
            BringForward,
            SendBackward,
            Play,
            StepBack,
            StepNext,
            Split,
            Delete,
            RippleDelete,
            Start,
            End,
            SetTool(Tool),
            ToggleKey,
            AddMarker,
            WorkIn,
            WorkOut,
            ToggleGrid,
            CelKey(bool),
            ShuttleReverse,
            DefaultTransition,
        }
        let command = ctx.input(|input| {
            let key = |key| input.key_pressed(key);
            if input.modifiers.command {
                match () {
                    _ if key(Key::N) => Some(Command::New),
                    _ if key(Key::O) => Some(Command::Open),
                    _ if key(Key::S) && input.modifiers.shift => Some(Command::SaveAs),
                    _ if key(Key::S) => Some(Command::Save),
                    _ if key(Key::I) => Some(Command::Import),
                    _ if key(Key::Z) && input.modifiers.shift || key(Key::Y) => Some(Command::Redo),
                    _ if key(Key::Z) => Some(Command::Undo),
                    _ if key(Key::C) => Some(Command::Copy),
                    _ if key(Key::X) => Some(Command::Cut),
                    _ if key(Key::V) => Some(Command::Paste),
                    _ if key(Key::D) => Some(Command::Duplicate),
                    _ if key(Key::CloseBracket) => Some(Command::BringForward),
                    _ if key(Key::OpenBracket) => Some(Command::SendBackward),
                    _ => None,
                }
            } else {
                match () {
                    _ if key(Key::Space) => Some(Command::Play),
                    _ if key(Key::ArrowLeft) => Some(Command::StepBack),
                    _ if key(Key::ArrowRight) => Some(Command::StepNext),
                    _ if key(Key::S) => Some(Command::Split),
                    _ if key(Key::D) && input.modifiers.shift => Some(Command::DefaultTransition),
                    _ if (key(Key::Delete) || key(Key::Backspace)) && input.modifiers.shift => {
                        Some(Command::RippleDelete)
                    }
                    _ if key(Key::Delete) || key(Key::Backspace) => Some(Command::Delete),
                    _ if key(Key::Home) => Some(Command::Start),
                    _ if key(Key::End) => Some(Command::End),
                    _ if key(Key::V) => Some(Command::SetTool(Tool::Select)),
                    _ if key(Key::A) => Some(Command::SetTool(Tool::DirectSelect)),
                    _ if key(Key::C) => Some(Command::SetTool(Tool::Razor)),
                    _ if key(Key::P) => Some(Command::SetTool(Tool::Pen)),
                    _ if key(Key::B) => Some(Command::SetTool(Tool::Brush)),
                    _ if key(Key::E) => Some(Command::SetTool(Tool::Eraser)),
                    _ if key(Key::R) => Some(Command::SetTool(Tool::Rectangle)),
                    _ if key(Key::O) && input.modifiers.shift => Some(Command::WorkOut),
                    _ if key(Key::O) => Some(Command::SetTool(Tool::Ellipse)),
                    _ if key(Key::Y) => Some(Command::SetTool(Tool::Star)),
                    _ if key(Key::L) => Some(Command::SetTool(Tool::Line)),
                    _ if key(Key::T) => Some(Command::SetTool(Tool::Text)),
                    _ if key(Key::H) => Some(Command::SetTool(Tool::Hand)),
                    _ if key(Key::K) => Some(Command::ToggleKey),
                    _ if key(Key::M) => Some(Command::AddMarker),
                    _ if key(Key::I) => Some(Command::WorkIn),
                    _ if key(Key::G) => Some(Command::ToggleGrid),
                    _ if key(Key::F6) => Some(Command::CelKey(false)),
                    _ if key(Key::F7) => Some(Command::CelKey(true)),
                    _ if key(Key::J) => Some(Command::ShuttleReverse),
                    _ => None,
                }
            }
        });
        match command {
            Some(Command::New) => self.request_switch(ctx, Switch::New),
            Some(Command::Open) => self.request_switch(ctx, Switch::Open),
            Some(Command::Save) => {
                self.save(false);
            }
            Some(Command::SaveAs) => {
                self.save(true);
            }
            Some(Command::Import) => self.choose_import(ctx),
            Some(Command::Undo) => self.undo(),
            Some(Command::Redo) => self.redo(),
            Some(Command::Copy) => self.copy_clip(),
            Some(Command::Cut) => self.cut_clip(),
            Some(Command::Paste) => self.paste_clip_at(self.playhead),
            Some(Command::Duplicate) => self.duplicate_clip(),
            Some(Command::BringForward) => self.arrange_selected(ZOrder::BringForward),
            Some(Command::SendBackward) => self.arrange_selected(ZOrder::SendBackward),
            Some(Command::Play) => self.set_playing(!self.playing),
            Some(Command::StepBack) => self.step(-1.0),
            Some(Command::StepNext) => self.step(1.0),
            Some(Command::Split) => self.split(),
            Some(Command::Delete) => self.delete_clip(),
            Some(Command::RippleDelete) => self.ripple_delete_clip(),
            Some(Command::Start) => {
                self.set_playing(false);
                self.seek(0.0);
            }
            Some(Command::End) => {
                self.set_playing(false);
                self.seek(self.project.duration);
            }
            Some(Command::SetTool(tool)) => {
                self.tool = tool;
                self.status(format!("Tool: {}", tool.label()));
            }
            Some(Command::ToggleKey) => self.toggle_keyframe_at_playhead(),
            Some(Command::AddMarker) => self.add_marker_at(self.playhead),
            Some(Command::WorkIn) => self.set_work_in(self.playhead),
            Some(Command::WorkOut) => self.set_work_out(self.playhead),
            Some(Command::ToggleGrid) => self.show_grid = !self.show_grid,
            Some(Command::CelKey(blank)) => self.insert_cel_keyframe(blank),
            Some(Command::ShuttleReverse) => {
                self.shuttle_speed = if self.playing && self.shuttle_speed < 0.0 {
                    (self.shuttle_speed * 2.0).max(-4.0)
                } else {
                    -1.0
                };
                self.set_playing(true);
                self.status(format!("Shuttle {:.0}×", self.shuttle_speed));
            }
            Some(Command::DefaultTransition) => {
                self.apply_transition_smart(TransitionStyle::Dissolve);
            }
            None => {}
        }
    }

    fn step(&mut self, frames: f32) {
        self.set_playing(false);
        let fps = self.project.fps as f32;
        self.seek(((self.playhead * fps).round() + frames) / fps);
    }

    fn file_drop_overlay(&self, ctx: &Context) {
        let hovered_count = ctx.input(|i| i.raw.hovered_files.len());
        if hovered_count == 0 {
            return;
        }
        let screen = ctx.screen_rect();
        let layer = egui::LayerId::new(egui::Order::Foreground, Id::new("file_drop_overlay"));
        let p = ctx.layer_painter(layer);
        p.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(10, 14, 20, 185));
        let card = Rect::from_center_size(screen.center(), vec2(360.0, 128.0));
        p.rect(
            card,
            12.0,
            Color32::from_rgba_unmultiplied(22, 28, 38, 245),
            Stroke::new(2.0_f32, ACCENT),
            StrokeKind::Inside,
        );
        draw_icon(&p, Icon::Upload, pos2(card.center().x, card.top() + 34.0), 24.0, ACCENT);
        p.text(
            pos2(card.center().x, card.center().y + 6.0),
            Align2::CENTER_CENTER,
            format!(
                "Drop {} file{} to import into Lumaform",
                hovered_count,
                if hovered_count == 1 { "" } else { "s" }
            ),
            FontId::proportional(15.0),
            Color32::WHITE,
        );
        p.text(
            pos2(card.center().x, card.bottom() - 26.0),
            Align2::CENTER_CENTER,
            "Video, Audio, Images, GIF, or Subtitles (.srt / .vtt)",
            FontId::proportional(11.0),
            SECONDARY,
        );
    }

    fn toast_banner(&mut self, ctx: &Context) {
        let Some((message, is_error, created)) = self.toast.clone() else {
            return;
        };
        let ttl = if is_error {
            std::time::Duration::from_secs(8)
        } else {
            std::time::Duration::from_secs(2) + std::time::Duration::from_millis(600)
        };
        let elapsed = created.elapsed();
        if elapsed >= ttl {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(ttl - elapsed);
        let screen = ctx.screen_rect();
        let mut dismiss = false;
        egui::Area::new(Id::new("studio_toast"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_TOP, vec2(0.0, 62.0))
            .show(ctx, |ui| {
                let bg = if is_error {
                    Color32::from_rgba_unmultiplied(46, 24, 24, 242)
                } else {
                    Color32::from_rgba_unmultiplied(22, 30, 38, 238)
                };
                let stroke = if is_error {
                    Color32::from_rgb(248, 161, 120)
                } else {
                    ACCENT.gamma_multiply(0.8)
                };
                let resp = Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.2_f32, stroke))
                    .corner_radius(8.0)
                    .inner_margin(Margin::symmetric(14, 7))
                    .show(ui, |ui| {
                        ui.set_max_width((screen.width() - 80.0).clamp(240.0, 620.0));
                        ui.horizontal(|ui| {
                            let dot_col = if is_error {
                                Color32::from_rgb(248, 161, 120)
                            } else {
                                ACCENT
                            };
                            let (dot, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.2, dot_col);
                            ui.add(
                                egui::Label::new(text(
                                    &message,
                                    11.5,
                                    if is_error {
                                        Color32::from_rgb(255, 210, 190)
                                    } else {
                                        TEXT
                                    },
                                ))
                                .wrap(),
                            );
                            if ui
                                .add(Button::new(text("×", 12.0, MUTED)).frame(false))
                                .on_hover_text("Dismiss")
                                .clicked()
                            {
                                dismiss = true;
                            }
                        });
                    })
                    .response;
                if resp.clicked() {
                    dismiss = true;
                }
            });
        if dismiss {
            self.toast = None;
        }
    }

    fn dropped_files(&mut self, ctx: &Context) {
        if self.switch.is_some()
            || self.export_dialog
            || self.settings.is_some()
        {
            return;
        }
        let paths: Vec<_> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        if !paths.is_empty() {
            let time = self.playhead;
            self.set_playing(false);
            let (subtitles, media): (Vec<_>, Vec<_>) =
                paths.into_iter().partition(|path| is_caption_file(path));
            for path in subtitles {
                self.import_captions(&path);
            }
            if !media.is_empty() {
                self.seek(time);
                self.start_import(ctx, media, true);
            }
        }
    }
}

pub(super) fn section<R>(
    ui: &mut Ui,
    id: &'static str,
    rect: Rect,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.scope_builder(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(rect));
            add(ui)
        },
    )
    .inner
}

fn divider(ui: &mut Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, height), Sense::hover());
    ui.painter()
        .vline(rect.center().x, rect.y_range(), Stroke::new(1.0_f32, EDGE));
}

fn track_icon(kind: TrackKind) -> Icon {
    match kind {
        TrackKind::Graphics => Icon::Layers,
        TrackKind::Video => Icon::Film,
        TrackKind::Audio => Icon::Sound,
    }
}

fn timecode(time: f32, fps: u32) -> String {
    let frames = (f64::from(time.max(0.0)) * f64::from(fps)).round() as u32;
    let seconds = frames / fps;
    format!(
        "{:02}:{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        frames % fps
    )
}

pub(super) fn ellipsis(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        value.to_owned()
    } else {
        value
            .chars()
            .take(limit.saturating_sub(1))
            .chain(std::iter::once('…'))
            .collect()
    }
}

fn toggle_maximize(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::Maximized(
        !ctx.input(|input| input.viewport().maximized.unwrap_or(false)),
    ));
}

fn resize_border(ctx: &Context) {
    if ctx.input(|input| input.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let Some(at) = ctx.input(|input| input.pointer.hover_pos()) else {
        return;
    };
    let bounds = ctx.screen_rect();
    let edge = 4.0;
    let x = if at.x <= bounds.left() + edge {
        -1
    } else if at.x >= bounds.right() - edge {
        1
    } else {
        0
    };
    let y = if at.y <= bounds.top() + edge {
        -1
    } else if at.y >= bounds.bottom() - edge {
        1
    } else {
        0
    };
    let (direction, cursor) = match (x, y) {
        (-1, -1) => (ResizeDirection::NorthWest, egui::CursorIcon::ResizeNwSe),
        (1, -1) => (ResizeDirection::NorthEast, egui::CursorIcon::ResizeNeSw),
        (-1, 1) => (ResizeDirection::SouthWest, egui::CursorIcon::ResizeNeSw),
        (1, 1) => (ResizeDirection::SouthEast, egui::CursorIcon::ResizeNwSe),
        (-1, _) => (ResizeDirection::West, egui::CursorIcon::ResizeHorizontal),
        (1, _) => (ResizeDirection::East, egui::CursorIcon::ResizeHorizontal),
        (_, -1) => (ResizeDirection::North, egui::CursorIcon::ResizeVertical),
        (_, 1) => (ResizeDirection::South, egui::CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|input| input.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

fn paint_transition_preview(p: &egui::Painter, art: Rect, style: TransitionStyle) {
    let a_col = Color32::from_rgb(56, 62, 86);
    let b_col = Color32::from_rgb(46, 128, 146);
    let line = Stroke::new(1.3_f32, ACCENT);
    p.rect_filled(art, 3.0, a_col);
    let c = art.center();
    match style {
        TransitionStyle::Dissolve => {
            let right = Rect::from_min_max(pos2(c.x, art.top()), art.max);
            p.rect_filled(right, 2.0, b_col.gamma_multiply(0.85));
            p.line_segment([art.left_bottom(), art.right_top()], line);
            p.line_segment([art.left_top(), art.right_bottom()], Stroke::new(1.0_f32, PURPLE));
        }
        TransitionStyle::Zoom | TransitionStyle::Grow => {
            p.rect_stroke(art.shrink(5.0), 2.0, Stroke::new(1.0_f32, PURPLE), StrokeKind::Inside);
            p.rect_filled(art.shrink(9.0), 2.0, b_col);
            p.rect_stroke(art.shrink(9.0), 2.0, line, StrokeKind::Inside);
        }
        TransitionStyle::Spin => {
            p.circle_stroke(c, art.height() * 0.34, line);
            p.line_segment([c, c + vec2(8.0, -5.0)], line);
            p.circle_filled(c, 2.5, ACCENT);
        }
        TransitionStyle::SlideLeft
        | TransitionStyle::SlideRight
        | TransitionStyle::SlideUp
        | TransitionStyle::SlideDown => {
            let half = match style {
                TransitionStyle::SlideLeft => Rect::from_min_max(pos2(c.x, art.top()), art.max),
                TransitionStyle::SlideRight => Rect::from_min_max(art.min, pos2(c.x, art.bottom())),
                TransitionStyle::SlideUp => Rect::from_min_max(pos2(art.left(), c.y), art.max),
                _ => Rect::from_min_max(art.min, pos2(art.right(), c.y)),
            };
            p.rect_filled(half, 2.0, b_col);
            let dir = match style {
                TransitionStyle::SlideLeft => vec2(-8.0, 0.0),
                TransitionStyle::SlideRight => vec2(8.0, 0.0),
                TransitionStyle::SlideUp => vec2(0.0, -7.0),
                _ => vec2(0.0, 7.0),
            };
            p.arrow(c - dir * 0.5, dir, line);
        }
        TransitionStyle::WipeLeft
        | TransitionStyle::WipeRight
        | TransitionStyle::WipeUp
        | TransitionStyle::WipeDown => {
            let half = match style {
                TransitionStyle::WipeLeft => Rect::from_min_max(pos2(c.x, art.top()), art.max),
                TransitionStyle::WipeRight => Rect::from_min_max(art.min, pos2(c.x, art.bottom())),
                TransitionStyle::WipeUp => Rect::from_min_max(pos2(art.left(), c.y), art.max),
                _ => Rect::from_min_max(art.min, pos2(art.right(), c.y)),
            };
            p.rect_filled(half, 2.0, b_col);
            if matches!(style, TransitionStyle::WipeLeft | TransitionStyle::WipeRight) {
                p.vline(c.x, art.y_range(), line);
            } else {
                p.hline(art.x_range(), c.y, line);
            }
        }
        TransitionStyle::WipeDiagonal => {
            p.add(egui::Shape::convex_polygon(
                vec![art.left_top(), art.right_top(), art.left_bottom()],
                b_col,
                Stroke::NONE,
            ));
            p.line_segment([art.left_bottom(), art.right_top()], line);
        }
        TransitionStyle::BarnDoor => {
            let mid = Rect::from_center_size(c, vec2(art.width() * 0.48, art.height()));
            p.rect_filled(mid, 0.0, b_col);
            p.vline(mid.left(), art.y_range(), line);
            p.vline(mid.right(), art.y_range(), line);
        }
        TransitionStyle::ClockWipe => {
            p.add(egui::Shape::convex_polygon(
                vec![c, pos2(c.x, art.top()), art.right_top(), art.right_center()],
                b_col,
                Stroke::NONE,
            ));
            p.line_segment([c, pos2(c.x, art.top())], line);
            p.line_segment([c, art.right_center()], line);
        }
        TransitionStyle::Iris | TransitionStyle::None => {
            p.circle_filled(c, art.height() * 0.34, b_col);
            p.circle_stroke(c, art.height() * 0.34, line);
        }
    }
    p.rect_stroke(art, 3.0, Stroke::new(0.8_f32, EDGE), StrokeKind::Inside);
}

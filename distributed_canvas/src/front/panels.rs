#![allow(deprecated)]

use std::net::SocketAddr;

use eframe::egui;
use uuid::Uuid;

use super::color::Color;

pub const ROWS: usize = 32;
pub const COLS: usize = 32;
pub const CELL_SIZE: f32 = 16.0;

pub struct PeerInfo {
    pub addr: SocketAddr,
    pub state: String,
    pub id: Option<Uuid>,
}

pub fn draw_canvas_panel(
    ctx: &egui::Context,
    grid: &[[Color; COLS]; ROWS],
    selected: Color,
) -> Vec<((usize, usize), Color)> {
    let mut actions = Vec::new();
    egui::SidePanel::left("canvas")
        .resizable(false)
        .exact_width(COLS as f32 * CELL_SIZE)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            // Read pointer state once outside the cell loop.
            let (btn_down, cursor) =
                ui.input(|i| (i.pointer.primary_down(), i.pointer.hover_pos()));
            for row in 0..ROWS {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    for col in 0..COLS {
                        let color = grid[row][col];
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(CELL_SIZE, CELL_SIZE),
                            egui::Sense::click_and_drag(),
                        );
                        ui.painter().rect_filled(rect, 0.0, color.to_egui());
                        ui.painter().rect_stroke(
                            rect,
                            0.0,
                            egui::Stroke::new(0.5, egui::Color32::from_gray(160)),
                            egui::StrokeKind::Outside,
                        );
                        // Use raw rect-hit instead of resp.hovered() to avoid
                        // egui drag-capture locking paint to the first cell.
                        if btn_down && cursor.map_or(false, |p| rect.contains(p)) {
                            actions.push(((row, col), selected));
                        }
                    }
                });
            }
        });
    actions
}

pub fn draw_controls_panel(
    ctx: &egui::Context,
    peers: &[PeerInfo],
    selected_color: &mut Color,
    new_peer_addr: &mut String,
    auto_sync: &mut bool,
    sync_interval_ms: &mut String,
) -> (Option<Uuid>, Option<SocketAddr>) {
    let mut sync_action: Option<Uuid> = None;
    let mut connect_action: Option<SocketAddr> = None;

    egui::CentralPanel::default().show(ctx, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            draw_color_palette(ui, selected_color);

            ui.add_space(12.0);
            ui.heading("Participants");
            draw_participants(ui, peers, &mut sync_action);

            ui.add_space(8.0);
            draw_new_peer(ui, new_peer_addr, &mut connect_action);

            ui.add_space(12.0);
            draw_auto_sync(ui, auto_sync, sync_interval_ms);
        });
    });

    (sync_action, connect_action)
}

fn draw_color_palette(ui: &mut egui::Ui, selected_color: &mut Color) {
    ui.heading("Color");
    ui.horizontal(|ui| {
        for &color in &Color::ALL {
            let is_selected = *selected_color == color;
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::click());
            ui.painter().rect_filled(rect, 4.0, color.to_egui());
            let outline_color = if is_selected {
                egui::Color32::BLACK
            } else {
                egui::Color32::from_gray(120)
            };
            let outline_width = if is_selected { 3.0 } else { 1.0 };
            ui.painter().rect_stroke(
                rect,
                4.0,
                egui::Stroke::new(outline_width, outline_color),
                egui::StrokeKind::Outside,
            );
            if resp.clicked() {
                *selected_color = color;
            }
        }
    });
}

fn draw_participants(ui: &mut egui::Ui, peers: &[PeerInfo], sync_action: &mut Option<Uuid>) {
    if peers.is_empty() {
        ui.label("(nenhum)");
    }
    for peer in peers {
        ui.horizontal(|ui| {
            ui.label(format!("{} ({})", peer.addr, peer.state));
            if ui
                .add_enabled(peer.id.is_some(), egui::Button::new("Sync"))
                .clicked()
            {
                *sync_action = peer.id;
            }
        });
    }
}

fn draw_new_peer(
    ui: &mut egui::Ui,
    new_peer_addr: &mut String,
    connect_action: &mut Option<SocketAddr>,
) {
    ui.label("New participant:");
    ui.horizontal(|ui| {
        ui.text_edit_singleline(new_peer_addr);
        if ui.button("Connect").clicked() {
            if let Ok(addr) = new_peer_addr.parse::<SocketAddr>() {
                *connect_action = Some(addr);
            }
        }
    });
}

fn draw_auto_sync(ui: &mut egui::Ui, auto_sync: &mut bool, sync_interval_ms: &mut String) {
    let label = if *auto_sync {
        "Auto-sync: ON"
    } else {
        "Auto-sync: OFF"
    };
    if ui.button(label).clicked() {
        *auto_sync = !*auto_sync;
    }
    ui.horizontal(|ui| {
        ui.label("Interval (ms):");
        ui.add(egui::TextEdit::singleline(sync_interval_ms).desired_width(60.0));
    });
}

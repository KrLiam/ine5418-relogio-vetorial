//! Demonstração visual dos cenários do FAQ (Q1..Q9).
//!
//! Uma janela com botões para cada caso. Ao escolher um, os nós aparecem lado a
//! lado e dá para avançar passo a passo ou rodar tudo. O canvas de cada nó
//! atualiza na hora e a biblioteca loga cada evento no terminal.
//!
//! Rodar:  cargo run -p distributed_canvas --bin demos
#![allow(deprecated)]

use eframe::egui;
use distributed_canvas::scenarios::{catalog, Scenario};

const ROWS: usize = 32;
const COLS: usize = 32;
const CELL: f32 = 8.0;

fn color_of(name: &str) -> egui::Color32 {
    match name {
        "Red" => egui::Color32::from_rgb(220, 70, 70),
        "Green" => egui::Color32::from_rgb(70, 170, 90),
        "Blue" => egui::Color32::from_rgb(70, 110, 200),
        "Yellow" => egui::Color32::from_rgb(230, 200, 60),
        _ => egui::Color32::from_gray(120),
    }
}

struct Demo {
    catalog: Vec<(&'static str, &'static str, fn() -> Scenario)>,
    current: Option<Scenario>,
    selected: Option<usize>,
    last_step: Option<String>,
}

impl Demo {
    fn new() -> Self {
        Self { catalog: catalog(), current: None, selected: None, last_step: None }
    }

    fn load(&mut self, idx: usize) {
        let (_, _, build) = self.catalog[idx];
        self.current = Some(build()); // o cenário antigo é descartado aqui (fecha sockets)
        self.selected = Some(idx);
        self.last_step = None;
    }
}

fn draw_canvas(ui: &mut egui::Ui, cells: &[((usize, usize), String)], alive: bool) {
    let size = egui::vec2(COLS as f32 * CELL, ROWS as f32 * CELL);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    let bg = if alive { egui::Color32::WHITE } else { egui::Color32::from_gray(60) };
    painter.rect_filled(rect, 0.0, bg);
    if alive {
        for ((r, c), name) in cells {
            if *r < ROWS && *c < COLS {
                let min = rect.min + egui::vec2(*c as f32 * CELL, *r as f32 * CELL);
                let cr = egui::Rect::from_min_size(min, egui::vec2(CELL, CELL));
                painter.rect_filled(cr, 0.0, color_of(name));
            }
        }
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.0, egui::Color32::from_gray(150)),
            egui::StrokeKind::Outside,
        );
    } else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "morto",
            egui::FontId::proportional(16.0),
            egui::Color32::WHITE,
        );
    }
}

fn draw_node(ui: &mut egui::Ui, s: &Scenario, i: usize) {
    ui.group(|ui| {
        ui.vertical(|ui| {
            ui.strong(format!("{}  ({})", s.nodes[i].label, s.node_id_fmt(i)));
            ui.label(format!("relógio {}", s.clock_str(i)));
            ui.label(format!("células {} | log {}", s.cell_count(i), s.log_len(i)));
            ui.add_space(4.0);
            draw_canvas(ui, &s.grid(i), s.is_alive(i));
            ui.add_space(4.0);
            for (addr, st) in s.peer_states(i) {
                ui.small(format!("{} — {}", addr, st));
            }
        });
    });
}

impl eframe::App for Demo {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // mantém as conexões vivas e recebe mensagens atrasadas entre os passos
        if let Some(s) = self.current.as_mut() {
            s.tick();
        }

        let mut load: Option<usize> = None;
        let mut do_step = false;
        let mut do_run = false;
        let mut do_reset = false;

        egui::SidePanel::left("controls")
            .resizable(false)
            .exact_width(280.0)
            .show(&ctx, |ui| {
                ui.add_space(6.0);
                ui.heading("Cenários (FAQ)");
                ui.label("Cada botão reproduz um caso dos slides.");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (idx, (key, title, _)) in self.catalog.iter().enumerate() {
                        if ui.button(*key).on_hover_text(*title).clicked() {
                            load = Some(idx);
                        }
                    }
                });
                ui.separator();

                if let Some(s) = self.current.as_ref() {
                    ui.heading(format!("{} — {}", s.key, s.title));
                    ui.label(s.summary);
                    ui.add_space(6.0);
                    ui.label(format!("Passo {} de {}", s.cursor, s.steps.len()));
                    if let Some(d) = &self.last_step {
                        ui.label(format!("Último: {}", d));
                    } else if !s.finished() {
                        ui.label(format!("Próximo: {}", s.steps[s.cursor].desc));
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!s.finished(), egui::Button::new("Próximo passo"))
                            .clicked()
                        {
                            do_step = true;
                        }
                        if ui
                            .add_enabled(!s.finished(), egui::Button::new("Rodar tudo"))
                            .clicked()
                        {
                            do_run = true;
                        }
                    });
                    if ui.button("Reiniciar cenário").clicked() {
                        do_reset = true;
                    }
                } else {
                    ui.add_space(8.0);
                    ui.label("Escolha um caso acima para começar.");
                    ui.label("Os logs detalhados aparecem no terminal.");
                }
            });

        egui::CentralPanel::default().show(&ctx, |ui| {
            if let Some(s) = self.current.as_ref() {
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        for i in 0..s.nodes.len() {
                            draw_node(ui, s, i);
                            ui.add_space(10.0);
                        }
                    });
                });
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label("Distributed Canvas — demonstração dos cenários do FAQ");
                });
            }
        });

        if let Some(idx) = load {
            self.load(idx);
        }
        if do_step {
            let d = self.current.as_mut().and_then(|s| s.step());
            self.last_step = d;
        }
        if do_run {
            if let Some(s) = self.current.as_mut() {
                s.run_all();
            }
            self.last_step = Some("rodou todos os passos".to_string());
        }
        if do_reset {
            if let Some(idx) = self.selected {
                self.load(idx);
            }
        }

        ctx.request_repaint();
    }
}

fn main() {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 680.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Distributed Canvas — Cenários",
        options,
        Box::new(|_cc| Ok(Box::new(Demo::new()))),
    )
    .unwrap();
}

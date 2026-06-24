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
const CELL: f32 = 14.0;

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

    // Pré-carrega um cenário pelo índice (usado pelo argumento de linha de comando).
    fn with_preselected(idx: usize, run: bool) -> Self {
        let mut demo = Self::new();
        if idx < demo.catalog.len() {
            demo.load(idx);
            if run {
                if let Some(s) = demo.current.as_mut() {
                    s.run_all();
                }
            }
        }
        demo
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
            egui::FontId::proportional(24.0),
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
                ui.heading("Cenários");
                ui.label("Casos:");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (idx, (key, title, _)) in self.catalog.iter().enumerate() {
                        if ui.button(*key).on_hover_text(*title).clicked() {
                            load = Some(idx);
                        }
                    }
                });
                ui.add_space(6.0);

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
                // No máximo 2 canvas por linha para não estourar a largura.
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for row in (0..s.nodes.len()).step_by(2) {
                        ui.horizontal_top(|ui| {
                            for i in row..(row + 2).min(s.nodes.len()) {
                                draw_node(ui, s, i);
                                ui.add_space(10.0);
                            }
                        });
                        ui.add_space(10.0);
                    }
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
    // Argumento opcional: "qN" ou "N" (1..9) pré-seleciona e roda o cenário.
    let app = match std::env::args().nth(1) {
        Some(arg) => {
            let n: usize = arg
                .trim_start_matches(['q', 'Q'])
                .parse()
                .unwrap_or_else(|_| panic!("Cenário inválido: '{arg}' (use q1..q9)"));
            assert!((1..=9).contains(&n), "Cenário inválido: '{arg}' (use q1..q9)");
            Demo::with_preselected(n - 1, true)
        }
        None => Demo::new(),
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 680.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Distributed Canvas — Cenários",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            // Aumenta as fontes de todos os estilos de texto.
            let mut style = (*cc.egui_ctx.style()).clone();
            for (_, font) in style.text_styles.iter_mut() {
                font.size *= 1.6;
            }
            cc.egui_ctx.set_style(style);
            Ok(Box::new(app))
        }),
    )
    .unwrap();
}

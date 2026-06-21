use std::time::{Duration, Instant};

use eframe::egui;
use vector_clock::{
    group::{PeerState, format_id},
    replication::Replicated,
    types::{Atom, Map, MapCommand},
};

use super::color::Color;
use super::panels::{draw_canvas_panel, draw_controls_panel, PeerInfo, COLS, ROWS};

pub type Canvas = Map<(usize, usize), Atom<String>>;

pub struct App {
    pub replicated: Replicated<Canvas>,
    selected_color: Color,
    new_peer_addr: String,
    auto_sync: bool,
    sync_interval_ms: String,
    last_sync: Instant,
}

impl App {
    pub fn new(replicated: Replicated<Canvas>) -> Self {
        Self {
            replicated,
            selected_color: Color::Red,
            new_peer_addr: String::new(),
            auto_sync: false,
            sync_interval_ms: "50".to_string(),
            last_sync: Instant::now(),
        }
    }

    fn tick(&mut self) {
        self.replicated.poll_with_timeout(Duration::ZERO);
        if self.auto_sync {
            let interval = self.sync_interval_ms.parse::<u64>().unwrap_or(50);
            if self.last_sync.elapsed().as_millis() >= interval as u128 {
                self.replicated.sync_one();
                self.last_sync = Instant::now();
            }
        }
    }

    fn snapshot_grid(&self) -> [[Color; COLS]; ROWS] {
        let mut grid = [[Color::White; COLS]; ROWS];
        for row in 0..ROWS {
            for col in 0..COLS {
                if let Some(atom) = self.replicated.get().get(&(row, col)) {
                    grid[row][col] = Color::from_str(atom.get());
                }
            }
        }
        grid
    }

    fn snapshot_peers(&self) -> Vec<PeerInfo> {
        self.replicated
            .group()
            .peers()
            .map(|p| PeerInfo {
                addr: p.addr(),
                state: match p.state() {
                    PeerState::Closed => "Fechado".to_string(),
                    PeerState::Connecting => "Conectando".to_string(),
                    PeerState::Handshaking => "Handshaking".to_string(),
                    PeerState::Connected(u) => format_id(*u),
                    PeerState::Failed(_) => "Falhou".to_string(),
                },
                id: p.id(),
            })
            .collect()
    }
}

fn apply_paint(rep: &mut Replicated<Canvas>, key: (usize, usize), color: Color) {
    let exists = rep.get().contains_key(&key);
    match color {
        Color::White if exists => rep.apply(MapCommand::Remove(key)),
        Color::White => {}
        _ => rep.apply(MapCommand::Insert(key, Atom::new(color.name().to_string()))),
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        self.tick();
        let grid = self.snapshot_grid();
        let peers = self.snapshot_peers();

        let paint = draw_canvas_panel(&ctx, &grid, self.selected_color);
        let (sync_with, connect) = draw_controls_panel(
            &ctx,
            &peers,
            &mut self.selected_color,
            &mut self.new_peer_addr,
            &mut self.auto_sync,
            &mut self.sync_interval_ms,
        );

        for (key, color) in paint {
            apply_paint(&mut self.replicated, key, color);
        }
        if let Some(id) = sync_with {
            self.replicated.sync_with(id);
        }
        if let Some(addr) = connect {
            self.replicated.group_mut().add_node(addr);
            self.new_peer_addr.clear();
        }

        ctx.request_repaint();
    }
}

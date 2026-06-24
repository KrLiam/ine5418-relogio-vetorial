mod front;

use std::net::SocketAddr;

use eframe::egui;
use front::App;
use vector_clock::{group::TcpGroup, replication::Replicated};

fn main() {
    let addr_str = std::env::args()
        .nth(1)
        .expect("Usage: distributed_canvas <addr>  e.g. 127.0.0.1:9000");
    let addr: SocketAddr = addr_str.parse().expect("Invalid socket address");

    let group = TcpGroup::new(addr);
    let replicated = Replicated::new(group);
    let title = format!("Distributed Canvas - {}", addr.port());

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([900.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        &title,
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            Ok(Box::new(App::new(replicated)))
        }),
    )
    .unwrap();
}

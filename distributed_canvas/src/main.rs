mod front;

use std::net::SocketAddr;

use eframe::egui;
use front::App;
use vector_clock::{group::TcpGroup, replication::Replicated};

fn main() {
    let mut args = std::env::args().skip(1);
    let addr_str = args
        .next()
        .expect("Usage: distributed_canvas <addr> [font_scale]  e.g. 127.0.0.1:9000 1.5");
    let addr: SocketAddr = addr_str.parse().expect("Invalid socket address");
    let font_scale: f32 = args
        .next()
        .as_deref()
        .map(|s| s.parse().expect("font_scale must be a number, e.g. 1.5"))
        .unwrap_or(1.0);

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
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            if font_scale != 1.0 {
                let mut style = (*cc.egui_ctx.style()).clone();
                for font in style.text_styles.values_mut() {
                    font.size *= font_scale;
                }
                cc.egui_ctx.set_style(style);
            }
            Ok(Box::new(App::new(replicated)))
        }),
    )
    .unwrap();
}

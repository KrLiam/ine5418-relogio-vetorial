use eframe::egui;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Color {
    White,
    Red,
    Green,
    Blue,
    Yellow,
}

impl Color {
    pub const ALL: [Color; 5] = [
        Color::White,
        Color::Red,
        Color::Green,
        Color::Blue,
        Color::Yellow,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Color::White => "White",
            Color::Red => "Red",
            Color::Green => "Green",
            Color::Blue => "Blue",
            Color::Yellow => "Yellow",
        }
    }

    pub fn from_str(s: &str) -> Color {
        match s {
            "Red" => Color::Red,
            "Green" => Color::Green,
            "Blue" => Color::Blue,
            "Yellow" => Color::Yellow,
            _ => Color::White,
        }
    }

    pub fn to_egui(self) -> egui::Color32 {
        match self {
            Color::White => egui::Color32::from_gray(220),
            Color::Red => egui::Color32::from_rgb(220, 50, 50),
            Color::Green => egui::Color32::from_rgb(50, 190, 50),
            Color::Blue => egui::Color32::from_rgb(50, 100, 220),
            Color::Yellow => egui::Color32::from_rgb(240, 210, 30),
        }
    }
}

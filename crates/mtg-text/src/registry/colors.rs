//! Registry for color names and conversions.

use mtg_ir::mana::{Color, ManaColor};

pub fn parse_color(word: &str) -> Option<Color> {
    match word {
        "white" => Some(Color::White),
        "blue" => Some(Color::Blue),
        "black" => Some(Color::Black),
        "red" => Some(Color::Red),
        "green" => Some(Color::Green),
        _ => None,
    }
}

pub fn parse_mana_color(word: &str) -> Option<ManaColor> {
    match word {
        "white" | "{w}" => Some(ManaColor::White),
        "blue" | "{u}" => Some(ManaColor::Blue),
        "black" | "{b}" => Some(ManaColor::Black),
        "red" | "{r}" => Some(ManaColor::Red),
        "green" | "{g}" => Some(ManaColor::Green),
        _ => None,
    }
}

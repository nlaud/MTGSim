use serde::{Deserialize, Serialize};
use std::fmt;

/// The five colors in Magic (rule 105.1).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Color {
    White,
    Blue,
    Black,
    Red,
    Green,
}

impl Color {
    pub fn to_mana_color(self) -> Option<ManaColor> {
        match self {
            Self::White => Some(ManaColor::White),
            Self::Blue => Some(ManaColor::Blue),
            Self::Black => Some(ManaColor::Black),
            Self::Red => Some(ManaColor::Red),
            Self::Green => Some(ManaColor::Green),
        }
    }
}

/// Mana colors including colorless mana (rules 105.1, 106.1b).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ManaColor {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

impl ManaColor {
    /// The five colors, in the order White, Blue, Black, Red, Green.
    pub const FIVE: [ManaColor; 5] = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ];

    pub fn to_symbol(self) -> &'static str {
        match self {
            Self::White => "{W}",
            Self::Blue => "{U}",
            Self::Black => "{B}",
            Self::Red => "{R}",
            Self::Green => "{G}",
            Self::Colorless => "{C}",
        }
    }

    pub fn to_color(self) -> Option<Color> {
        match self {
            Self::White => Some(Color::White),
            Self::Blue => Some(Color::Blue),
            Self::Black => Some(Color::Black),
            Self::Red => Some(Color::Red),
            Self::Green => Some(Color::Green),
            Self::Colorless => None,
        }
    }
}

/// Concrete mana cost components (rule 202.1).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ManaCost {
    pub generic: u32,
    pub white: u32,
    pub blue: u32,
    pub black: u32,
    pub red: u32,
    pub green: u32,
    pub colorless: u32,
    pub hybrid: Vec<(ManaColor, ManaColor)>,
    pub x: u32,
}

impl ManaCost {
    pub const EMPTY: Self = Self {
        generic: 0,
        white: 0,
        blue: 0,
        black: 0,
        red: 0,
        green: 0,
        colorless: 0,
        hybrid: Vec::new(),
        x: 0,
    };

    pub fn mana_value(&self) -> u32 {
        self.generic
            + self.white
            + self.blue
            + self.black
            + self.red
            + self.green
            + self.colorless
            + self.hybrid.len() as u32
    }

    pub fn cmc(&self) -> u32 {
        self.mana_value()
    }

    pub fn is_empty(&self) -> bool {
        self.mana_value() == 0 && self.x == 0
    }

    pub fn colors(&self) -> Vec<Color> {
        let mut cols = Vec::new();
        if self.white > 0 {
            cols.push(Color::White);
        }
        if self.blue > 0 {
            cols.push(Color::Blue);
        }
        if self.black > 0 {
            cols.push(Color::Black);
        }
        if self.red > 0 {
            cols.push(Color::Red);
        }
        if self.green > 0 {
            cols.push(Color::Green);
        }
        for (c1, c2) in &self.hybrid {
            if let Some(col) = c1.to_color()
                && !cols.contains(&col)
            {
                cols.push(col);
            }
            if let Some(col) = c2.to_color()
                && !cols.contains(&col)
            {
                cols.push(col);
            }
        }
        cols
    }
}

impl fmt::Display for ManaCost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return write!(f, "{{0}}");
        }
        if self.generic > 0 {
            write!(f, "{{{}}}", self.generic)?;
        }
        for _ in 0..self.colorless {
            write!(f, "{{C}}")?;
        }
        for _ in 0..self.white {
            write!(f, "{{W}}")?;
        }
        for _ in 0..self.blue {
            write!(f, "{{U}}")?;
        }
        for _ in 0..self.black {
            write!(f, "{{B}}")?;
        }
        for _ in 0..self.red {
            write!(f, "{{R}}")?;
        }
        for _ in 0..self.green {
            write!(f, "{{G}}")?;
        }
        Ok(())
    }
}

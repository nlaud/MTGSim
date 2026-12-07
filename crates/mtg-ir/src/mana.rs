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
    /// Phyrexian symbols: each is paid with one mana of its color or with 2 life (rule 107.4f).
    #[serde(default)]
    pub phyrexian: Vec<ManaColor>,
    /// Snow symbols: each is paid with one mana from a snow source (rule 107.4h).
    #[serde(default)]
    pub snow: u32,
    pub x: u32,
}

impl ManaCost {
    /// The same cost with every colored, colorless and hybrid symbol paid by mana of any type:
    /// what the player owes when mana can be spent as though it were mana of any type
    /// (rule 609.4b). The amount of mana stays the same.
    pub fn payable_with_any_type(&self) -> ManaCost {
        ManaCost {
            generic: self.generic
                + self.white
                + self.blue
                + self.black
                + self.red
                + self.green
                + self.colorless
                + self.hybrid.len() as u32,
            x: self.x,
            ..ManaCost::default()
        }
    }

    pub const EMPTY: Self = Self {
        generic: 0,
        white: 0,
        blue: 0,
        black: 0,
        red: 0,
        green: 0,
        colorless: 0,
        hybrid: Vec::new(),
        phyrexian: Vec::new(),
        snow: 0,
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
            + self.phyrexian.len() as u32
            + self.snow
    }

    /// Mana value accounting for X (rule 202.3e, on the stack X has its announced value).
    pub fn mana_value_with_x(&self, x: u32) -> u32 {
        self.mana_value() + self.x * x
    }

    /// Adds another mana cost to this one.
    /// This cost `n` times over.
    pub fn times(&self, n: u32) -> ManaCost {
        ManaCost {
            generic: self.generic.saturating_mul(n),
            white: self.white.saturating_mul(n),
            blue: self.blue.saturating_mul(n),
            black: self.black.saturating_mul(n),
            red: self.red.saturating_mul(n),
            green: self.green.saturating_mul(n),
            colorless: self.colorless.saturating_mul(n),
            hybrid: self.hybrid.repeat(n as usize),
            phyrexian: self.phyrexian.repeat(n as usize),
            snow: self.snow.saturating_mul(n),
            x: self.x.saturating_mul(n),
        }
    }

    pub fn add(&self, other: &ManaCost) -> ManaCost {
        let mut res = self.clone();
        res.generic += other.generic;
        res.white += other.white;
        res.blue += other.blue;
        res.black += other.black;
        res.red += other.red;
        res.green += other.green;
        res.colorless += other.colorless;
        res.hybrid.extend(other.hybrid.iter().cloned());
        res.phyrexian.extend(other.phyrexian.iter().cloned());
        res.snow += other.snow;
        res.x += other.x;
        res
    }

    /// Reduces this mana cost by another (Rule 601.2f, generic cost not below 0).
    pub fn reduce(&self, reduction: &ManaCost) -> ManaCost {
        let mut res = self.clone();
        let mut generic = reduction.generic;
        // A colored reduction beyond the colored part takes generic mana (rules 118.7b, 118.7c).
        macro_rules! take {
            ($field:ident) => {
                let used = res.$field.min(reduction.$field);
                res.$field -= used;
                generic += reduction.$field - used;
            };
        }
        take!(white);
        take!(blue);
        take!(black);
        take!(red);
        take!(green);
        take!(colorless);
        res.generic = res.generic.saturating_sub(generic);
        res
    }

    /// Replaces X in the cost with an announced X value as generic mana (Rule 107.3).
    pub fn apply_x(&self, x: u32) -> ManaCost {
        let mut res = self.clone();
        res.generic += res.x * x;
        res.x = 0;
        res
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
        for c in &self.phyrexian {
            if let Some(col) = c.to_color()
                && !cols.contains(&col)
            {
                cols.push(col);
            }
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
        for _ in 0..self.snow {
            write!(f, "{{S}}")?;
        }
        for c in &self.phyrexian {
            write!(f, "{{{}/P}}", &c.to_symbol()[1..2])?;
        }
        Ok(())
    }
}

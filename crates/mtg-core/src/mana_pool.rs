use crate::qty::Qty;
use mtg_ir::mana::{ManaColor, ManaCost};
use serde::{Deserialize, Serialize};

/// A player's counted mana pool (rules 106, 118).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ManaPool {
    pub white: Qty,
    pub blue: Qty,
    pub black: Qty,
    pub red: Qty,
    pub green: Qty,
    pub colorless: Qty,
}

impl ManaPool {
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties all mana from the pool (rule 106.4).
    pub fn empty(&mut self) {
        self.white = Qty::ZERO;
        self.blue = Qty::ZERO;
        self.black = Qty::ZERO;
        self.red = Qty::ZERO;
        self.green = Qty::ZERO;
        self.colorless = Qty::ZERO;
    }

    /// Adds mana of a specific color with a counted quantity.
    pub fn add(&mut self, color: ManaColor, qty: &Qty) {
        match color {
            ManaColor::White => self.white += qty,
            ManaColor::Blue => self.blue += qty,
            ManaColor::Black => self.black += qty,
            ManaColor::Red => self.red += qty,
            ManaColor::Green => self.green += qty,
            ManaColor::Colorless => self.colorless += qty,
        }
    }

    /// Adds mana from a concrete ManaCost.
    pub fn add_cost(&mut self, cost: &ManaCost) {
        self.white += Qty::from(cost.white);
        self.blue += Qty::from(cost.blue);
        self.black += Qty::from(cost.black);
        self.red += Qty::from(cost.red);
        self.green += Qty::from(cost.green);
        self.colorless += Qty::from(cost.colorless + cost.generic);
    }

    /// Adds the mana of a concrete ManaCost `times` times, for a counted group of sources.
    pub fn add_cost_times(&mut self, cost: &ManaCost, times: &Qty) {
        self.white += &(&Qty::from(cost.white) * times);
        self.blue += &(&Qty::from(cost.blue) * times);
        self.black += &(&Qty::from(cost.black) * times);
        self.red += &(&Qty::from(cost.red) * times);
        self.green += &(&Qty::from(cost.green) * times);
        self.colorless += &(&Qty::from(cost.colorless + cost.generic) * times);
    }

    /// Total amount of mana in the pool.
    pub fn total(&self) -> Qty {
        &self.white + &self.blue + &self.black + &self.red + &self.green + &self.colorless
    }

    /// Checks if this mana pool alone can pay the given cost.
    pub fn can_pay(&self, cost: &ManaCost) -> bool {
        if self.white < Qty::from(cost.white) {
            return false;
        }
        if self.blue < Qty::from(cost.blue) {
            return false;
        }
        if self.black < Qty::from(cost.black) {
            return false;
        }
        if self.red < Qty::from(cost.red) {
            return false;
        }
        if self.green < Qty::from(cost.green) {
            return false;
        }
        if self.colorless < Qty::from(cost.colorless) {
            return false;
        }

        let remaining_colored = (&self.white - Qty::from(cost.white))
            + (&self.blue - Qty::from(cost.blue))
            + (&self.black - Qty::from(cost.black))
            + (&self.red - Qty::from(cost.red))
            + (&self.green - Qty::from(cost.green))
            + (&self.colorless - Qty::from(cost.colorless));

        remaining_colored >= Qty::from(cost.generic)
    }

    /// Deducts the given cost from this mana pool. Returns true if successful.
    pub fn pay(&mut self, cost: &ManaCost) -> bool {
        if !self.can_pay(cost) {
            return false;
        }

        self.white -= Qty::from(cost.white);
        self.blue -= Qty::from(cost.blue);
        self.black -= Qty::from(cost.black);
        self.red -= Qty::from(cost.red);
        self.green -= Qty::from(cost.green);
        self.colorless -= Qty::from(cost.colorless);

        let mut generic_needed = cost.generic as i64;
        if generic_needed > 0 {
            // Spend colorless first
            let c_avail = self.colorless.to_i64().unwrap_or(0);
            let spend_c = generic_needed.min(c_avail);
            self.colorless -= Qty::from(spend_c);
            generic_needed -= spend_c;
        }

        for pool_color in [
            &mut self.white,
            &mut self.blue,
            &mut self.black,
            &mut self.red,
            &mut self.green,
        ] {
            if generic_needed <= 0 {
                break;
            }
            let avail = pool_color.to_i64().unwrap_or(0);
            let spend = generic_needed.min(avail);
            *pool_color -= Qty::from(spend);
            generic_needed -= spend;
        }

        true
    }
}

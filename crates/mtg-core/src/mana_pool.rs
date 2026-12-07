use crate::mana_payment::plan_payment;
use crate::qty::Qty;
use mtg_ir::mana::{ManaColor, ManaCost};
use mtg_ir::mana_production::ManaRestriction;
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
    /// How much of this mana came from snow sources (rule 107.4h).
    #[serde(default)]
    pub snow: Qty,
    /// The part of the mana above that can only be spent as a restriction says (rule 106.6).
    #[serde(default)]
    pub restricted: Vec<RestrictedMana>,
}

/// Mana in a pool that has a limit on how it can be spent (rule 106.6).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct RestrictedMana {
    pub color: ManaColor,
    pub qty: Qty,
    pub restriction: ManaRestriction,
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
        self.snow = Qty::ZERO;
        self.restricted.clear();
    }

    /// Adds mana that can only be spent as `restriction` says. It counts in the pool like any
    /// other mana (rule 106.6).
    pub fn add_restricted(&mut self, color: ManaColor, qty: &Qty, restriction: &ManaRestriction) {
        self.add(color, qty);
        if let Some(entry) = self
            .restricted
            .iter_mut()
            .find(|e| e.color == color && &e.restriction == restriction)
        {
            entry.qty += qty;
        } else {
            self.restricted.push(RestrictedMana {
                color,
                qty: qty.clone(),
                restriction: restriction.clone(),
            });
        }
    }

    /// The pool as seen by a payment: mana whose restriction `accepts` does not allow is left out.
    pub fn spendable(&self, accepts: &dyn Fn(&ManaRestriction) -> bool) -> ManaPool {
        let mut view = self.clone();
        view.restricted.clear();
        for entry in &self.restricted {
            if !accepts(&entry.restriction) {
                *view.get_mut(entry.color) -= &entry.qty;
            }
        }
        view
    }

    /// Pays `cost` with the mana that `accepts` allows, restricted mana first. Returns the life
    /// that Phyrexian symbols still cost, or `None` when the pool cannot pay.
    pub fn pay_with_life_for(
        &mut self,
        cost: &ManaCost,
        accepts: &dyn Fn(&ManaRestriction) -> bool,
    ) -> Option<u32> {
        if self.restricted.is_empty() {
            return self.pay_with_life(cost);
        }
        let before = self.spendable(accepts);
        let mut after = before.clone();
        let life = after.pay_with_life(cost)?;
        for color in [
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
            ManaColor::Red,
            ManaColor::Green,
            ManaColor::Colorless,
        ] {
            let mut spent = before.get(color) - after.get(color);
            for entry in self.restricted.iter_mut().filter(|e| e.color == color) {
                if accepts(&entry.restriction) && spent.is_positive() {
                    let take = if spent < entry.qty {
                        spent.clone()
                    } else {
                        entry.qty.clone()
                    };
                    entry.qty -= &take;
                    spent -= &take;
                }
            }
            let left_out = self.get(color) - before.get(color);
            *self.get_mut(color) = after.get(color) + &left_out;
        }
        self.restricted.retain(|e| e.qty.is_positive());
        self.snow = after.snow;
        let total = self.total();
        if self.snow > total {
            self.snow = total;
        }
        Some(life)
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

    /// Takes mana of one kind out of the pool, down to none.
    pub fn add_neg(&mut self, color: ManaColor, amount: u32) {
        *self.get_mut(color) -= Qty::from(amount);
    }

    /// Adds mana that a snow source made.
    pub fn add_snow(&mut self, color: ManaColor, qty: &Qty) {
        self.add(color, qty);
        self.snow += qty;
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

    /// Adds the mana of a concrete ManaCost `times` times, restricted as rule 106.6 says.
    pub fn add_cost_restricted_times(
        &mut self,
        cost: &ManaCost,
        times: &Qty,
        restriction: &ManaRestriction,
    ) {
        for (color, n) in [
            (ManaColor::White, cost.white),
            (ManaColor::Blue, cost.blue),
            (ManaColor::Black, cost.black),
            (ManaColor::Red, cost.red),
            (ManaColor::Green, cost.green),
            (ManaColor::Colorless, cost.colorless + cost.generic),
        ] {
            if n > 0 {
                self.add_restricted(color, &(&Qty::from(n) * times), restriction);
            }
        }
    }

    /// Total amount of mana in the pool.
    pub fn total(&self) -> Qty {
        &self.white + &self.blue + &self.black + &self.red + &self.green + &self.colorless
    }

    /// The amount of one kind of mana in the pool.
    pub fn get(&self, color: ManaColor) -> &Qty {
        match color {
            ManaColor::White => &self.white,
            ManaColor::Blue => &self.blue,
            ManaColor::Black => &self.black,
            ManaColor::Red => &self.red,
            ManaColor::Green => &self.green,
            ManaColor::Colorless => &self.colorless,
        }
    }

    fn get_mut(&mut self, color: ManaColor) -> &mut Qty {
        match color {
            ManaColor::White => &mut self.white,
            ManaColor::Blue => &mut self.blue,
            ManaColor::Black => &mut self.black,
            ManaColor::Red => &mut self.red,
            ManaColor::Green => &mut self.green,
            ManaColor::Colorless => &mut self.colorless,
        }
    }

    /// Checks if this mana pool alone can pay the given cost, hybrid symbols included.
    pub fn can_pay(&self, cost: &ManaCost) -> bool {
        plan_payment(self, &[], cost).is_some()
    }

    /// Deducts the given cost from this mana pool. Returns true if successful.
    pub fn pay(&mut self, cost: &ManaCost) -> bool {
        self.pay_with_life(cost).is_some()
    }

    /// Deducts the given cost from this mana pool and returns the life that its Phyrexian
    /// symbols still cost, or `None` when the pool cannot pay.
    pub fn pay_with_life(&mut self, cost: &ManaCost) -> Option<u32> {
        let plan = plan_payment(self, &[], cost)?;
        for (color, amount) in plan.pool_spend() {
            *self.get_mut(color) -= Qty::from(amount);
        }
        self.snow -= Qty::from(plan.snow_from_pool);
        let total = self.total();
        if self.snow > total {
            self.snow = total;
        }
        Some(plan.life)
    }
}

/// What was added to `before` to make `after`: the mana by color and limit, and the snow part.
pub fn pool_difference(
    before: &ManaPool,
    after: &ManaPool,
) -> (Vec<crate::replacement::ProducedMana>, Qty) {
    let mut out = Vec::new();
    for color in [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
        ManaColor::Colorless,
    ] {
        let mut free = after.get(color) - before.get(color);
        for entry in after.restricted.iter().filter(|e| e.color == color) {
            let had = before
                .restricted
                .iter()
                .find(|b| b.color == color && b.restriction == entry.restriction)
                .map_or(Qty::ZERO, |b| b.qty.clone());
            let added = &entry.qty - &had;
            if added.is_positive() {
                free -= &added;
                out.push(crate::replacement::ProducedMana {
                    color,
                    qty: added,
                    restriction: Some(entry.restriction.clone()),
                });
            }
        }
        if free.is_positive() {
            out.push(crate::replacement::ProducedMana {
                color,
                qty: free,
                restriction: None,
            });
        }
    }
    let snow = &after.snow - &before.snow;
    (out, snow)
}

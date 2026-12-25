use crate::game::Game;
use crate::keyword_costs::KeywordCostPayer;
use crate::keywords::crew::total_power;
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::cost::Cost;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::Value;

pub(crate) fn cost(power: Option<&Value>) -> Vec<Cost> {
    let power = match power {
        Some(Value::Fixed(power)) => power.to_i64().unwrap_or(0),
        _ => 0,
    };
    vec![Cost::Teamwork(u32::try_from(power).unwrap_or(0))]
}

impl Game {
    fn mana_left_after_tapping(
        &self,
        payer: &KeywordCostPayer,
        creatures: &[(GroupId, Qty)],
    ) -> bool {
        let mut after = self.clone();
        for (creature, qty) in creatures {
            after.modify_battlefield_state(*creature, qty, |state| state.tapped = true);
        }
        after.can_afford(payer.seat, &payer.other_mana)
    }

    pub(crate) fn team_to_tap(&self, payer: &KeywordCostPayer) -> Vec<(GroupId, Qty, i32)> {
        let mut creatures = self.crew_options(payer.seat, payer.asking, KeywordId::Teamwork);
        let everyone: Vec<(GroupId, Qty)> = creatures
            .iter()
            .map(|(creature, qty, _)| (*creature, qty.clone()))
            .collect();
        if payer.other_mana.is_empty() || self.mana_left_after_tapping(payer, &everyone) {
            return creatures;
        }
        creatures.sort_by_key(|(_, _, power)| std::cmp::Reverse(*power));
        let mut team: Vec<(GroupId, Qty)> = Vec::new();
        for (creature, qty, _) in &creatures {
            let copies = qty
                .to_i64()
                .and_then(|copies| u32::try_from(copies).ok())
                .unwrap_or(u32::MAX);
            let (mut fits, mut too_many) = (0, copies.saturating_add(1));
            while too_many - fits > 1 {
                let count = fits + (too_many - fits) / 2;
                let mut with = team.clone();
                with.push((*creature, Qty::from(u64::from(count))));
                if self.mana_left_after_tapping(payer, &with) {
                    fits = count;
                } else {
                    too_many = count;
                }
            }
            if fits > 0 {
                team.push((*creature, Qty::from(u64::from(fits))));
            }
        }
        creatures
            .into_iter()
            .filter_map(|(creature, _, power)| {
                let (_, qty) = team.iter().find(|(tapped, _)| *tapped == creature)?;
                Some((creature, qty.clone(), power))
            })
            .collect()
    }

    pub(crate) fn has_the_team(&self, payer: &KeywordCostPayer, power: u32) -> bool {
        total_power(&self.team_to_tap(payer)) >= i64::from(power)
    }

    pub(crate) fn tap_team(&mut self, team: &[(GroupId, Qty)]) {
        for (creature, qty) in team {
            if let Some(tapped) =
                self.modify_battlefield_state(*creature, qty, |state| state.tapped = true)
            {
                self.emit_becomes_tapped(tapped, qty.clone());
            }
        }
    }
}

use crate::game::Game;
use crate::keyword_costs::KeywordCostPayer;
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::card_type::CardType;
use mtg_ir::mana::ManaCost;

impl Game {
    pub(crate) fn waterbend_options(
        &self,
        seat: usize,
        exclude: Option<GroupId>,
    ) -> Vec<(GroupId, Qty)> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| {
                self.effective_controller(g) == seat
                    && !g.state.tapped
                    && self.with_characteristics(g, |c| {
                        c.card_types.contains(&CardType::Artifact)
                            || c.card_types.contains(&CardType::Creature)
                    })
            })
            .map(|g| {
                let own = Qty::from(u64::from(exclude == Some(g.id)));
                (g.id, &g.qty - &own)
            })
            .filter(|(_, qty)| qty.is_positive())
            .collect()
    }

    pub(crate) fn can_pay_waterbend(&self, payer: &KeywordCostPayer, cost: &ManaCost) -> bool {
        let spent = payer.source.filter(|_| payer.spends_source);
        let total = payer.other_mana.add(cost);
        let mut sources = self.mana_sources(payer.seat, &[], None);
        for source in &mut sources {
            if Some(source.group) == spent {
                source.qty = &source.qty - &Qty::ONE;
            }
        }
        let mut helpers = self.waterbend_options(payer.seat, spent);
        helpers.sort_by_key(|(id, _)| sources.iter().any(|s| s.group == *id));
        let pool = self.spendable_pool(payer.seat, None);
        for tapped in 0..=cost.generic {
            let mut left = i64::from(tapped);
            let mut rest = sources.clone();
            for (id, qty) in &helpers {
                let taken = qty.to_i64().unwrap_or(i64::MAX).min(left);
                left -= taken;
                if let Some(source) = rest.iter_mut().find(|s| s.group == *id) {
                    let free = &source.qty - &Qty::from(taken);
                    source.qty = free;
                }
            }
            if left > 0 {
                break;
            }
            rest.retain(|s| s.qty.is_positive());
            let reduced = ManaCost {
                generic: total.generic - tapped,
                ..total.clone()
            };
            if self.plan_affordable(payer.seat, &pool, &rest, &reduced) {
                return true;
            }
        }
        self.payable_by_hand(payer.seat, &total, None, spent)
    }

    pub(crate) fn tap_for_waterbend(
        &mut self,
        cost: &ManaCost,
        taps: &[(GroupId, Qty)],
    ) -> ManaCost {
        let mut tapped = 0;
        for (id, qty) in taps {
            let now = self.modify_battlefield_state(*id, qty, |s| s.tapped = true);
            self.emit_becomes_tapped(now.unwrap_or(*id), qty.clone());
            tapped += qty.to_usize().unwrap_or(0) as u32;
        }
        ManaCost {
            generic: cost.generic.saturating_sub(tapped),
            ..cost.clone()
        }
    }
}

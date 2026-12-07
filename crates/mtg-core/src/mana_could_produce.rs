//! Mana of a type that permanents "could produce" (rules 106.5 and 106.7).

use crate::game::*;
use crate::object::GroupId;
use mtg_ir::Filter;
use mtg_ir::ability::Ability;
use mtg_ir::effect::Effect;
use mtg_ir::mana::ManaColor;
use mtg_ir::mana_production::ManaProduction;
use std::collections::{BTreeSet, HashMap};

impl Game {
    /// The types of mana that the permanents matching `filter` could produce, seen from
    /// `seat` with `source` as the object that asks. The abilities are read as if they were to
    /// resolve now, and their costs are ignored (rule 106.7). Abilities that themselves look at
    /// what other permanents could produce are followed until nothing new turns up, so two
    /// such permanents that look at each other add nothing the others lack. Without any type
    /// the list is empty, and then no mana is produced (rule 106.5).
    pub(crate) fn mana_types_could_produce(
        &self,
        seat: usize,
        source: GroupId,
        filter: &Filter,
        any_type: bool,
    ) -> Vec<ManaColor> {
        let mut known: HashMap<GroupId, BTreeSet<ManaColor>> = HashMap::new();
        let mut looking: Vec<(GroupId, usize, Filter)> = Vec::new();
        for g in &self.battlefield.groups {
            if !self.has_card_def(&g.state.kind) {
                continue;
            }
            let set = known.entry(g.id).or_default();
            for ab in &self.abilities_in_play(g) {
                let Ability::Activated {
                    effects,
                    is_mana_ability: true,
                    ..
                } = ab
                else {
                    continue;
                };
                for eff in effects {
                    let Effect::AddMana { mana, .. } = eff else {
                        continue;
                    };
                    match mana {
                        ManaProduction::Fixed(cost) => {
                            for (c, n) in [
                                (ManaColor::White, cost.white),
                                (ManaColor::Blue, cost.blue),
                                (ManaColor::Black, cost.black),
                                (ManaColor::Red, cost.red),
                                (ManaColor::Green, cost.green),
                            ] {
                                if n > 0 {
                                    set.insert(c);
                                }
                            }
                            if cost.colorless + cost.generic > 0 {
                                set.insert(ManaColor::Colorless);
                            }
                        }
                        ManaProduction::Flexible { options, .. } => {
                            set.extend(options.iter().copied());
                        }
                        ManaProduction::ChosenColor { .. } => {
                            if let Some(mtg_ir::ChosenValue::Color { color }) =
                                self.ability_chosen(g.id, &g.state)
                            {
                                set.extend(color.to_mana_color());
                            }
                        }
                        ManaProduction::CommanderColorIdentity { .. } => {
                            set.extend(self.commander_mana_options(self.effective_controller(g)));
                        }
                        ManaProduction::Circled => {
                            set.extend(self.circled_colors(g.id));
                        }
                        ManaProduction::CouldProduce { filter, .. } => {
                            looking.push((g.id, self.effective_controller(g), filter.clone()));
                        }
                    }
                }
            }
        }
        // Follow the abilities that look at other permanents until nothing changes.
        loop {
            let mut changed = false;
            for (who, controller, f) in &looking {
                let mut add = BTreeSet::new();
                for g in &self.battlefield.groups {
                    if self.matches_static_ability_filter(g, f, *who, *controller)
                        && let Some(s) = known.get(&g.id)
                    {
                        add.extend(s.iter().copied());
                    }
                }
                let entry = known.entry(*who).or_default();
                let before = entry.len();
                entry.extend(add);
                changed |= entry.len() != before;
            }
            if !changed {
                break;
            }
        }
        let mut out = BTreeSet::new();
        for g in &self.battlefield.groups {
            if self.matches_static_ability_filter(g, filter, source, seat)
                && let Some(s) = known.get(&g.id)
            {
                out.extend(s.iter().copied());
            }
        }
        if !any_type {
            out.remove(&ManaColor::Colorless);
        }
        out.into_iter().collect()
    }
}

use crate::actions::create::make_incubator;
use crate::catalog::TokenDef;
use crate::game::Game;
use crate::object::ObjectKind;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::ability::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::{CounterKind, ObjRef};

impl Game {
    pub(crate) fn action_incubate(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let Effect::Incubate { count, player } = eff else {
            return;
        };
        let n = self.eval_context_value(count, context);
        let recipients = self.eval_context_player(player, controller, context);
        let source = context
            .source_snapshot
            .as_ref()
            .and_then(|snap| match &snap.state.kind {
                ObjectKind::Card(card_id) => Some(card_id.clone()),
                ObjectKind::Token(_) => None,
                ObjectKind::Ability(ab) => ab.source_card_id.clone(),
            });
        let transform_ability = Ability::Activated {
            costs: vec![Cost::Mana(ManaCost {
                generic: 2,
                ..Default::default()
            })],
            effects: vec![Effect::Transform {
                target: Affected::Ref(ObjRef::Source),
            }],
            is_mana_ability: false,
            restrictions: Vec::new(),
            keyword: None,
        };
        for p in recipients {
            let mut token_def = TokenDef {
                subtypes: vec!["Incubator".to_string()],
                abilities: vec![transform_ability.clone()],
                source: source.clone(),
                ..TokenDef::new("Incubator", vec![CardType::Artifact], None, None)
            };
            make_incubator(&mut token_def);
            let created = self.create_tokens_for(p, token_def, context.batch_qty.clone());
            for (gid, qty) in created {
                if let Some(g) = self.battlefield.find(gid) {
                    step_res.objects.push(crate::resolution::StepResultItem {
                        group_id: gid,
                        qty: qty.clone(),
                        snapshot: crate::zone::ObjectSnapshot {
                            old_group_id: gid,
                            state: g.state.clone(),
                            zone: crate::zone::ZoneId::Battlefield,
                            types: None,
                        },
                    });
                }
                if n > Qty::ZERO {
                    let scaled = &n * &Qty::from(self.counters_put_factor(p, CounterKind::P1P1));
                    self.apply_and_execute_event(PendingEvent::PutCounters {
                        object: gid,
                        controller: p,
                        counter: CounterKind::P1P1,
                        count: scaled,
                        qty,
                    });
                }
            }
        }
    }
}

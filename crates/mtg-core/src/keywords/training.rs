use crate::events::{GameEventKind, TriggerContext};
use crate::game::Game;
use crate::layers::FilterSource;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::Value;
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

pub(super) fn trigger() -> TriggeredAbility {
    let stronger = Filter::And(vec![
        Filter::HasType(CardType::Creature),
        Filter::stronger_than_source(),
    ]);
    super::event_trigger(
        EventPattern::AttacksWith {
            filter: Filter::SelfRef,
            others: stronger,
            count: 1,
        },
        vec![Effect::KeywordCounters {
            keyword: KeywordId::Training,
            count: Value::Fixed(Qty::ONE),
        }],
    )
}

impl Game {
    pub(crate) fn attacks_with_others(
        &self,
        event: &GameEventKind,
        (filter, others, count): (&Filter, &Filter, u32),
        source: FilterSource,
        controller: usize,
    ) -> Option<TriggerContext> {
        let GameEventKind::Attacks {
            attacker,
            defender_seat,
        } = event
        else {
            return None;
        };
        let matches = |id: GroupId, filter: &Filter| {
            self.battlefield.find(id).is_some_and(|group| {
                self.matches_static_ability_filter(group, filter, source, controller)
            })
        };
        if !matches(*attacker, filter) {
            return None;
        }
        let mut found = Qty::ZERO;
        for attack in &self.attacks {
            if matches(attack.attacker_group, others) {
                found += &attack.qty;
                if attack.attacker_group == *attacker {
                    found = &found - &Qty::ONE;
                }
            }
        }
        (found >= Qty::from(i64::from(count))).then(|| TriggerContext {
            triggering_object: self
                .snapshot_object(*attacker, ZoneId::Battlefield)
                .map(Box::new),
            triggering_player: Some(*defender_seat),
            amount: Some(Qty::ONE),
            damaged_object: None,
        })
    }
}

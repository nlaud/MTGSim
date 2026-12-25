use crate::ability::{Ability, OpeningHandAbility, SpecialAction, StaticAbility};
use crate::continuous::{ContinuousModification, TriggerCause};
use crate::copiable::CopiableValues;
use crate::cost::Cost;
use crate::effect::{Affected, CombatEntry, DefenderSpec, DieResultRow, Effect};
use crate::filter::Filter;
use crate::mana::Color;
use crate::mana_production::{ManaProduction, ManaRestriction};
use crate::mode::{Mode, Modes};
use crate::obj_ref::{ObjRef, PlayerRef, Value};
use crate::player_stat::PlayerStat;
use crate::replacement::{
    AsEntersChoice, DamageModification, EnterCharacteristicOption, LifeGainModification,
    ReplacementEffect, ReplacementKind,
};
use crate::target::{TargetFilter, TargetSpec};
use crate::trigger::{
    AttackTargetFilter, Condition, DamageTargetFilter, EventPattern, PlayerFilter, Trigger,
    TriggeredAbility,
};

pub trait VisitMut: Sized {
    fn visit_ability(&mut self, node: &mut Ability) {
        visit_ability_mut(self, node);
    }

    fn visit_static_ability(&mut self, node: &mut StaticAbility) {
        visit_static_ability_mut(self, node);
    }

    fn visit_triggered_ability(&mut self, node: &mut TriggeredAbility) {
        visit_triggered_ability_mut(self, node);
    }

    fn visit_opening_hand_ability(&mut self, node: &mut OpeningHandAbility) {
        visit_opening_hand_ability_mut(self, node);
    }

    fn visit_special_action(&mut self, node: &mut SpecialAction) {
        visit_special_action_mut(self, node);
    }

    fn visit_effect(&mut self, node: &mut Effect) {
        visit_effect_mut(self, node);
    }

    fn visit_affected(&mut self, node: &mut Affected) {
        visit_affected_mut(self, node);
    }

    fn visit_filter(&mut self, node: &mut Filter) {
        visit_filter_mut(self, node);
    }

    fn visit_target_filter(&mut self, node: &mut TargetFilter) {
        visit_target_filter_mut(self, node);
    }

    fn visit_target_spec(&mut self, node: &mut TargetSpec) {
        visit_target_spec_mut(self, node);
    }

    fn visit_continuous_modification(&mut self, node: &mut ContinuousModification) {
        visit_continuous_modification_mut(self, node);
    }

    fn visit_copiable_values(&mut self, node: &mut CopiableValues) {
        visit_copiable_values_mut(self, node);
    }

    fn visit_cost(&mut self, node: &mut Cost) {
        visit_cost_mut(self, node);
    }

    fn visit_condition(&mut self, node: &mut Condition) {
        visit_condition_mut(self, node);
    }

    fn visit_trigger(&mut self, node: &mut Trigger) {
        visit_trigger_mut(self, node);
    }

    fn visit_event_pattern(&mut self, node: &mut EventPattern) {
        visit_event_pattern_mut(self, node);
    }

    fn visit_player_filter(&mut self, node: &mut PlayerFilter) {
        visit_player_filter_mut(self, node);
    }

    fn visit_player_ref(&mut self, node: &mut PlayerRef) {
        visit_player_ref_mut(self, node);
    }

    fn visit_value(&mut self, node: &mut Value) {
        visit_value_mut(self, node);
    }

    fn visit_player_stat(&mut self, node: &mut PlayerStat) {
        visit_player_stat_mut(self, node);
    }

    fn visit_damage_target_filter(&mut self, node: &mut DamageTargetFilter) {
        visit_damage_target_filter_mut(self, node);
    }

    fn visit_attack_target_filter(&mut self, node: &mut AttackTargetFilter) {
        visit_attack_target_filter_mut(self, node);
    }

    fn visit_mana_production(&mut self, node: &mut ManaProduction) {
        visit_mana_production_mut(self, node);
    }

    fn visit_mana_restriction(&mut self, node: &mut ManaRestriction) {
        visit_mana_restriction_mut(self, node);
    }

    fn visit_mode(&mut self, node: &mut Mode) {
        visit_mode_mut(self, node);
    }

    fn visit_modes(&mut self, node: &mut Modes) {
        visit_modes_mut(self, node);
    }

    fn visit_replacement_effect(&mut self, node: &mut ReplacementEffect) {
        visit_replacement_effect_mut(self, node);
    }

    fn visit_replacement_kind(&mut self, node: &mut ReplacementKind) {
        visit_replacement_kind_mut(self, node);
    }

    fn visit_as_enters_choice(&mut self, node: &mut AsEntersChoice) {
        visit_as_enters_choice_mut(self, node);
    }

    fn visit_enter_characteristic_option(&mut self, node: &mut EnterCharacteristicOption) {
        visit_enter_characteristic_option_mut(self, node);
    }

    fn visit_damage_modification(&mut self, node: &mut DamageModification) {
        visit_damage_modification_mut(self, node);
    }

    fn visit_life_gain_modification(&mut self, node: &mut LifeGainModification) {
        visit_life_gain_modification_mut(self, node);
    }

    fn visit_trigger_cause(&mut self, node: &mut TriggerCause) {
        visit_trigger_cause_mut(self, node);
    }

    fn visit_combat_entry(&mut self, node: &mut CombatEntry) {
        visit_combat_entry_mut(self, node);
    }

    fn visit_defender_spec(&mut self, node: &mut DefenderSpec) {
        visit_defender_spec_mut(self, node);
    }

    fn visit_die_result_row(&mut self, node: &mut DieResultRow) {
        visit_die_result_row_mut(self, node);
    }

    fn visit_obj_ref(&mut self, _node: &mut ObjRef) {}

    fn visit_color(&mut self, _node: &mut Color) {}

    fn visit_subtype(&mut self, _node: &mut String) {}
}

pub fn visit_ability_mut<V: VisitMut>(v: &mut V, node: &mut Ability) {
    match node {
        Ability::Spell(effects) => {
            for e in effects {
                v.visit_effect(e);
            }
        }
        Ability::Activated {
            costs,
            effects,
            is_mana_ability: _,
            restrictions,
            keyword: _,
        } => {
            for r in restrictions {
                if let crate::ability::ActivationRestriction::OnlyIf(condition) = r {
                    v.visit_condition(condition);
                }
            }
            for c in costs {
                v.visit_cost(c);
            }
            for e in effects {
                v.visit_effect(e);
            }
        }
        Ability::Triggered(ta) => v.visit_triggered_ability(ta),
        Ability::Static(sa) => v.visit_static_ability(sa),
        Ability::OpeningHand(oh) => v.visit_opening_hand_ability(oh),
        Ability::ColorIndicator(colors) => {
            for c in colors {
                v.visit_color(c);
            }
        }
        Ability::SpecialAction(sa) => v.visit_special_action(sa),
        Ability::KeywordWith(ka) => visit_keyword_ability_mut(v, ka),
        Ability::Keyword(_)
        | Ability::CastOnlyAfterUpkeep { .. }
        | Ability::CastOnlyAtCombatTiming(_) => {}
    }
}

fn visit_keyword_ability_mut<V: VisitMut>(v: &mut V, node: &mut crate::keyword::KeywordAbility) {
    if let Some(crate::keyword::KeywordQuality::Filter(filter)) = &mut node.quality {
        v.visit_filter(filter);
    }
    if let Some(value) = &mut node.value {
        v.visit_value(value);
    }
    for cost in &mut node.cost {
        v.visit_cost(cost);
    }
}

pub fn visit_static_ability_mut<V: VisitMut>(v: &mut V, node: &mut StaticAbility) {
    v.visit_filter(&mut node.filter);
    for m in &mut node.modifications {
        v.visit_continuous_modification(m);
    }
    if let Some(cond) = &mut node.condition {
        v.visit_condition(cond);
    }
    if let Some(repl) = &mut node.replacement {
        v.visit_replacement_effect(repl);
    }
}

pub fn visit_triggered_ability_mut<V: VisitMut>(v: &mut V, node: &mut TriggeredAbility) {
    v.visit_trigger(&mut node.trigger);
    for e in &mut node.effects {
        v.visit_effect(e);
    }
    if let Some(cond) = &mut node.intervening_if {
        v.visit_condition(cond);
    }
}

pub fn visit_opening_hand_ability_mut<V: VisitMut>(v: &mut V, node: &mut OpeningHandAbility) {
    match node {
        OpeningHandAbility::Reveal { effects } => {
            for e in effects {
                v.visit_effect(e);
            }
        }
        OpeningHandAbility::MulliganExileAndDraw | OpeningHandAbility::BeginOnBattlefield => {}
    }
}

pub fn visit_special_action_mut<V: VisitMut>(v: &mut V, node: &mut SpecialAction) {
    match node {
        SpecialAction::IgnorePreviousStatic { cost, .. } => {
            for c in cost {
                v.visit_cost(c);
            }
        }
        SpecialAction::DiscardSelf => {}
    }
}

pub fn visit_effect_mut<V: VisitMut>(v: &mut V, node: &mut Effect) {
    match node {
        Effect::GrantToCards { cards, abilities } => {
            v.visit_affected(cards);
            for ability in abilities {
                v.visit_ability(ability);
            }
        }
        Effect::CastForMadness { cost } | Effect::CastForMiracle { cost } => {
            for part in cost {
                v.visit_cost(part);
            }
        }
        Effect::DealDamage { target, amount }
        | Effect::DealDamageExcessToController { target, amount } => {
            v.visit_affected(target);
            v.visit_value(amount);
        }
        Effect::DealDamageFrom {
            source,
            target,
            amount,
        } => {
            v.visit_obj_ref(source);
            v.visit_affected(target);
            v.visit_value(amount);
        }
        Effect::Draw { count, player }
        | Effect::GainLife {
            amount: count,
            player,
        }
        | Effect::Mill { count, player }
        | Effect::Discard { count, player }
        | Effect::LoseLife {
            amount: count,
            player,
        }
        | Effect::ExileTopOfLibrary { count, player, .. }
        | Effect::PutTopIntoHand { count, player }
        | Effect::SetLife {
            player,
            value: count,
        }
        | Effect::GivePlayerCounters {
            player,
            counter: _,
            count,
        } => {
            v.visit_value(count);
            v.visit_player_ref(player);
        }
        Effect::DrawRevealDiscardUnlessLand { player }
        | Effect::DiscardHand { player }
        | Effect::PlayCardIfAble { player, .. }
        | Effect::PutTopOntoBattlefield { player }
        | Effect::ControlPlayer { player }
        | Effect::BecomeMonarch { player }
        | Effect::TakeInitiative { player }
        | Effect::RadiationCheck { player }
        | Effect::IncreaseSpeed { player }
        | Effect::GameResult { player, .. }
        | Effect::CreateNamedToken { player, .. } => {
            v.visit_player_ref(player);
        }
        Effect::ReturnCard { target, .. }
        | Effect::CounterSpell { target }
        | Effect::Attach { target }
        | Effect::PutInLibrary { target, .. }
        | Effect::PreventAllDamageFrom { target, .. }
        | Effect::AttachCreatedToken { target }
        | Effect::Retarget { target, .. } => {
            v.visit_target_spec(target);
        }
        Effect::AttachEntering { object, target } => {
            v.visit_obj_ref(object);
            v.visit_target_spec(target);
        }
        Effect::MoveAllCounters { from, to } => {
            v.visit_obj_ref(from);
            v.visit_affected(to);
        }
        Effect::MayCastExiled { object } | Effect::CastExiled { object, .. } => {
            v.visit_obj_ref(object);
        }
        Effect::Destroy { target, .. }
        | Effect::Regenerate { target }
        | Effect::ScalePt { target, .. }
        | Effect::DoubleCounters { target, .. } => v.visit_affected(target),
        Effect::DoubleLife { player } | Effect::DoubleMana { player } => {
            v.visit_player_ref(player);
        }
        Effect::Fight { first, second } | Effect::ExchangeControl { first, second } => {
            v.visit_affected(first);
            v.visit_affected(second);
        }
        Effect::ExchangeLifeTotals { first, second } => {
            v.visit_player_ref(first);
            v.visit_player_ref(second);
        }
        Effect::ExchangeZones { player, .. } => {
            v.visit_player_ref(player);
        }
        Effect::ExchangeLifeWithToughness { player, target, .. } => {
            v.visit_player_ref(player);
            v.visit_affected(target);
        }
        Effect::CopySpellTimes { target, count, .. } => {
            v.visit_affected(target);
            v.visit_value(count);
        }
        Effect::NextSpellGains { filter, gains } => {
            v.visit_filter(filter);
            for ability in gains {
                v.visit_ability(ability);
            }
        }
        Effect::Exile { target, .. }
        | Effect::Sacrifice { target, .. }
        | Effect::Tap { target }
        | Effect::Untap { target }
        | Effect::CopySpell { target, .. }
        | Effect::CopyAbility { target, .. }
        | Effect::Transform { target }
        | Effect::Flip { target }
        | Effect::ExileFaceDown { target }
        | Effect::ReselectAttack { target }
        | Effect::ExchangeText { target }
        | Effect::ChangeText { target, .. }
        | Effect::CastCopy { cards: target, .. }
        | Effect::NoteCardName { card: target }
        | Effect::Flicker { target, .. }
        | Effect::SetPrepared { target, .. }
        | Effect::UnlockDoor { target }
        | Effect::LockDoor { target }
        | Effect::TurnFaceDown { target }
        | Effect::TurnFaceUp { target }
        | Effect::RevealFaceDown { target, .. }
        | Effect::ReturnToHand { target }
        | Effect::PutOnTopOfLibrary { target }
        | Effect::ContinuousMod {
            affected: target, ..
        } => {
            v.visit_affected(target);
        }
        Effect::CreateToken {
            count,
            colors,
            subtypes,
            abilities,
            player,
            ..
        } => {
            v.visit_value(count);
            for c in colors {
                v.visit_color(c);
            }
            for st in subtypes {
                v.visit_subtype(st);
            }
            for ab in abilities {
                v.visit_ability(ab);
            }
            v.visit_player_ref(player);
        }
        Effect::PutCounters { target, count, .. }
        | Effect::RemoveCounters { target, count, .. } => {
            v.visit_affected(target);
            v.visit_value(count);
        }
        Effect::MoveCounters {
            from,
            to,
            counter: _,
            count,
        } => {
            v.visit_affected(from);
            v.visit_affected(to);
            v.visit_value(count);
        }
        Effect::CounterUnlessPays { cost }
        | Effect::PayAnyNumberOfTimes { cost }
        | Effect::BecomeAura { end_cost: cost } => {
            for c in cost {
                v.visit_cost(c);
            }
        }
        Effect::UnlessPays {
            cost,
            effects,
            if_paid: _,
            otherwise,
        } => {
            for c in cost {
                v.visit_cost(c);
            }
            for effect in effects {
                v.visit_effect(effect);
            }
            for effect in otherwise {
                v.visit_effect(effect);
            }
        }
        Effect::Continuous {
            affected,
            modifications,
            duration: _,
        } => {
            v.visit_affected(affected);
            for m in modifications {
                v.visit_continuous_modification(m);
            }
        }
        Effect::AddMana { player, mana } => {
            v.visit_player_ref(player);
            v.visit_mana_production(mana);
        }
        Effect::AddRestrictedMana {
            player,
            mana,
            restriction,
        } => {
            v.visit_player_ref(player);
            v.visit_mana_production(mana);
            v.visit_mana_restriction(restriction);
        }
        Effect::CreateDelayedTrigger { ability, .. } | Effect::ReflexiveTrigger { ability } => {
            v.visit_triggered_ability(ability);
        }
        Effect::GrantTrigger {
            target, ability, ..
        } => {
            v.visit_affected(target);
            v.visit_triggered_ability(ability);
        }
        Effect::Conditional { condition, effects } => {
            v.visit_condition(condition);
            for e in effects {
                v.visit_effect(e);
            }
        }
        Effect::SelfReplacement {
            condition,
            replacement,
            replaced,
        } => {
            v.visit_condition(condition);
            for e in replacement {
                v.visit_effect(e);
            }
            v.visit_effect(replaced);
        }
        Effect::CreateReplacement {
            replacement,
            duration: _,
        } => {
            v.visit_replacement_effect(replacement);
        }
        Effect::CreateTokenCopy {
            target,
            count,
            exceptions,
            player,
        } => {
            v.visit_target_spec(target);
            v.visit_value(count);
            for ex in exceptions {
                v.visit_continuous_modification(ex);
            }
            v.visit_player_ref(player);
        }
        Effect::CreateTokenCopyOf {
            object,
            count,
            exceptions,
            player,
        } => {
            v.visit_obj_ref(object);
            v.visit_value(count);
            for ex in exceptions {
                v.visit_continuous_modification(ex);
            }
            v.visit_player_ref(player);
        }
        Effect::CreateTokenCopyOfSource {
            count,
            exceptions,
            player,
        } => {
            v.visit_value(count);
            for ex in exceptions {
                v.visit_continuous_modification(ex);
            }
            v.visit_player_ref(player);
        }
        Effect::Modal(modes) => v.visit_modes(modes),
        Effect::EnterCombat { object, entry } => {
            v.visit_affected(object);
            v.visit_combat_entry(entry);
        }
        Effect::DealDamageDivided { target, amount } => {
            v.visit_target_spec(target);
            v.visit_value(amount);
        }
        Effect::NoteAmount { value } => v.visit_value(value),
        Effect::PumpByValue {
            affected,
            power,
            toughness,
        } => {
            v.visit_affected(affected);
            v.visit_value(power);
            v.visit_value(toughness);
        }
        Effect::PreventDamageFromChosenSource {
            source_filter,
            target,
            amount,
        } => {
            if let Some(f) = source_filter {
                v.visit_filter(f);
            }
            v.visit_damage_target_filter(target);
            if let Some(val) = amount {
                v.visit_value(val);
            }
        }
        Effect::ReturnAllFromGraveyard { filter, to: _ }
        | Effect::PutSticker { class: _, filter } => {
            v.visit_filter(filter);
        }
        Effect::FlipCoin {
            player,
            check_face_only: _,
            on_win,
            on_lose,
            on_heads,
            on_tails,
        } => {
            v.visit_player_ref(player);
            for e in on_win
                .iter_mut()
                .chain(on_lose)
                .chain(on_heads)
                .chain(on_tails)
            {
                v.visit_effect(e);
            }
        }
        Effect::RollDie {
            player,
            results_table,
            effects,
            on_doubles,
            ..
        } => {
            v.visit_player_ref(player);
            for row in results_table {
                v.visit_die_result_row(row);
            }
            for e in effects.iter_mut().chain(on_doubles) {
                v.visit_effect(e);
            }
        }
        Effect::BecomeCopy {
            target,
            duration: _,
            becomers,
        } => {
            v.visit_target_spec(target);
            if let Some(f) = becomers {
                v.visit_filter(f);
            }
        }
        Effect::CopyForEachCouldTarget { spell, candidates } => {
            v.visit_affected(spell);
            v.visit_target_filter(candidates);
        }
        Effect::CopyWithTarget { spell, new_target } => {
            v.visit_affected(spell);
            v.visit_target_spec(new_target);
        }
        Effect::RestartGame {
            leave_in_exile,
            then_battlefield: _,
        } => {
            if let Some(f) = leave_in_exile {
                v.visit_filter(f);
            }
        }
        Effect::PutExiledToGraveyard { owner } => v.visit_player_filter(owner),
        Effect::SacrificeChoice {
            player,
            filter,
            count,
        } => {
            v.visit_player_ref(player);
            v.visit_filter(filter);
            v.visit_value(count);
        }
        Effect::TakeFromOutsideGame { filter, player } => {
            v.visit_filter(filter);
            v.visit_player_ref(player);
        }
        Effect::Scry { count, player }
        | Effect::Surveil { count, player }
        | Effect::Fateseal { count, player }
        | Effect::RevealCards { count, player, .. }
        | Effect::DrawAndReveal { count, player, .. } => {
            v.visit_value(count);
            v.visit_player_ref(player);
        }
        Effect::Shuffle { player, .. } => {
            v.visit_player_ref(player);
        }
        Effect::ShuffleIntoLibrary { objects, library } => {
            v.visit_affected(objects);
            v.visit_player_ref(library);
        }
        Effect::RevealUntil {
            player,
            filter,
            count,
            ..
        } => {
            v.visit_player_ref(player);
            v.visit_filter(filter);
            v.visit_value(count);
        }
        Effect::SearchLibrary {
            searcher,
            library_owner,
            filter,
            count,
            ..
        } => {
            v.visit_player_ref(searcher);
            v.visit_player_ref(library_owner);
            if let Some(f) = filter {
                v.visit_filter(f);
            }
            v.visit_value(count);
        }
        Effect::LookAtTop {
            player,
            count,
            pick_count,
            filter,
            ..
        } => {
            v.visit_player_ref(player);
            v.visit_value(count);
            v.visit_value(pick_count);
            if let Some(f) = filter {
                v.visit_filter(f);
            }
        }
        Effect::Detain { target }
        | Effect::Explore { target }
        | Effect::HealDamage { target }
        | Effect::PhaseOut { target, .. }
        | Effect::BecomeBlocked { target }
        | Effect::Suspect { target }
        | Effect::EndSuspected { target }
        | Effect::BecomeSaddled { target }
        | Effect::Harness { target } => {
            v.visit_affected(target);
        }
        Effect::Connive { target, count } => {
            v.visit_affected(target);
            v.visit_value(count);
        }
        Effect::Incubate { count, player } => {
            v.visit_value(count);
            v.visit_player_ref(player);
        }
        Effect::Recruit { player } | Effect::RingTempts { player } => {
            v.visit_player_ref(player);
        }
        Effect::VillainousChoice {
            player,
            effects_a,
            effects_b,
            ..
        } => {
            v.visit_player_ref(player);
            for e in effects_a {
                v.visit_effect(e);
            }
            for e in effects_b {
                v.visit_effect(e);
            }
        }
        Effect::Endure { target, count } => {
            v.visit_affected(target);
            v.visit_value(count);
        }
        Effect::SacrificeAtTheEndStep { object } => v.visit_obj_ref(object),
        Effect::Firebend { count } => v.visit_value(count),
        Effect::GainSuspend { target }
        | Effect::BecomePlotted { target }
        | Effect::ExileWarped { target }
        | Effect::MayPlay { target, .. }
        | Effect::BecomeForetold { target, .. } => {
            v.visit_affected(target);
        }
        Effect::PlayExiled { .. }
        | Effect::Cascade
        | Effect::Demonstrate
        | Effect::Pair(_)
        | Effect::SwapWithAuraInHand => {}
        Effect::Ripple { count } | Effect::Fabricate { count } => v.visit_value(count),
        Effect::Mentor { target } => v.visit_target_spec(target),
        Effect::TimeTravel { player } => {
            v.visit_player_ref(player);
        }
        Effect::Discover { player, value } => {
            v.visit_player_ref(player);
            v.visit_value(value);
        }
        Effect::Blight { player, count } => {
            v.visit_player_ref(player);
            v.visit_value(count);
        }
        Effect::Airbend { target } | Effect::Assimilate { target } => {
            v.visit_affected(target);
        }
        Effect::Earthbend { target, count } | Effect::Awaken { target, count } => {
            v.visit_target_spec(target);
            v.visit_value(count);
        }
        Effect::Backup {
            target,
            count,
            abilities,
        } => {
            v.visit_target_spec(target);
            v.visit_value(count);
            for ability in abilities {
                v.visit_ability(ability);
            }
        }
        Effect::EmpowerJace { player, count } => {
            v.visit_player_ref(player);
            v.visit_value(count);
        }
        Effect::ReturnEarthbent => {}
        Effect::Clash { with } => v.visit_player_ref(with),
        Effect::Vote { .. } | Effect::Learn => {}
        Effect::Monstrosity { count } => {
            v.visit_value(count);
        }
        Effect::KeywordCounters { count, .. } => v.visit_value(count),
        Effect::Proliferate
        | Effect::Populate
        | Effect::Exploit
        | Effect::Encode
        | Effect::Myriad => {}
        Effect::Bolster { count } | Effect::Adapt { count } | Effect::Amass { count, .. } => {
            v.visit_value(count);
        }
        Effect::Support { target } => {
            v.visit_target_spec(target);
        }
        Effect::Goad { target } | Effect::ExileHaunting { target } => {
            v.visit_affected(target);
        }
        Effect::EachPlayerLosesLifeUnless {
            life,
            sacrifice_filter,
            ..
        } => {
            v.visit_value(life);
            if let Some(f) = sacrifice_filter {
                v.visit_filter(f);
            }
        }
        Effect::Manifest { player, count, .. } => {
            v.visit_player_ref(player);
            v.visit_value(count);
        }
        Effect::CreateEmblem { player, abilities } => {
            v.visit_player_ref(player);
            for ab in abilities {
                v.visit_ability(ab);
            }
        }
        Effect::CounterAllSpells { filter, .. } => {
            if let Some(filter) = filter {
                v.visit_filter(filter);
            }
        }
        Effect::Unattach
        | Effect::AttachToCreatedToken
        | Effect::UnearthSource
        | Effect::ReturnCrafted
        | Effect::TokenOfSource(_)
        | Effect::SacrificeEncored(_)
        | Effect::Venture
        | Effect::NextCardText
        | Effect::GiveGift(_)
        | Effect::VentureInto { .. }
        | Effect::ReturnExiledWith { .. }
        | Effect::TurnStructure { .. }
        | Effect::MayCastResult { .. }
        | Effect::ChooseColor
        | Effect::ChooseSector
        | Effect::LimitBlocksToSectors
        | Effect::NextSpellCostReduction { .. }
        | Effect::SeparateIntoPiles { .. }
        | Effect::EachPlayerChoosesParty
        | Effect::RerollStoredDice { .. }
        | Effect::CastNotedCopy { .. }
        | Effect::CastCopyByName { .. }
        | Effect::Meld { .. }
        | Effect::BecomeSolved
        | Effect::BecomeDayNight { .. }
        | Effect::EndTurnOrPhase { .. }
        | Effect::StationCounters
        | Effect::OpenAttraction
        | Effect::SetClassLevel { .. }
        | Effect::ReturnSource { .. }
        | Effect::ReturnGranter { .. } => {}
    }
}

pub fn visit_affected_mut<V: VisitMut>(v: &mut V, node: &mut Affected) {
    match node {
        Affected::Target(spec) => v.visit_target_spec(spec),
        Affected::Filtered(filter) | Affected::Chosen(filter) => v.visit_filter(filter),
        Affected::Players(player) => v.visit_player_ref(player),
        Affected::Ref(obj) => v.visit_obj_ref(obj),
    }
}

pub fn visit_filter_mut<V: VisitMut>(v: &mut V, node: &mut Filter) {
    match node {
        Filter::HasSubtype(st) => v.visit_subtype(st),
        Filter::Color(c) => v.visit_color(c),
        Filter::PropertyCompare { value, .. } => v.visit_value(value),
        Filter::And(parts) | Filter::Or(parts) => {
            for f in parts {
                v.visit_filter(f);
            }
        }
        Filter::Not(inner)
        | Filter::SpellCast(inner)
        | Filter::Targets(inner)
        | Filter::TargetsOnly(inner) => v.visit_filter(inner),
        Filter::ControlledBy(player) => v.visit_player_ref(player),
        Filter::SelfRef
        | Filter::TriggeredAbility
        | Filter::ActivatedAbility
        | Filter::AttachedToSelf
        | Filter::HasType(_)
        | Filter::HasSupertype(_)
        | Filter::Named(_)
        | Filter::SubtypeBatch(_)
        | Filter::Controller(_)
        | Filter::Owner(_)
        | Filter::ControlledByPlayer(_)
        | Filter::Tapped
        | Filter::Attacking
        | Filter::Unblocked
        | Filter::Blocking
        | Filter::BandedWithSource
        | Filter::PairedWithSource
        | Filter::ConvokedSource
        | Filter::CrewedSource
        | Filter::SaddledSource
        | Filter::DealtDamageThisTurn
        | Filter::ChosenColor
        | Filter::ChosenName
        | Filter::ChosenType
        | Filter::CreatedWithSource
        | Filter::AssimilatedWithSource
        | Filter::HauntedBySource
        | Filter::Modified
        | Filter::Historic
        | Filter::Kicked
        | Filter::FaceDown
        | Filter::Transformed
        | Filter::RingBearer
        | Filter::Suspected
        | Filter::InChosenSector
        | Filter::InSector(_)
        | Filter::Renowned
        | Filter::Harnessed
        | Filter::Saddled
        | Filter::CantBeBeamedUp
        | Filter::TougherThanPower
        | Filter::HasKeyword(_)
        | Filter::HasAdventure
        | Filter::HasOmen
        | Filter::HasPrepareSpell
        | Filter::Worthy
        | Filter::ActivatedThisTurn
        | Filter::OwnedByPlayer(_)
        | Filter::Token
        | Filter::Commander
        | Filter::TargetCount(_)
        | Filter::Stickered
        | Filter::SameNameAsSelf
        | Filter::DifferentNameThanSelf => {}
    }
}

pub fn visit_target_filter_mut<V: VisitMut>(v: &mut V, node: &mut TargetFilter) {
    match node {
        TargetFilter::Permanent(f)
        | TargetFilter::CardInYourGraveyard(f)
        | TargetFilter::Spell(f)
        | TargetFilter::Ability(f)
        | TargetFilter::CardInAnyGraveyard(f) => v.visit_filter(f),
        TargetFilter::PerOpponent(inner) => v.visit_target_filter(inner),
        TargetFilter::AnyTarget | TargetFilter::Player | TargetFilter::Opponent => {}
    }
}

pub fn visit_target_spec_mut<V: VisitMut>(v: &mut V, node: &mut TargetSpec) {
    v.visit_target_filter(&mut node.filter);
}

pub fn visit_continuous_modification_mut<V: VisitMut>(
    v: &mut V,
    node: &mut ContinuousModification,
) {
    match node {
        ContinuousModification::Copy { values, exceptions } => {
            v.visit_copiable_values(values);
            for ex in exceptions {
                v.visit_continuous_modification(ex);
            }
        }
        ContinuousModification::IfCopyHasType { modifications, .. } => {
            for m in modifications {
                v.visit_continuous_modification(m);
            }
        }
        ContinuousModification::AddSubtype(st)
        | ContinuousModification::SetSubtype(st)
        | ContinuousModification::SetCreatureType(st) => {
            v.visit_subtype(st);
        }
        ContinuousModification::AddColor(c) => v.visit_color(c),
        ContinuousModification::SetColors(colors) => {
            for c in colors {
                v.visit_color(c);
            }
        }
        ContinuousModification::AddAbility(ab) => v.visit_ability(ab),
        ContinuousModification::SetPtCda { power, toughness }
        | ContinuousModification::SetPt { power, toughness }
        | ContinuousModification::ModifyPtValue { power, toughness } => {
            v.visit_value(power);
            v.visit_value(toughness);
        }
        ContinuousModification::SetToughness(toughness) => v.visit_value(toughness),
        ContinuousModification::CantAttackPlayer(player) => v.visit_player_ref(player),
        ContinuousModification::CostReductionGeneric(val)
        | ContinuousModification::EntersWithCounters { count: val, .. } => v.visit_value(val),
        ContinuousModification::DelayedWhenCastFromFaceDownExile(ta)
        | ContinuousModification::LinkedTrigger { ability: ta } => v.visit_triggered_ability(ta),
        ContinuousModification::TriggersAdditionalTime { cause } => v.visit_trigger_cause(cause),
        ContinuousModification::ReplaceRulesText(abs)
        | ContinuousModification::CardsHave { abilities: abs, .. }
        | ContinuousModification::SpellsCastGain(abs)
        | ContinuousModification::CastFromGraveyard { gains: abs } => {
            for ab in abs {
                v.visit_ability(ab);
            }
        }
        ContinuousModification::CopyChosenObject
        | ContinuousModification::ChangeController(_)
        | ContinuousModification::TextChange { .. }
        | ContinuousModification::AddType(_)
        | ContinuousModification::RemoveType(_)
        | ContinuousModification::SetType(_)
        | ContinuousModification::AddAllCreatureTypes
        | ContinuousModification::ChooseColorBeforeGame
        | ContinuousModification::AddKeyword(_)
        | ContinuousModification::RemoveKeyword(_)
        | ContinuousModification::LoseAllAbilities
        | ContinuousModification::HasStickerAbilities
        | ContinuousModification::ModifyPt { .. }
        | ContinuousModification::SwitchPt
        | ContinuousModification::CantAttack
        | ContinuousModification::CantAttackAlone
        | ContinuousModification::CantBlock
        | ContinuousModification::CantCrew
        | ContinuousModification::CrewsAs(_)
        | ContinuousModification::CantBeBlocked
        | ContinuousModification::AttacksEachCombatIfAble
        | ContinuousModification::CostReduction(_)
        | ContinuousModification::KeywordCostChange { .. }
        | ContinuousModification::ActivateAgain { .. }
        | ContinuousModification::CostIncrease(_)
        | ContinuousModification::CantBeBlockedByMoreThanOne
        | ContinuousModification::DoesntUntap
        | ContinuousModification::AdditionalLandPlays(_)
        | ContinuousModification::SurveilBonus(_)
        | ContinuousModification::ExtraVotes { .. }
        | ContinuousModification::MayExertAsItAttacks
        | ContinuousModification::AttackTax { .. }
        | ContinuousModification::BlockTax { .. }
        | ContinuousModification::BlocksEachCombatIfAble
        | ContinuousModification::BlocksSourceIfAble
        | ContinuousModification::RevealTopOfLibrary
        | ContinuousModification::LookAtTopOfLibrary
        | ContinuousModification::PlotOnLibraryTop
        | ContinuousModification::DiscardToLibraryTop
        | ContinuousModification::MayPlotFromLibraryTop
        | ContinuousModification::MayCastFromLibraryTop
        | ContinuousModification::CantCastSpells(_)
        | ContinuousModification::CastAsThoughFlash
        | ContinuousModification::CastOnlyDuring(_)
        | ContinuousModification::CastFromFaceDownExile
        | ContinuousModification::CantActivateAbilities { .. }
        | ContinuousModification::ActivationCostChange { .. }
        | ContinuousModification::LoyaltyCostChange { .. }
        | ContinuousModification::CantEnterBattlefield
        | ContinuousModification::SpendManaAsAnyType
        | ContinuousModification::SetName(_)
        | ContinuousModification::AddNameWord { .. }
        | ContinuousModification::AddAllCreatureNames
        | ContinuousModification::FullTextOfTopGraveyardCreature
        | ContinuousModification::CounterLimit { .. }
        | ContinuousModification::CantHaveKeyword(_)
        | ContinuousModification::PlayerKeyword(_)
        | ContinuousModification::CantBeCountered
        | ContinuousModification::CantBeCopied
        | ContinuousModification::CastableFromGraveyard
        | ContinuousModification::CastableFromGraveyardFor(_)
        | ContinuousModification::CantHaveCounters(_)
        | ContinuousModification::CantGainLife(_)
        | ContinuousModification::CantLoseLife(_)
        | ContinuousModification::CantDraw(_)
        | ContinuousModification::CantDrawMoreThanOne(_)
        | ContinuousModification::SpendManaAsAnyColor
        | ContinuousModification::PutLandAsYouCascade
        | ContinuousModification::RevealFirstDraw
        | ContinuousModification::LoseTapActivatedAbilities
        | ContinuousModification::DoubleCountersYouPut(_)
        | ContinuousModification::MayBlockCreaturesWith(_)
        | ContinuousModification::GoadedBy(_)
        | ContinuousModification::AttacksPlayerIfAble(_)
        | ContinuousModification::Detained
        | ContinuousModification::CantBeRegenerated
        | ContinuousModification::CantTransform
        | ContinuousModification::CantBeBeamedUp
        | ContinuousModification::CantPhaseIn
        | ContinuousModification::StaticRegenerate
        | ContinuousModification::ExtraVillainousChoice(_)
        | ContinuousModification::KeywordsAmong { .. }
        | ContinuousModification::ProtectionKeep(_) => {}
        ContinuousModification::PlayerKeywordWith(ka)
        | ContinuousModification::AsThoughWithout { keyword: ka, .. } => {
            visit_keyword_ability_mut(v, ka);
        }
    }
}

pub fn visit_copiable_values_mut<V: VisitMut>(v: &mut V, node: &mut CopiableValues) {
    for st in &mut node.subtypes {
        v.visit_subtype(st);
    }
    for c in &mut node.colors {
        v.visit_color(c);
    }
    for ab in &mut node.abilities {
        v.visit_ability(ab);
    }
    if let Some(enchant) = &mut node.enchant {
        v.visit_filter(enchant);
    }
}

pub fn visit_cost_mut<V: VisitMut>(v: &mut V, node: &mut Cost) {
    match node {
        Cost::Sacrifice { filter, count } => {
            v.visit_filter(filter);
            v.visit_value(count);
        }
        Cost::PayLife(val)
        | Cost::GenericMana(val)
        | Cost::DiscardCard(val)
        | Cost::PayPlayerCounters { count: val, .. }
        | Cost::RemoveCounters { count: val, .. } => v.visit_value(val),
        Cost::MayExileFromGraveyard { filter, .. }
        | Cost::Behold { filter, .. }
        | Cost::HandCard { filter, .. } => v.visit_filter(filter),
        Cost::ManaCostOf(obj) => v.visit_obj_ref(obj),
        Cost::Morph(costs) | Cost::Megamorph(costs) | Cost::Disguise(costs) => {
            for cost in costs {
                v.visit_cost(cost);
            }
        }
        Cost::ReturnToHand { filter, count } | Cost::TapUntapped { filter, count } => {
            v.visit_filter(filter);
            v.visit_value(count);
        }
        Cost::Champion { filter }
        | Cost::Craft {
            materials: filter, ..
        } => v.visit_filter(filter),
        Cost::Optional { cost, .. } | Cost::PerCounter { cost, .. } => v.visit_cost(cost),
        Cost::Mana(_)
        | Cost::Tap
        | Cost::SacrificeSelf
        | Cost::Loyalty(_)
        | Cost::Crew(_)
        | Cost::Saddle(_)
        | Cost::Teamwork(_)
        | Cost::PromiseGift(_)
        | Cost::Waterbend(_)
        | Cost::CollectEvidence(_)
        | Cost::Forage
        | Cost::ExileOthersFromGraveyard(_)
        | Cost::Blight(_)
        | Cost::Station
        | Cost::Mutate(_)
        | Cost::Untap
        | Cost::ExertSelf
        | Cost::ExileSelfFromGraveyard
        | Cost::DiscardSelf
        | Cost::RevealSelfFromHand
        | Cost::Mill(_)
        | Cost::SacrificeGranter => {}
    }
}

pub fn visit_condition_mut<V: VisitMut>(v: &mut V, node: &mut Condition) {
    match node {
        Condition::Compare { lhs, rhs, .. } => {
            v.visit_value(lhs);
            v.visit_value(rhs);
        }
        Condition::ControlCount { filter, count, .. } => {
            v.visit_filter(filter);
            v.visit_value(count);
        }
        Condition::YouControl(f) | Condition::TargetsMatch(f) => v.visit_filter(f),
        Condition::Not(inner) | Condition::AsItTriggers(inner) => v.visit_condition(inner),
        Condition::LifeTotal { player, value, .. } => {
            v.visit_player_ref(player);
            v.visit_value(value);
        }
        Condition::All(parts) => {
            for c in parts {
                v.visit_condition(c);
            }
        }
        Condition::HasCounter { target, .. } => v.visit_obj_ref(target),
        Condition::ObjectMatches { object, filter } => {
            v.visit_obj_ref(object);
            v.visit_filter(filter);
        }
        Condition::WasKicked { with, .. } => {
            for cost in with.iter_mut().flatten() {
                v.visit_cost(cost);
            }
        }
        Condition::YourTurn
        | Condition::WasCastFor(_)
        | Condition::AdditionalCostPaid { .. }
        | Condition::AttackedThisTurn
        | Condition::HadToAttack
        | Condition::AllTriggerConditionsThisTurn
        | Condition::AbilityResolvedThisTurn(_)
        | Condition::ChoseWord(_)
        | Condition::PaidAsEntered
        | Condition::CounterRange { .. }
        | Condition::ClassLevel { .. }
        | Condition::Solved
        | Condition::CanMeldWith { .. }
        | Condition::WonClash
        | Condition::WonVote { .. }
        | Condition::Monstrous
        | Condition::Paired
        | Condition::Attached
        | Condition::CanPair(_)
        | Condition::EchoDue
        | Condition::SourceInZone(_)
        | Condition::SourceNotInZones(_) => {}
    }
}

pub fn visit_trigger_mut<V: VisitMut>(v: &mut V, node: &mut Trigger) {
    match node {
        Trigger::Event { event, .. } => v.visit_event_pattern(event),
        Trigger::Phase { whose, .. } => v.visit_player_filter(whose),
        Trigger::State(cond) => v.visit_condition(cond),
        Trigger::VenturedIntoRoom => {}
    }
}

pub fn visit_event_pattern_mut<V: VisitMut>(v: &mut V, node: &mut EventPattern) {
    match node {
        EventPattern::KeywordActivated { player, of, .. } => {
            v.visit_player_filter(player);
            if let Some(of) = of {
                v.visit_filter(of);
            }
        }
        EventPattern::Transforms { filter, into } => {
            v.visit_filter(filter);
            if let Some(into) = into {
                v.visit_filter(into);
            }
        }
        EventPattern::AttacksWith { filter, others, .. } => {
            v.visit_filter(filter);
            v.visit_filter(others);
        }
        EventPattern::KeywordDone { filter, other, .. } => {
            v.visit_filter(filter);
            if let Some(other) = other {
                v.visit_filter(other);
            }
        }
        EventPattern::ZoneChange { filter, .. }
        | EventPattern::Dies { filter }
        | EventPattern::SpellCopied { filter }
        | EventPattern::AbilityActivated { filter, .. }
        | EventPattern::Attacks { filter, .. }
        | EventPattern::DealtDamage { target: filter, .. }
        | EventPattern::BecomesTapped { filter }
        | EventPattern::BecomesUntapped { filter }
        | EventPattern::PhasesOut { filter }
        | EventPattern::PhasesIn { filter }
        | EventPattern::CounterAdded { filter, .. }
        | EventPattern::CounterRemoved { filter, .. }
        | EventPattern::Championed { filter }
        | EventPattern::Sacrificed { filter }
        | EventPattern::Unblocked { attacker: filter }
        | EventPattern::CounterSpell { target: filter }
        | EventPattern::TurnedFaceUp { filter }
        | EventPattern::Unattached { attachment: filter }
        | EventPattern::SagaChapter { saga: filter, .. }
        | EventPattern::BattleDefeated { filter }
        | EventPattern::Explore { filter }
        | EventPattern::Mentors { filter }
        | EventPattern::Crews {
            creature: filter, ..
        }
        | EventPattern::Connive { filter }
        | EventPattern::BecomesMonstrous { filter }
        | EventPattern::Exert { filter, .. }
        | EventPattern::Crew { vehicle: filter }
        | EventPattern::Equip { equipment: filter }
        | EventPattern::Fight { filter }
        | EventPattern::ControlLost { filter }
        | EventPattern::Mutates { filter } => v.visit_filter(filter),
        EventPattern::SpellCast { filter, caster, .. } => {
            v.visit_filter(filter);
            v.visit_player_filter(caster);
        }
        EventPattern::AttacksTarget { attacker, target } => {
            v.visit_filter(attacker);
            v.visit_attack_target_filter(target);
        }
        EventPattern::Blocks { blocker, attacker } => {
            v.visit_filter(blocker);
            if let Some(f) = attacker {
                v.visit_filter(f);
            }
        }
        EventPattern::BecomesBlocked {
            attacker, blocker, ..
        } => {
            v.visit_filter(attacker);
            if let Some(f) = blocker {
                v.visit_filter(f);
            }
        }
        EventPattern::DealsDamage { source, target, .. } => {
            v.visit_filter(source);
            v.visit_damage_target_filter(target);
        }
        EventPattern::DamagePrevented { target } => v.visit_damage_target_filter(target),
        EventPattern::LifeGained { player }
        | EventPattern::LifeLost { player }
        | EventPattern::DrawCard { player, .. }
        | EventPattern::Discards {
            player,
            filter: None,
        }
        | EventPattern::LandPlayed { player }
        | EventPattern::SearchesLibrary { player }
        | EventPattern::Shuffles { player }
        | EventPattern::LosesGame { player }
        | EventPattern::Foretells { player }
        | EventPattern::Scry { player }
        | EventPattern::Surveil { player }
        | EventPattern::Proliferate { player }
        | EventPattern::KeywordAction { player, .. }
        | EventPattern::CommitsCrime { player }
        | EventPattern::Expends { player, .. }
        | EventPattern::FacesDilemma { player }
        | EventPattern::RollsToVisit { player, .. }
        | EventPattern::FlipsCoin { player }
        | EventPattern::WinsCoinFlip { player }
        | EventPattern::LosesCoinFlip { player }
        | EventPattern::RollsDie { player, .. }
        | EventPattern::TakeInitiative { player } => v.visit_player_filter(player),
        EventPattern::TokenCreated { filter, player }
        | EventPattern::TappedForMana { filter, player }
        | EventPattern::CardRevealed { filter, player }
        | EventPattern::Discards {
            player,
            filter: Some(filter),
        }
        | EventPattern::Cycle { player, filter } => {
            v.visit_filter(filter);
            v.visit_player_filter(player);
        }
        EventPattern::BecomesTarget { target, targeter } => {
            v.visit_filter(target);
            if let Some(f) = targeter {
                v.visit_filter(f);
            }
        }
        EventPattern::Attached { attachment, target } => {
            v.visit_filter(attachment);
            if let Some(f) = target {
                v.visit_filter(f);
            }
        }
        EventPattern::AttackDeclared { attacker, defender } => {
            v.visit_player_filter(attacker);
            if let Some(pf) = defender {
                v.visit_player_filter(pf);
            }
        }
        EventPattern::AnyOf(patterns) => {
            for p in patterns {
                v.visit_event_pattern(p);
            }
        }
        EventPattern::ClassLevelUp { .. }
        | EventPattern::SpellResolved
        | EventPattern::UnlocksDoor { .. }
        | EventPattern::DayNightChanges => {}
    }
}

pub fn visit_player_filter_mut<V: VisitMut>(v: &mut V, node: &mut PlayerFilter) {
    match node {
        PlayerFilter::ControllerOf(obj) => v.visit_obj_ref(obj),
        PlayerFilter::You
        | PlayerFilter::Opponent
        | PlayerFilter::Any
        | PlayerFilter::Defending
        | PlayerFilter::Triggering
        | PlayerFilter::Enchanted => {}
    }
}

pub fn visit_player_ref_mut<V: VisitMut>(v: &mut V, node: &mut PlayerRef) {
    match node {
        PlayerRef::Target(spec) => v.visit_target_spec(spec),
        PlayerRef::Each(filter) => v.visit_filter(filter),
        PlayerRef::Controller(obj) | PlayerRef::Owner(obj) | PlayerRef::DefendingPlayer(obj) => {
            v.visit_obj_ref(obj)
        }
        PlayerRef::You | PlayerRef::TriggeringPlayer | PlayerRef::Chosen | PlayerRef::Enchanted => {
        }
    }
}

pub fn visit_value_mut<V: VisitMut>(v: &mut V, node: &mut Value) {
    match node {
        Value::CountMatching(f)
        | Value::GreatestPower(f)
        | Value::ColorPairs(f)
        | Value::Devoured(f) => {
            v.visit_filter(f);
        }
        Value::Sum(a, b) | Value::Product(a, b) | Value::Difference(a, b) => {
            v.visit_value(a);
            v.visit_value(b);
        }
        Value::CardsDrawnThisTurn(p)
        | Value::CommanderProperty { player: p, .. }
        | Value::CommanderColorIdentityCount(p) => v.visit_player_ref(p),
        Value::PlayerStat { stat, player } => {
            v.visit_player_stat(stat);
            v.visit_player_ref(player);
        }
        Value::Property { of: obj, .. } | Value::Count(obj) => v.visit_obj_ref(obj),
        Value::Fixed(_)
        | Value::X
        | Value::EventAmount
        | Value::OtherSpellsCastThisTurn
        | Value::ColorsSpentToCast
        | Value::SpellsCastBefore
        | Value::PermanentsBuriedThisTurn
        | Value::CreaturesAttackedThisTurn
        | Value::VotesFor(_)
        | Value::ChosenAmount
        | Value::LinkedExiled(_)
        | Value::DieResult
        | Value::StoredDieSum
        | Value::ExcessDamage
        | Value::LifeLostThisWay
        | Value::OpponentsAttackedThisCombat
        | Value::CardsInHand
        | Value::StickerStat(_) => {}
        Value::CreaturesBlocking { of, .. } => v.visit_obj_ref(of),
        Value::TimesKicked { with } => {
            for cost in with.iter_mut().flatten() {
                v.visit_cost(cost);
            }
        }
    }
}

pub fn visit_player_stat_mut<V: VisitMut>(v: &mut V, node: &mut PlayerStat) {
    match node {
        PlayerStat::Devotion(colors) => {
            for c in colors {
                v.visit_color(c);
            }
        }
        PlayerStat::PartySize
        | PlayerStat::DescendedThisTurn
        | PlayerStat::DilemmasFacedThisTurn
        | PlayerStat::CrimesCommittedThisTurn
        | PlayerStat::ExhaustAbilitiesActivatedThisTurn
        | PlayerStat::NonlandLeftOrWarpedThisTurn
        | PlayerStat::ManaSpentOnSpellsThisTurn
        | PlayerStat::DamageToOpponentsThisTurn
        | PlayerStat::Speed
        | PlayerStat::Monarch
        | PlayerStat::Initiative
        | PlayerStat::CitysBlessing
        | PlayerStat::EnduringStory
        | PlayerStat::ItIsDay
        | PlayerStat::ItIsNight
        | PlayerStat::LifeLostThisTurn
        | PlayerStat::RadCounters => {}
    }
}

pub fn visit_damage_target_filter_mut<V: VisitMut>(v: &mut V, node: &mut DamageTargetFilter) {
    match node {
        DamageTargetFilter::Player(pf) => v.visit_player_filter(pf),
        DamageTargetFilter::Creature(Some(f)) => v.visit_filter(f),
        DamageTargetFilter::Any
        | DamageTargetFilter::PlayerOrPlaneswalker
        | DamageTargetFilter::Creature(None)
        | DamageTargetFilter::Planeswalker
        | DamageTargetFilter::Battle => {}
    }
}

pub fn visit_attack_target_filter_mut<V: VisitMut>(v: &mut V, node: &mut AttackTargetFilter) {
    match node {
        AttackTargetFilter::Player(pf) => v.visit_player_filter(pf),
        AttackTargetFilter::Any
        | AttackTargetFilter::PlayerWithMostLife
        | AttackTargetFilter::Planeswalker
        | AttackTargetFilter::Battle => {}
    }
}

pub fn visit_mana_production_mut<V: VisitMut>(v: &mut V, node: &mut ManaProduction) {
    match node {
        ManaProduction::ChosenColor { amount }
        | ManaProduction::Flexible { amount, .. }
        | ManaProduction::CommanderColorIdentity { amount, .. } => v.visit_value(amount),
        ManaProduction::CouldProduce { filter, .. } => v.visit_filter(filter),
        ManaProduction::Fixed(_) | ManaProduction::Circled => {}
    }
}

pub fn visit_mana_restriction_mut<V: VisitMut>(v: &mut V, node: &mut ManaRestriction) {
    match node {
        ManaRestriction::CastSpells { filter } | ManaRestriction::NotCastSpells { filter } => {
            v.visit_filter(filter);
        }
    }
}

pub fn visit_mode_mut<V: VisitMut>(v: &mut V, node: &mut Mode) {
    for e in &mut node.effects {
        v.visit_effect(e);
    }
    for c in &mut node.costs {
        v.visit_cost(c);
    }
}

pub fn visit_modes_mut<V: VisitMut>(v: &mut V, node: &mut Modes) {
    if let Some(other) = &mut node.instead {
        v.visit_condition(&mut other.condition);
    }
    for mode in &mut node.modes {
        v.visit_mode(mode);
    }
}

pub fn visit_replacement_effect_mut<V: VisitMut>(v: &mut V, node: &mut ReplacementEffect) {
    if let Some(cond) = &mut node.condition {
        v.visit_condition(cond);
    }
    v.visit_replacement_kind(&mut node.kind);
}

pub fn visit_replacement_kind_mut<V: VisitMut>(v: &mut V, node: &mut ReplacementKind) {
    match node {
        ReplacementKind::SkipPart { player, then, .. } => {
            v.visit_player_filter(player);
            for e in then {
                v.visit_effect(e);
            }
        }
        ReplacementKind::EntersTapped { filter }
        | ReplacementKind::AsTurnedFaceUpAttach { filter, .. } => {
            if let Some(f) = filter {
                v.visit_filter(f);
            }
        }
        ReplacementKind::EntersWithCounters { filter, count, .. } => {
            if let Some(f) = filter {
                v.visit_filter(f);
            }
            v.visit_value(count);
        }
        ReplacementKind::AsTurnedFaceUp { count, .. }
        | ReplacementKind::Amplify { count }
        | ReplacementKind::Tribute { count } => {
            v.visit_value(count);
        }
        ReplacementKind::Devour { filter, count } => {
            v.visit_filter(filter);
            v.visit_value(count);
        }
        ReplacementKind::Sunburst | ReplacementKind::BecomesDay => {}
        ReplacementKind::AsTransformsGetEmblem { abilities } => {
            for ability in abilities {
                v.visit_ability(ability);
            }
        }
        ReplacementKind::AsEntersChoose { choice } => v.visit_as_enters_choice(choice),
        ReplacementKind::EntersAsCopy { filter, exceptions } => {
            if let Some(f) = filter {
                v.visit_filter(f);
            }
            for ex in exceptions {
                v.visit_continuous_modification(ex);
            }
        }
        ReplacementKind::ZoneChange {
            filter, delayed, ..
        } => {
            if let Some(f) = filter {
                v.visit_filter(f);
            }
            if let Some(ta) = delayed {
                v.visit_triggered_ability(ta);
            }
        }
        ReplacementKind::Draw { player, .. }
        | ReplacementKind::TokenCreation { player, .. }
        | ReplacementKind::Mill { player, .. }
        | ReplacementKind::Counters { player, .. }
        | ReplacementKind::CantHappen { player, .. }
        | ReplacementKind::PayLifeExileTop { player }
        | ReplacementKind::CoinFlip { player, .. } => v.visit_player_filter(player),
        ReplacementKind::Damage {
            source_filter,
            target_filter,
            modification,
            ..
        } => {
            if let Some(f) = source_filter {
                v.visit_filter(f);
            }
            if let Some(tf) = target_filter {
                v.visit_damage_target_filter(tf);
            }
            v.visit_damage_modification(modification);
        }
        ReplacementKind::EntersUnderControl { filter, from } => {
            if let Some(f) = filter {
                v.visit_filter(f);
            }
            v.visit_player_filter(from);
        }
        ReplacementKind::LifeGain {
            player,
            modification,
        } => {
            v.visit_player_filter(player);
            v.visit_life_gain_modification(modification);
        }
        ReplacementKind::DieRoll { player, cost, .. } => {
            v.visit_player_filter(player);
            for c in cost {
                v.visit_cost(c);
            }
        }
        ReplacementKind::ManaProduction { player, filter, .. } => {
            v.visit_player_filter(player);
            if let Some(f) = filter {
                v.visit_filter(f);
            }
        }
        ReplacementKind::SearchLibraryTop { player, .. } => {
            v.visit_player_filter(player);
        }
        ReplacementKind::DamageCantBePrevented | ReplacementKind::RadiationGain => {}
    }
}

pub fn visit_as_enters_choice_mut<V: VisitMut>(v: &mut V, node: &mut AsEntersChoice) {
    match node {
        AsEntersChoice::CardName { filter } => {
            if let Some(f) = filter {
                v.visit_filter(f);
            }
        }
        AsEntersChoice::CharacteristicOptions { options, .. } => {
            for opt in options {
                v.visit_enter_characteristic_option(opt);
            }
        }
        AsEntersChoice::ExileFromGraveyard { filter } | AsEntersChoice::Permanent { filter } => {
            v.visit_filter(filter)
        }
        AsEntersChoice::Color
        | AsEntersChoice::Player
        | AsEntersChoice::Opponent
        | AsEntersChoice::CardType
        | AsEntersChoice::CreatureType
        | AsEntersChoice::Words { .. }
        | AsEntersChoice::MayPayLife { .. }
        | AsEntersChoice::PayAnyLife => {}
    }
}

pub fn visit_enter_characteristic_option_mut<V: VisitMut>(
    v: &mut V,
    node: &mut EnterCharacteristicOption,
) {
    for c in &mut node.colors {
        v.visit_color(c);
    }
    for st in &mut node.subtypes {
        v.visit_subtype(st);
    }
}

pub fn visit_damage_modification_mut<V: VisitMut>(v: &mut V, node: &mut DamageModification) {
    match node {
        DamageModification::PreventNext(val)
        | DamageModification::Add(val)
        | DamageModification::Reduce(val) => v.visit_value(val),
        DamageModification::Double
        | DamageModification::PreventAll
        | DamageModification::PreventAllThenGainLife
        | DamageModification::RedirectToSource => {}
    }
}

pub fn visit_life_gain_modification_mut<V: VisitMut>(v: &mut V, node: &mut LifeGainModification) {
    match node {
        LifeGainModification::Add(val) => v.visit_value(val),
        LifeGainModification::Double | LifeGainModification::DrawThatMany => {}
    }
}

pub fn visit_trigger_cause_mut<V: VisitMut>(v: &mut V, node: &mut TriggerCause) {
    match node {
        TriggerCause::Enters(f) | TriggerCause::Dies(f) => v.visit_filter(f),
        TriggerCause::Any => {}
    }
}

pub fn visit_combat_entry_mut<V: VisitMut>(v: &mut V, node: &mut CombatEntry) {
    match node {
        CombatEntry::Attacking { defender, .. } => v.visit_defender_spec(defender),
        CombatEntry::Tapped => {}
        CombatEntry::Blocking { attacker } => v.visit_target_spec(attacker),
    }
}

pub fn visit_defender_spec_mut<V: VisitMut>(v: &mut V, node: &mut DefenderSpec) {
    match node {
        DefenderSpec::Player(p) => v.visit_player_ref(p),
        DefenderSpec::Choose | DefenderSpec::AsReturned => {}
    }
}

pub fn visit_die_result_row_mut<V: VisitMut>(v: &mut V, node: &mut DieResultRow) {
    for e in &mut node.effects {
        v.visit_effect(e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TargetController, TriggerLimit};

    #[test]
    fn rewrites_nested_filters_colors_and_subtypes() {
        struct Rewrite;

        impl VisitMut for Rewrite {
            fn visit_filter(&mut self, node: &mut Filter) {
                if matches!(node, Filter::ChosenColor) {
                    *node = Filter::Color(Color::Blue);
                    return;
                }
                visit_filter_mut(self, node);
            }

            fn visit_color(&mut self, node: &mut Color) {
                if *node == Color::Red {
                    *node = Color::Green;
                }
            }

            fn visit_subtype(&mut self, node: &mut String) {
                if node.eq_ignore_ascii_case("Elf") {
                    *node = "Goblin".to_string();
                }
            }
        }

        let mut ability = Ability::Triggered(TriggeredAbility {
            trigger: Trigger::Event {
                event: EventPattern::ZoneChange {
                    filter: Filter::And(vec![
                        Filter::ChosenColor,
                        Filter::HasSubtype("Elf".to_string()),
                        Filter::Controller(TargetController::You),
                    ]),
                    from: None,
                    to: None,
                },
                one_or_more: false,
            },
            effects: vec![Effect::CreateToken {
                count: Value::Fixed(crate::Qty::ONE),
                power: 1,
                toughness: 1,
                colors: vec![Color::Red],
                subtypes: vec!["Elf".to_string()],
                card_types: vec![crate::CardType::Creature],
                keywords: vec![],
                abilities: vec![],
                player: PlayerRef::You,
                name: None,
                supertypes: vec![],
            }],
            optional: false,
            intervening_if: Some(Condition::YouControl(Filter::Color(Color::Red))),
            limit: Some(TriggerLimit::OnceEachTurn),
            functions_in: None,
        });

        Rewrite.visit_ability(&mut ability);

        let Ability::Triggered(ta) = ability else {
            panic!("expected triggered ability");
        };
        let Trigger::Event {
            event: EventPattern::ZoneChange { filter, .. },
            ..
        } = ta.trigger
        else {
            panic!("expected zone change trigger");
        };
        assert_eq!(
            filter,
            Filter::And(vec![
                Filter::Color(Color::Blue),
                Filter::HasSubtype("Goblin".to_string()),
                Filter::Controller(TargetController::You),
            ])
        );
        assert_eq!(
            ta.intervening_if,
            Some(Condition::YouControl(Filter::Color(Color::Green)))
        );
        let Effect::CreateToken {
            colors, subtypes, ..
        } = &ta.effects[0]
        else {
            panic!("expected create token");
        };
        assert_eq!(colors, &[Color::Green]);
        assert_eq!(subtypes, &["Goblin".to_string()]);
    }
}

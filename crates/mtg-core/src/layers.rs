//! Implementation of the Magic: The Gathering layer system (Rule 613),
//! characteristic evaluation, and dependency resolution (Rule 613.8).

use crate::catalog::CardCatalog;
use crate::continuous::{
    ComputedCharacteristics, ContinuousEffectRecord, EffectId, LayerTraceStep,
};
use crate::object::{Group, GroupId};
use mtg_ir::ability::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration, Layer};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{CounterKind, ObjProperty, Value};
use mtg_ir::trigger::Condition;
use std::collections::HashMap;

const ALL_LAYERS: [Layer; 11] = [
    Layer::Copy,
    Layer::Control,
    Layer::Text,
    Layer::Type,
    Layer::Color,
    Layer::Ability,
    Layer::Pt7aCda,
    Layer::Pt7bSet,
    Layer::Pt7cModify,
    Layer::Pt7dSwitch,
    Layer::Rules,
];

/// Computes characteristics for all permanents on the battlefield by executing the Comprehensive Rules layer system (Rule 613).
pub fn compute_battlefield_characteristics(
    battlefield: &[Group],
    continuous_effects: &[ContinuousEffectRecord],
    catalog: &dyn CardCatalog,
    life: &[i64],
) -> HashMap<GroupId, ComputedCharacteristics> {
    let mut current_chars = HashMap::new();

    // Initialize base values (Layer 1 base)
    for g in battlefield {
        let mut chars = ComputedCharacteristics::from_base(&g.state, catalog);
        let base_summary = if let (Some(p), Some(t)) = (chars.power, chars.toughness) {
            format!("{p}/{t}")
        } else {
            chars.name.clone()
        };
        chars.trace.push(LayerTraceStep {
            layer: Layer::Copy,
            effect_id: None,
            source_group: Some(g.id),
            source_name: Some(chars.name.clone()),
            timestamp: g.state.timestamp,
            characteristic: "base".to_string(),
            value_after: base_summary,
            duration: None,
            granted_keywords: Vec::new(),
        });
        current_chars.insert(g.id, chars);
    }

    for layer in ALL_LAYERS {
        // Collect records for this layer
        let mut layer_records = Vec::new();

        // 1. Registered game-level effects (from spells and activated abilities)
        for rec in continuous_effects {
            if rec.modification.layer() == layer {
                if let Some(ref cond) = rec.condition {
                    if !eval_condition(
                        cond,
                        rec.controller,
                        rec.source,
                        life,
                        battlefield,
                        &current_chars,
                    ) {
                        continue;
                    }
                }
                layer_records.push(rec.clone());
            }
        }

        // 2. Static abilities from permanents on the battlefield (Rule 611.3)
        for src in battlefield {
            if let Some(src_chars) = current_chars.get(&src.id) {
                let src_ctrl = src_chars.controller;
                for ab in &src_chars.abilities {
                    if let Ability::Static(sa) = ab {
                        if let Some(ref cond) = sa.condition {
                            if !eval_condition(
                                cond,
                                src_ctrl,
                                src.id,
                                life,
                                battlefield,
                                &current_chars,
                            ) {
                                continue;
                            }
                        }
                        for m in &sa.modifications {
                            if m.layer() == layer {
                                layer_records.push(ContinuousEffectRecord {
                                    id: EffectId(0),
                                    timestamp: src.state.timestamp,
                                    source: src.id,
                                    controller: src_ctrl,
                                    duration: EffectDuration::WhileSourceOnBattlefield,
                                    modification: match m {
                                        ContinuousModification::ChangeController(_) => {
                                            ContinuousModification::ChangeController(src_ctrl)
                                        }
                                        other => other.clone(),
                                    },
                                    filter: Some(sa.filter.clone()),
                                    condition: sa.condition.clone(),
                                });
                            }
                        }
                    }
                }
            }
        }

        // Apply layer records according to Rule 613.8 dependency resolution
        let mut remaining = layer_records;
        if remaining.len() == 1 {
            apply_layer_record(&remaining[0], &mut current_chars, battlefield);
        } else {
            while !remaining.is_empty() {
                let mut independent = Vec::new();
                for (i, b) in remaining.iter().enumerate() {
                    let mut depends = false;
                    for (j, a) in remaining.iter().enumerate() {
                        if i != j && effect_depends_on(b, a, &current_chars, battlefield, catalog) {
                            depends = true;
                            break;
                        }
                    }
                    if !depends {
                        independent.push(i);
                    }
                }

                // Fast path: if all remaining effects are independent, apply in timestamp order (613.8b)
                if independent.len() == remaining.len() {
                    remaining.sort_by_key(|rec| rec.timestamp);
                    for rec in remaining {
                        apply_layer_record(&rec, &mut current_chars, battlefield);
                    }
                    break;
                }

                let chosen_idx = if !independent.is_empty() {
                    *independent
                        .iter()
                        .min_by_key(|&&idx| remaining[idx].timestamp)
                        .unwrap()
                } else {
                    // Dependency loop: break with earliest timestamp (Rule 613.8b)
                    (0..remaining.len())
                        .min_by_key(|&idx| remaining[idx].timestamp)
                        .unwrap()
                };

                let chosen_rec = remaining.remove(chosen_idx);
                apply_layer_record(&chosen_rec, &mut current_chars, battlefield);
            }
        }

        // At the end of Layer 7c, apply counters (Rule 613.4c)
        if layer == Layer::Pt7cModify {
            for g in battlefield {
                let p1 = g
                    .state
                    .counters
                    .get(&CounterKind::P1P1)
                    .and_then(|q| q.to_i64())
                    .unwrap_or(0) as i32;
                let m1 = g
                    .state
                    .counters
                    .get(&CounterKind::M1M1)
                    .and_then(|q| q.to_i64())
                    .unwrap_or(0) as i32;
                let net = p1 - m1;
                if net != 0 {
                    if let Some(chars) = current_chars.get_mut(&g.id) {
                        if let (Some(p), Some(t)) = (&mut chars.power, &mut chars.toughness) {
                            *p += net;
                            *t += net;
                            let after_str = format!("{p}/{t}");
                            chars.trace.push(LayerTraceStep {
                                layer: Layer::Pt7cModify,
                                effect_id: None,
                                source_group: Some(g.id),
                                source_name: Some("Counters".to_string()),
                                timestamp: g.state.timestamp,
                                characteristic: "Counters (+1/+1 / -1/-1)".to_string(),
                                value_after: after_str,
                                duration: None,
                                granted_keywords: Vec::new(),
                            });
                        }
                    }
                }
            }
        }
    }

    current_chars
}

/// Computes characteristics for a single group. If the group is on the battlefield,
/// evaluates the full battlefield state; otherwise computes base values plus locked-in effects.
pub fn compute_characteristics(
    group: &Group,
    battlefield: &[Group],
    continuous_effects: &[ContinuousEffectRecord],
    catalog: &dyn CardCatalog,
    life: &[i64],
) -> ComputedCharacteristics {
    if battlefield.iter().any(|g| g.id == group.id) {
        let all =
            compute_battlefield_characteristics(battlefield, continuous_effects, catalog, life);
        all.get(&group.id)
            .cloned()
            .unwrap_or_else(|| ComputedCharacteristics::from_base(&group.state, catalog))
    } else {
        let mut chars = ComputedCharacteristics::from_base(&group.state, catalog);
        for rec in continuous_effects {
            if group.state.applied_effects.contains(&rec.id) {
                let eval_p = match &rec.modification {
                    ContinuousModification::SetPtCda { power, .. }
                    | ContinuousModification::SetPt { power, .. }
                    | ContinuousModification::ModifyPtValue { power, .. } => Some(eval_val(
                        power,
                        chars.controller,
                        rec.source,
                        battlefield,
                        &HashMap::new(),
                    )),
                    _ => None,
                };
                let eval_t = match &rec.modification {
                    ContinuousModification::SetPtCda { toughness, .. }
                    | ContinuousModification::SetPt { toughness, .. }
                    | ContinuousModification::ModifyPtValue { toughness, .. } => Some(eval_val(
                        toughness,
                        chars.controller,
                        rec.source,
                        battlefield,
                        &HashMap::new(),
                    )),
                    _ => None,
                };
                apply_continuous_modification(&mut chars, &rec.modification, eval_p, eval_t);
            }
        }
        chars
    }
}

fn apply_layer_record(
    chosen_rec: &ContinuousEffectRecord,
    current_chars: &mut HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
) {
    let still_exists = if chosen_rec.id.0 == 0 {
        if let Some(src_chars) = current_chars.get(&chosen_rec.source) {
            src_chars.abilities.iter().any(|ab| {
                if let Ability::Static(sa) = ab {
                    // "You control it" names the source's controller, which the record
                    // already holds instead of the printed seat (rule 613.1b).
                    sa.modifications
                        .iter()
                        .any(|m| match (m, &chosen_rec.modification) {
                            (
                                ContinuousModification::ChangeController(_),
                                ContinuousModification::ChangeController(_),
                            ) => true,
                            (a, b) => a == b,
                        })
                } else {
                    false
                }
            })
        } else {
            false
        }
    } else {
        true
    };

    if still_exists {
        for g in battlefield {
            if matches_record_filter(chosen_rec, g, current_chars, battlefield) {
                let src_name = current_chars
                    .get(&chosen_rec.source)
                    .map(|c| c.name.clone());
                let eval_p = match &chosen_rec.modification {
                    ContinuousModification::SetPtCda { power, .. }
                    | ContinuousModification::SetPt { power, .. }
                    | ContinuousModification::ModifyPtValue { power, .. } => {
                        let ctrl = value_viewer(chosen_rec.source, g.id, current_chars);
                        Some(eval_val(
                            power,
                            ctrl,
                            chosen_rec.source,
                            battlefield,
                            current_chars,
                        ))
                    }
                    _ => None,
                };
                let eval_t = match &chosen_rec.modification {
                    ContinuousModification::SetPtCda { toughness, .. }
                    | ContinuousModification::SetPt { toughness, .. }
                    | ContinuousModification::ModifyPtValue { toughness, .. } => {
                        let ctrl = value_viewer(chosen_rec.source, g.id, current_chars);
                        Some(eval_val(
                            toughness,
                            ctrl,
                            chosen_rec.source,
                            battlefield,
                            current_chars,
                        ))
                    }
                    _ => None,
                };
                let chars = current_chars.get_mut(&g.id).unwrap();
                let keywords_before = chars.keywords.clone();
                apply_continuous_modification(chars, &chosen_rec.modification, eval_p, eval_t);
                let granted_keywords = chars
                    .keywords
                    .iter()
                    .filter(|k| !keywords_before.contains(k))
                    .copied()
                    .collect();
                let after_summary = char_summary(chars, chosen_rec.modification.layer());
                chars.trace.push(LayerTraceStep {
                    layer: chosen_rec.modification.layer(),
                    effect_id: if chosen_rec.id.0 != 0 {
                        Some(chosen_rec.id)
                    } else {
                        None
                    },
                    source_group: Some(chosen_rec.source),
                    source_name: src_name,
                    timestamp: chosen_rec.timestamp,
                    characteristic: format!("{:?}", chosen_rec.modification.layer()),
                    value_after: after_summary,
                    duration: Some(chosen_rec.duration),
                    granted_keywords,
                });
            }
        }
    }
}

fn filter_inspects_property(
    filter: &Filter,
    prop_check: impl Fn(&ObjProperty) -> bool + Copy,
) -> bool {
    match filter {
        Filter::PropertyCompare { prop, .. } => prop_check(prop),
        Filter::And(list) | Filter::Or(list) => {
            list.iter().any(|f| filter_inspects_property(f, prop_check))
        }
        Filter::Not(inner) => filter_inspects_property(inner, prop_check),
        _ => false,
    }
}

fn filter_inspects_types(filter: &Filter) -> bool {
    match filter {
        Filter::HasType(_)
        | Filter::HasSupertype(_)
        | Filter::HasSubtype(_)
        | Filter::SubtypeBatch(_) => true,
        Filter::And(list) | Filter::Or(list) => list.iter().any(filter_inspects_types),
        Filter::Not(inner) => filter_inspects_types(inner),
        _ => false,
    }
}

fn filter_inspects_colors(filter: &Filter) -> bool {
    match filter {
        Filter::Color(_) => true,
        Filter::And(list) | Filter::Or(list) => list.iter().any(filter_inspects_colors),
        Filter::Not(inner) => filter_inspects_colors(inner),
        _ => false,
    }
}

fn filter_inspects_controller(filter: &Filter) -> bool {
    match filter {
        Filter::Controller(_) => true,
        Filter::And(list) | Filter::Or(list) => list.iter().any(filter_inspects_controller),
        Filter::Not(inner) => filter_inspects_controller(inner),
        _ => false,
    }
}

/// Checks whether effect B depends on effect A within the same layer by evaluation (Rule 613.8a).
pub fn effect_depends_on(
    b: &ContinuousEffectRecord,
    a: &ContinuousEffectRecord,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
    _catalog: &dyn CardCatalog,
) -> bool {
    // 613.8a(a): Must be in the same layer
    if b.modification.layer() != a.modification.layer() {
        return false;
    }

    // 613.8a(b): Characteristic-defining abilities never depend on anything
    if matches!(b.modification, ContinuousModification::SetPtCda { .. })
        || matches!(a.modification, ContinuousModification::SetPtCda { .. })
    {
        return false;
    }

    // 613.8a(c): Applying A would change:
    // (1) Existence of B:
    if matches!(
        a.modification,
        ContinuousModification::LoseAllAbilities | ContinuousModification::RemoveKeyword(_)
    ) {
        if let Some(src_group) = battlefield.iter().find(|g| g.id == b.source) {
            if matches_record_filter(a, src_group, current_chars, battlefield) {
                return true;
            }
        }
    }

    // (2) What B applies to (the set of objects B applies to):
    if let Some(ref b_filter) = b.filter {
        let can_affect_filter = match &a.modification {
            ContinuousModification::ModifyPt { .. }
            | ContinuousModification::ModifyPtValue { .. }
            | ContinuousModification::SetPt { .. }
            | ContinuousModification::SetPtCda { .. }
            | ContinuousModification::SwitchPt => filter_inspects_property(b_filter, |p| {
                matches!(p, ObjProperty::Power | ObjProperty::Toughness)
            }),
            ContinuousModification::AddType(_) | ContinuousModification::SetType(_) => {
                filter_inspects_types(b_filter)
            }
            ContinuousModification::AddColor(_) | ContinuousModification::SetColors(_) => {
                filter_inspects_colors(b_filter)
            }
            ContinuousModification::ChangeController(_) => filter_inspects_controller(b_filter),
            ContinuousModification::AddKeyword(_)
            | ContinuousModification::RemoveKeyword(_)
            | ContinuousModification::LoseAllAbilities => true,
            _ => true,
        };

        if can_affect_filter {
            for g in battlefield {
                if matches_record_filter(a, g, current_chars, battlefield) {
                    let matched_before = matches_record_filter(b, g, current_chars, battlefield);
                    let mut sim_c = current_chars.get(&g.id).unwrap().clone();
                    let eval_p = match &a.modification {
                        ContinuousModification::SetPtCda { power, .. }
                        | ContinuousModification::SetPt { power, .. }
                        | ContinuousModification::ModifyPtValue { power, .. } => {
                            let ctrl = value_viewer(a.source, g.id, current_chars);
                            Some(eval_val(power, ctrl, a.source, battlefield, current_chars))
                        }
                        _ => None,
                    };
                    let eval_t = match &a.modification {
                        ContinuousModification::SetPtCda { toughness, .. }
                        | ContinuousModification::SetPt { toughness, .. }
                        | ContinuousModification::ModifyPtValue { toughness, .. } => {
                            let ctrl = value_viewer(a.source, g.id, current_chars);
                            Some(eval_val(
                                toughness,
                                ctrl,
                                a.source,
                                battlefield,
                                current_chars,
                            ))
                        }
                        _ => None,
                    };
                    apply_continuous_modification(&mut sim_c, &a.modification, eval_p, eval_t);
                    let matched_after = chars_match_filter(
                        &sim_c,
                        g,
                        b_filter,
                        b.source,
                        b.controller,
                        battlefield,
                    );
                    if matched_before != matched_after {
                        return true;
                    }
                }
            }
        }
    }

    false
}

/// Applies a single continuous modification to ComputedCharacteristics.
pub fn apply_continuous_modification(
    chars: &mut ComputedCharacteristics,
    m: &ContinuousModification,
    eval_p: Option<i32>,
    eval_t: Option<i32>,
) {
    match m {
        ContinuousModification::Copy { values, exceptions } => {
            chars.name = values.name.clone();
            chars.card_types = values.card_types.clone();
            chars.supertypes = values.supertypes.clone();
            chars.subtypes = values.subtypes.clone();
            chars.colors = values.colors.clone();
            chars.power = values.power;
            chars.toughness = values.toughness;
            chars.keywords = values.keywords.clone();
            chars.abilities = values.abilities.clone();
            chars.mana_value = values.mana_cost.as_ref().map_or(0, |c| c.mana_value());
            for ex in exceptions {
                apply_continuous_modification(chars, ex, None, None);
            }
        }
        ContinuousModification::ChangeController(p) => {
            chars.controller = *p;
        }
        ContinuousModification::TextChange { from, to } => {
            if chars.name.contains(from) {
                chars.name = chars.name.replace(from, to);
            }
            for st in &mut chars.subtypes {
                if st == from {
                    *st = to.clone();
                }
            }
        }
        ContinuousModification::AddType(t) => {
            if !chars.card_types.contains(t) {
                chars.card_types.push(*t);
            }
        }
        ContinuousModification::SetType(t) => {
            chars.card_types = vec![*t];
        }
        ContinuousModification::AddSubtype(st) => {
            if !chars.subtypes.contains(st) {
                chars.subtypes.push(st.clone());
                // A land that gets a basic land type has its mana ability (rule 305.6).
                if chars.card_types.contains(&CardType::Land)
                    && let Some(ability) = mtg_ir::basic_land_mana_ability(st)
                {
                    chars.abilities.push(ability);
                }
            }
        }
        ContinuousModification::AddAllCreatureTypes => {
            let all = mtg_ir::continuous::ALL_CREATURE_TYPES.to_string();
            if !chars.subtypes.contains(&all) {
                chars.subtypes.push(all);
            }
        }
        ContinuousModification::SetSubtype(st) => {
            chars.subtypes = vec![st.clone()];
            // Setting a land's type to a basic land type removes the abilities of its rules
            // text and its old land types, and gives it that type's mana ability (rule 305.7).
            if chars.card_types.contains(&CardType::Land)
                && let Some(ability) = mtg_ir::basic_land_mana_ability(st)
            {
                chars.abilities = vec![ability];
                chars.keywords.clear();
            }
        }
        ContinuousModification::AddColor(c) => {
            if !chars.colors.contains(c) {
                chars.colors.push(*c);
            }
        }
        ContinuousModification::SetColors(colors) => {
            chars.colors = colors.clone();
        }
        ContinuousModification::AddKeyword(kw) => {
            if !chars.keywords.contains(kw) {
                chars.keywords.push(*kw);
            }
        }
        ContinuousModification::RemoveKeyword(kw) => {
            chars.keywords.retain(|k| k != kw);
        }
        ContinuousModification::AddAbility(ab) => {
            chars.abilities.push(*ab.clone());
            if let Ability::Keyword(kw) = ab.as_ref() {
                if !chars.keywords.contains(kw) {
                    chars.keywords.push(*kw);
                }
            }
        }
        ContinuousModification::LoseAllAbilities => {
            chars.abilities.clear();
            chars.keywords.clear();
        }
        ContinuousModification::SetPtCda { .. } | ContinuousModification::SetPt { .. } => {
            if let Some(p) = eval_p {
                chars.power = Some(p);
            }
            if let Some(t) = eval_t {
                chars.toughness = Some(t);
            }
        }
        ContinuousModification::ModifyPt { power, toughness } => {
            if let Some(ref mut p) = chars.power {
                *p += power;
            }
            if let Some(ref mut t) = chars.toughness {
                *t += toughness;
            }
        }
        ContinuousModification::ModifyPtValue { .. } => {
            if let (Some(p), Some(dp)) = (chars.power.as_mut(), eval_p) {
                *p += dp;
            }
            if let (Some(t), Some(dt)) = (chars.toughness.as_mut(), eval_t) {
                *t += dt;
            }
        }
        ContinuousModification::SwitchPt => {
            std::mem::swap(&mut chars.power, &mut chars.toughness);
        }
        ContinuousModification::CantAttack => {
            chars.cant_attack = true;
        }
        ContinuousModification::CantBlock => {
            chars.cant_block = true;
        }
        ContinuousModification::DoesntUntap => {
            chars.doesnt_untap = true;
        }
        ContinuousModification::BlockTax { generic } => {
            chars.block_tax += generic;
        }
        ContinuousModification::BlocksEachCombatIfAble => {
            chars.blocks_each_combat_if_able = true;
        }
        ContinuousModification::AttackTax { generic, walkers } => {
            chars.attack_tax_players += generic;
            if *walkers {
                chars.attack_tax_walkers += generic;
            }
        }
        ContinuousModification::AdditionalLandPlays(n) => {
            chars.extra_land_plays += n;
        }
        // Read from the registered effects when casting and playing from a graveyard.
        ContinuousModification::MayCastFromGraveyard(_)
        | ContinuousModification::RevealTopOfLibrary
        | ContinuousModification::MayCastFromLibraryTop => {}
        ContinuousModification::CantBeBlocked => {
            chars.cant_be_blocked = true;
        }
        ContinuousModification::AttacksEachCombatIfAble => {
            chars.attacks_each_combat_if_able = true;
        }
        // Cost changes are read from the static abilities when a spell is cast, and the block
        // limit is read from the ability when blockers are declared.
        ContinuousModification::CostReduction(_)
        | ContinuousModification::CostIncrease(_)
        | ContinuousModification::CostReductionGeneric(_) => {}
        ContinuousModification::CantBeBlockedByMoreThanOne => {
            chars.cant_be_blocked_by_more_than_one = true;
        }
    }
}

/// The seat that "you" in a counted value means: the controller of the object whose ability
/// makes the effect, or else of the object it applies to.
fn value_viewer(
    source: GroupId,
    affected: GroupId,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
) -> usize {
    current_chars
        .get(&source)
        .or_else(|| current_chars.get(&affected))
        .map(|c| c.controller)
        .unwrap_or(0)
}

fn eval_val(
    val: &Value,
    controller: usize,
    source: GroupId,
    battlefield: &[Group],
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
) -> i32 {
    match val {
        Value::Fixed(q) => q.to_i64().unwrap_or(0) as i32,
        Value::Product(a, b) => {
            eval_val(a, controller, source, battlefield, current_chars)
                * eval_val(b, controller, source, battlefield, current_chars)
        }
        Value::Sum(a, b) => {
            eval_val(a, controller, source, battlefield, current_chars)
                + eval_val(b, controller, source, battlefield, current_chars)
        }
        Value::Difference(a, b) => {
            eval_val(a, controller, source, battlefield, current_chars)
                - eval_val(b, controller, source, battlefield, current_chars)
        }
        Value::CountMatching(filter) => {
            let mut count = 0i32;
            for g in battlefield {
                if let Some(gc) = current_chars.get(&g.id) {
                    if chars_match_filter(gc, g, filter, source, controller, battlefield) {
                        count += g.qty.to_i64().unwrap_or(1) as i32;
                    }
                }
            }
            count
        }
        Value::GreatestPower(filter) => {
            let mut best = 0i32;
            for g in battlefield {
                if let Some(gc) = current_chars.get(&g.id)
                    && chars_match_filter(gc, g, filter, source, controller, battlefield)
                {
                    best = best.max(gc.power.unwrap_or(0));
                }
            }
            best
        }
        Value::Count(_) => {
            let mut count = 0i32;
            for g in battlefield {
                if let Some(gc) = current_chars.get(&g.id) {
                    if gc.controller == controller && gc.card_types.contains(&CardType::Creature) {
                        count += g.qty.to_i64().unwrap_or(1) as i32;
                    }
                }
            }
            count
        }
        Value::X
        | Value::EventAmount
        | Value::Property { .. }
        | Value::OtherSpellsCastThisTurn
        | Value::CardsDrawnThisTurn(_) => 0,
    }
}

/// Checks whether an effect record applies to a battlefield group.
pub fn matches_record_filter(
    rec: &ContinuousEffectRecord,
    group: &Group,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
) -> bool {
    if let Some(ref filter) = rec.filter {
        if let Some(chars) = current_chars.get(&group.id) {
            chars_match_filter(
                chars,
                group,
                filter,
                rec.source,
                rec.controller,
                battlefield,
            )
        } else {
            false
        }
    } else {
        group.state.applied_effects.contains(&rec.id)
    }
}

/// Evaluates a filter against the computed characteristics of a permanent.
pub fn chars_match_filter(
    chars: &ComputedCharacteristics,
    group: &Group,
    filter: &Filter,
    source_id: GroupId,
    viewer: usize,
    battlefield: &[Group],
) -> bool {
    match filter {
        Filter::SelfRef => group.id == source_id,
        Filter::Attacking => group.state.attacking.is_some(),
        Filter::DealtDamageThisTurn => group.state.marked_damage > 0,
        Filter::ControlledByPlayer(p) => chars.controller == *p,
        Filter::AttachedToSelf => {
            let src_attached = battlefield
                .iter()
                .find(|g| g.id == source_id)
                .and_then(|s| s.state.attached_to);
            src_attached == Some(group.id) || group.state.attached_to == Some(source_id)
        }
        Filter::And(parts) => parts
            .iter()
            .all(|f| chars_match_filter(chars, group, f, source_id, viewer, battlefield)),
        Filter::Or(parts) => parts
            .iter()
            .any(|f| chars_match_filter(chars, group, f, source_id, viewer, battlefield)),
        Filter::Not(inner) => {
            !chars_match_filter(chars, group, inner, source_id, viewer, battlefield)
        }
        Filter::PropertyCompare { prop, cmp, value } => {
            let wanted = match &**value {
                Value::Fixed(q) => q.to_i64().unwrap_or(0),
                Value::X
                | Value::EventAmount
                | Value::Property { .. }
                | Value::Count(_)
                | Value::OtherSpellsCastThisTurn
                | Value::CountMatching(_)
                | Value::Sum(_, _)
                | Value::Product(_, _)
                | Value::Difference(_, _)
                | Value::GreatestPower(_)
                | Value::CardsDrawnThisTurn(_) => 0,
            };
            let actual = match prop {
                ObjProperty::Power => chars.power.unwrap_or(0) as i64,
                ObjProperty::Toughness => chars.toughness.unwrap_or(0) as i64,
                ObjProperty::ManaValue => chars.mana_value as i64,
                ObjProperty::Controller
                | ObjProperty::Owner
                | ObjProperty::Colors
                | ObjProperty::CardTypes
                | ObjProperty::Subtypes
                | ObjProperty::CounterCount(_) => 0,
            };
            cmp.compare_i64(actual, wanted)
        }
        Filter::SpellCast(_) => false,
        other => other.matches_static(
            &chars.card_types,
            &chars.supertypes,
            &chars.subtypes,
            &chars.colors,
            group.state.tapped,
            chars.controller == viewer,
        ),
    }
}

/// Evaluates a static ability activation condition against current characteristics.
pub fn eval_condition(
    cond: &Condition,
    controller: usize,
    source: GroupId,
    life: &[i64],
    battlefield: &[Group],
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
) -> bool {
    match cond {
        Condition::YourTurn => true,
        Condition::TargetsMatch(_) => true,
        Condition::YouControl(filter) => battlefield.iter().any(|g| {
            if let Some(c) = current_chars.get(&g.id) {
                c.controller == controller
                    && chars_match_filter(c, g, filter, g.id, controller, battlefield)
            } else {
                false
            }
        }),
        Condition::ControlCount { filter, cmp, count } => {
            let wanted = match count {
                Value::Fixed(q) => q.to_i64().unwrap_or(0),
                _ => 0,
            };
            let mut total = 0i64;
            for g in battlefield {
                if let Some(c) = current_chars.get(&g.id) {
                    if c.controller == controller
                        && chars_match_filter(c, g, filter, g.id, controller, battlefield)
                    {
                        if let Some(n) = g.qty.to_i64() {
                            total += n;
                        }
                    }
                }
            }
            cmp.compare_i64(total, wanted)
        }
        Condition::Compare { lhs, cmp, rhs } => {
            let left = match lhs {
                Value::Fixed(q) => q.to_i64().unwrap_or(0),
                _ => 0,
            };
            let right = match rhs {
                Value::Fixed(q) => q.to_i64().unwrap_or(0),
                _ => 0,
            };
            cmp.compare_i64(left, right)
        }
        Condition::Not(inner) => {
            !eval_condition(inner, controller, source, life, battlefield, current_chars)
        }
        Condition::LifeTotal { player, cmp, value } => {
            let seat = match player {
                mtg_ir::obj_ref::PlayerRef::You => Some(controller),
                _ => None,
            };
            let wanted = eval_val(value, controller, source, battlefield, current_chars) as i64;
            seat.and_then(|s| life.get(s))
                .is_some_and(|l| cmp.compare_i64(*l, wanted))
        }
        Condition::HasCounter { target, counter } => match target {
            mtg_ir::obj_ref::ObjRef::Source => battlefield
                .iter()
                .find(|g| g.id == source)
                .and_then(|g| g.state.counters.get(counter))
                .is_some_and(|q| q.to_i64().unwrap_or(0) > 0),
            _ => false,
        },
        Condition::WasKicked => crate::game::Game::static_was_kicked(cond, source, battlefield),
        // Both depend on this turn's combat, which a static ability does not see.
        Condition::AttackedThisTurn | Condition::HadToAttack => false,
    }
}

fn char_summary(chars: &ComputedCharacteristics, layer: Layer) -> String {
    match layer {
        Layer::Copy => {
            if let (Some(p), Some(t)) = (chars.power, chars.toughness) {
                format!("{p}/{t}")
            } else {
                chars.name.clone()
            }
        }
        Layer::Control => format!("Seat {}", chars.controller),
        Layer::Text => chars.name.clone(),
        Layer::Type => format!("{:?}", chars.card_types),
        Layer::Color => format!("{:?}", chars.colors),
        Layer::Ability => format!("{:?}", chars.keywords),
        Layer::Pt7aCda | Layer::Pt7bSet | Layer::Pt7cModify | Layer::Pt7dSwitch => {
            if let (Some(p), Some(t)) = (chars.power, chars.toughness) {
                format!("{p}/{t}")
            } else {
                "-/-".to_string()
            }
        }
        Layer::Rules => format!(
            "cant_attack: {}, cant_block: {}",
            chars.cant_attack, chars.cant_block
        ),
    }
}

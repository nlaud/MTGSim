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
    monarch: Option<usize>,
) -> HashMap<GroupId, ComputedCharacteristics> {
    compute_battlefield_characteristics_with(
        battlefield,
        continuous_effects,
        catalog,
        life,
        &[],
        monarch,
        None,
    )
}

/// Like [`compute_battlefield_characteristics`], and also knows the card on top of each player's
/// graveyard (in seat order), which effects that give "the full text" of it need (rule 612.6).
pub fn compute_battlefield_characteristics_with(
    battlefield: &[Group],
    continuous_effects: &[ContinuousEffectRecord],
    catalog: &dyn CardCatalog,
    life: &[i64],
    graveyard_tops: &[Option<ComputedCharacteristics>],
    monarch: Option<usize>,
    initiative: Option<usize>,
) -> HashMap<GroupId, ComputedCharacteristics> {
    let mut current_chars = HashMap::new();
    // Records that came from a static ability that is replaced in an early layer, but whose
    // effect on later layers stays (rule 612.6).
    let mut deferred: Vec<ContinuousEffectRecord> = Vec::new();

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
            timestamp: g.state.timestamp.0,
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

        // A keyword counter gives its permanent the keyword (rule 122.1b). A name sticker adds
        // a word to the name (rule 612.9), a power and toughness sticker sets the power and
        // toughness (rule 123.8) and an ability sticker gives an ability (rule 123.7). Each
        // applies in the order of its own timestamp (rules 613.7c and 613.7k).
        for g in battlefield {
            mark_records(g, layer, &current_chars, &mut layer_records);
        }

        // 1. Registered game-level effects (from spells and activated abilities)
        for rec in continuous_effects {
            if rec.modification.layer() == layer {
                if let Some(ref cond) = rec.condition {
                    if !eval_condition(
                        cond,
                        rec.controller,
                        rec.source,
                        life,
                        monarch,
                        initiative,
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
                for (ability_index, ab) in src_chars.abilities.iter().enumerate() {
                    // A granted ability has the timestamp of the effect that granted it when that
                    // is later than the object's own (rule 613.7a).
                    let ability_stamp = src.state.timestamp.0.max(
                        src_chars
                            .ability_stamps
                            .get(ability_index)
                            .copied()
                            .unwrap_or(0),
                    );
                    if let Ability::Static(sa) = ab {
                        if let Some(ref cond) = sa.condition {
                            if !eval_condition(
                                cond,
                                src_ctrl,
                                src.id,
                                life,
                                monarch,
                                initiative,
                                battlefield,
                                &current_chars,
                            ) {
                                continue;
                            }
                        }
                        let mut mods: Vec<ContinuousModification> = Vec::new();
                        for m in &sa.modifications {
                            if matches!(m, ContinuousModification::FullTextOfTopGraveyardCreature) {
                                // The full text of the creature card on top of the graveyard:
                                // name, mana value, colors, power and toughness, and abilities.
                                if layer == Layer::Text
                                    && let Some(Some(top)) = graveyard_tops.get(src_ctrl)
                                    && top.card_types.contains(&CardType::Creature)
                                {
                                    let ts = ability_stamp;
                                    let mk = |modification| ContinuousEffectRecord {
                                        id: EffectId(u64::MAX),
                                        timestamp: ts,
                                        source: src.id,
                                        controller: src_ctrl,
                                        duration: EffectDuration::WhileSourceOnBattlefield,
                                        modification,
                                        filter: Some(sa.filter.clone()),
                                        condition: None,
                                    };
                                    layer_records.push(mk(ContinuousModification::SetName(
                                        top.name.clone(),
                                    )));
                                    layer_records.push(mk(
                                        ContinuousModification::ReplaceRulesText(
                                            top.abilities.clone(),
                                        ),
                                    ));
                                    deferred.push(mk(ContinuousModification::SetColors(
                                        top.colors.clone(),
                                    )));
                                    if let (Some(p), Some(t)) = (top.power, top.toughness) {
                                        deferred.push(mk(ContinuousModification::SetPt {
                                            power: Value::Fixed(mtg_ir::Qty::from(i64::from(p))),
                                            toughness: Value::Fixed(mtg_ir::Qty::from(i64::from(
                                                t,
                                            ))),
                                        }));
                                    }
                                }
                            } else {
                                mods.push(m.clone());
                            }
                        }
                        for m in &mods {
                            if m.layer() == layer {
                                let modification = match m {
                                    ContinuousModification::ChangeController(_) => {
                                        ContinuousModification::ChangeController(src_ctrl)
                                    }
                                    ContinuousModification::CopyChosenObject => {
                                        let Some(ref copy) = src.state.chosen_copy else {
                                            continue;
                                        };
                                        copy.modification()
                                    }
                                    other => other.clone(),
                                };
                                layer_records.push(ContinuousEffectRecord {
                                    id: EffectId(0),
                                    timestamp: ability_stamp,
                                    source: src.id,
                                    controller: src_ctrl,
                                    duration: EffectDuration::WhileSourceOnBattlefield,
                                    modification,
                                    filter: Some(sa.filter.clone()),
                                    condition: sa.condition.clone(),
                                });
                            }
                        }
                    }
                }
            }
        }

        for rec in &deferred {
            if rec.modification.layer() == layer {
                layer_records.push(rec.clone());
            }
        }

        // Characteristic-defining abilities apply first in layers 2 to 6 (rule 613.3); the rest
        // follow, each group in timestamp order with dependencies applied (rule 613.8).
        let (defining, others): (Vec<_>, Vec<_>) = layer_records
            .into_iter()
            .partition(is_characteristic_defining);
        for mut remaining in [defining, others] {
            if remaining.is_empty() {
                continue;
            }
            if remaining.len() == 1 {
                apply_layer_record(&remaining[0], &mut current_chars, battlefield);
            } else {
                while !remaining.is_empty() {
                    let mut independent = Vec::new();
                    for (i, b) in remaining.iter().enumerate() {
                        let mut depends = false;
                        for (j, a) in remaining.iter().enumerate() {
                            if i != j
                                && effect_depends_on(b, a, &current_chars, battlefield, catalog)
                            {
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
        }

        // Update attachment-based modification after control (Layer 2) and type (Layer 4) so
        // later layers and post-layer filters see exact Equipment/Aura attachment status (rule 700.9).
        if matches!(layer, Layer::Control | Layer::Type) {
            update_modified_by_attachment(battlefield, &mut current_chars);
        }
        // The values the setting effects left are the base values (rule 208.4b).
        if layer == Layer::Pt7bSet {
            for chars in current_chars.values_mut() {
                chars.base_power = chars.power;
                chars.base_toughness = chars.toughness;
            }
        }

        // A hone counter on an Equipment gives +1/+0 to the creature it is attached to
        // (rule 122.1j).
        if layer == Layer::Pt7cModify {
            for g in battlefield {
                let Some(target) = g.state.attached_to else {
                    continue;
                };
                let hone = g
                    .state
                    .counters
                    .get(&CounterKind::Hone)
                    .and_then(|q| q.to_i64())
                    .unwrap_or(0) as i32;
                let hone = hone.saturating_mul(g.copies());
                if hone > 0
                    && let Some(chars) = current_chars.get_mut(&target)
                    && let Some(p) = &mut chars.power
                {
                    *p += hone;
                }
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
                                timestamp: g.state.timestamp.0,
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

fn update_modified_by_attachment(
    battlefield: &[Group],
    current_chars: &mut HashMap<GroupId, ComputedCharacteristics>,
) {
    let mut modified_targets = std::collections::HashSet::new();
    for att in battlefield {
        let Some(target_id) = att.state.attached_to else {
            continue;
        };
        let Some(att_chars) = current_chars.get(&att.id) else {
            continue;
        };
        let Some(target_chars) = current_chars.get(&target_id) else {
            continue;
        };
        let is_equipment = att_chars
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Equipment"));
        let is_own_aura = att_chars
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Aura"))
            && att_chars.controller == target_chars.controller;
        if is_equipment || is_own_aura {
            modified_targets.insert(target_id);
        }
    }
    for (gid, chars) in current_chars.iter_mut() {
        chars.modified_by_attachment = modified_targets.contains(gid);
    }
}

/// Computes characteristics for a single group. If the group is on the battlefield,
/// evaluates the full battlefield state; otherwise computes base values plus locked-in effects.
pub fn compute_characteristics(
    group: &Group,
    battlefield: &[Group],
    continuous_effects: &[ContinuousEffectRecord],
    catalog: &dyn CardCatalog,
    life: &[i64],
    monarch: Option<usize>,
    initiative: Option<usize>,
) -> ComputedCharacteristics {
    if battlefield.iter().any(|g| g.id == group.id) {
        let all = compute_battlefield_characteristics_with(
            battlefield,
            continuous_effects,
            catalog,
            life,
            &[],
            monarch,
            initiative,
        );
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
                apply_continuous_modification(
                    &mut chars,
                    &rec.modification,
                    eval_p,
                    eval_t,
                    Some(rec.source),
                    Some(rec.controller),
                );
            }
        }
        chars
    }
}

/// Whether a record comes from a characteristic-defining ability that defines a type or a color
/// (rule 604.3): a static ability that is about its own object and says what that object is.
fn is_characteristic_defining(rec: &ContinuousEffectRecord) -> bool {
    rec.id.0 == 0
        && matches!(rec.filter, Some(Filter::SelfRef))
        && matches!(
            rec.modification,
            ContinuousModification::AddAllCreatureTypes | ContinuousModification::SetColors(_)
        )
}

/// Stand for the effect of keyword counters and of a sticker, which no spell or ability made.
const COUNTER_EFFECT: EffectId = EffectId(u64::MAX);
const STICKER_EFFECT: EffectId = EffectId(u64::MAX - 1);

/// The effects that the keyword counters and stickers on a permanent have in a layer.
fn mark_records(
    g: &Group,
    layer: Layer,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    records: &mut Vec<ContinuousEffectRecord>,
) {
    if g.state.stickers.is_empty() && g.state.counters.is_empty() {
        return;
    }
    let Some(chars) = current_chars.get(&g.id) else {
        return;
    };
    let record = |id, stamp: Option<u64>, modification| ContinuousEffectRecord {
        id,
        // A mark that has no timestamp yet is as new as its object.
        timestamp: stamp.filter(|s| *s != 0).unwrap_or(g.state.timestamp.0),
        source: g.id,
        controller: chars.controller,
        duration: EffectDuration::WhileSourceOnBattlefield,
        modification,
        filter: Some(Filter::SelfRef),
        condition: None,
    };
    if layer == Layer::Ability {
        for (kind, count) in &g.state.counters {
            if let CounterKind::Keyword(kw) = kind
                && count.is_positive()
            {
                let stamp = g.state.counter_stamps.get(*kw).map(|(_, stamp)| stamp);
                records.push(record(
                    COUNTER_EFFECT,
                    stamp,
                    ContinuousModification::AddKeyword(*kw),
                ));
            }
        }
    }
    for placed in &g.state.stickers {
        use mtg_ir::sticker::StickerKind;
        let modification = match &placed.sticker.kind {
            StickerKind::Name(word) => ContinuousModification::AddNameWord {
                word: word.clone(),
                position: placed.position,
            },
            StickerKind::Ability(kw) => ContinuousModification::AddKeyword(*kw),
            StickerKind::PowerToughness(p, t) if chars.power.is_some() => {
                ContinuousModification::SetPt {
                    power: Value::Fixed(mtg_ir::Qty::from(i64::from(*p))),
                    toughness: Value::Fixed(mtg_ir::Qty::from(i64::from(*t))),
                }
            }
            _ => continue,
        };
        if modification.layer() == layer {
            records.push(record(STICKER_EFFECT, Some(placed.stamp.0), modification));
        }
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
                            )
                            | (
                                ContinuousModification::CopyChosenObject,
                                ContinuousModification::Copy { .. },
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
        let source_pile = battlefield
            .iter()
            .find(|g| g.id == chosen_rec.source)
            .map_or(1, Group::copies);
        for g in battlefield {
            // A face-down permanent that becomes a copy keeps its face-down characteristics:
            // the copy takes effect when it is turned face up (rule 708.10).
            if g.state.face_down
                && matches!(chosen_rec.modification, ContinuousModification::Copy { .. })
            {
                continue;
            }
            let copies = record_copies_on(chosen_rec, source_pile, g, current_chars, battlefield);
            if copies > 0 {
                let src_name = match chosen_rec.id {
                    COUNTER_EFFECT => Some("Counters".to_string()),
                    STICKER_EFFECT => Some("Sticker".to_string()),
                    _ => current_chars
                        .get(&chosen_rec.source)
                        .map(|c| c.name.clone()),
                };
                let from_mark = matches!(chosen_rec.id, COUNTER_EFFECT | STICKER_EFFECT);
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
                let (modification, times) = stacked(&chosen_rec.modification, copies);
                let total = |v: Option<i32>| {
                    v.map(|v| v.saturating_mul(value_factor(&modification, copies)))
                };
                let copy_link =
                    matches!(&*modification, ContinuousModification::Copy { .. }).then(|| {
                        if chosen_rec.id.0 != 0 {
                            chosen_rec.id.0
                        } else {
                            chosen_rec.source.0 | (1u64 << 63)
                        }
                    });
                for _ in 0..times {
                    apply_continuous_modification_with_copy(
                        chars,
                        &modification,
                        total(eval_p),
                        total(eval_t),
                        Some(chosen_rec.source),
                        Some(chosen_rec.controller),
                        copy_link,
                    );
                    chars.ability_stamps.truncate(chars.abilities.len());
                    if matches!(*modification, ContinuousModification::AddAbility(_)) {
                        chars.ability_stamps.resize(chars.abilities.len() - 1, 0);
                        chars.ability_stamps.push(chosen_rec.timestamp);
                    }
                }
                if matches!(
                    chosen_rec.modification,
                    ContinuousModification::HasStickerAbilities
                ) {
                    let owner = chars.controller;
                    let granted: Vec<_> = battlefield
                        .iter()
                        .filter(|o| o.id != g.id && o.state.owner.0 == owner)
                        .flat_map(|o| o.state.stickers.iter())
                        .filter_map(|p| match p.sticker.kind {
                            mtg_ir::sticker::StickerKind::Ability(kw) => Some(kw),
                            _ => None,
                        })
                        .collect();
                    for kw in granted {
                        if !chars.keywords.contains(&kw) && !chars.cant_have.contains(&kw) {
                            chars.keywords.push(kw);
                        }
                    }
                }
                let granted_keywords = chars
                    .keywords
                    .iter()
                    .filter(|k| !keywords_before.contains(k))
                    .copied()
                    .collect();
                let after_summary = char_summary(chars, chosen_rec.modification.layer());
                chars.trace.push(LayerTraceStep {
                    layer: chosen_rec.modification.layer(),
                    effect_id: if chosen_rec.id.0 != 0 && !from_mark {
                        Some(chosen_rec.id)
                    } else {
                        None
                    },
                    source_group: Some(chosen_rec.source),
                    source_name: src_name,
                    timestamp: chosen_rec.timestamp,
                    characteristic: characteristic_name(chosen_rec.modification.layer())
                        .to_string(),
                    value_after: after_summary,
                    duration: (!from_mark).then_some(chosen_rec.duration),
                    granted_keywords,
                });
            }
        }
    }
}

/// What the effects of a layer change, in the words the table shows (rule 613.1).
fn characteristic_name(layer: Layer) -> &'static str {
    match layer {
        Layer::Copy => "Copiable values",
        Layer::Control => "Controller",
        Layer::Text => "Text",
        Layer::Type => "Types",
        Layer::Color => "Colors",
        Layer::Ability => "Abilities",
        Layer::Pt7aCda | Layer::Pt7bSet | Layer::Pt7cModify | Layer::Pt7dSwitch => {
            "Power and toughness"
        }
        Layer::Rules => "Rules",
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
    // (1) Existence of B: losing all abilities of B's source removes its static abilities, whereas
    // counters and stickers are not abilities of the object and losing a keyword is not losing an
    // ability that generates another effect (rules 613.7c, 613.8a).
    if b.id.0 == 0 && matches!(a.modification, ContinuousModification::LoseAllAbilities) {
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
                    apply_continuous_modification(
                        &mut sim_c,
                        &a.modification,
                        eval_p,
                        eval_t,
                        Some(a.source),
                        Some(a.controller),
                    );
                    let src_key = current_chars.get(&b.source).and_then(|s| s.name_key());
                    let matched_after = chars_match_filter(
                        &sim_c,
                        g,
                        b_filter,
                        b.source,
                        src_key.as_deref(),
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

/// Applies one exception of a copy effect. A set power and toughness is a fixed value here,
/// part of what the copy is (rule 707.9b).
fn apply_copy_exception(
    chars: &mut ComputedCharacteristics,
    m: &ContinuousModification,
    source: Option<GroupId>,
) {
    if let ContinuousModification::SetPt { power, toughness } = m
        && let (Value::Fixed(p), Value::Fixed(t)) = (power, toughness)
    {
        chars.power = p.to_i64().map(|v| v as i32);
        chars.toughness = t.to_i64().map(|v| v as i32);
        return;
    }
    apply_continuous_modification(chars, m, None, None, source, None);
}

/// Applies a single continuous modification to ComputedCharacteristics. `source` is the object
/// the effect comes from and `effect_controller` the seat that controls the effect.
pub fn apply_continuous_modification(
    chars: &mut ComputedCharacteristics,
    m: &ContinuousModification,
    eval_p: Option<i32>,
    eval_t: Option<i32>,
    source: Option<GroupId>,
    effect_controller: Option<usize>,
) {
    apply_continuous_modification_with_copy(
        chars,
        m,
        eval_p,
        eval_t,
        source,
        effect_controller,
        None,
    );
}

fn apply_continuous_modification_with_copy(
    chars: &mut ComputedCharacteristics,
    m: &ContinuousModification,
    eval_p: Option<i32>,
    eval_t: Option<i32>,
    source: Option<GroupId>,
    effect_controller: Option<usize>,
    copy_link: Option<u64>,
) {
    match m {
        ContinuousModification::Copy { values, exceptions } => {
            chars.name = values.name.clone();
            chars.interchangeable_key = values.interchangeable_key.clone();
            chars.enchant = values.enchant.clone();
            chars.card_types = values.card_types.clone();
            chars.supertypes = values.supertypes.clone();
            chars.subtypes = values.subtypes.clone();
            chars.colors = values.colors.clone();
            chars.power = values.power;
            chars.toughness = values.toughness;
            chars.keywords = values.keywords.clone();
            chars.set_abilities_with_copy(
                values.abilities.clone(),
                values.granter.map(GroupId),
                copy_link,
            );
            chars.mana_value = values.mana_cost.as_ref().map_or(0, |c| c.mana_value());
            chars.mana_cost = values.mana_cost.clone();
            // An exception that depends on what the copy is looks at the copy with every
            // other exception already applied (rule 707.9f).
            for ex in exceptions {
                if !matches!(ex, ContinuousModification::IfCopyHasType { .. }) {
                    apply_copy_exception(chars, ex, source);
                }
            }
            for ex in exceptions {
                if let ContinuousModification::IfCopyHasType {
                    card_type,
                    modifications,
                } = ex
                    && chars.card_types.contains(card_type)
                {
                    for m in modifications {
                        apply_copy_exception(chars, m, source);
                    }
                }
            }
        }
        ContinuousModification::IfCopyHasType { .. } => {}
        ContinuousModification::ChangeController(p) => {
            chars.controller = *p;
        }
        ContinuousModification::AddNameWord { word, position } => {
            crate::stickers::add_name_word(&mut chars.name, word, *position);
            chars.interchangeable_key = None;
        }
        ContinuousModification::SetName(name) => {
            chars.name = name.clone();
            chars.all_creature_names = false;
        }
        ContinuousModification::AddAllCreatureNames => {
            chars.all_creature_names = true;
        }
        ContinuousModification::ReplaceRulesText(abilities) => {
            chars.set_abilities(abilities.clone(), source);
            chars.keywords = abilities
                .iter()
                .filter_map(|a| match a {
                    Ability::Keyword(k) => Some(*k),
                    _ => None,
                })
                .collect();
        }
        ContinuousModification::FullTextOfTopGraveyardCreature
        | ContinuousModification::SpellsCastGainKeyword(_)
        | ContinuousModification::CastFromGraveyard { .. } => {}
        ContinuousModification::TextChange { from, to } => {
            for st in &mut chars.subtypes {
                if st == from {
                    *st = to.clone();
                }
            }
            change_words_in_abilities(&mut chars.abilities, from, to);
        }
        ContinuousModification::AddType(t) => {
            if !chars.card_types.contains(t) {
                chars.card_types.push(*t);
            }
        }
        ContinuousModification::SetType(t) => {
            // An instant or a sorcery keeps its type (rule 205.1a).
            let mut kept: Vec<_> = chars
                .card_types
                .iter()
                .copied()
                .filter(|c| {
                    matches!(
                        c,
                        mtg_ir::card_type::CardType::Instant | mtg_ir::card_type::CardType::Sorcery
                    )
                })
                .collect();
            if !kept.contains(t) {
                kept.push(*t);
            }
            chars.card_types = kept;
        }
        ContinuousModification::AddSubtype(st) => {
            // An object can't gain a subtype that does not fit its types (rule 205.3d).
            if !chars.subtypes.contains(st)
                && mtg_ir::card_type::subtype_fits(st, &chars.card_types)
            {
                chars.subtypes.push(st.clone());
                // A land that gets a basic land type has its mana ability (rule 305.6).
                if chars.card_types.contains(&CardType::Land)
                    && let Some(ability) = mtg_ir::basic_land_mana_ability(st)
                {
                    chars.push_ability(ability, None);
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
                chars.set_abilities(vec![ability], None);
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
            if !chars.keywords.contains(kw) && !chars.cant_have.contains(kw) {
                chars.keywords.push(*kw);
            }
        }
        ContinuousModification::CantHaveKeyword(kw) => {
            if !chars.cant_have.contains(kw) {
                chars.cant_have.push(*kw);
            }
            chars.keywords.retain(|k| k != kw);
            chars.retain_abilities(|a| !matches!(a, Ability::Keyword(k) if k == kw));
        }
        // A player ability is read from the source when a player is asked about (rule 113.1b).
        ContinuousModification::PlayerKeyword(_)
        | ContinuousModification::CantBeCountered
        | ContinuousModification::CantBeCopied
        | ContinuousModification::CastableFromGraveyard
        | ContinuousModification::CantHaveCounters(_)
        | ContinuousModification::DoubleCountersYouPut(_)
        | ContinuousModification::CantGainLife(_)
        | ContinuousModification::SpendManaAsAnyColor
        | ContinuousModification::RevealFirstDraw
        | ContinuousModification::CantDraw(_)
        | ContinuousModification::CantDrawMoreThanOne(_)
        | ContinuousModification::CantLoseLife(_) => {}
        ContinuousModification::RemoveKeyword(kw) => {
            chars.keywords.retain(|k| k != kw);
        }
        ContinuousModification::AddAbility(ab) => {
            if let Ability::Keyword(kw) = ab.as_ref() {
                if chars.cant_have.contains(kw) {
                    return;
                }
                if !chars.keywords.contains(kw) {
                    chars.keywords.push(*kw);
                }
            }
            chars.push_ability(*ab.clone(), source);
        }
        ContinuousModification::LoseTapActivatedAbilities => {
            chars.retain_abilities(|a| {
                !matches!(a, Ability::Activated { costs, .. }
                    if costs.contains(&mtg_ir::cost::Cost::Tap))
            });
        }
        // The abilities come from the stickers; `apply_layer_record` adds them.
        ContinuousModification::HasStickerAbilities => {}
        ContinuousModification::LoseAllAbilities => {
            chars.clear_abilities();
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
        ContinuousModification::CantAttackAlone => {
            chars.cant_attack_alone = true;
        }
        ContinuousModification::CantAttackPlayer(pref) => {
            let seat = match pref {
                mtg_ir::obj_ref::PlayerRef::You => effect_controller,
                _ => None,
            };
            if let Some(s) = seat
                && !chars.cant_attack_players.contains(&s)
            {
                chars.cant_attack_players.push(s);
            }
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
        ContinuousModification::RevealTopOfLibrary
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
        | ContinuousModification::CostReductionGeneric(_)
        | ContinuousModification::CantCastSpells(_)
        | ContinuousModification::CastAsThoughFlash
        | ContinuousModification::CastOnlyDuring(_)
        | ContinuousModification::CastFromFaceDownExile
        | ContinuousModification::DelayedWhenCastFromFaceDownExile(_)
        | ContinuousModification::ActivationCostChange { .. }
        | ContinuousModification::LoyaltyCostChange { .. }
        | ContinuousModification::CantEnterBattlefield
        | ContinuousModification::SpendManaAsAnyType
        | ContinuousModification::TriggersAdditionalTime { .. }
        | ContinuousModification::CantActivateAbilities { .. } => {}
        // The counter limit is read by the state-based actions (rule 704.5r).
        ContinuousModification::CounterLimit { .. } => {}
        // The counters are put on the permanent as it enters (rule 707.9e).
        ContinuousModification::EntersWithCounters { .. }
        | ContinuousModification::LinkedTrigger { .. } => {}
        ContinuousModification::CantBeBlockedByMoreThanOne => {
            chars.cant_be_blocked_by_more_than_one = true;
        }
        ContinuousModification::ChooseColorBeforeGame
        | ContinuousModification::CopyChosenObject => {}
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
            let src_key = current_chars.get(&source).and_then(|s| s.name_key());
            let mut count = 0i32;
            for g in battlefield {
                if let Some(gc) = current_chars.get(&g.id) {
                    if chars_match_filter(
                        gc,
                        g,
                        filter,
                        source,
                        src_key.as_deref(),
                        controller,
                        battlefield,
                    ) {
                        count += g.qty.to_i64().unwrap_or(1) as i32;
                    }
                }
            }
            count
        }
        Value::GreatestPower(filter) => {
            let src_key = current_chars.get(&source).and_then(|s| s.name_key());
            let mut best = 0i32;
            for g in battlefield {
                if let Some(gc) = current_chars.get(&g.id)
                    && chars_match_filter(
                        gc,
                        g,
                        filter,
                        source,
                        src_key.as_deref(),
                        controller,
                        battlefield,
                    )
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
        | Value::CreaturesAttackedThisTurn
        | Value::CommanderProperty { .. }
        | Value::CommanderColorIdentityCount(_)
        | Value::PlayerStat { .. }
        | Value::CardsDrawnThisTurn(_)
        | Value::DieResult
        | Value::CardsInHand
        | Value::StickerStat(_)
        | Value::ExcessDamage
        | Value::ColorPairs(_)
        | Value::LinkedExiled(_) => 0,
        Value::ChosenAmount => battlefield
            .iter()
            .find(|g| g.id == source)
            .and_then(|g| match &g.state.chosen {
                Some(mtg_ir::ChosenValue::Amount { amount }) => Some(*amount as i32),
                _ => None,
            })
            .unwrap_or(0),
        Value::StoredDieSum => battlefield
            .iter()
            .find(|g| g.id == source)
            .map(|g| {
                g.state
                    .stored_die_rolls
                    .iter()
                    .map(|(_, r)| *r as i32)
                    .sum()
            })
            .unwrap_or(0),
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
            let src_key = current_chars.get(&rec.source).and_then(|s| s.name_key());
            chars_match_filter(
                chars,
                group,
                filter,
                rec.source,
                src_key.as_deref(),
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

/// How many of the `source_pile` permanents that make up the source of an effect affect one
/// object of `group`. Each permanent of a pile has its own static ability, and for one permanent
/// of that same pile the others are other permanents: two creatures with "other creatures you
/// control get +1/+1" give each other the bonus (rule 611.3a).
fn record_copies_on(
    rec: &ContinuousEffectRecord,
    source_pile: i32,
    group: &Group,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
) -> i32 {
    let matches = matches_record_filter(rec, group, current_chars, battlefield);
    // An effect of a spell or ability exists once, whatever made it.
    if rec.id.0 != 0 || source_pile <= 1 {
        return i32::from(matches);
    }
    if group.id != rec.source {
        return if matches { source_pile } else { 0 };
    }
    let another = ContinuousEffectRecord {
        source: ANOTHER_OF_PILE,
        ..rec.clone()
    };
    let others = if matches_record_filter(&another, group, current_chars, battlefield) {
        source_pile - 1
    } else {
        0
    };
    i32::from(matches) + others
}

/// Stands for another permanent of the same pile when a filter asks about the source.
pub(crate) const ANOTHER_OF_PILE: GroupId = GroupId(u64::MAX);

/// Most granted copies of one ability that an object keeps apart. Further copies of a granted
/// ability would make every later step slower.
const MAX_GRANTED_COPIES: i32 = 64;

/// One modification that does what `copies` equal ones do, and how often to apply it. Most
/// modifications do nothing more the second time.
fn stacked(
    modification: &ContinuousModification,
    copies: i32,
) -> (std::borrow::Cow<'_, ContinuousModification>, i32) {
    use std::borrow::Cow;
    match modification {
        ContinuousModification::ModifyPt { power, toughness } if copies > 1 => (
            Cow::Owned(ContinuousModification::ModifyPt {
                power: power.saturating_mul(copies),
                toughness: toughness.saturating_mul(copies),
            }),
            1,
        ),
        ContinuousModification::SwitchPt => (Cow::Borrowed(modification), copies % 2),
        ContinuousModification::AddAbility(ability) => {
            let times = match ability.as_ref() {
                Ability::Keyword(_) | Ability::Activated { .. } => 1,
                _ => copies.min(MAX_GRANTED_COPIES),
            };
            (Cow::Borrowed(modification), times)
        }
        _ => (Cow::Borrowed(modification), 1),
    }
}

/// What the evaluated power and toughness of a modification are multiplied by for `copies` equal
/// effects: a bonus adds up, and a set value stays as it is.
fn value_factor(modification: &ContinuousModification, copies: i32) -> i32 {
    if matches!(modification, ContinuousModification::ModifyPtValue { .. }) {
        copies
    } else {
        1
    }
}

/// Evaluates a filter against the computed characteristics of a permanent.
pub fn chars_match_filter(
    chars: &ComputedCharacteristics,
    group: &Group,
    filter: &Filter,
    source_id: GroupId,
    source_name_key: Option<&str>,
    viewer: usize,
    battlefield: &[Group],
) -> bool {
    match filter {
        Filter::SelfRef => group.id == source_id,
        Filter::Attacking => group.state.attacking.is_some(),
        Filter::DealtDamageThisTurn => group.state.marked_damage > 0,
        // The color/name/creature type the source chose as it entered (rule 607.2d); with no
        // choice, nothing matches (rule 607.5a).
        Filter::ChosenColor => match battlefield
            .iter()
            .find(|g| g.id == source_id)
            .and_then(|s| s.state.chosen.as_ref())
        {
            Some(mtg_ir::ChosenValue::Color { color: c }) => chars.colors.contains(c),
            _ => false,
        },
        Filter::ChosenName => battlefield
            .iter()
            .find(|g| g.id == source_id)
            .and_then(|s| s.state.chosen.as_ref()?.name_key())
            .is_some_and(|wanted| chars.name_key() == Some(wanted)),
        Filter::ChosenType => battlefield
            .iter()
            .find(|g| g.id == source_id)
            .and_then(|s| s.state.chosen.as_ref())
            .is_some_and(|c| c.is_type_of(&chars.card_types, &chars.subtypes)),
        Filter::CreatedWithSource => group.state.put_with == Some(source_id),
        Filter::Stickered => !group.state.stickers.is_empty(),
        Filter::SameNameAsSelf | Filter::DifferentNameThanSelf => {
            let mine = chars.name_key();
            let both = mine.is_some() && source_name_key.is_some();
            let same = both && mine.as_deref() == source_name_key;
            if matches!(filter, Filter::SameNameAsSelf) {
                same
            } else {
                both && !same
            }
        }
        Filter::ControlledByPlayer(p) => chars.controller == *p,
        Filter::OwnedByPlayer(p) => group.state.owner.0 == *p,
        Filter::Token => matches!(group.state.kind, crate::object::ObjectKind::Token(_)),
        Filter::Commander => !group.state.commander_ids().is_empty(),
        // Rule 700.9: a counter, an Equipment, or an Aura controlled by that permanent's controller.
        Filter::Modified => group.state.has_counters() || chars.modified_by_attachment,
        // Rule 700.10: the permanent was the source of an activated ability this turn.
        Filter::FaceDown => group.state.face_down,
        // A permanent has the alternative characteristics of an Adventure only through its card;
        // spells and cards are checked where their card is known (rule 716.2a).
        Filter::HasAdventure | Filter::HasOmen | Filter::HasPrepareSpell => false,
        Filter::ActivatedThisTurn => group.state.activations_this_turn.values().any(|n| *n > 0),
        Filter::AttachedToSelf => {
            let src_attached = battlefield
                .iter()
                .find(|g| g.id == source_id)
                .and_then(|s| s.state.attached_to);
            src_attached == Some(group.id) || group.state.attached_to == Some(source_id)
        }
        Filter::And(parts) => parts.iter().all(|f| {
            chars_match_filter(
                chars,
                group,
                f,
                source_id,
                source_name_key,
                viewer,
                battlefield,
            )
        }),
        Filter::Or(parts) => parts.iter().any(|f| {
            chars_match_filter(
                chars,
                group,
                f,
                source_id,
                source_name_key,
                viewer,
                battlefield,
            )
        }),
        Filter::Not(inner) => !chars_match_filter(
            chars,
            group,
            inner,
            source_id,
            source_name_key,
            viewer,
            battlefield,
        ),
        Filter::PropertyCompare { prop, cmp, value } => {
            let wanted = match &**value {
                Value::Fixed(q) => q.to_i64().unwrap_or(0),
                Value::X
                | Value::EventAmount
                | Value::Property { .. }
                | Value::Count(_)
                | Value::OtherSpellsCastThisTurn
                | Value::CreaturesAttackedThisTurn
                | Value::CountMatching(_)
                | Value::Sum(_, _)
                | Value::Product(_, _)
                | Value::Difference(_, _)
                | Value::GreatestPower(_)
                | Value::ChosenAmount
                | Value::LinkedExiled(_)
                | Value::PlayerStat { .. }
                | Value::CardsDrawnThisTurn(_)
                | Value::DieResult
                | Value::StoredDieSum
                | Value::CommanderProperty { .. }
                | Value::CommanderColorIdentityCount(_)
                | Value::CardsInHand
                | Value::StickerStat(_)
                | Value::ExcessDamage
                | Value::ColorPairs(_) => 0,
            };
            let actual = match prop {
                ObjProperty::Power => chars.power.unwrap_or(0) as i64,
                ObjProperty::Toughness => chars.toughness.unwrap_or(0) as i64,
                ObjProperty::BasePower => chars.base_power.or(chars.power).unwrap_or(0) as i64,
                ObjProperty::BaseToughness => {
                    chars.base_toughness.or(chars.toughness).unwrap_or(0) as i64
                }
                ObjProperty::ManaValue => chars.mana_value as i64,
                ObjProperty::Controller
                | ObjProperty::Owner
                | ObjProperty::Colors
                | ObjProperty::CardTypes
                | ObjProperty::Subtypes
                | ObjProperty::CounterCount(_)
                | ObjProperty::XValue => 0,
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
#[allow(clippy::too_many_arguments)]
pub fn eval_condition(
    cond: &Condition,
    controller: usize,
    source: GroupId,
    life: &[i64],
    monarch: Option<usize>,
    initiative: Option<usize>,
    battlefield: &[Group],
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
) -> bool {
    match cond {
        Condition::YourTurn => true,
        Condition::TargetsMatch(_) => true,
        Condition::YouControl(filter) => battlefield.iter().any(|g| {
            if let Some(c) = current_chars.get(&g.id) {
                let src_key = c.name_key();
                c.controller == controller
                    && chars_match_filter(
                        c,
                        g,
                        filter,
                        g.id,
                        src_key.as_deref(),
                        controller,
                        battlefield,
                    )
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
                    let src_key = c.name_key();
                    if c.controller == controller
                        && chars_match_filter(
                            c,
                            g,
                            filter,
                            g.id,
                            src_key.as_deref(),
                            controller,
                            battlefield,
                        )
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
                // "As long as you're the monarch": with no monarch the effect does nothing
                // (rule 726.5).
                Value::PlayerStat {
                    stat: mtg_ir::PlayerStat::Monarch,
                    player: mtg_ir::obj_ref::PlayerRef::You,
                } => i64::from(monarch == Some(controller)),
                Value::PlayerStat {
                    stat: mtg_ir::PlayerStat::Initiative,
                    player: mtg_ir::obj_ref::PlayerRef::You,
                } => i64::from(initiative == Some(controller)),
                _ => 0,
            };
            let right = match rhs {
                Value::Fixed(q) => q.to_i64().unwrap_or(0),
                _ => 0,
            };
            cmp.compare_i64(left, right)
        }
        Condition::Not(inner) => !eval_condition(
            inner,
            controller,
            source,
            life,
            monarch,
            initiative,
            battlefield,
            current_chars,
        ),
        Condition::LifeTotal { player, cmp, value } => {
            let seat = match player {
                mtg_ir::obj_ref::PlayerRef::You => Some(controller),
                _ => None,
            };
            let wanted = eval_val(value, controller, source, battlefield, current_chars) as i64;
            seat.and_then(|s| life.get(s))
                .is_some_and(|l| cmp.compare_i64(*l, wanted))
        }
        Condition::Solved => battlefield
            .iter()
            .find(|g| g.id == source)
            .is_some_and(|g| g.state.solved),
        Condition::All(all) => all.iter().all(|c| {
            eval_condition(
                c,
                controller,
                source,
                life,
                monarch,
                initiative,
                battlefield,
                current_chars,
            )
        }),
        Condition::ClassLevel { min } => battlefield
            .iter()
            .find(|g| g.id == source)
            .is_some_and(|g| g.state.class_level.max(1) >= *min),
        Condition::CounterRange { counter, min, max } => {
            let count = battlefield
                .iter()
                .find(|g| g.id == source)
                .and_then(|g| g.state.counters.get(counter))
                .and_then(|q| q.to_i64())
                .unwrap_or(0);
            count >= i64::from(*min) && max.is_none_or(|m| count <= i64::from(m))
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
        Condition::AllTriggerConditionsThisTurn
        | Condition::AbilityResolvedThisTurn(_)
        | Condition::PaidAsEntered
        | Condition::CanMeldWith { .. }
        | Condition::ChoseWord(_) => false,
        // Evaluated for objects outside the battlefield by the trigger code.
        Condition::SourceInZone(zone) => *zone == mtg_ir::zone::ZoneKind::Battlefield,
        Condition::SourceNotInZones(zones) => !zones.contains(&mtg_ir::zone::ZoneKind::Battlefield),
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

/// Replaces a color word or a land type word that the abilities use as such, and no other
/// use of the same letters (rule 612.2). Mana symbols and words used in another way stay.
fn change_words_in_abilities(abilities: &mut Vec<mtg_ir::Ability>, from: &str, to: &str) {
    fn same(value: &str, from: &str) -> bool {
        value.eq_ignore_ascii_case(from)
    }
    fn walk(value: &mut serde_json::Value, from: &str, to: &str) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, inner) in map.iter_mut() {
                    match (key.as_str(), &mut *inner) {
                        ("color" | "hasSubtype", serde_json::Value::String(word))
                            if same(word, from) =>
                        {
                            *word = if key == "color" {
                                to.to_ascii_lowercase()
                            } else {
                                to.to_string()
                            };
                        }
                        ("colors" | "subtypes", serde_json::Value::Array(items)) => {
                            for item in items.iter_mut() {
                                if let serde_json::Value::String(word) = item
                                    && same(word, from)
                                {
                                    *word = if key == "colors" {
                                        to.to_ascii_lowercase()
                                    } else {
                                        to.to_string()
                                    };
                                }
                            }
                        }
                        _ => walk(inner, from, to),
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    walk(item, from, to);
                }
            }
            _ => {}
        }
    }
    let Ok(mut value) = serde_json::to_value(&*abilities) else {
        return;
    };
    walk(&mut value, from, to);
    if let Ok(changed) = serde_json::from_value(value) {
        *abilities = changed;
    }
}

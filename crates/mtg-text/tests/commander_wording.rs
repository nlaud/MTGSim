//! Wording that names commanders, and the moves that send a permanent back to its owner.

use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{ObjProperty, PlayerRef, Value};
use mtg_ir::{Ability, CardFace};

fn spell(text: &str) -> CardFace {
    mtg_text::parse_card(
        "Test Rite",
        Some("{U}"),
        "Instant",
        Some(text),
        None,
        None,
        None,
        None,
    )
    .unwrap_or_else(|e| panic!("parse '{text}': {e}"))
}

fn first_effect(text: &str) -> Effect {
    spell(text)
        .abilities
        .iter()
        .find_map(|a| match a {
            Ability::Spell(effects) => effects.first().cloned(),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no spell effect in '{text}'"))
}

#[test]
fn a_permanent_returns_to_its_owners_hand() {
    let effect = first_effect("Return target creature to its owner's hand.");
    assert!(matches!(
        effect,
        Effect::ReturnToHand {
            target: Affected::Target(_)
        }
    ));
    let all = first_effect("Return all creatures to their owners' hands.");
    assert!(matches!(
        all,
        Effect::ReturnToHand {
            target: Affected::Filtered(_)
        }
    ));
}

#[test]
fn a_permanent_goes_on_top_of_its_owners_library() {
    let effect = first_effect("Put target green creature on top of its owner's library.");
    assert!(matches!(
        effect,
        Effect::PutOnTopOfLibrary {
            target: Affected::Target(_)
        }
    ));
}

#[test]
fn your_commanders_power_is_a_value() {
    let effect = first_effect("~ deals damage equal to your commander's power to target player.");
    assert!(matches!(
        effect,
        Effect::DealDamage {
            amount: Value::CommanderProperty {
                player: PlayerRef::You,
                prop: ObjProperty::Power
            },
            ..
        }
    ));
}

#[test]
fn commanders_are_a_kind_of_object() {
    let face = mtg_text::parse_card(
        "Test Banner",
        Some("{1}"),
        "Enchantment",
        Some("Commanders you control get +1/+1."),
        None,
        None,
        None,
        None,
    )
    .expect("parse the anthem");
    let text = format!("{:?}", face.abilities);
    assert!(text.contains(&format!("{:?}", Filter::Commander)), "{text}");
}

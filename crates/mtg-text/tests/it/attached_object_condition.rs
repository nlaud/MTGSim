use mtg_ir::obj_ref::{Cmp, ObjProperty, ObjRef, Value};
use mtg_ir::trigger::Condition;
use mtg_ir::{Ability, CardFace};

fn parse(type_line: &str, text: &str) -> CardFace {
    mtg_text::parse_single_face(
        "Test Card",
        Some("{1}"),
        type_line,
        Some(text),
        None,
        None,
        None,
        None,
    )
    .unwrap()
}

fn static_condition(face: &CardFace) -> &Condition {
    face.abilities
        .iter()
        .find_map(|ability| match ability {
            Ability::Static(s) => s.condition.as_ref(),
            _ => None,
        })
        .expect("a static ability with a condition")
}

fn power_of(of: ObjRef, prop: ObjProperty, cmp: Cmp, bound: i64) -> Condition {
    Condition::Compare {
        lhs: Value::Property { of, prop },
        cmp,
        rhs: Value::Fixed(bound.into()),
    }
}

#[test]
fn an_equipment_condition_reads_the_equipped_creature() {
    let face = parse(
        "Artifact - Equipment",
        "Equipped creature can't be blocked as long as its power is 2 or less.\nEquip {1}",
    );
    assert_eq!(
        static_condition(&face),
        &power_of(ObjRef::AttachedTo, ObjProperty::Power, Cmp::LessOrEqual, 2)
    );
}

#[test]
fn an_aura_condition_reads_the_enchanted_creature() {
    let face = parse(
        "Enchantment - Aura",
        "Enchant creature\nEnchanted creature gets +2/+2 as long as its toughness is 4 or greater.",
    );
    assert_eq!(
        static_condition(&face),
        &power_of(
            ObjRef::AttachedTo,
            ObjProperty::Toughness,
            Cmp::GreaterOrEqual,
            4
        )
    );
}

#[test]
fn a_creature_condition_still_reads_the_creature_itself() {
    let face = parse(
        "Creature - Ogre",
        "As long as its power is 4 or greater, this creature has flying.",
    );
    assert_eq!(
        static_condition(&face),
        &power_of(ObjRef::Source, ObjProperty::Power, Cmp::GreaterOrEqual, 4)
    );
}

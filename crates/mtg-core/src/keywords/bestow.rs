use crate::card_abilities::KeywordCast;
use crate::catalog::CardDef;
use crate::decision::{CastBlock, FaceOption};
use crate::game::{Game, PendingCast};
use crate::object::{Group, GroupId};
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::ability::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;

const ENCHANTMENT_TYPES: [&str; 12] = [
    "Aura",
    "Background",
    "Cartouche",
    "Case",
    "Class",
    "Curse",
    "Role",
    "Room",
    "Rune",
    "Saga",
    "Shard",
    "Shrine",
];

fn become_aura(card_types: &mut Vec<CardType>, subtypes: &mut Vec<String>) {
    *card_types = vec![CardType::Enchantment];
    subtypes.retain(|subtype| {
        ENCHANTMENT_TYPES
            .iter()
            .any(|kept| kept.eq_ignore_ascii_case(subtype))
    });
    if !subtypes.iter().any(|s| s.eq_ignore_ascii_case("Aura")) {
        subtypes.push("Aura".to_string());
    }
}

pub(crate) fn bestow(
    card_types: &mut Vec<CardType>,
    subtypes: &mut Vec<String>,
    enchant: &mut Option<Box<Filter>>,
) {
    become_aura(card_types, subtypes);
    *enchant = Some(Box::new(Filter::HasType(CardType::Creature)));
}

pub(crate) fn bestowed_face(face: &CardFace) -> Option<CardFace> {
    let has_bestow = face.abilities.iter().any(
        |ability| matches!(ability, Ability::KeywordWith(keyword) if keyword.kind == KeywordId::Bestow),
    );
    has_bestow.then(|| {
        let mut face = face.clone();
        become_aura(&mut face.card_types, &mut face.subtypes);
        face.enchant_filter = Some(Filter::HasType(CardType::Creature));
        face
    })
}

impl CardDef {
    pub(crate) fn face_to_cast(
        &self,
        face_index: usize,
        keyword_cast: Option<&KeywordCast>,
    ) -> &CardFace {
        if keyword_cast.is_some_and(|cast| cast.keyword == KeywordId::Bestow)
            && let Some(face) = &self.bestowed_face
        {
            return face;
        }
        self.faces.get(face_index).unwrap_or(&self.face)
    }

    pub(crate) fn is_bestowed_face(&self, face: &CardFace) -> bool {
        self.bestowed_face.as_ref() == Some(face)
    }
}

impl Game {
    pub(crate) fn bestow_blocker(
        &self,
        seat: usize,
        card: &Group,
        card_id: &str,
        from_graveyard: bool,
    ) -> Option<CastBlock> {
        let Some((def, face)) = self
            .catalog
            .peek(card_id)
            .and_then(|def| Some((def, def.bestowed_face.as_ref()?)))
        else {
            return Some(CastBlock::Prohibited);
        };
        let blocked = self.spell_blocker(seat, card.id, card_id, face, &[ManaCost::default()]);
        if blocked.is_some() {
            return blocked;
        }
        let payable = self
            .alternative_casts(seat, card_id, &def.face)
            .into_iter()
            .chain(self.bestow_from_graveyard(card, &def.face))
            .filter(|cast| cast.keyword == KeywordId::Bestow)
            .any(|cast| {
                let form = PendingCast {
                    from_graveyard,
                    face_index: Some(0),
                    keyword_cast: Some(cast.clone()),
                    ..PendingCast::new(seat, card.id)
                };
                self.can_pay_keyword_form(&form, &cast)
            });
        (!payable).then_some(CastBlock::NotEnoughMana)
    }

    pub(crate) fn may_cast_from_graveyard_for(&self, card: &Group, keyword: KeywordId) -> bool {
        self.may_have_keyword(keyword)
            && self
                .abilities_in_zone(card, ZoneId::Graveyard(card.state.owner.0))
                .iter()
                .any(|ability| {
                    matches!(ability.as_ref(), Ability::Static(permission)
                    if permission.modifications.contains(
                        &ContinuousModification::CastableFromGraveyardFor(keyword)
                    ) && permission.condition.as_ref().is_none_or(|condition| {
                        self.eval_condition(condition, card.state.owner.0)
                    }))
                })
    }

    pub(crate) fn bestow_from_graveyard(&self, card: &Group, face: &CardFace) -> Vec<KeywordCast> {
        if !self.may_cast_from_graveyard_for(card, KeywordId::Bestow) {
            return Vec::new();
        }
        let mut casts = self.keyword_casts(
            card,
            ZoneId::Graveyard(card.state.owner.0),
            KeywordId::Bestow,
        );
        casts.retain(|_| face.mana_cost.is_some());
        casts
    }

    pub(crate) fn bestow_choice_is_castable(
        &self,
        seat: usize,
        card: GroupId,
        def: &CardDef,
        option: &FaceOption,
    ) -> bool {
        let face = def.face_to_cast(option.face_index, option.keyword_cast.as_ref());
        let permissions = self.cast_permissions(seat, &def.card_id, face);
        let form = PendingCast {
            keyword_cast: option.keyword_cast.clone(),
            ..PendingCast::new(seat, card)
        };
        !permissions.prohibited
            && (self.spell_has_timing(seat, face, permissions.as_though_flash)
                || self.pending_cast_has_timing(&form, face))
    }

    pub(crate) fn end_bestow(&mut self, aura: GroupId, qty: &Qty) {
        self.set_attachment(aura, qty, None);
        if let Some(group) = self.battlefield.find_mut(aura) {
            group.state.attached_to = None;
            group.state.bestowed = false;
        }
        self.bump_characteristics_generation();
    }
}

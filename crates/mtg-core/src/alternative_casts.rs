use crate::card_abilities::KeywordCast;
use crate::catalog::CardDef;
use crate::decision::FaceOption;
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind};
use crate::zone::ZoneId;
use mtg_ir::card_face::CardFace;
use mtg_ir::cost::Cost;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::ObjRef;

const ALTERNATIVE_CASTS: [KeywordId; 16] = [
    KeywordId::Bestow,
    KeywordId::Evoke,
    KeywordId::Prowl,
    KeywordId::Freerunning,
    KeywordId::Impending,
    KeywordId::Overload,
    KeywordId::Dash,
    KeywordId::WebSlinging,
    KeywordId::Sneak,
    KeywordId::Awaken,
    KeywordId::Surge,
    KeywordId::Emerge,
    KeywordId::Spectacle,
    KeywordId::Cleave,
    KeywordId::Blitz,
    KeywordId::MoreThanMeetsTheEye,
];

pub(crate) fn is_cast_at_any_time(keyword: KeywordId) -> bool {
    matches!(
        keyword,
        KeywordId::Madness | KeywordId::Miracle | KeywordId::Sneak
    )
}

pub(crate) fn costs_of_card(costs: &[Cost], face: &CardFace) -> Option<Vec<Cost>> {
    costs
        .iter()
        .map(|cost| match cost {
            Cost::ManaCostOf(ObjRef::Source) => face.mana_cost.clone().map(Cost::Mana),
            cost => Some(cost.clone()),
        })
        .collect()
}

fn returned_creature(keyword: KeywordId) -> Option<Cost> {
    match keyword {
        KeywordId::WebSlinging => Some(crate::keywords::web_slinging::return_a_tapped_creature()),
        KeywordId::Sneak => Some(crate::keywords::sneak::return_an_unblocked_creature()),
        _ => None,
    }
}

impl Game {
    fn may_cast_for(&self, seat: usize, face: &CardFace, keyword: KeywordId) -> bool {
        match keyword {
            KeywordId::Prowl => self.may_prowl(seat, face),
            KeywordId::Freerunning => self.players[seat].tally.freerunning,
            KeywordId::Sneak => self.may_sneak_now(seat),
            KeywordId::Surge => self.players[seat].spells_cast_this_turn > 0,
            KeywordId::Spectacle => self.an_opponent_lost_life(seat),
            _ => true,
        }
    }

    pub(crate) fn alternative_casts(
        &self,
        seat: usize,
        card_id: &str,
        face: &CardFace,
    ) -> Vec<KeywordCast> {
        let mut casts = Vec::new();
        let abilities = self.all_keyword_abilities_of_spell(seat, card_id, face);
        for keyword in ALTERNATIVE_CASTS {
            let mut found = abilities
                .iter()
                .filter(|ability| ability.kind == keyword)
                .peekable();
            if found.peek().is_none() || !self.may_cast_for(seat, face, keyword) {
                continue;
            }
            for ability in found {
                if let Some(mut cost) = costs_of_card(&ability.cost, face) {
                    cost.extend(returned_creature(keyword));
                    let cast = KeywordCast {
                        sacrifice: (keyword == KeywordId::Emerge)
                            .then(|| crate::keywords::emerge::sacrificed(ability)),
                        keyword,
                        cost,
                    };
                    if !casts.contains(&cast) {
                        casts.push(cast);
                    }
                }
            }
        }
        casts
    }

    pub(crate) fn can_cast_for_other_targets(
        &self,
        seat: usize,
        card: GroupId,
        card_id: &str,
        face: &CardFace,
    ) -> bool {
        self.alternative_casts(seat, card_id, face)
            .into_iter()
            .filter(|cast| matches!(cast.keyword, KeywordId::Overload | KeywordId::Cleave))
            .filter(|cast| self.spell_targets_choosable(seat, card, face, Some(cast.keyword)))
            .any(|cast| {
                let cost = self.compute_spell_cost(seat, &cast.mana(), Some(card_id), 0, None);
                self.can_afford_spell(seat, &cost, card, card_id)
                    && self.can_pay_keyword_cast(seat, card, &cast)
            })
    }

    pub(crate) fn alternative_cast_costs(
        &self,
        seat: usize,
        card: GroupId,
        face: &CardFace,
    ) -> Vec<ManaCost> {
        let Some(card_id) = self.spell_card_id(seat, card) else {
            return Vec::new();
        };
        let from_hand = self.players[seat]
            .hand
            .find(card)
            .map(|held| self.warp_casts(seat, held, ZoneId::Hand(seat)));
        self.alternative_casts(seat, &card_id, face)
            .iter()
            .chain(from_hand.iter().flatten())
            .filter(|cast| {
                cast.keyword != KeywordId::Bestow
                    && cast.sacrifice.is_none()
                    && self.can_pay_keyword_cast(seat, card, cast)
            })
            .map(|cast| self.keyword_mana(seat, cast.keyword, cast.mana()))
            .collect()
    }

    pub(crate) fn spell_card_id(&self, seat: usize, card: GroupId) -> Option<String> {
        let group = self
            .find_pending_spell_group(seat, card, false)
            .or_else(|| self.find_pending_spell_group(seat, card, true))?;
        match &group.state.kind {
            ObjectKind::Card(card_id) => Some(card_id.clone()),
            _ => None,
        }
    }

    pub(crate) fn with_alternative_casts(
        &self,
        seat: usize,
        from_graveyard: bool,
        group: &Group,
        def: &CardDef,
        options: Vec<FaceOption>,
    ) -> Vec<FaceOption> {
        let from_hand = if self.players[seat].hand.find(group.id).is_some() {
            self.warp_casts(seat, group, ZoneId::Hand(seat))
        } else {
            Vec::new()
        };
        let mut added = Vec::new();
        if group.state.may_cast_alt_cost.is_none() {
            for opt in &options {
                if opt.is_land || opt.is_fused || opt.is_alternative || opt.is_face_down {
                    continue;
                }
                let face = def.faces.get(opt.face_index).unwrap_or(&def.face);
                added.extend(
                    self.alternative_casts(seat, &def.card_id, face)
                        .into_iter()
                        .chain(from_hand.iter().cloned())
                        .map(|cast| crate::keywords::disturb::as_option(opt, cast, def))
                        .filter(|opt| {
                            self.can_pay_keyword_option(seat, from_graveyard, group.id, opt)
                        }),
                );
            }
        }
        options.into_iter().chain(added).collect()
    }
}

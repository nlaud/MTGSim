use crate::continuous::ComputedCharacteristics;
use mtg_ir::keyword::{KeywordAbility, KeywordId};
use std::borrow::Cow;

pub fn can_be_ignored(kind: KeywordId) -> bool {
    matches!(
        kind,
        KeywordId::Defender | KeywordId::Hexproof | KeywordId::Shroud | KeywordId::Landwalk
    )
}

impl ComputedCharacteristics {
    pub(crate) fn ignores_kind(&self, kind: KeywordId, seat: Option<usize>) -> bool {
        self.as_though_without.iter().any(|(keyword, player)| {
            keyword.kind == kind
                && keyword.quality.is_none()
                && (player.is_none() || *player == seat)
        })
    }

    pub(crate) fn ignores_ability(&self, ability: &KeywordAbility) -> bool {
        self.ignores_kind(ability.kind, None)
            || self
                .as_though_without
                .iter()
                .any(|(keyword, _)| keyword == ability)
    }

    pub(crate) fn keywords_against(&self, seat: usize) -> Cow<'_, [KeywordId]> {
        if self.as_though_without.is_empty() {
            return Cow::Borrowed(&self.keywords);
        }
        self.keywords
            .iter()
            .copied()
            .filter(|kind| !self.ignores_kind(*kind, Some(seat)))
            .collect()
    }
}

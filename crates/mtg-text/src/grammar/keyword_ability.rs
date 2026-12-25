use crate::ast::{CostAst, KeywordAbilityAst, KeywordQualityAst, ValueAst};
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;
use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::{KeywordForm, KeywordId, KeywordQuality};
use mtg_ir::mana::{ManaColor, ManaCost};
use mtg_ir::obj_ref::PlayerRef;
use mtg_ir::{Gift, PlayerStat};

fn known(filter: Filter) -> KeywordQualityAst {
    KeywordQualityAst::Known(KeywordQuality::Filter(filter))
}

fn supertype_adjective(word: &str) -> Option<Filter> {
    match word {
        "basic" => Some(Filter::HasSupertype(SuperType::Basic)),
        "nonbasic" => Some(Filter::Not(Box::new(Filter::HasSupertype(
            SuperType::Basic,
        )))),
        "snow" => Some(Filter::HasSupertype(SuperType::Snow)),
        "legendary" => Some(Filter::HasSupertype(SuperType::Legendary)),
        "artifact" => Some(Filter::HasType(CardType::Artifact)),
        _ => None,
    }
}

fn offering(stream: &mut TokenStream) -> Option<KeywordAbilityAst> {
    let sacrificed = card_type_or_subtype(stream)?;
    stream
        .match_word("offering")
        .then(|| KeywordAbilityAst::with_quality(KeywordId::Offering, known(sacrificed)))
}

fn gift(stream: &mut TokenStream) -> Option<KeywordAbilityAst> {
    if !stream.match_word("gift") {
        return None;
    }
    let promised = Gift::ALL
        .into_iter()
        .find(|gift| match_phrase(stream, gift.words()))?;
    Some(KeywordAbilityAst {
        kind: KeywordId::Gift,
        quality: None,
        value: None,
        cost: vec![CostAst::PromiseGift(promised)],
    })
}

fn either_kind(stream: &mut TokenStream) -> Option<Filter> {
    let first = card_type_or_subtype(stream)?;
    if !stream.match_word("or") {
        return Some(first);
    }
    Some(Filter::Or(vec![first, card_type_or_subtype(stream)?]))
}

pub(crate) fn spell_gains(stream: &mut TokenStream) -> Option<Vec<KeywordAbilityAst>> {
    if let Some(gain) = crate::grammar::cards_have::parse_keyword_for_mana_cost(stream) {
        return Some(vec![gain]);
    }
    let mut gains = Vec::new();
    loop {
        match parse_keyword_abilities(stream) {
            Some(abilities) => gains.extend(abilities),
            None => gains.push(KeywordAbilityAst {
                kind: keyword_name(stream).filter(|kind| kind.is_word())?,
                quality: None,
                value: None,
                cost: Vec::new(),
            }),
        }
        if !stream.match_word("and") {
            return Some(gains);
        }
    }
}

fn landwalk(stream: &mut TokenStream) -> Option<KeywordAbilityAst> {
    let first = stream.peek_word()?.to_lowercase();
    let modifier = supertype_adjective(&first);
    if modifier.is_some() {
        stream.next();
    }
    let walk = stream.peek_word()?.to_lowercase();
    let land = walk.strip_suffix("walk")?;
    let mut parts = vec![Filter::HasType(CardType::Land)];
    parts.extend(modifier);
    if land != "land" {
        parts.push(Filter::HasSubtype(crate::registry::lookup_subtype(land)?));
    }
    stream.next();
    Some(KeywordAbilityAst::with_quality(
        KeywordId::Landwalk,
        known(Filter::And(parts)),
    ))
}

const FIXED_QUALITIES: &[(&str, KeywordQuality)] = &[
    ("everything", KeywordQuality::Everything),
    ("each color", KeywordQuality::EachColor),
    ("each of its colors", KeywordQuality::EachOfItsColors),
    ("each of your opponents", KeywordQuality::Opponents),
    (
        "the chosen player",
        KeywordQuality::Player(PlayerRef::Chosen),
    ),
    (
        "the chosen color",
        KeywordQuality::Filter(Filter::ChosenColor),
    ),
    (
        "the chosen card type",
        KeywordQuality::Filter(Filter::ChosenType),
    ),
    (
        "the chosen card name",
        KeywordQuality::Filter(Filter::ChosenName),
    ),
];

pub(crate) fn match_phrase(stream: &mut TokenStream, phrase: &str) -> bool {
    let start = stream.checkpoint();
    if phrase.split(' ').all(|word| match word.strip_suffix('!') {
        Some(word) => {
            stream.match_word(word) && {
                let _ = stream.match_exact_token(&Token::Symbol('!'));
                true
            }
        }
        None => stream.match_word(word),
    }) {
        return true;
    }
    stream.restore(start);
    false
}

fn card_type_or_subtype(stream: &mut TokenStream) -> Option<Filter> {
    let word = stream.peek_word()?.to_lowercase();
    let singular = word.strip_suffix('s').unwrap_or(&word);
    let filter = match word.as_str() {
        "sorceries" => Filter::HasType(CardType::Sorcery),
        "snow" => Filter::HasSupertype(SuperType::Snow),
        "colorless" => Filter::colorless(),
        "monocolored" => Filter::monocolored(),
        "multicolored" => Filter::multicolored(),
        _ => crate::registry::parse_color(&word)
            .map(Filter::Color)
            .or_else(|| crate::registry::parse_card_type(singular).map(Filter::HasType))
            .or_else(|| {
                crate::registry::lookup_subtype(&word)
                    .or_else(|| crate::registry::lookup_subtype(singular))
                    .map(Filter::HasSubtype)
            })?,
    };
    stream.next();
    Some(filter)
}

fn ends_a_quality(stream: &TokenStream) -> bool {
    match stream.peek_token() {
        Some(Token::Word(word)) => matches!(
            word.to_lowercase().as_str(),
            "and" | "or" | "until" | "as" | "this"
        ),
        Some(Token::Mana(_)) => false,
        _ => true,
    }
}

fn quality(stream: &mut TokenStream) -> Option<KeywordQualityAst> {
    if stream.match_color_choice() {
        return Some(known(Filter::ChosenColor));
    }
    if let Some((_, quality)) = FIXED_QUALITIES
        .iter()
        .find(|(phrase, _)| match_phrase(stream, phrase))
    {
        return Some(KeywordQualityAst::Known(quality.clone()));
    }
    if match_phrase(stream, "activated and triggered abilities") {
        return Some(known(Filter::Or(vec![
            Filter::ActivatedAbility,
            Filter::TriggeredAbility,
        ])));
    }
    let start = stream.checkpoint();
    if let Some(filter) = card_type_or_subtype(stream)
        && ends_a_quality(stream)
    {
        return Some(known(filter));
    }
    stream.restore(start);
    if let Ok(phrase) = crate::grammar::parse_noun_phrase(stream) {
        return Some(KeywordQualityAst::Objects(phrase));
    }
    stream.restore(start);
    None
}

fn qualities(stream: &mut TokenStream) -> Option<Vec<KeywordQualityAst>> {
    let mut found = vec![quality(stream)?];
    loop {
        let start = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Comma);
        let _ = stream.match_word("and");
        if stream.match_word("from")
            && let Some(next) = quality(stream)
        {
            found.push(next);
            continue;
        }
        stream.restore(start);
        break;
    }
    if let [KeywordQualityAst::Known(KeywordQuality::Filter(first))] = &found[..] {
        let mut kinds = vec![first.clone()];
        let start = stream.checkpoint();
        loop {
            let comma = stream.match_exact_token(&Token::Comma);
            let and = stream.match_word("and");
            if (comma || and)
                && let Some(next) = card_type_or_subtype(stream)
            {
                kinds.push(next);
                if and {
                    return Some(vec![known(Filter::Or(kinds))]);
                }
                continue;
            }
            stream.restore(start);
            break;
        }
    }
    Some(found)
}

fn parameters(
    stream: &mut TokenStream,
    kind: KeywordId,
    form: KeywordForm,
) -> Option<Vec<KeywordAbilityAst>> {
    let mut ability = KeywordAbilityAst {
        kind,
        quality: None,
        value: None,
        cost: Vec::new(),
    };
    match form {
        KeywordForm::Plain | KeywordForm::Own => return None,
        KeywordForm::Stacking => return Some(vec![ability]),
        KeywordForm::From | KeywordForm::PlainOrFrom => {
            if !stream.match_word("from") {
                return None;
            }
            return Some(
                qualities(stream)?
                    .into_iter()
                    .map(|quality| KeywordAbilityAst::with_quality(kind, quality))
                    .collect(),
            );
        }
        KeywordForm::Cost => {}
        KeywordForm::OptionalCost => {
            if !stream.has_more() {
                return Some(vec![ability]);
            }
        }
        KeywordForm::OptionalValue => {
            let start = stream.checkpoint();
            ability.value = keyword_value(stream, kind);
            if ability.value.is_none() {
                stream.restore(start);
            }
            return Some(vec![ability]);
        }
        KeywordForm::Value | KeywordForm::ValueCost => {
            ability.value = Some(keyword_value(stream, kind)?);
        }
        KeywordForm::Quality if kind == KeywordId::Champion => {
            let _ = stream.match_word("a") || stream.match_word("an");
            let championed = known(either_kind(stream)?);
            return Some(vec![KeywordAbilityAst::with_quality(kind, championed)]);
        }
        KeywordForm::Quality => {
            return Some(vec![KeywordAbilityAst::with_quality(
                kind,
                KeywordQualityAst::Objects(crate::grammar::parse_noun_phrase(stream).ok()?),
            )]);
        }
        KeywordForm::ForQuality => {
            if !stream.match_word("for") {
                return None;
            }
            return Some(vec![KeywordAbilityAst::with_quality(
                kind,
                KeywordQualityAst::Objects(crate::grammar::parse_noun_phrase(stream).ok()?),
            )]);
        }
        KeywordForm::OntoQualityCost => {
            if !stream.match_word("onto") {
                return None;
            }
            ability.quality = Some(known(either_kind(stream)?));
        }
        KeywordForm::FromQualityCost => {
            if stream.match_word("from") {
                ability.quality = Some(known(either_kind(stream)?));
            }
        }
        KeywordForm::QualityValue => {
            ability.quality = card_type_or_subtype(stream).map(known);
            ability.value = Some(keyword_value(stream, kind)?);
        }
        KeywordForm::QualityCost => {
            ability.quality = Some(KeywordQualityAst::Objects(
                crate::grammar::parse_noun_phrase(stream).ok()?,
            ));
        }
    }
    if !matches!(form, KeywordForm::Value | KeywordForm::QualityValue) {
        let _ = stream.match_exact_token(&Token::Minus);
        ability.cost = crate::grammar::parse_costs(stream).ok()?;
        if let [CostAst::Mana(mana)] = ability.cost.as_slice()
            && mana.x == 1
            && mana.mana_value() == 0
            && let Some(value) = where_x(stream)
        {
            ability.cost = vec![CostAst::GenericMana(value)];
        }
        if kind == KeywordId::Suspend && ability.value == Some(ValueAst::Variable('X')) {
            skip_x_is_not_zero(stream);
        }
        if kind == KeywordId::Kicker {
            let mut kickers = vec![ability];
            while stream.match_word("and/or") {
                kickers.push(KeywordAbilityAst {
                    kind,
                    quality: None,
                    value: None,
                    cost: crate::grammar::parse_costs(stream).ok()?,
                });
            }
            return Some(kickers);
        }
        if kind == KeywordId::CumulativeUpkeep
            && let Some(hybrid) = either_symbol(stream, &ability.cost)
        {
            ability.cost = vec![CostAst::Mana(hybrid)];
        }
    }
    Some(vec![ability])
}

fn skip_x_is_not_zero(stream: &mut TokenStream) {
    let start = stream.checkpoint();
    let limited = stream.match_exact_token(&Token::Period)
        && stream.match_exact_token(&Token::Variable('X'))
        && match_phrase(stream, "can't be")
        && stream.match_exact_token(&Token::Number(0));
    if !limited {
        stream.restore(start);
    }
}

fn single_color(mana: &ManaCost) -> Option<ManaColor> {
    let mut colors = mana.colors().into_iter();
    match (colors.next(), colors.next(), mana.mana_value()) {
        (Some(color), None, 1) => ManaColor::FIVE
            .into_iter()
            .find(|mana| mana.to_color() == Some(color)),
        _ => None,
    }
}

fn either_symbol(stream: &mut TokenStream, cost: &[CostAst]) -> Option<ManaCost> {
    let [CostAst::Mana(first)] = cost else {
        return None;
    };
    let start = stream.checkpoint();
    if stream.match_word("or")
        && let Some(Token::Mana(second)) = stream.peek_token()
        && let (Some(one), Some(other)) = (single_color(first), single_color(second))
    {
        stream.next();
        return Some(ManaCost {
            hybrid: vec![(one, other)],
            ..Default::default()
        });
    }
    stream.restore(start);
    None
}

fn keyword_value(stream: &mut TokenStream, kind: KeywordId) -> Option<ValueAst> {
    if kind == KeywordId::Modular
        && stream.match_exact_token(&Token::Minus)
        && stream.match_word("sunburst")
    {
        return Some(ValueAst::ColorsSpentToCast);
    }
    if !stream.match_exact_token(&Token::Variable('X')) {
        return crate::grammar::parse_value(stream).ok();
    }
    if kind == KeywordId::Bloodthirst {
        return Some(ValueAst::PlayerStat(PlayerStat::DamageToOpponentsThisTurn));
    }
    Some(where_x(stream).unwrap_or(ValueAst::Variable('X')))
}

fn where_x(stream: &mut TokenStream) -> Option<ValueAst> {
    let start = stream.checkpoint();
    let _ = stream.match_exact_token(&Token::Comma);
    if stream.match_word("where")
        && stream.match_exact_token(&Token::Variable('X'))
        && stream.match_word("is")
        && let Ok(value) = crate::grammar::object_phrase::parse_value_expression(stream)
    {
        return Some(value);
    }
    stream.restore(start);
    None
}

pub(crate) fn parse_keyword_abilities(stream: &mut TokenStream) -> Option<Vec<KeywordAbilityAst>> {
    let start = stream.checkpoint();
    if let Some(ability) = landwalk(stream) {
        return Some(vec![ability]);
    }
    stream.restore(start);
    if let Some(ability) = offering(stream) {
        return Some(vec![ability]);
    }
    stream.restore(start);
    if let Some(ability) = gift(stream) {
        return Some(vec![ability]);
    }
    stream.restore(start);
    for &kind in KeywordId::ALL {
        if match_phrase(stream, kind.name())
            && let Some(abilities) = parameters(stream, kind, kind.form())
        {
            return Some(abilities);
        }
        stream.restore(start);
    }
    None
}

pub(crate) fn keyword_name(stream: &mut TokenStream) -> Option<KeywordId> {
    longest_name(stream, |kind| kind.form() != KeywordForm::Own)
}

fn longest_name(
    stream: &mut TokenStream,
    accepts: impl Fn(KeywordId) -> bool,
) -> Option<KeywordId> {
    KeywordId::ALL
        .iter()
        .copied()
        .filter(|kind| accepts(*kind))
        .filter(|kind| {
            let start = stream.checkpoint();
            let found = match_phrase(stream, kind.name());
            stream.restore(start);
            found
        })
        .max_by_key(|kind| kind.name().len())
        .filter(|kind| match_phrase(stream, kind.name()))
}

pub(crate) fn keyword_names(stream: &mut TokenStream) -> Option<Vec<KeywordId>> {
    let before = stream.checkpoint();
    if stream.match_word("a")
        && let Some(kind) = longest_name(stream, |_| true)
        && stream.match_word("ability")
    {
        return Some(vec![kind]);
    }
    stream.restore(before);
    let mut kinds = vec![longest_name(stream, |_| true)?];
    let start = stream.checkpoint();
    if stream.match_word("or")
        && let Some(other) = longest_name(stream, |_| true)
    {
        kinds.push(other);
    } else {
        stream.restore(start);
    }
    Some(kinds)
}

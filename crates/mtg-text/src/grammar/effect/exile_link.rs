use crate::ast::*;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;
use mtg_ir::obj_ref::ObjProperty;
use mtg_ir::zone::ZoneKind;

pub(crate) fn match_face_down(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    if stream.match_word("face") && stream.match_word("down") {
        return true;
    }
    stream.restore(cp);
    false
}

pub(crate) fn match_and_look(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    if stream.match_word("and")
        && stream.match_word("look")
        && stream.match_word("at")
        && (stream.match_word("it") || stream.match_word("them"))
    {
        return true;
    }
    stream.restore(cp);
    false
}

pub(crate) fn parse_may_cast_exiled(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    let head = [
        "may", "cast", "that", "card", "for", "as", "long", "as", "it",
    ];
    if head.iter().all(|w| stream.match_word(w))
        && (stream.match_word("remains") || stream.match_word("stays"))
        && stream.match_word("exiled")
    {
        return true;
    }
    stream.restore(cp);
    false
}

pub(crate) fn parse_may_exile_cost(stream: &mut TokenStream) -> Option<CostAst> {
    let cp = stream.checkpoint();
    let parsed = (|| {
        if !(stream.match_word("you") && stream.match_word("may") && stream.match_word("exile")) {
            return None;
        }
        let any = stream.checkpoint();
        let max =
            if stream.match_word("any") && stream.match_word("number") && stream.match_word("of") {
                None
            } else {
                stream.restore(any);
                Some(1)
            };
        let cards = crate::grammar::object_phrase::parse_noun_phrase(stream).ok()?;
        (matches!(cards.head, HeadNounAst::Card)
            && stream.match_word("from")
            && stream.match_word("your")
            && stream.match_word("graveyard"))
        .then(|| CostAst::MayExileFromGraveyard {
            cards: Box::new(cards),
            max,
        })
    })();
    if parsed.is_none() {
        stream.restore(cp);
    }
    parsed
}

fn skip_used_to_craft(stream: &mut TokenStream) {
    let cp = stream.checkpoint();
    let names_crafted = ["used", "to", "craft"].iter().all(|w| stream.match_word(w))
        && (stream.match_word("it") || stream.match_exact_token(&Token::SelfRef));
    if !names_crafted {
        stream.restore(cp);
    }
}

pub(crate) fn parse_exiled_card_property(stream: &mut TokenStream) -> Option<ObjProperty> {
    let cp = stream.checkpoint();
    let property = |stream: &mut TokenStream| {
        if stream.match_word("power") {
            Some(ObjProperty::Power)
        } else if stream.match_word("toughness") {
            Some(ObjProperty::Toughness)
        } else if stream.match_word("mana") && stream.match_word("value") {
            Some(ObjProperty::ManaValue)
        } else {
            None
        }
    };
    if stream.match_word("the") {
        if stream.match_word("exiled") && stream.match_word("card's") {
            if let Some(prop) = property(stream) {
                return Some(prop);
            }
        } else if let Some(prop) = property(stream)
            && stream.match_word("of")
            && stream.match_word("the")
            && stream.match_word("exiled")
            && stream.match_word("card")
        {
            skip_used_to_craft(stream);
            return Some(prop);
        }
    }
    stream.restore(cp);
    None
}

fn parse_return_the_exiled_card(stream: &mut TokenStream) -> Option<VerbAst> {
    let cp = stream.checkpoint();
    if ["the", "exiled", "card", "to", "its", "owner's", "hand"]
        .iter()
        .all(|w| stream.match_word(w))
    {
        return Some(VerbAst::ReturnExiledWith { to: ZoneKind::Hand });
    }
    stream.restore(cp);
    None
}

pub(crate) fn parse_return_exiled_with(stream: &mut TokenStream) -> Option<VerbAst> {
    if let Some(verb) = parse_return_the_exiled_card(stream) {
        return Some(verb);
    }
    let cp = stream.checkpoint();
    let parsed = (|| {
        if !(stream.match_word("each")
            && stream.match_word("card")
            && stream.match_word("exiled")
            && stream.match_word("with"))
        {
            return None;
        }
        if !stream.match_exact_token(&Token::SelfRef) {
            if !stream.match_word("this") {
                return None;
            }
            stream.next()?;
        }
        if !stream.match_word("to") {
            return None;
        }
        if stream.match_word("its") && stream.match_word("owner's") && stream.match_word("hand") {
            Some(ZoneKind::Hand)
        } else {
            None
        }
    })();
    match parsed {
        Some(to) => Some(VerbAst::ReturnExiledWith { to }),
        None => {
            stream.restore(cp);
            None
        }
    }
}

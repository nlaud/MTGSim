//! Parser for noun phrases used in targets, filters, costs, and for-each clauses.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::stream::TokenStream;
use crate::registry::*;
use crate::tokenize::Token;
use mtg_ir::card_type::CardType;
use mtg_ir::obj_ref::{Cmp, ObjProperty};

pub fn parse_noun_phrase(stream: &mut TokenStream) -> Result<NounPhraseAst, ParseError> {
    let start_pos = stream.checkpoint();

    // 1. Determiner
    let determiner = parse_determiner(stream);

    // Check for "any target"
    if determiner == Some(DeterminerAst::Any) && stream.match_word("target") {
        return Ok(NounPhraseAst {
            determiner: Some(DeterminerAst::Target),
            adjectives: Vec::new(),
            head: HeadNounAst::AnyTarget,
            qualifiers: Vec::new(),
        });
    }

    // Pronouns / references
    if stream.match_exact_token(&Token::SelfRef) {
        return Ok(NounPhraseAst {
            determiner,
            adjectives: Vec::new(),
            head: HeadNounAst::SelfToken,
            qualifiers: parse_qualifiers(stream)?,
        });
    }
    if stream.match_exact_token(&Token::GranterRef) {
        return Ok(NounPhraseAst {
            determiner,
            adjectives: Vec::new(),
            head: HeadNounAst::GranterToken,
            qualifiers: parse_qualifiers(stream)?,
        });
    }
    if stream.match_word("it") {
        return Ok(NounPhraseAst {
            determiner,
            adjectives: Vec::new(),
            head: HeadNounAst::It,
            qualifiers: parse_qualifiers(stream)?,
        });
    }
    if stream.match_word("its") {
        return Ok(NounPhraseAst {
            determiner,
            adjectives: Vec::new(),
            head: HeadNounAst::Its,
            qualifiers: parse_qualifiers(stream)?,
        });
    }
    if stream.match_word("that") {
        if stream.match_word("creature") {
            return Ok(NounPhraseAst {
                determiner,
                adjectives: Vec::new(),
                head: HeadNounAst::ThatCreature,
                qualifiers: parse_qualifiers(stream)?,
            });
        }
        if stream.match_word("permanent") {
            return Ok(NounPhraseAst {
                determiner,
                adjectives: Vec::new(),
                head: HeadNounAst::ThatPermanent,
                qualifiers: parse_qualifiers(stream)?,
            });
        }
        if stream.match_word("spell") {
            return Ok(NounPhraseAst {
                determiner,
                adjectives: Vec::new(),
                head: HeadNounAst::ThatSpell,
                qualifiers: parse_qualifiers(stream)?,
            });
        }
        if ["artifact", "land", "enchantment", "planeswalker"]
            .iter()
            .any(|w| stream.match_word(w))
        {
            return Ok(NounPhraseAst {
                determiner,
                adjectives: Vec::new(),
                head: HeadNounAst::ThatPermanent,
                qualifiers: parse_qualifiers(stream)?,
            });
        }
        // Any other "that ..." is not a reference this parser knows.
        stream.restore(start_pos);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    if stream.match_word("they") || stream.match_word("them") {
        return Ok(NounPhraseAst {
            determiner,
            adjectives: Vec::new(),
            head: HeadNounAst::ThoseCreatures,
            qualifiers: Vec::new(),
        });
    }
    if stream.match_word("those") && stream.match_word("creatures") {
        return Ok(NounPhraseAst {
            determiner,
            adjectives: Vec::new(),
            head: HeadNounAst::ThoseCreatures,
            qualifiers: parse_qualifiers(stream)?,
        });
    }

    // 2. Adjectives & Head Noun
    // Parse sequence of adjective tokens until head noun or qualifier
    let mut adjectives = Vec::new();
    let mut head: Option<HeadNounAst> = None;

    while stream.has_more() {
        // Check if next word is a qualifier beginning (e.g. "you control", "with", "destroyed")
        let cp = stream.checkpoint();
        if is_qualifier_start(stream) {
            stream.restore(cp);
            break;
        }

        // A power and toughness pair: "a 1/1 creature"
        if let Some(Token::Pt(p, t)) = stream.peek_token().cloned() {
            if matches!(stream.peek_at(1).map(|t| &t.token), Some(Token::Word(_))) {
                stream.next();
                adjectives.push(AdjectiveAst::PowerToughness(p, t));
                continue;
            }
        }

        // "permanent spell" is an artifact, battle, creature, enchantment or planeswalker spell
        // (rule 110.4b).
        if stream.peek_word() == Some("permanent")
            && matches!(
                stream.peek_at(1).map(|t| &t.token),
                Some(Token::Word(w)) if w == "spell" || w == "spells"
            )
        {
            stream.next();
            adjectives.push(AdjectiveAst::Or(vec![
                AdjectiveAst::CardType(CardType::Artifact),
                AdjectiveAst::CardType(CardType::Battle),
                AdjectiveAst::CardType(CardType::Creature),
                AdjectiveAst::CardType(CardType::Enchantment),
                AdjectiveAst::CardType(CardType::Planeswalker),
            ]));
            continue;
        }

        // Check for head noun
        if let Some(h) = try_parse_head_noun(stream) {
            let cp_next = stream.checkpoint();
            if stream.match_word("and") || stream.match_word("or") {
                if let Some(next_h) = try_parse_head_noun(stream) {
                    head = Some(HeadNounAst::CompoundOr(vec![h, next_h]));
                    break;
                } else {
                    stream.restore(cp_next);
                }
            }
            head = Some(h);
            break;
        }

        // Check for adjective
        if let Some(adj) = try_parse_adjective(stream) {
            // Check for "or" conjunction between adjectives, e.g. "instant or sorcery"
            let cp_or = stream.checkpoint();
            if stream.match_word("or") {
                if let Some(second_adj) = try_parse_adjective(stream) {
                    adjectives.push(AdjectiveAst::Or(vec![adj, second_adj]));
                    continue;
                } else {
                    stream.restore(cp_or);
                }
            }
            adjectives.push(adj);
            continue;
        }

        // Unknown token in noun phrase
        break;
    }

    let Some(head_noun) = head.or_else(|| {
        // If adjectives ended with a card type, that card type can be the head noun
        // e.g. "target noncreature spell", or "target creature"
        if let Some(last_adj) = adjectives.pop() {
            match last_adj {
                AdjectiveAst::CardType(ct) => match ct {
                    CardType::Creature => Some(HeadNounAst::Creature),
                    CardType::Artifact => Some(HeadNounAst::Artifact),
                    CardType::Enchantment => Some(HeadNounAst::Enchantment),
                    CardType::Land => Some(HeadNounAst::Land),
                    CardType::Planeswalker => Some(HeadNounAst::Planeswalker),
                    CardType::Instant => Some(HeadNounAst::Spell),
                    CardType::Sorcery => Some(HeadNounAst::Spell),
                    CardType::Battle => Some(HeadNounAst::Battle),
                    CardType::Kindred => Some(HeadNounAst::Spell),
                    CardType::Dungeon => None,
                },
                AdjectiveAst::Subtype(st) => Some(HeadNounAst::Subtype(st)),
                // "all tokens created with this": the qualifier says it is a token, and a token
                // is a permanent.
                AdjectiveAst::Token if stream.peek_word() == Some("created") => {
                    Some(HeadNounAst::Permanent)
                }
                other => {
                    adjectives.push(other);
                    None
                }
            }
        } else {
            None
        }
    }) else {
        stream.restore(start_pos);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    };

    // 3. Qualifiers
    let qualifiers = parse_qualifiers(stream)?;

    Ok(NounPhraseAst {
        determiner,
        adjectives,
        head: head_noun,
        qualifiers,
    })
}

fn parse_determiner(stream: &mut TokenStream) -> Option<DeterminerAst> {
    let cp_up = stream.checkpoint();
    if stream.match_word("up") {
        if stream.match_word("to") {
            if let Some(tok) = stream.peek_token() {
                if let Some(n) = tok.as_amount() {
                    stream.next();
                    if stream.match_word("target") {
                        return Some(DeterminerAst::UpToTarget(n));
                    }
                }
            }
        }
    }
    stream.restore(cp_up);

    if stream.match_word("target") {
        return Some(DeterminerAst::Target);
    }
    if stream.match_word("each") {
        // "each other creature" is every creature but the source.
        if stream.match_word("other") {
            return Some(DeterminerAst::Other);
        }
        return Some(DeterminerAst::Each);
    }
    if stream.match_word("all") {
        if stream.match_word("other") {
            return Some(DeterminerAst::Other);
        }
        return Some(DeterminerAst::All);
    }
    if stream.match_word("another") {
        if stream.match_word("target") {
            return Some(DeterminerAst::AnotherTarget);
        }
        return Some(DeterminerAst::Another);
    }
    if stream.match_word("other") {
        return Some(DeterminerAst::Other);
    }
    if stream.match_word("any") {
        return Some(DeterminerAst::Any);
    }

    let cp = stream.checkpoint();
    if let Some(tok) = stream.peek_token() {
        if let Some(n) = tok.as_amount() {
            stream.next();
            if stream.match_word("target") {
                return Some(DeterminerAst::NTarget(n));
            } else if n == 1
                && (stream.peek_word() == Some("a") || stream.peek_word() == Some("an"))
            {
                return Some(DeterminerAst::A);
            }
        }
    }
    stream.restore(cp);

    if stream.match_word("a") || stream.match_word("an") {
        return Some(DeterminerAst::A);
    }

    None
}

fn try_parse_head_noun(stream: &mut TokenStream) -> Option<HeadNounAst> {
    let word = stream.peek_word()?.to_lowercase();

    // If the word is a card type, but the NEXT token is "spell", "card", "permanent", or another card type (e.g. "artifact creature"),
    // this word is acting as an adjective modifying the subsequent noun!
    if matches!(
        word.as_str(),
        "creature"
            | "creatures"
            | "artifact"
            | "artifacts"
            | "enchantment"
            | "enchantments"
            | "land"
            | "lands"
            | "planeswalker"
            | "planeswalkers"
            | "battle"
            | "battles"
            | "commander"
    ) {
        if let Some(next_tok) = stream.peek_at(1) {
            if let Token::Word(next_w) = &next_tok.token {
                if matches!(
                    next_w.as_str(),
                    "spell"
                        | "spells"
                        | "card"
                        | "cards"
                        | "permanent"
                        | "permanents"
                        | "creature"
                        | "creatures"
                        | "token"
                        | "tokens"
                ) {
                    return None;
                }
            }
        }
    }

    let noun = match word.as_str() {
        "permanent" | "permanents" => HeadNounAst::Permanent,
        "creature" | "creatures" => HeadNounAst::Creature,
        "artifact" | "artifacts" => HeadNounAst::Artifact,
        "enchantment" | "enchantments" => HeadNounAst::Enchantment,
        "land" | "lands" => HeadNounAst::Land,
        "planeswalker" | "planeswalkers" => HeadNounAst::Planeswalker,
        "battle" | "battles" => HeadNounAst::Battle,
        "spell" | "spells" => HeadNounAst::Spell,
        "ability" | "abilities" => HeadNounAst::Ability,
        "card" | "cards" => HeadNounAst::Card,
        "commander" | "commanders" => HeadNounAst::Commander,
        "player" | "players" => HeadNounAst::Player,
        "opponent" | "opponents" => HeadNounAst::Opponent,
        _ => return None,
    };
    stream.next();
    Some(noun)
}

/// Maps a bare word (already lowercase) to a simple adjective, without consuming anything.
fn simple_adjective(word: &str) -> Option<AdjectiveAst> {
    match word {
        "colorless" => return Some(AdjectiveAst::Colorless),
        "multicolored" => return Some(AdjectiveAst::Multicolored),
        "tapped" => return Some(AdjectiveAst::Tapped),
        "stickered" => return Some(AdjectiveAst::Stickered),
        "untapped" => return Some(AdjectiveAst::Untapped),
        "token" | "tokens" => return Some(AdjectiveAst::Token),
        "nontoken" => return Some(AdjectiveAst::Nontoken),
        "attacking" => return Some(AdjectiveAst::Attacking),
        "blocking" => return Some(AdjectiveAst::Blocking),
        "enchanted" => return Some(AdjectiveAst::Enchanted),
        "equipped" => return Some(AdjectiveAst::Equipped),
        "activated" => return Some(AdjectiveAst::Activated),
        "triggered" => return Some(AdjectiveAst::Triggered),
        "modified" => return Some(AdjectiveAst::Modified),
        "historic" => return Some(AdjectiveAst::Historic),
        "face-down" => return Some(AdjectiveAst::FaceDown),
        "worthy" => return Some(AdjectiveAst::Worthy),
        "commander" => return Some(AdjectiveAst::Commander),
        _ => {}
    }
    if let Some(c) = parse_color(word) {
        return Some(AdjectiveAst::Color(c));
    }
    if let Some(st) = parse_supertype(word) {
        return Some(AdjectiveAst::SuperType(st));
    }
    if let Some(b) = parse_batch(word) {
        return Some(AdjectiveAst::Batch(b));
    }
    if let Some(ct) = parse_card_type(word) {
        return Some(AdjectiveAst::CardType(ct));
    }
    // Some card types are spelled like ordinary words ("you", "it"): those are never subtypes here.
    if matches!(
        word,
        "you"
            | "your"
            | "it"
            | "its"
            | "they"
            | "them"
            | "that"
            | "this"
            | "those"
            | "he"
            | "she"
            | "target"
            | "each"
            | "all"
            | "any"
            | "a"
            | "an"
            | "the"
            | "other"
            | "another"
            | "of"
            | "or"
            | "and"
            | "with"
            | "without"
            | "from"
            | "to"
            | "in"
            | "on"
            | "controller"
            | "opponent"
            | "player"
            | "spell"
            | "ability"
            | "card"
    ) {
        return None;
    }
    lookup_subtype(word).map(AdjectiveAst::Subtype)
}

fn try_parse_adjective(stream: &mut TokenStream) -> Option<AdjectiveAst> {
    let word = stream.peek_word()?.to_lowercase();
    // "Time Lord" is the one creature type of two words (rule 205.3m).
    if word == "time" {
        let cp = stream.checkpoint();
        stream.next();
        if stream.match_word("lord") || stream.match_word("lords") {
            return Some(AdjectiveAst::Subtype("Time Lord".to_string()));
        }
        stream.restore(cp);
    }

    // "non-" or "non" prefix: "non-outlaw", "noncreature", "nonland", "nonblack"
    if let Some(rest) = word
        .strip_prefix("non-")
        .or_else(|| word.strip_prefix("non"))
    {
        let inner = if rest == "token" || rest == "tokens" {
            Some(AdjectiveAst::Nontoken)
        } else {
            simple_adjective(rest).map(|a| AdjectiveAst::Non(Box::new(a)))
        };
        if inner.is_some() {
            stream.next();
            return inner;
        }
    }

    let adj = simple_adjective(&word)?;
    stream.next();
    Some(adj)
}

/// Skips the "that" of "that you control" when "you" follows it.
fn skip_that_before_you(stream: &mut TokenStream) {
    let cp = stream.checkpoint();
    if !(stream.match_word("that") && stream.peek_word() == Some("you")) {
        stream.restore(cp);
    }
}

fn is_qualifier_start(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    skip_that_before_you(stream);
    if stream.match_word("you") {
        if stream.match_word("control")
            || stream.match_word("cast")
            || (stream.match_word("don't") && stream.match_word("control"))
            || (stream.match_word("dont") && stream.match_word("control"))
        {
            stream.restore(cp);
            return true;
        }
    }
    if stream.match_word("an") && stream.match_word("opponent") && stream.match_word("controls") {
        stream.restore(cp);
        return true;
    }
    stream.restore(cp);
    if stream.match_word("of")
        && stream.match_word("an")
        && stream.match_word("opponent's")
        && stream.match_word("choice")
    {
        stream.restore(cp);
        return true;
    }
    stream.restore(cp);
    if stream.match_word("that") && stream.match_word("player") && stream.match_word("controls") {
        stream.restore(cp);
        return true;
    }
    if stream.match_word("that") && stream.match_word("targets") {
        stream.restore(cp);
        return true;
    }
    if stream.match_word("your") && stream.match_word("opponents") && stream.match_word("control") {
        stream.restore(cp);
        return true;
    }
    if stream.match_word("with") || stream.match_word("without") {
        stream.restore(cp);
        return true;
    }
    if stream.match_word("destroyed") && stream.match_word("this") && stream.match_word("way") {
        stream.restore(cp);
        return true;
    }
    if stream.match_word("exiled") && stream.match_word("this") && stream.match_word("way") {
        stream.restore(cp);
        return true;
    }
    if stream.match_word("sacrificed") && stream.match_word("this") && stream.match_word("way") {
        stream.restore(cp);
        return true;
    }
    stream.restore(cp);
    false
}

pub(crate) fn parse_qualifiers(stream: &mut TokenStream) -> Result<Vec<QualifierAst>, ParseError> {
    let mut qualifiers = Vec::new();

    while stream.has_more() {
        skip_that_before_you(stream);
        if stream.match_word("you") {
            if stream.match_word("control") || stream.match_word("cast") {
                qualifiers.push(QualifierAst::YouControl);
                continue;
            }
            if (stream.match_word("don't") || stream.match_word("dont"))
                && stream.match_word("control")
            {
                qualifiers.push(QualifierAst::YouDontControl);
                continue;
            }
        }
        if stream.match_word("an") && stream.match_word("opponent") && stream.match_word("controls")
        {
            qualifiers.push(QualifierAst::AnOpponentControls);
            continue;
        }
        // "of an opponent's choice [they control]": an opponent picks the target.
        let cp_choice = stream.checkpoint();
        if stream.match_word("of")
            && stream.match_word("an")
            && stream.match_word("opponent's")
            && stream.match_word("choice")
        {
            qualifiers.push(QualifierAst::OfAnOpponentsChoice);
            if stream.match_word("they") && stream.match_word("control") {
                qualifiers.push(QualifierAst::AnOpponentControls);
            }
            continue;
        }
        stream.restore(cp_choice);
        // "that targets [only] <noun phrase>" (rule 115.9b, 115.9c)
        let cp_targets = stream.checkpoint();
        if stream.match_word("that") && stream.match_word("targets") {
            let only = stream.match_word("only");
            let what = parse_noun_phrase(stream)?;
            qualifiers.push(QualifierAst::Targets {
                only,
                what: Box::new(what),
            });
            continue;
        }
        stream.restore(cp_targets);
        // "with the same name as ~" and "with a different name than ~" (rules 201.2a, 201.2c)
        let cp_name = stream.checkpoint();
        if stream.match_word("with") {
            let same = stream.match_word("the") && stream.match_word("same");
            let different = !same && stream.match_word("a") && stream.match_word("different");
            if (same || different)
                && stream.match_word("name")
                && (stream.match_word("as") || stream.match_word("than"))
                && (stream.match_exact_token(&Token::SelfRef)
                    || (stream.match_word("this")
                        && (stream.match_word("creature") || stream.match_word("permanent"))))
            {
                qualifiers.push(if same {
                    QualifierAst::SameName
                } else {
                    QualifierAst::DifferentName
                });
                continue;
            }
        }
        stream.restore(cp_name);
        // "with a single target", "with two targets" (rule 115.9a)
        if stream.match_word("with") {
            let _ = stream.match_word("exactly");
            let count = if (stream.match_word("a") && stream.match_word("single"))
                || stream.match_word("one")
            {
                Some(1)
            } else if let Some(Token::Number(n)) = stream.peek_token().cloned() {
                stream.next();
                u32::try_from(n).ok()
            } else {
                None
            };
            if let Some(count) = count
                && (stream.match_word("target") || stream.match_word("targets"))
            {
                qualifiers.push(QualifierAst::TargetCount(count));
                continue;
            }
        }
        stream.restore(cp_targets);
        let cp_dealt = stream.checkpoint();
        if stream.match_word("that")
            && stream.match_word("was")
            && stream.match_word("dealt")
            && stream.match_word("damage")
            && stream.match_word("this")
            && stream.match_word("turn")
        {
            qualifiers.push(QualifierAst::DealtDamageThisTurn);
            continue;
        }
        stream.restore(cp_dealt);
        let cp_chosen = stream.checkpoint();
        if stream.match_word("of") && stream.match_word("the") && stream.match_word("chosen") {
            if stream.match_word("color") {
                qualifiers.push(QualifierAst::OfTheChosenColor);
                continue;
            }
            if (stream.match_word("creature") && stream.match_word("type"))
                || stream.match_word("type")
            {
                qualifiers.push(QualifierAst::OfTheChosenType);
                continue;
            }
        }
        stream.restore(cp_chosen);
        let cp_chosen_name = stream.checkpoint();
        if stream.match_word("with")
            && stream.match_word("the")
            && stream.match_word("chosen")
            && stream.match_word("name")
        {
            qualifiers.push(QualifierAst::WithTheChosenName);
            continue;
        }
        stream.restore(cp_chosen_name);
        // "created with this enchantment" / "created with ~" (rule 607.2c)
        let cp_created = stream.checkpoint();
        if stream.match_word("created") && stream.match_word("with") {
            if stream.match_exact_token(&Token::SelfRef) {
                qualifiers.push(QualifierAst::CreatedWithSource);
                continue;
            }
            if stream.match_word("this") && stream.next().is_some() {
                qualifiers.push(QualifierAst::CreatedWithSource);
                continue;
            }
        }
        stream.restore(cp_created);
        if stream.match_word("that")
            && stream.match_word("was")
            && stream.match_word("activated")
            && stream.match_word("this")
            && stream.match_word("turn")
        {
            qualifiers.push(QualifierAst::ActivatedThisTurn);
            continue;
        }
        stream.restore(cp_dealt);
        // "that has an Adventure" and "with an Adventure" (rule 716.2a)
        let _ = stream.match_word("that");
        if (stream.match_word("has") || stream.match_word("have") || stream.match_word("with"))
            && stream.match_word("an")
            && stream.match_word("adventure")
        {
            qualifiers.push(QualifierAst::HasAdventure);
            continue;
        }
        stream.restore(cp_dealt);
        // "that has a prepare spell" (rule 723.2a)
        let _ = stream.match_word("that");
        if (stream.match_word("has") || stream.match_word("have") || stream.match_word("with"))
            && stream.match_word("a")
            && stream.match_word("prepare")
            && stream.match_word("spell")
        {
            qualifiers.push(QualifierAst::HasPrepareSpell);
            continue;
        }
        stream.restore(cp_dealt);
        // "that has an Omen" (rule 721.2a)
        let _ = stream.match_word("that");
        if (stream.match_word("has") || stream.match_word("have") || stream.match_word("with"))
            && stream.match_word("an")
            && stream.match_word("omen")
        {
            qualifiers.push(QualifierAst::HasOmen);
            continue;
        }
        stream.restore(cp_dealt);

        if stream.match_word("that") && stream.match_word("player") && stream.match_word("controls")
        {
            qualifiers.push(QualifierAst::AnOpponentControls);
            continue;
        }
        if stream.match_word("opponents") && stream.match_word("control") {
            qualifiers.push(QualifierAst::AnOpponentControls);
            continue;
        }
        if stream.match_word("your")
            && stream.match_word("opponents")
            && stream.match_word("control")
        {
            qualifiers.push(QualifierAst::AnOpponentControls);
            continue;
        }

        // "attached to it" and "that was dealt damage this turn"
        let cp_attached = stream.checkpoint();
        if stream.match_word("attached") && stream.match_word("to") {
            if stream.match_word("it") || stream.match_exact_token(&Token::SelfRef) {
                qualifiers.push(QualifierAst::AttachedToIt);
                continue;
            }
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        stream.restore(cp_attached);
        // Action qualifiers: "destroyed this way", "exiled this way", "sacrificed this way"
        if stream.match_word("destroyed") && stream.match_word("this") && stream.match_word("way") {
            qualifiers.push(QualifierAst::Action(ActionQualifier::DestroyedThisWay));
            continue;
        }
        if stream.match_word("exiled") && stream.match_word("this") && stream.match_word("way") {
            qualifiers.push(QualifierAst::Action(ActionQualifier::ExiledThisWay));
            continue;
        }
        if stream.match_word("sacrificed") && stream.match_word("this") && stream.match_word("way")
        {
            qualifiers.push(QualifierAst::Action(ActionQualifier::SacrificedThisWay));
            continue;
        }

        // "with <property/keyword>"
        if stream.match_word("with") {
            if stream.match_word("mana") && stream.match_word("value") {
                let cmp_val = parse_comparison_value(stream)?;
                qualifiers.push(QualifierAst::PropertyCompare {
                    prop: ObjProperty::ManaValue,
                    cmp: cmp_val.0,
                    value: cmp_val.1,
                });
                continue;
            }
            let cp_base = stream.checkpoint();
            if stream.match_word("base") {
                let prop = if stream.match_word("power") {
                    Some(ObjProperty::BasePower)
                } else if stream.match_word("toughness") {
                    Some(ObjProperty::BaseToughness)
                } else {
                    None
                };
                if let Some(prop) = prop {
                    let cmp_val = parse_comparison_value(stream)?;
                    qualifiers.push(QualifierAst::PropertyCompare {
                        prop,
                        cmp: cmp_val.0,
                        value: cmp_val.1,
                    });
                    continue;
                }
                stream.restore(cp_base);
            }
            if stream.match_word("power") {
                let cmp_val = parse_comparison_value(stream)?;
                qualifiers.push(QualifierAst::PropertyCompare {
                    prop: ObjProperty::Power,
                    cmp: cmp_val.0,
                    value: cmp_val.1,
                });
                continue;
            }
            if stream.match_word("toughness") {
                let cmp_val = parse_comparison_value(stream)?;
                qualifiers.push(QualifierAst::PropertyCompare {
                    prop: ObjProperty::Toughness,
                    cmp: cmp_val.0,
                    value: cmp_val.1,
                });
                continue;
            }
            if let Some(word) = stream.peek_word() {
                if let Some(kw) = parse_keyword(word) {
                    stream.next();
                    qualifiers.push(QualifierAst::WithKeyword(kw));
                    continue;
                }
            }
        }

        // "without <keyword>"
        if stream.match_word("without") {
            if let Some(word) = stream.peek_word() {
                if let Some(kw) = parse_keyword(word) {
                    stream.next();
                    qualifiers.push(QualifierAst::WithoutKeyword(kw));
                    continue;
                }
            }
        }

        break;
    }

    Ok(qualifiers)
}

fn parse_comparison_value(stream: &mut TokenStream) -> Result<(Cmp, ValueAst), ParseError> {
    // Examples: "2 or less", "4 or greater", "less than or equal to 2", "greater than 3", "equal to 2", "2"
    if stream.match_word("less") {
        if stream.match_word("than") {
            if stream.match_word("or") && stream.match_word("equal") && stream.match_word("to") {
                let val = parse_value(stream)?;
                return Ok((Cmp::LessOrEqual, val));
            }
            let val = parse_value(stream)?;
            return Ok((Cmp::Less, val));
        }
    }
    if stream.match_word("greater") {
        if stream.match_word("than") {
            if stream.match_word("or") && stream.match_word("equal") && stream.match_word("to") {
                let val = parse_value(stream)?;
                return Ok((Cmp::GreaterOrEqual, val));
            }
            let val = parse_value(stream)?;
            return Ok((Cmp::Greater, val));
        }
    }
    if stream.match_word("equal") && stream.match_word("to") {
        let val = parse_value(stream)?;
        return Ok((Cmp::Equal, val));
    }

    // Number followed by "or less", "or greater", or just number
    let val = parse_value(stream)?;
    if stream.match_word("or") {
        if stream.match_word("less") {
            return Ok((Cmp::LessOrEqual, val));
        }
        if stream.match_word("greater") {
            return Ok((Cmp::GreaterOrEqual, val));
        }
    }

    Ok((Cmp::Equal, val))
}

/// The keywords a keyword counter can be (rule 122.1b), as far as the game has them.
const KEYWORD_COUNTERS: [mtg_ir::keyword::KeywordId; 12] = {
    use mtg_ir::keyword::KeywordId as K;
    [
        K::Flying,
        K::FirstStrike,
        K::DoubleStrike,
        K::Deathtouch,
        K::Haste,
        K::Hexproof,
        K::Indestructible,
        K::Lifelink,
        K::Menace,
        K::Reach,
        K::Trample,
        K::Vigilance,
    ]
};

/// Reads the kind of a counter: "+1/+1", "-1/-1", "shield", "stun", "loyalty", "defense".
/// The word "counter" or "counters" after it is not consumed.
pub fn parse_counter_kind(stream: &mut TokenStream) -> Option<mtg_ir::obj_ref::CounterKind> {
    use mtg_ir::obj_ref::CounterKind;
    match stream.peek_token() {
        Some(Token::Pt(1, 1)) => {
            stream.next();
            return Some(CounterKind::P1P1);
        }
        Some(Token::Pt(-1, -1)) => {
            stream.next();
            return Some(CounterKind::M1M1);
        }
        _ => {}
    }
    for (word, kind) in [
        ("shield", CounterKind::Shield),
        ("stun", CounterKind::Stun),
        ("loyalty", CounterKind::Loyalty),
        ("defense", CounterKind::Defense),
        ("level", CounterKind::Level),
        ("charge", CounterKind::Charge),
        ("lore", CounterKind::Lore),
        ("finality", CounterKind::Finality),
        ("hone", CounterKind::Hone),
    ] {
        if stream.match_word(word) {
            return Some(kind);
        }
    }
    // A keyword counter: "flying", "first strike" and so on (rule 122.1b).
    for keyword in KEYWORD_COUNTERS {
        let cp = stream.checkpoint();
        if keyword.name().split(' ').all(|w| stream.match_word(w)) {
            if matches!(stream.peek_word(), Some("counter" | "counters")) {
                return Some(CounterKind::Keyword(keyword));
            }
        }
        stream.restore(cp);
    }
    None
}

pub fn parse_value(stream: &mut TokenStream) -> Result<ValueAst, ParseError> {
    // "the damage dealt": the damage of the source that triggered the ability (rule 120.9)
    let cp_dealt = stream.checkpoint();
    if stream.match_word("the") && stream.match_word("damage") && stream.match_word("dealt") {
        return Ok(ValueAst::EventAmount);
    }
    stream.restore(cp_dealt);

    let cp_that = stream.checkpoint();
    if stream.match_word("that") {
        if stream.match_word("much") || stream.match_word("many") {
            return Ok(ValueAst::EventAmount);
        }
        stream.restore(cp_that);
    }

    if let Some(tok) = stream.peek_token() {
        if let Some(n) = tok.as_amount() {
            stream.next();
            return Ok(ValueAst::Fixed(n));
        }
        if let Token::Variable(c) = tok {
            let var_char = *c;
            stream.next();
            return Ok(ValueAst::Variable(var_char));
        }
    }

    // "equal to <value>"
    if stream.match_word("equal") && stream.match_word("to") {
        return parse_value_expression(stream);
    }

    Err(ParseError::Unparsed(stream.remaining_span()))
}

/// Parses the value expressions that follow "equal to" or "where X is":
/// "its power", "that creature's toughness", "the number of creatures you control", a number.
pub fn parse_value_expression(stream: &mut TokenStream) -> Result<ValueAst, ParseError> {
    let mut value = parse_value_term(stream)?;
    loop {
        if stream.match_word("plus") {
            let rhs = parse_value_term(stream)?;
            value = ValueAst::Sum(Box::new(value), Box::new(rhs));
        } else if stream.match_word("minus") {
            let rhs = parse_value_term(stream)?;
            value = ValueAst::Difference(Box::new(value), Box::new(rhs));
        } else {
            return Ok(value);
        }
    }
}

/// Parses the player stats of rule 700 as a value: "your devotion to red", "the number of
/// creatures in your party", "the number of times you descended this turn", "the number of
/// dilemmas you've faced this turn", "the number of crimes you've committed this turn".
pub fn parse_player_stat_value(stream: &mut TokenStream) -> Option<ValueAst> {
    use mtg_ir::PlayerStat;
    let cp = stream.checkpoint();
    if stream.match_word("your") && stream.match_word("devotion") && stream.match_word("to") {
        let mut colors = Vec::new();
        while let Some(word) = stream.peek_word().map(|w| w.to_lowercase()) {
            let Some(color) = parse_color(&word) else {
                break;
            };
            stream.next();
            colors.push(color);
            if !stream.match_word("and") {
                break;
            }
        }
        if !colors.is_empty() {
            return Some(ValueAst::PlayerStat(PlayerStat::Devotion(colors)));
        }
    }
    stream.restore(cp);
    if stream.match_word("the") && stream.match_word("number") && stream.match_word("of") {
        if stream.match_word("creatures") && stream.match_word("in") && stream.match_word("your") {
            if stream.match_word("party") {
                return Some(ValueAst::PlayerStat(PlayerStat::PartySize));
            }
        } else if stream.match_word("times") && stream.match_word("you")
            || stream.match_word("times") && stream.match_word("you've")
        {
            let _ = stream.match_word("have");
            if stream.match_word("descended")
                && stream.match_word("this")
                && stream.match_word("turn")
            {
                return Some(ValueAst::PlayerStat(PlayerStat::DescendedThisTurn));
            }
        } else if stream.match_word("dilemmas")
            && (stream.match_word("you've")
                || (stream.match_word("you") && stream.match_word("have")))
            && stream.match_word("faced")
            && stream.match_word("this")
            && stream.match_word("turn")
        {
            return Some(ValueAst::PlayerStat(PlayerStat::DilemmasFacedThisTurn));
        } else if stream.match_word("crimes")
            && (stream.match_word("you've")
                || (stream.match_word("you") && stream.match_word("have")))
            && stream.match_word("committed")
            && stream.match_word("this")
            && stream.match_word("turn")
        {
            return Some(ValueAst::PlayerStat(PlayerStat::CrimesCommittedThisTurn));
        }
    }
    stream.restore(cp);
    None
}
/// "the number of unique vowels on that sticker", "the number of letters on that sticker" and
/// "the total power (toughness) of [all] [power and toughness] stickers on permanents you
/// control".
fn parse_sticker_stat(stream: &mut TokenStream) -> Option<mtg_ir::sticker::StickerStat> {
    use mtg_ir::sticker::StickerStat;
    let _ = stream.match_word("the");
    if stream.match_word("number") && stream.match_word("of") {
        let stat = if stream.match_word("unique") && stream.match_word("vowels") {
            StickerStat::UniqueVowels
        } else if stream.match_word("letters") {
            StickerStat::Letters
        } else {
            return None;
        };
        let ok =
            stream.match_word("on") && stream.match_word("that") && stream.match_word("sticker");
        return ok.then_some(stat);
    }
    if stream.match_word("total") {
        let stat = if stream.match_word("power") {
            StickerStat::TotalPower
        } else if stream.match_word("toughness") {
            StickerStat::TotalToughness
        } else {
            return None;
        };
        if !stream.match_word("of") {
            return None;
        }
        let _ = stream.match_word("all");
        if stream.match_word("power") {
            let _ = stream.match_word("and") && stream.match_word("toughness");
        }
        let ok = stream.match_word("stickers")
            && stream.match_word("on")
            && stream.match_word("permanents")
            && stream.match_word("you")
            && stream.match_word("control");
        return ok.then_some(stat);
    }
    None
}

fn parse_value_term(stream: &mut TokenStream) -> Result<ValueAst, ParseError> {
    let cp = stream.checkpoint();

    // "the number of creatures you attacked with this turn" (rule 608.2i)
    if stream.match_word("the")
        && stream.match_word("number")
        && stream.match_word("of")
        && stream.match_word("creatures")
        && stream.match_word("you")
        && stream.match_word("attacked")
        && stream.match_word("with")
        && stream.match_word("this")
        && stream.match_word("turn")
    {
        return Ok(ValueAst::CreaturesAttackedThisTurn);
    }
    stream.restore(cp);

    // "the exiled card's mana value" and the like (rule 607.3)
    if let Some(prop) = crate::grammar::effect::exile_link::parse_exiled_card_property(stream) {
        return Ok(ValueAst::LinkedExiled(prop));
    }
    stream.restore(cp);

    // "the noted number" (rule 607.2e)
    if stream.match_word("the") && stream.match_word("noted") && stream.match_word("number") {
        return Ok(ValueAst::ChosenAmount);
    }
    stream.restore(cp);

    // "the life paid as it entered" (rule 607.2g)
    if stream.match_word("the")
        && stream.match_word("life")
        && stream.match_word("paid")
        && stream.match_word("as")
    {
        let _ = stream.match_word("it")
            || stream.match_exact_token(&Token::SelfRef)
            || (stream.match_word("this") && stream.peek_word().is_some() && {
                stream.next();
                true
            });
        if stream.match_word("entered") {
            return Ok(ValueAst::ChosenAmount);
        }
    }
    stream.restore(cp);

    if let Some(stat) = parse_player_stat_value(stream) {
        return Ok(stat);
    }
    stream.restore(cp);

    // "the result" / "that result" (die roll result, rule 706.4)
    if (stream.match_word("the") || stream.match_word("that")) && stream.match_word("result") {
        return Ok(ValueAst::DieResult);
    }
    stream.restore(cp);

    // "the sum of the stored results [on ~]" / "the stored results [on ~]" (rule 706.8)
    if stream.match_word("the") {
        let has_sum = stream.match_word("sum") && stream.match_word("of");
        let _ = stream.match_word("the");
        if stream.match_word("stored") && stream.match_word("results") {
            let cp_on = stream.checkpoint();
            if stream.match_word("on")
                && (stream.match_exact_token(&Token::SelfRef) || stream.match_word("this"))
            {
                // consumed "on ~"
            } else {
                stream.restore(cp_on);
            }
            return Ok(ValueAst::StoredDieSum);
        }
        let _ = has_sum;
    }
    stream.restore(cp);

    // "the number of colors in your commander's color identity" (rule 903.4, 903.4f)
    if stream.match_word("the")
        && stream.match_word("number")
        && stream.match_word("of")
        && stream.match_word("colors")
        && stream.match_word("in")
        && stream.match_word("your")
        && stream.match_word("commander's")
        && stream.match_word("color")
        && stream.match_word("identity")
    {
        return Ok(ValueAst::CommanderColorIdentityCount);
    }
    stream.restore(cp);

    // "the damage dealt" (rule 120.9)
    if stream.match_word("the") && stream.match_word("damage") && stream.match_word("dealt") {
        return Ok(ValueAst::EventAmount);
    }
    stream.restore(cp);

    // "[the amount of | the | that] excess damage [dealt this way]" (rule 120.4a)
    let _ = stream.match_word("the") || stream.match_word("that");
    if stream.match_word("amount") {
        let _ = stream.match_word("of");
    }
    if stream.match_word("excess") && stream.match_word("damage") {
        if stream.match_word("dealt") {
            let _ = stream.match_word("to");
            if !stream.match_word("this") {
                // "dealt to that creature this way"
                let _ = stream.match_word("that");
                let _ = stream.match_word("creature") || stream.match_word("permanent");
                let _ = stream.match_word("this");
            }
            let _ = stream.match_word("way");
        }
        return Ok(ValueAst::ExcessDamage);
    }
    stream.restore(cp);

    // Numbers read from stickers (rules 123.6d, 123.6e and 123.8a).
    if let Some(stat) = parse_sticker_stat(stream) {
        return Ok(ValueAst::StickerStat(stat));
    }
    stream.restore(cp);

    // "the number of [different] color pairs among <noun phrase>" (rule 105.5)
    if stream.match_word("the") && stream.match_word("number") && stream.match_word("of") {
        let cp_pair = stream.checkpoint();
        let _ = stream.match_word("different");
        if stream.match_word("color")
            && (stream.match_word("pairs") || stream.match_word("pair"))
            && stream.match_word("among")
        {
            let np = parse_noun_phrase(stream)?;
            return Ok(ValueAst::ColorPairs(Box::new(np)));
        }
        stream.restore(cp_pair);
        let np = parse_noun_phrase(stream)?;
        return Ok(ValueAst::Count(Box::new(np)));
    }
    stream.restore(cp);

    // "the greatest power among <noun phrase>"
    if stream.match_word("the")
        && stream.match_word("greatest")
        && stream.match_word("power")
        && stream.match_word("among")
    {
        let np = parse_noun_phrase(stream)?;
        return Ok(ValueAst::GreatestPower(Box::new(np)));
    }
    stream.restore(cp);

    // "the greatest number of cards an opponent has drawn this turn"
    if stream.match_word("the")
        && stream.match_word("greatest")
        && stream.match_word("number")
        && stream.match_word("of")
        && stream.match_word("cards")
    {
        let opponents = if stream.match_word("an") && stream.match_word("opponent") {
            Some(true)
        } else if stream.match_word("you") {
            Some(false)
        } else {
            None
        };
        if let Some(opponents) = opponents
            && (stream.match_word("has") || stream.match_word("have"))
            && stream.match_word("drawn")
            && stream.match_word("this")
            && stream.match_word("turn")
        {
            return Ok(ValueAst::CardsDrawnThisTurn { opponents });
        }
    }
    stream.restore(cp);

    // "your commander's <property>" (rule 903.3e)
    if stream.match_word("your") && stream.match_word("commander's") {
        let prop = if stream.match_word("power") {
            Some(ObjProperty::Power)
        } else if stream.match_word("toughness") {
            Some(ObjProperty::Toughness)
        } else if stream.match_word("mana") && stream.match_word("value") {
            Some(ObjProperty::ManaValue)
        } else {
            None
        };
        if let Some(prop) = prop {
            return Ok(ValueAst::CommanderProperty(prop));
        }
    }
    stream.restore(cp);

    // "its <property>" or "that creature's <property>"
    let reference = if stream.match_word("its") {
        Some(HeadNounAst::Its)
    } else if stream.match_word("that") {
        if stream.match_word("creature's") {
            Some(HeadNounAst::ThatCreature)
        } else if stream.match_word("permanent's") {
            Some(HeadNounAst::ThatPermanent)
        } else if stream.match_word("spell's") {
            Some(HeadNounAst::ThatSpell)
        } else {
            None
        }
    } else {
        None
    };
    if let Some(head) = reference {
        let of = Box::new(NounPhraseAst {
            determiner: None,
            adjectives: Vec::new(),
            head,
            qualifiers: Vec::new(),
        });
        let prop = if stream.match_word("power") {
            Some(ObjProperty::Power)
        } else if stream.match_word("toughness") {
            Some(ObjProperty::Toughness)
        } else if stream.match_word("mana") && stream.match_word("value") {
            Some(ObjProperty::ManaValue)
        } else if stream.match_exact_token(&Token::Variable('X')) {
            Some(ObjProperty::XValue)
        } else {
            None
        };
        if let Some(prop) = prop {
            return Ok(ValueAst::Property { of, prop });
        }
    }
    stream.restore(cp);

    if let Some(tok) = stream.peek_token() {
        if let Some(n) = tok.as_amount() {
            stream.next();
            return Ok(ValueAst::Fixed(n));
        }
        if let Token::Variable(c) = tok {
            let var_char = *c;
            stream.next();
            return Ok(ValueAst::Variable(var_char));
        }
    }

    Err(ParseError::Unparsed(stream.remaining_span()))
}

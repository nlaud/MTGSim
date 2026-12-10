//! Parser for one verb clause: the dispatch over every verb.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::effect::counters::{
    parse_move_counters, parse_put_counters, parse_remove_counters,
};
use crate::grammar::effect::mana::parse_add_mana;
use crate::grammar::effect::pump::parse_pump_and_keywords;
use crate::grammar::effect::subject::try_parse_subject;
use crate::grammar::effect::token::parse_create_token;
use crate::grammar::object_phrase::{parse_noun_phrase, parse_value};
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;

/// "creature cards", "nonland cards" or "permanent cards": which cards a restart leaves in exile
/// (rule 728.5).
fn parse_card_kind(stream: &mut TokenStream) -> Option<mtg_ir::Filter> {
    use mtg_ir::Filter;
    use mtg_ir::card_type::CardType;
    let cp = stream.checkpoint();
    let types = [
        ("creature", CardType::Creature),
        ("artifact", CardType::Artifact),
        ("enchantment", CardType::Enchantment),
        ("land", CardType::Land),
        ("planeswalker", CardType::Planeswalker),
        ("battle", CardType::Battle),
    ];
    let mut found = None;
    if stream.match_word("permanent") {
        found = Some(Filter::Or(
            types.iter().map(|(_, t)| Filter::HasType(*t)).collect(),
        ));
    } else if stream.match_word("nonland") {
        found = Some(Filter::Not(Box::new(Filter::HasType(CardType::Land))));
    } else {
        for (word, card_type) in types {
            if stream.match_word(word) {
                found = Some(Filter::HasType(card_type));
                break;
            }
        }
    }
    if found.is_some() && (stream.match_word("cards") || stream.match_word("card")) {
        return found;
    }
    stream.restore(cp);
    None
}

pub fn parse_verb_clause(stream: &mut TokenStream) -> Result<VerbAst, ParseError> {
    parse_verb_clause_for(stream, None)
}

/// The player or source a verb acts for, which a clause joined to it with "and" shares when it
/// names no subject of its own.
pub fn verb_subject(verb: &VerbAst) -> Option<SubjectAst> {
    match verb {
        VerbAst::Draw { player, .. }
        | VerbAst::DrawRevealDiscardUnlessLand { player }
        | VerbAst::GainLife { player, .. }
        | VerbAst::SetLife { player, .. }
        | VerbAst::LoseLife { player, .. }
        | VerbAst::GameResult { player, .. }
        | VerbAst::GivePlayerCounters { player, .. }
        | VerbAst::Sacrifice { player, .. }
        | VerbAst::Mill { player, .. }
        | VerbAst::PutTopIntoHand { player, .. }
        | VerbAst::Discard { player, .. }
        | VerbAst::DiscardHand { player }
        | VerbAst::AddMana { player, .. }
        | VerbAst::CreateToken { player, .. } => Some(player.clone()),
        VerbAst::DealDamage { source, .. } | VerbAst::DealDamageDivided { source, .. } => {
            Some(source.clone())
        }
        _ => None,
    }
}

/// Parses one verb clause. A clause with no subject of its own takes `inherited`, the subject of
/// the clause before it, as in "you draw a card and lose 1 life".
pub fn parse_verb_clause_for(
    stream: &mut TokenStream,
    inherited: Option<SubjectAst>,
) -> Result<VerbAst, ParseError> {
    let cp = stream.checkpoint();

    // "restart the game", with the cards it leaves in exile (rule 728)
    if stream.match_word("restart") && stream.match_word("the") && stream.match_word("game") {
        let mut leave_in_exile = None;
        let mut then_battlefield = false;
        let cp_leave = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Comma);
        if stream.match_word("leaving")
            && stream.match_word("in")
            && stream.match_word("exile")
            && stream.match_word("all")
            && let Some(filter) = parse_card_kind(stream)
        {
            leave_in_exile = Some(filter);
            let cp_then = stream.checkpoint();
            let _ = stream.match_exact_token(&Token::Comma);
            if stream.match_word("then")
                && ((stream.match_word("put")
                    && stream.match_word("those")
                    && stream.match_word("cards")
                    && stream.match_word("onto"))
                    || (stream.match_word("return")
                        && stream.match_word("those")
                        && stream.match_word("cards")
                        && stream.match_word("to")))
                && stream.match_word("the")
                && stream.match_word("battlefield")
                && stream.match_word("under")
                && stream.match_word("your")
                && stream.match_word("control")
            {
                then_battlefield = true;
            } else {
                stream.restore(cp_then);
            }
        } else {
            stream.restore(cp_leave);
        }
        return Ok(VerbAst::RestartGame {
            leave_in_exile,
            then_battlefield,
        });
    }
    stream.restore(cp);

    // "it becomes day", "it becomes night", "day becomes night", "night becomes day"
    // (rules 732.1 and 732.1a)
    if stream.match_word("it") && stream.match_word("becomes") {
        if stream.match_word("day") {
            return Ok(VerbAst::BecomeDayNight {
                night: false,
                from_other: false,
            });
        }
        if stream.match_word("night") {
            return Ok(VerbAst::BecomeDayNight {
                night: true,
                from_other: false,
            });
        }
    }
    stream.restore(cp);
    if stream.match_word("day") && stream.match_word("becomes") && stream.match_word("night") {
        return Ok(VerbAst::BecomeDayNight {
            night: true,
            from_other: true,
        });
    }
    stream.restore(cp);
    if stream.match_word("night") && stream.match_word("becomes") && stream.match_word("day") {
        return Ok(VerbAst::BecomeDayNight {
            night: false,
            from_other: true,
        });
    }
    // "Your life total becomes 7", "Target player's life total becomes 7" (rule 119.5)
    {
        let cp_life = stream.checkpoint();
        let player = if stream.match_word("your") {
            Some(SubjectAst::You)
        } else if stream.match_word("target") && stream.match_word("player's") {
            Some(SubjectAst::TargetPlayer(Box::new(NounPhraseAst {
                determiner: Some(DeterminerAst::Target),
                adjectives: Vec::new(),
                head: HeadNounAst::Player,
                qualifiers: Vec::new(),
            })))
        } else {
            None
        };
        if let Some(player) = player
            && stream.match_word("life")
            && stream.match_word("total")
            && (stream.match_word("becomes") || stream.match_word("become"))
        {
            let value = parse_value(stream)?;
            return Ok(VerbAst::SetLife { player, value });
        }
        stream.restore(cp_life);
    }

    // "Spend this mana only to cast Bear spells." (rule 106.6)
    if stream.match_word("spend")
        && stream.match_word("this")
        && stream.match_word("mana")
        && stream.match_word("only")
        && ((stream.match_word("to") && stream.match_word("cast")) || stream.match_word("on"))
    {
        let spells = crate::grammar::object_phrase::parse_noun_phrase(stream)?;
        return Ok(VerbAst::SpendManaOnlyOnSpells {
            spells,
            forbid: false,
        });
    }
    stream.restore(cp);

    // The limit on what a mana may not be spent on (rule 106.6)
    if stream.match_word("this")
        && stream.match_word("mana")
        && (stream.match_word("can't") || stream.match_word("cant"))
        && stream.match_word("be")
        && stream.match_word("spent")
        && stream.match_word("to")
        && stream.match_word("cast")
    {
        let spells = crate::grammar::object_phrase::parse_noun_phrase(stream)?;
        return Ok(VerbAst::SpendManaOnlyOnSpells {
            spells,
            forbid: true,
        });
    }
    stream.restore(cp);

    // Check for leading subject (e.g. "Its controller", "You", "Target player", "~")
    let (mut subject, has_explicit_subject) = try_parse_subject(stream);
    if !has_explicit_subject && let Some(inherited) = inherited {
        subject = inherited;
    }
    if crate::grammar::effect::exile_link::parse_may_cast_exiled(stream) {
        return Ok(VerbAst::MayCastExiled);
    }
    // "you may cast it / that card [without paying its mana cost]" (rule 608.2g)
    let cp_may_cast = stream.checkpoint();
    if stream.match_word("may")
        && stream.match_word("cast")
        && (stream.match_word("it") || (stream.match_word("that") && stream.match_word("card")))
    {
        // "for free" says the same as "without paying its mana cost".
        let without_paying = (stream.match_word("for") && stream.match_word("free"))
            || (stream.match_word("without")
                && stream.match_word("paying")
                && stream.match_word("its")
                && stream.match_word("mana")
                && stream.match_word("cost"));
        return Ok(VerbAst::MayCastResult { without_paying });
    }
    stream.restore(cp_may_cast);

    // "may" makes the effect optional. Only a triggered ability records that, so anywhere else
    // the clause does not parse.
    let may_cast = stream.peek_word() == Some("may")
        && matches!(stream.peek_at(1).map(|t| &t.token), Some(Token::Word(w)) if w == "cast");
    if may_cast {
        // Casting a copy asks its own question when it happens (rule 707.12a).
        stream.next();
    } else if stream.peek_word() == Some("may") {
        if stream.may_allowed {
            stream.next();
            stream.may_allowed = false;
        } else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
    }

    // "If a source would deal damage to you this turn, it deals double that damage instead."
    // (rules 614.3, 614.4)
    let cp_dmg_repl = stream.checkpoint();
    if stream.match_word("if")
        && stream.match_word("a")
        && stream.match_word("source")
        && stream.match_word("would")
        && stream.match_word("deal")
        && stream.match_word("damage")
        && stream.match_word("to")
        && let Some(replacement) =
            crate::grammar::replacement::parse_damage_replacement_this_turn(stream)?
    {
        return Ok(VerbAst::CreateReplacement {
            replacement,
            duration: DurationAst::UntilEndOfTurn,
        });
    }
    stream.restore(cp_dmg_repl);

    // "Exchange the text boxes of <np>." (rule 612.5)
    let cp_exchange = stream.checkpoint();
    if stream.match_word("exchange")
        && stream.match_word("the")
        && stream.match_word("text")
        && stream.match_word("boxes")
        && stream.match_word("of")
        && let Ok(target) = parse_noun_phrase(stream)
    {
        return Ok(VerbAst::ExchangeText { target });
    }
    stream.restore(cp_exchange);

    // "Change the text of <np> by replacing all instances of one color word with another."
    let cp_text = stream.checkpoint();
    if stream.match_word("change")
        && stream.match_word("the")
        && stream.match_word("text")
        && stream.match_word("of")
        && let Ok(target) = parse_noun_phrase(stream)
        && stream.match_word("by")
        && stream.match_word("replacing")
        && stream.match_word("all")
        && stream.match_word("instances")
        && stream.match_word("of")
        && (stream.match_word("one") || stream.match_exact_token(&Token::Number(1)))
    {
        let kind = if stream.match_word("creature") && stream.match_word("type") {
            Some(mtg_ir::effect::TextWordKind::CreatureType)
        } else if stream.match_word("color") && stream.match_word("word") {
            Some(mtg_ir::effect::TextWordKind::Color)
        } else if stream.match_word("basic")
            && stream.match_word("land")
            && stream.match_word("type")
        {
            Some(mtg_ir::effect::TextWordKind::BasicLandType)
        } else {
            None
        };
        if let Some(kind) = kind
            && stream.match_word("with")
        {
            if kind == mtg_ir::effect::TextWordKind::CreatureType {
                // The new creature type is named in the text: "with Vampire".
                if let Some(Token::Word(w)) = stream.peek_token().cloned() {
                    stream.next();
                    let mut c = w.chars();
                    let to = c
                        .next()
                        .map(|f| f.to_uppercase().collect::<String>() + c.as_str());
                    return Ok(VerbAst::ChangeText { target, kind, to });
                }
            } else if stream.match_word("another") {
                return Ok(VerbAst::ChangeText {
                    target,
                    kind,
                    to: None,
                });
            }
        }
    }
    stream.restore(cp_text);

    // "The next spell you cast this turn costs {N} less to cast."
    let cp_next = stream.checkpoint();
    if stream.match_word("the")
        && stream.match_word("next")
        && stream.match_word("spell")
        && stream.match_word("you")
        && stream.match_word("cast")
        && stream.match_word("this")
        && stream.match_word("turn")
        && (stream.match_word("costs") || stream.match_word("cost"))
    {
        if let Some(Token::Mana(mc)) = stream.peek_token().cloned()
            && mc.x == 0
        {
            stream.next();
            if stream.match_word("less") {
                let _ = stream.match_word("to") && stream.match_word("cast");
                return Ok(VerbAst::NextSpellCostReduction { reduction: mc });
            }
        }
    }
    stream.restore(cp_next);

    // Now look for the verb
    if let Some(verb) = crate::grammar::effect::game_state::parse_game_state_verb(stream, &subject)?
    {
        return Ok(verb);
    }
    if stream.match_word("destroy") {
        let target = parse_noun_phrase(stream)?;
        let mut cant_be_regenerated = false;
        let cp_reg = stream.checkpoint();
        if (stream.match_word("it") || stream.match_word("they"))
            && (stream.match_word("can't") || stream.match_word("cant"))
            && stream.match_word("be")
            && stream.match_word("regenerated")
        {
            cant_be_regenerated = true;
        } else {
            stream.restore(cp_reg);
        }
        return Ok(VerbAst::Destroy {
            target,
            cant_be_regenerated,
        });
    }

    if stream.match_word("exile") {
        let cp_top = stream.checkpoint();
        if stream.match_word("the") && stream.match_word("top") {
            let count = if stream.match_word("card") {
                ValueAst::Fixed(1)
            } else {
                let c = parse_value(stream)?;
                let _ = stream.match_word("cards") || stream.match_word("card");
                c
            };
            if stream.match_word("of") {
                let target_player = if stream.match_word("your") {
                    SubjectAst::You
                } else if stream.match_word("target") {
                    if stream.match_word("player's") {
                        SubjectAst::TargetPlayer(Box::new(NounPhraseAst {
                            determiner: Some(DeterminerAst::Target),
                            adjectives: Vec::new(),
                            head: HeadNounAst::Player,
                            qualifiers: Vec::new(),
                        }))
                    } else if stream.match_word("opponent's") {
                        SubjectAst::TargetOpponent
                    } else {
                        SubjectAst::You
                    }
                } else {
                    SubjectAst::You
                };
                if stream.match_word("library") {
                    let face_down = crate::grammar::effect::exile_link::match_face_down(stream);
                    let look =
                        face_down && crate::grammar::effect::exile_link::match_and_look(stream);
                    return Ok(VerbAst::ExileTopOfLibrary {
                        count,
                        player: target_player,
                        face_down,
                        look,
                    });
                }
            }
        }
        stream.restore(cp_top);
        let target = parse_noun_phrase(stream)?;
        if matches!(target.head, HeadNounAst::Card) {
            let _ = match_in_your_graveyard(stream);
        }
        let cp_flicker = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Comma);
        if stream.match_word("then")
            && stream.match_word("return")
            && stream.match_word("it")
            && stream.match_word("to")
            && stream.match_word("the")
            && stream.match_word("battlefield")
            && stream.match_word("under")
        {
            // "under its owner's control" or "under your control".
            let under_your_control = stream.match_word("your");
            if under_your_control || (stream.match_word("its") && stream.match_word("owner's")) {
                if stream.match_word("control") {
                    return Ok(VerbAst::Flicker {
                        target,
                        under_your_control,
                    });
                }
            }
        }
        stream.restore(cp_flicker);
        if crate::grammar::effect::exile_link::match_face_down(stream) {
            return Ok(VerbAst::ExileFaceDown { target });
        }
        let cp_until = stream.checkpoint();
        let until = if stream.match_word("until")
            && stream.match_exact_token(&crate::tokenize::Token::SelfRef)
            && stream.match_word("leaves")
            && stream.match_word("the")
            && stream.match_word("battlefield")
        {
            Some(mtg_ir::effect::ExileUntil::SourceLeaves)
        } else {
            stream.restore(cp_until);
            None
        };
        return Ok(VerbAst::Exile { target, until });
    }

    if let Some(verb) = crate::grammar::effect::combat_entry::parse_reselect(stream)? {
        return Ok(verb);
    }

    if stream.match_word("venture") {
        if !stream.match_word("into") {
            return Err(ParseError::Unparsed("venture".to_string()));
        }
        if stream.match_word("the") && stream.match_word("dungeon") {
            return Ok(VerbAst::Venture);
        }
        if let Some(word) = stream.peek_word().map(str::to_string)
            && mtg_ir::card_type::is_dungeon_type(&word)
        {
            stream.next();
            return Ok(VerbAst::VentureInto {
                subtype: mtg_ir::card_type::UNDERCITY.to_string(),
            });
        }
        return Err(ParseError::Unparsed("venture into".to_string()));
    }

    // "Each face-down creature you control becomes a copy of target creature until end of turn."
    if !has_explicit_subject {
        let cp_each = stream.checkpoint();
        if stream.match_word("each")
            && let Ok(becomers) = parse_noun_phrase(stream)
            && (stream.match_word("becomes") || stream.match_word("become"))
            && stream.match_word("a")
            && stream.match_word("copy")
            && stream.match_word("of")
        {
            let target = parse_noun_phrase(stream)?;
            let duration = if stream.match_word("until")
                && stream.match_word("end")
                && stream.match_word("of")
                && stream.match_word("turn")
            {
                DurationAst::UntilEndOfTurn
            } else {
                DurationAst::Indefinite
            };
            return Ok(VerbAst::BecomeCopy {
                becomers: Some(becomers),
                target,
                duration,
            });
        }
        stream.restore(cp_each);
    }

    if matches!(subject, SubjectAst::SelfToken) {
        let cp_become = stream.checkpoint();
        if (stream.match_word("becomes") || stream.match_word("become"))
            && stream.match_word("a")
            && stream.match_word("copy")
            && stream.match_word("of")
        {
            let target = parse_noun_phrase(stream)?;
            let duration = if stream.match_word("until")
                && stream.match_word("end")
                && stream.match_word("of")
                && stream.match_word("turn")
            {
                DurationAst::UntilEndOfTurn
            } else {
                DurationAst::Indefinite
            };
            return Ok(VerbAst::BecomeCopy {
                becomers: None,
                target,
                duration,
            });
        }
        stream.restore(cp_become);
    }

    // "you become the monarch", "target player becomes the monarch" (rule 726.1)
    {
        let cp_monarch = stream.checkpoint();
        if (stream.match_word("become") || stream.match_word("becomes"))
            && stream.match_word("the")
            && stream.match_word("monarch")
        {
            return Ok(VerbAst::BecomeMonarch { player: subject });
        }
        stream.restore(cp_monarch);
    }
    // "you take the initiative", "target player takes the initiative" (rule 727.2)
    {
        let cp_init = stream.checkpoint();
        if (stream.match_word("take") || stream.match_word("takes"))
            && stream.match_word("the")
            && stream.match_word("initiative")
        {
            return Ok(VerbAst::TakeInitiative { player: subject });
        }
        stream.restore(cp_init);
    }
    // "you control target player during that player's next turn" (rule 724.1)
    if matches!(subject, SubjectAst::You) {
        let cp_control = stream.checkpoint();
        if stream.match_word("control") {
            let (player, found) = try_parse_subject(stream);
            if found
                && stream.match_word("during")
                && stream.match_word("that")
                && stream.match_word("player's")
                && stream.match_word("next")
                && stream.match_word("turn")
            {
                return Ok(VerbAst::ControlPlayer { player });
            }
        }
        stream.restore(cp_control);
    }
    // "end the turn", "end the combat phase" (rule 725)
    {
        let cp_end = stream.checkpoint();
        if stream.match_word("end") && stream.match_word("the") {
            if stream.match_word("turn") {
                return Ok(VerbAst::EndTurnOrPhase { combat_only: false });
            }
            if stream.match_word("combat") && stream.match_word("phase") {
                return Ok(VerbAst::EndTurnOrPhase { combat_only: true });
            }
        }
        stream.restore(cp_end);
    }

    // "~ becomes prepared", "target creature becomes unprepared" (rule 723.3).
    {
        let cp_prepared = stream.checkpoint();
        let target = if matches!(subject, SubjectAst::SelfToken) {
            Some(NounPhraseAst::self_ref())
        } else {
            parse_noun_phrase(stream).ok()
        };
        if let Some(target) = target
            && (stream.match_word("becomes") || stream.match_word("become"))
        {
            if stream.match_word("prepared") {
                return Ok(VerbAst::SetPrepared {
                    target,
                    prepared: true,
                });
            }
            if stream.match_word("unprepared") {
                return Ok(VerbAst::SetPrepared {
                    target,
                    prepared: false,
                });
            }
        }
        stream.restore(cp_prepared);
    }

    if stream.match_word("transform") {
        let target = if !stream.has_more() || stream.peek_token() == Some(&Token::Period) {
            NounPhraseAst::self_ref()
        } else {
            parse_noun_phrase(stream).unwrap_or(NounPhraseAst::self_ref())
        };
        return Ok(VerbAst::Transform { target });
    }

    if stream.match_word("turn") {
        let target = parse_noun_phrase(stream)?;
        if stream.match_word("face") {
            if stream.match_word("down") {
                return Ok(VerbAst::TurnFaceDown { target });
            }
            if stream.match_word("up") {
                return Ok(VerbAst::TurnFaceUp { target });
            }
        }
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }

    let unlock = stream.match_word("unlock");
    if unlock || stream.match_word("lock") {
        let _ = stream.match_word("a") || stream.match_word("an");
        let _ = stream.match_word("locked") || stream.match_word("unlocked");
        if !(stream.match_word("door") && stream.match_word("of")) {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        let target = parse_noun_phrase(stream)?;
        return Ok(if unlock {
            VerbAst::UnlockDoor { target }
        } else {
            VerbAst::LockDoor { target }
        });
    }

    let manifest = stream.match_word("manifest");
    if manifest || stream.match_word("cloak") {
        let cloak = !manifest;
        if !cloak && stream.match_word("dread") {
            return Ok(VerbAst::Manifest {
                kind: mtg_ir::effect::ManifestKind::ManifestDread,
            });
        }
        let top = stream.match_word("the")
            && stream.match_word("top")
            && stream.match_word("card")
            && stream.match_word("of")
            && stream.match_word("your")
            && stream.match_word("library");
        if !top {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        return Ok(VerbAst::Manifest {
            kind: if cloak {
                mtg_ir::effect::ManifestKind::Cloak
            } else {
                mtg_ir::effect::ManifestKind::Manifest
            },
        });
    }

    if (stream.match_word("open") || stream.match_word("opens"))
        && stream.match_word("an")
        && stream.match_word("attraction")
    {
        return Ok(VerbAst::OpenAttraction);
    }

    if stream.match_word("flip") {
        let cp_coin = stream.checkpoint();
        if stream.match_word("a") && stream.match_word("coin") {
            return Ok(VerbAst::FlipCoin {
                player: subject,
                check_face_only: false,
                on_win: Vec::new(),
                on_lose: Vec::new(),
                on_heads: Vec::new(),
                on_tails: Vec::new(),
            });
        }
        stream.restore(cp_coin);
        let target = if !stream.has_more() || stream.peek_token() == Some(&Token::Period) {
            NounPhraseAst::self_ref()
        } else {
            parse_noun_phrase(stream).unwrap_or(NounPhraseAst::self_ref())
        };
        return Ok(VerbAst::Flip { target });
    }

    if stream.match_word("roll") {
        let mut dice = Vec::new();
        while let Some(chunk) = parse_die_chunk(stream) {
            dice.extend(chunk);
            let cp_sep = stream.checkpoint();
            if stream.match_exact_token(&Token::Comma) {
                let _ = stream.match_word("and");
                continue;
            }
            if stream.match_word("and") {
                if let Some(more) = parse_die_chunk(stream) {
                    dice.extend(more);
                    continue;
                }
                stream.restore(cp_sep);
            }
            break;
        }
        if !dice.is_empty() {
            let mut modifier = 0i32;
            let mut ignore_lowest = false;
            let mut store_on_source = false;
            loop {
                let cp_tail = stream.checkpoint();
                let _ = stream.match_exact_token(&Token::Comma);
                if stream.match_word("and") {
                    if stream.match_word("add")
                        && let Some(amt) = stream.next().and_then(|t| t.token.as_amount())
                        && let Ok(n) = i32::try_from(amt)
                    {
                        modifier += n;
                        continue;
                    }
                    stream.restore(cp_tail);
                    let _ = stream.match_exact_token(&Token::Comma);
                    let _ = stream.match_word("and");
                    if stream.match_word("subtract")
                        && let Some(amt) = stream.next().and_then(|t| t.token.as_amount())
                        && let Ok(n) = i32::try_from(amt)
                    {
                        modifier -= n;
                        continue;
                    }
                    stream.restore(cp_tail);
                    let _ = stream.match_exact_token(&Token::Comma);
                    let _ = stream.match_word("and");
                    if stream.match_word("ignore")
                        && stream.match_word("the")
                        && stream.match_word("lowest")
                        && stream.match_word("roll")
                    {
                        ignore_lowest = true;
                        continue;
                    }
                    stream.restore(cp_tail);
                    let _ = stream.match_exact_token(&Token::Comma);
                    let _ = stream.match_word("and");
                    if stream.match_word("store")
                        && (stream.match_word("those") || stream.match_word("the"))
                        && stream.match_word("results")
                        && stream.match_word("on")
                        && (stream.match_exact_token(&Token::SelfRef) || stream.match_word("it"))
                    {
                        store_on_source = true;
                        continue;
                    }
                }
                stream.restore(cp_tail);
                break;
            }
            return Ok(VerbAst::RollDie {
                player: subject,
                dice,
                modifier,
                ignore_lowest,
                on_doubles: Vec::new(),
                store_on_source,
            });
        }
        stream.restore(cp);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }

    if stream.match_word("reroll") {
        let any_number =
            stream.match_word("any") && stream.match_word("number") && stream.match_word("of");
        if !any_number {
            let _ = stream.match_word("all");
        }
        let _ = stream.match_word("the");
        if stream.match_word("stored")
            && stream.match_word("results")
            && stream.match_word("on")
            && (stream.match_exact_token(&Token::SelfRef) || stream.match_word("this"))
        {
            return Ok(VerbAst::RerollStoredDice { any_number });
        }
        stream.restore(cp);
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }
    // "Change the target of target spell" and "Choose new targets for target spell" (rule 115.7)
    {
        let cp_retarget = stream.checkpoint();
        if stream.match_word("change") {
            use mtg_ir::effect::RetargetLimit;
            let limit = if stream.match_word("the")
                && (stream.match_word("target") || stream.match_word("targets"))
            {
                Some(RetargetLimit::All)
            } else if stream.match_word("a") && stream.match_word("target") {
                Some(RetargetLimit::One)
            } else if stream.match_word("any") && stream.match_word("targets") {
                Some(RetargetLimit::Any)
            } else {
                None
            };
            if let Some(limit) = limit
                && stream.match_word("of")
            {
                let target = parse_noun_phrase(stream)?;
                return Ok(VerbAst::Retarget {
                    target,
                    must_change: true,
                    limit,
                });
            }
        }
        stream.restore(cp_retarget);
        if stream.match_word("choose")
            && stream.match_word("new")
            && stream.match_word("targets")
            && stream.match_word("for")
        {
            let target = parse_noun_phrase(stream)?;
            return Ok(VerbAst::Retarget {
                target,
                must_change: false,
                limit: mtg_ir::effect::RetargetLimit::All,
            });
        }
        stream.restore(cp_retarget);
    }

    if stream.match_word("counter") {
        // "counter all other spells"
        let cp_all = stream.checkpoint();
        if stream.match_word("all") {
            let except_source = stream.match_word("other");
            if stream.match_word("spells") {
                return Ok(VerbAst::CounterAllSpells { except_source });
            }
        }
        stream.restore(cp_all);
        let target = parse_noun_phrase(stream)?;
        return Ok(VerbAst::CounterSpell { target });
    }

    // "switch each creature's power and toughness until end of turn"
    if stream.match_word("switch") {
        let determiner = if stream.match_word("each") {
            DeterminerAst::Each
        } else if stream.match_word("target") {
            DeterminerAst::Target
        } else {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        };
        if !(stream.match_word("creature's")
            && stream.match_word("power")
            && stream.match_word("and")
            && stream.match_word("toughness")
            && stream.match_word("until")
            && stream.match_word("end")
            && stream.match_word("of")
            && stream.match_word("turn"))
        {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        return Ok(VerbAst::SwitchPt {
            target: NounPhraseAst {
                determiner: Some(determiner),
                adjectives: Vec::new(),
                head: HeadNounAst::Creature,
                qualifiers: Vec::new(),
            },
        });
    }

    if stream.match_word("cast") {
        let cp_cast = stream.checkpoint();
        if stream.match_word("a") && stream.match_word("copy") && stream.match_word("of") {
            let target = if stream.match_word("it") {
                NounPhraseAst {
                    determiner: None,
                    adjectives: Vec::new(),
                    head: HeadNounAst::It,
                    qualifiers: Vec::new(),
                }
            } else {
                parse_noun_phrase(stream)?
            };
            let _ = match_in_your_graveyard(stream);
            let transformed = stream.match_word("transformed");
            let without_paying = match_without_paying(stream);
            return Ok(VerbAst::CastCopy {
                target,
                without_paying,
                transformed,
            });
        }
        stream.restore(cp_cast);
        if stream.match_word("copies") && stream.match_word("of") {
            let target = if stream.match_word("it") {
                NounPhraseAst {
                    determiner: None,
                    adjectives: Vec::new(),
                    head: HeadNounAst::It,
                    qualifiers: Vec::new(),
                }
            } else {
                parse_noun_phrase(stream)?
            };
            let _ = match_in_your_graveyard(stream);
            let transformed = stream.match_word("transformed");
            let without_paying = match_without_paying(stream);
            return Ok(VerbAst::CastCopy {
                target,
                without_paying,
                transformed,
            });
        }
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }

    if stream.match_word("copy") {
        let target = parse_noun_phrase(stream)?;
        let cp_each = stream.checkpoint();
        if stream.match_word("for") && stream.match_word("each") {
            let candidates = parse_noun_phrase(stream)?;
            // "that the spell could target"
            let _ = stream.match_word("that");
            let _ = stream.match_word("the") || stream.match_word("that");
            if (stream.match_word("spell") || stream.match_word("ability"))
                && stream.match_word("could")
                && stream.match_word("target")
            {
                let _ = stream.match_exact_token(&Token::Period);
                // A sentence that says each copy gets its own target.
                if stream.match_word("each") {
                    skip_sentence(stream);
                }
                return Ok(VerbAst::CopyForEachCouldTarget { target, candidates });
            }
            stream.restore(cp_each);
        }
        let cp_new = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Period);
        if stream.match_word("the") && stream.match_word("copy") && stream.match_word("targets") {
            let new_target = parse_noun_phrase(stream)?;
            return Ok(VerbAst::CopyWithTarget { target, new_target });
        }
        stream.restore(cp_new);
        let mut choose_new_targets = false;
        let cp_targets = stream.checkpoint();
        let _ = stream.match_exact_token(&Token::Period);
        if (stream.match_word("you")
            || (stream.match_word("its") && stream.match_word("controller")))
            && stream.match_word("may")
            && stream.match_word("choose")
            && stream.match_word("new")
            && (stream.match_word("targets") || stream.match_word("target"))
        {
            choose_new_targets = true;
            if stream.match_word("for") {
                let _ = stream.match_word("the") || stream.match_word("that");
                let _ = stream.match_word("copy");
            }
        } else {
            stream.restore(cp_targets);
        }
        let _ = stream.match_exact_token(&Token::Period);
        if matches!(target.head, HeadNounAst::Ability) {
            return Ok(VerbAst::CopyAbility {
                target,
                choose_new_targets,
            });
        } else {
            return Ok(VerbAst::CopySpell {
                target,
                choose_new_targets,
            });
        }
    }

    if stream.match_word("draw") || stream.match_word("draws") {
        let _ = stream.match_word("cards") || stream.match_word("card");
        let count = parse_value(stream)?;
        let _ = stream.match_word("cards") || stream.match_word("card");
        // "Draw a card and reveal it. If it isn't a land card, discard it." (rule 614.11b)
        let cp_reveal = stream.checkpoint();
        if stream.match_word("and")
            && stream.match_word("reveal")
            && stream.match_word("it")
            && stream.match_exact_token(&Token::Period)
            && stream.match_word("if")
            && stream.match_word("it")
            && (stream.match_word("isn't") || stream.match_word("isnt"))
            && stream.match_word("a")
            && stream.match_word("land")
            && stream.match_word("card")
            && stream.match_exact_token(&Token::Comma)
            && stream.match_word("discard")
            && stream.match_word("it")
        {
            return Ok(VerbAst::DrawRevealDiscardUnlessLand { player: subject });
        }
        stream.restore(cp_reveal);
        return Ok(VerbAst::Draw {
            player: subject,
            count,
        });
    }

    if stream.match_word("gain") || stream.match_word("gains") {
        if stream.match_word("control") {
            // Only the controller of the effect can gain control.
            if !matches!(subject, SubjectAst::You) {
                return Err(ParseError::Unparsed(
                    "Someone else gaining control not supported".to_string(),
                ));
            }
            let _ = stream.match_word("of");
            let target = parse_noun_phrase(stream)?;
            let cp_duration = stream.checkpoint();
            let ends_turn = stream.match_word("until")
                && stream.match_word("end")
                && stream.match_word("of")
                && stream.match_word("turn");
            let ends_combat = !ends_turn && {
                stream.restore(cp_duration);
                stream.match_word("until")
                    && stream.match_word("end")
                    && stream.match_word("of")
                    && stream.match_word("combat")
            };
            let duration = if ends_turn {
                DurationAst::UntilEndOfTurn
            } else if ends_combat {
                DurationAst::UntilEndOfCombat
            } else if stream.match_word("for")
                && stream.match_word("as")
                && stream.match_word("long")
                && stream.match_word("as")
            {
                let _ = stream.match_word("you") && stream.match_word("control");
                let _ = stream.match_exact_token(&Token::SelfRef);
                DurationAst::WhileSourceOnBattlefield
            } else {
                DurationAst::Indefinite
            };
            return Ok(VerbAst::GainControl { target, duration });
        }
        let _ = stream.match_word("life");
        let amount = parse_value(stream)?;
        let _ = stream.match_word("life");
        return Ok(VerbAst::GainLife {
            player: subject,
            amount,
        });
    }

    // "reveal a <card> you own from outside the game and put it into your hand" (rule 108.3b)
    {
        let cp_reveal = stream.checkpoint();
        if stream.match_word("reveal")
            && let Ok(card) = parse_noun_phrase(stream)
            && {
                // The noun phrase may have read "you" as the start of a qualifier.
                let _ = stream.match_word("you");
                stream.match_word("own")
            }
            && stream.match_word("from")
            && stream.match_word("outside")
            && stream.match_word("the")
            && stream.match_word("game")
            && stream.match_word("and")
            && stream.match_word("put")
            && stream.match_word("it")
            && stream.match_word("into")
            && stream.match_word("your")
            && stream.match_word("hand")
        {
            return Ok(VerbAst::TakeFromOutsideGame {
                player: subject,
                card,
            });
        }
        stream.restore(cp_reveal);
    }

    // "reveal <target>" (rule 708.12: optionally followed by ". If it's a <type> card, [you may] turn it face up.")
    {
        let cp_reveal_target = stream.checkpoint();
        if stream.match_word("reveal")
            && let Ok(target) = parse_noun_phrase(stream)
        {
            return Ok(VerbAst::RevealFaceDown {
                target,
                if_type: None,
                optional: false,
            });
        }
        stream.restore(cp_reveal_target);
    }

    // "put the top [N] card[s] of your library into your hand" (rule 121.5)
    let cp_put_top = stream.checkpoint();
    if (stream.match_word("put") || stream.match_word("puts")) && stream.match_word("the") {
        if stream.match_word("top") {
            let count = if stream.match_word("card") {
                ValueAst::Fixed(1)
            } else {
                let n = parse_value(stream)?;
                if !stream.match_word("cards") {
                    return Err(ParseError::Unparsed(stream.remaining_span()));
                }
                n
            };
            if stream.match_word("of")
                && stream.match_word("your")
                && stream.match_word("library")
                && stream.match_word("into")
                && stream.match_word("your")
                && stream.match_word("hand")
            {
                return Ok(VerbAst::PutTopIntoHand {
                    player: subject,
                    count,
                });
            }
        }
    }
    stream.restore(cp_put_top);

    if stream.match_word("mill") || stream.match_word("mills") {
        let count = parse_value(stream)?;
        if !(stream.match_word("cards") || stream.match_word("card")) {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        return Ok(VerbAst::Mill {
            player: subject,
            count,
        });
    }

    if let Some(change) = crate::grammar::effect::turn_structure::parse_turn_structure(stream) {
        return Ok(VerbAst::TurnStructure { change });
    }

    if stream.match_word("discard") || stream.match_word("discards") {
        if let Some(verb) =
            crate::grammar::effect::library::parse_discard_hand(stream, subject.clone())
        {
            return Ok(verb);
        }
        let count = parse_value(stream)?;
        if !(stream.match_word("cards") || stream.match_word("card")) {
            return Err(ParseError::Unparsed(stream.remaining_span()));
        }
        return Ok(VerbAst::Discard {
            player: subject,
            count,
        });
    }

    if stream.match_word("return") {
        if let Some(verb) = crate::grammar::effect::exile_link::parse_return_exiled_with(stream) {
            return Ok(verb);
        }
        let target = parse_noun_phrase(stream)?;
        let any_graveyard = {
            let cp_gy = stream.checkpoint();
            let any = stream.match_word("from") && stream.match_word("a");
            stream.restore(cp_gy);
            any
        };
        let from = if stream.match_word("from") {
            if (stream.match_word("your") || stream.match_word("a"))
                && stream.match_word("graveyard")
                && stream.match_word("to")
            {
                Some(mtg_ir::zone::ZoneKind::Graveyard)
            } else if stream.match_word("exile") && stream.match_word("to") {
                Some(mtg_ir::zone::ZoneKind::Exile)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(from) = from {
            let to = if stream.match_word("the") && stream.match_word("battlefield") {
                // "under your control" is what an entering permanent has anyway (rule 110.2).
                let _ = stream.match_word("under")
                    && stream.match_word("your")
                    && stream.match_word("control");
                Some(mtg_ir::zone::ZoneKind::Battlefield)
            } else if stream.match_word("your") && stream.match_word("hand") {
                Some(mtg_ir::zone::ZoneKind::Hand)
            } else {
                None
            };
            if let Some(to) = to {
                let transformed = stream.match_word("transformed");
                let mut attach_to = None;
                let mut combat = None;
                if to == mtg_ir::zone::ZoneKind::Battlefield {
                    combat = crate::grammar::effect::combat_entry::parse_combat_entry(stream);
                    let cp_att = stream.checkpoint();
                    let _ = stream.match_exact_token(&Token::Comma);
                    if stream.match_word("attached") && stream.match_word("to") {
                        attach_to = Some(parse_noun_phrase(stream)?);
                    } else {
                        stream.restore(cp_att);
                    }
                }
                return Ok(VerbAst::ReturnFromGraveyard {
                    target,
                    from,
                    to,
                    any_graveyard,
                    attach_to,
                    combat,
                    transformed,
                });
            }
        }
        if match_to_owners_hand(stream) {
            return Ok(VerbAst::ReturnToHand { target });
        }
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }

    if stream.match_word("lose") || stream.match_word("loses") {
        let _ = stream.match_word("life");
        let amount = parse_value(stream)?;
        let _ = stream.match_word("life");
        return Ok(VerbAst::LoseLife {
            player: subject,
            amount,
        });
    }

    if stream.match_word("deals") || stream.match_word("deal") {
        let _ = stream.match_word("damage");
        let amount = parse_value(stream)?;
        let _ = stream.match_word("damage");
        let cp = stream.checkpoint();
        if stream.match_word("divided")
            && stream.match_word("as")
            && stream.match_word("you")
            && stream.match_word("choose")
            && stream.match_word("among")
        {
            let target = parse_noun_phrase(stream)?;
            return Ok(VerbAst::DealDamageDivided {
                source: subject,
                amount,
                target,
            });
        }
        stream.restore(cp);
        let _ = stream.match_word("to");
        let target = parse_damage_recipient(stream)?;
        return Ok(VerbAst::DealDamage {
            source: subject,
            amount,
            target,
        });
    }

    let cp_note = stream.checkpoint();
    if stream.match_word("note")
        && stream.match_word("the")
        && stream.match_word("name")
        && stream.match_word("of")
    {
        let target = parse_noun_phrase(stream)?;
        let _ = match_in_your_graveyard(stream);
        return Ok(VerbAst::NoteCardName { target });
    }
    stream.restore(cp_note);

    if stream.match_word("create") || stream.match_word("creates") {
        if let Some(verb) = parse_noted_copy(stream) {
            return Ok(verb);
        }
        return parse_create_token(stream, subject);
    }

    // "The next time a [red] source of your choice would deal damage to you this turn, prevent
    // that damage." (rule 609.7)
    let cp_next_time = stream.checkpoint();
    if stream.match_word("the") && stream.match_word("next") && stream.match_word("time") {
        if let Some((source_filter, target)) = parse_chosen_source_clause(stream, false)
            && stream.match_exact_token(&Token::Comma)
            && stream.match_word("prevent")
            && {
                let _ = stream.match_word("all") && stream.match_word("of");
                true
            }
            && stream.match_word("that")
            && stream.match_word("damage")
        {
            return Ok(VerbAst::PreventFromChosenSource {
                source_filter,
                target,
                amount: None,
            });
        }
        stream.restore(cp_next_time);
    }

    // "Note the number of <noun phrase>." (rule 607.2e)
    if stream.match_word("note") {
        let value = crate::grammar::object_phrase::parse_value_expression(stream)?;
        return Ok(VerbAst::NoteAmount { value });
    }

    // "Choose a color." (rule 607.1c)
    if (stream.match_word("choose") || stream.match_word("chooses"))
        && stream.match_word("a")
        && stream.match_word("color")
    {
        return Ok(VerbAst::ChooseColor);
    }

    if stream.match_word("put") || stream.match_word("puts") {
        let cp = stream.checkpoint();
        if let Ok(verb) = crate::grammar::effect::library::parse_put_in_library(stream) {
            return Ok(verb);
        }
        stream.restore(cp);
        let cp_exile_gy = stream.checkpoint();
        if (stream.match_word("a") || stream.match_word("one"))
            && stream.match_word("card")
            && let Some(owner) = if stream.match_word("an") && stream.match_word("opponent") {
                Some(mtg_ir::trigger::PlayerFilter::Opponent)
            } else if stream.match_word("a") && stream.match_word("player") {
                Some(mtg_ir::trigger::PlayerFilter::Any)
            } else if stream.match_word("you") {
                Some(mtg_ir::trigger::PlayerFilter::You)
            } else {
                None
            }
            && (stream.match_word("owns") || stream.match_word("own"))
            && stream.match_word("from")
            && stream.match_word("exile")
            && stream.match_word("into")
            && ((stream.match_word("that") && stream.match_word("player's"))
                || (stream.match_word("its") && stream.match_word("owner's"))
                || stream.match_word("your"))
            && stream.match_word("graveyard")
        {
            return Ok(VerbAst::PutExiledToGraveyard { owner });
        }
        stream.restore(cp_exile_gy);
        let cp_top = stream.checkpoint();
        if stream.match_word("the")
            && stream.match_word("top")
            && stream.match_word("card")
            && stream.match_word("of")
            && stream.match_word("your")
            && stream.match_word("library")
            && stream.match_word("onto")
            && stream.match_word("the")
            && stream.match_word("battlefield")
        {
            return Ok(VerbAst::PutTopOntoBattlefield { player: subject });
        }
        stream.restore(cp_top);
        if let Ok(target) = parse_noun_phrase(stream)
            && stream.match_word("on")
            && stream.match_word("top")
            && stream.match_word("of")
            && stream.match_word("its")
            && stream.match_word("owner's")
            && stream.match_word("library")
        {
            return Ok(VerbAst::PutOnTopOfLibrary { target });
        }
        stream.restore(cp_top);
        return parse_put_counters(stream);
    }

    if stream.match_word("remove") || stream.match_word("removes") {
        return parse_remove_counters(stream);
    }

    if stream.match_word("move") || stream.match_word("moves") {
        return parse_move_counters(stream);
    }

    if stream.match_word("add") || stream.match_word("adds") {
        return parse_add_mana(stream, subject);
    }

    if stream.match_word("tap") || stream.match_word("taps") {
        let target = parse_noun_phrase(stream)?;
        return Ok(VerbAst::Tap { target });
    }

    if stream.match_word("untap") || stream.match_word("untaps") {
        let target = parse_noun_phrase(stream)?;
        return Ok(VerbAst::Untap { target });
    }

    if stream.match_word("sacrifice") || stream.match_word("sacrifices") {
        let target = parse_noun_phrase(stream)?;
        return Ok(VerbAst::Sacrifice {
            player: subject,
            target,
        });
    }

    if stream.match_word("prevent") || stream.match_word("prevents") {
        let cp_prev = stream.checkpoint();
        if stream.match_word("all") && stream.match_word("damage") {
            let _ = (stream.match_word("that")
                && stream.match_word("would")
                && stream.match_word("be")
                && stream.match_word("dealt"))
                || stream.match_word("dealt");
            let _ = stream.match_word("this") && stream.match_word("turn");
            if stream.match_word("by") {
                let target = parse_noun_phrase(stream)?;
                let _ = stream.match_word("this") && stream.match_word("turn");
                return Ok(VerbAst::PreventAllDamageFrom {
                    target,
                    duration: DurationAst::UntilEndOfTurn,
                });
            }
            stream.restore(cp_prev);
        } else {
            stream.restore(cp_prev);
        }
        if stream.match_word("all") && stream.match_word("combat") && stream.match_word("damage") {
            let _ = (stream.match_word("that")
                && stream.match_word("would")
                && stream.match_word("be")
                && stream.match_word("dealt"))
                || stream.match_word("dealt");
            let _ = stream.match_word("this") && stream.match_word("turn");
            return Ok(VerbAst::CreateReplacement {
                replacement: ReplacementEffectAst {
                    is_self: false,
                    condition: None,
                    kind: ReplacementKindAst::Damage {
                        source_filter: None,
                        target_filter: None,
                        is_combat: Some(true),
                        modification: DamageModificationAst::PreventAll,
                    },
                },
                duration: DurationAst::UntilEndOfTurn,
            });
        }
        if stream.match_word("the") && stream.match_word("next") {
            let val = parse_value(stream)?;
            let _ = stream.match_word("damage");
            // "... that a source of your choice would deal to you this turn" (rule 609.7a)
            let cp_chosen = stream.checkpoint();
            if stream.match_word("that")
                && let Some((source_filter, target)) = parse_chosen_source_clause(stream, true)
            {
                return Ok(VerbAst::PreventFromChosenSource {
                    source_filter,
                    target,
                    amount: Some(val),
                });
            }
            stream.restore(cp_chosen);
            let _ = (stream.match_word("that")
                && stream.match_word("would")
                && stream.match_word("be")
                && stream.match_word("dealt"))
                || stream.match_word("dealt");
            if stream.match_word("to") {
                let target_filter = if stream.match_word("you") {
                    DamageTargetFilterAst::Player(SubjectAst::You)
                } else {
                    let tgt = parse_noun_phrase(stream)?;
                    if matches!(
                        tgt.determiner,
                        Some(
                            DeterminerAst::Target
                                | DeterminerAst::AnotherTarget
                                | DeterminerAst::UpToTarget(_)
                                | DeterminerAst::NTarget(_)
                        )
                    ) || tgt.head == HeadNounAst::AnyTarget
                    {
                        // The shield would apply to every matching creature, not the chosen one.
                        return Err(ParseError::Unparsed(
                            "Damage prevention for a chosen target not supported".to_string(),
                        ));
                    }
                    DamageTargetFilterAst::Creature(Some(tgt))
                };
                if !(stream.match_word("this") && stream.match_word("turn")) {
                    return Err(ParseError::Unparsed(stream.remaining_span()));
                }
                return Ok(VerbAst::CreateReplacement {
                    replacement: ReplacementEffectAst {
                        is_self: false,
                        condition: None,
                        kind: ReplacementKindAst::Damage {
                            source_filter: None,
                            target_filter: Some(target_filter),
                            is_combat: None,
                            modification: DamageModificationAst::PreventNext(val),
                        },
                    },
                    duration: DurationAst::UntilEndOfTurn,
                });
            }
        }
    }

    // "Activated abilities of <permanents> cost {N} less to activate this turn."
    if !has_explicit_subject {
        stream.restore(cp);
        if let Some((target, modification)) =
            crate::grammar::static_ability::parse_activation_cost_effect(stream)
        {
            return Ok(VerbAst::Restrict {
                target,
                modifications: vec![modification],
                duration: DurationAst::UntilEndOfTurn,
            });
        }
    }

    // "<noun phrase> is a <type> in addition to its other types" (rule 611.2e)
    if !has_explicit_subject {
        stream.restore(cp);
        if let Ok(np) = parse_noun_phrase(stream)
            && (stream.match_word("is") || stream.match_word("it's"))
            && let Ok(Some(modifications)) =
                crate::grammar::static_ability::parse_type_change(stream)
        {
            return Ok(VerbAst::BecomeTypes {
                target: np,
                modifications,
            });
        }
    }

    // Check for pump & keyword grant: "<noun phrase> get(s) <P/T> and/or gain(s) <keywords> until end of turn"
    if !has_explicit_subject {
        stream.restore(cp);
        if let Ok(np) = parse_noun_phrase(stream) {
            // "<noun phrase> becomes named <Name> [until end of turn]" (rule 612.8)
            if stream.match_word("becomes") && stream.match_word("named") {
                let mut words: Vec<String> = Vec::new();
                while let Some(Token::Word(w)) = stream.peek_token().cloned() {
                    if w == "until" {
                        break;
                    }
                    stream.next();
                    let mut c = w.chars();
                    words.push(
                        c.next()
                            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                            .unwrap_or_default(),
                    );
                }
                let until_end_of_turn = stream.match_word("until")
                    && stream.match_word("end")
                    && stream.match_word("of")
                    && stream.match_word("turn");
                if !words.is_empty() {
                    return Ok(VerbAst::SetName {
                        target: np,
                        name: words.join(" "),
                        until_end_of_turn,
                    });
                }
            }
            stream.restore(cp);
            if let Ok(np) = parse_noun_phrase(stream)
                && (stream.peek_word() == Some("get")
                    || stream.peek_word() == Some("gets")
                    || stream.peek_word() == Some("gain")
                    || stream.peek_word() == Some("gains"))
            {
                return parse_pump_and_keywords(stream, np, cp);
            }
            stream.restore(cp);
            let np = parse_noun_phrase(stream)?;
            if stream.peek_word() == Some("get")
                || stream.peek_word() == Some("gets")
                || stream.peek_word() == Some("gain")
                || stream.peek_word() == Some("gains")
            {
                return parse_pump_and_keywords(stream, np, cp);
            }
            // "target creature loses all abilities until end of turn" and "loses <keyword>
            // until end of turn" (rule 113.10)
            let cp_lose = stream.checkpoint();
            if stream.match_word("loses") || stream.match_word("lose") {
                let cp_what = stream.checkpoint();
                let lost = if stream.match_word("all") && stream.match_word("abilities") {
                    Some(ContinuousModificationAst::LoseAllAbilities)
                } else {
                    stream.restore(cp_what);
                    crate::grammar::effect::pump::try_parse_next_keyword(stream)
                        .map(ContinuousModificationAst::RemoveKeyword)
                };
                if let Some(modification) = lost
                    && stream.match_word("until")
                    && stream.match_word("end")
                    && stream.match_word("of")
                    && stream.match_word("turn")
                {
                    return Ok(VerbAst::Restrict {
                        target: np,
                        modifications: vec![modification],
                        duration: DurationAst::UntilEndOfTurn,
                    });
                }
            }
            stream.restore(cp_lose);
            // "target creature becomes red until end of turn" (rule 105.3)
            if let Some(modifications) = parse_color_change(stream) {
                return Ok(VerbAst::Restrict {
                    target: np,
                    modifications,
                    duration: DurationAst::UntilEndOfTurn,
                });
            }
            // "target creature has base power and toughness 5/5 until end of turn" (rules 208.4 and
            // 613.4b)
            if let Some(modifications) = parse_base_pt_change(stream) {
                return Ok(VerbAst::Restrict {
                    target: np,
                    modifications,
                    duration: DurationAst::UntilEndOfTurn,
                });
            }
            // "creatures can't be blocked this turn"
            if let Some((modifications, duration)) = parse_turn_restriction(stream) {
                return Ok(VerbAst::Restrict {
                    target: np,
                    modifications,
                    duration,
                });
            }
            // "<noun phrase> becomes an attacking creature"
            if let Some(entry) =
                crate::grammar::effect::combat_entry::parse_becomes_attacking(stream)
            {
                return Ok(VerbAst::EnterCombat { target: np, entry });
            }
            // "<noun phrase> becomes <type change> until end of turn"
            let cp_become = stream.checkpoint();
            if (stream.match_word("becomes") || stream.match_word("become"))
                && let Some(modifications) =
                    crate::grammar::static_ability::parse_type_change(stream)?
                && ((stream.match_word("until")
                    && stream.match_word("end")
                    && stream.match_word("of")
                    && stream.match_word("turn"))
                    || (stream.match_word("this") && stream.match_word("turn")))
            {
                return Ok(VerbAst::Restrict {
                    target: np,
                    modifications,
                    duration: DurationAst::UntilEndOfTurn,
                });
            }
            stream.restore(cp_become);
        }
    }

    stream.restore(cp);
    Err(ParseError::Unparsed(stream.remaining_span()))
}

/// Who or what takes damage: "you", "that player", "its controller", or a noun phrase.
pub(crate) fn parse_damage_recipient(
    stream: &mut TokenStream,
) -> Result<NounPhraseAst, ParseError> {
    let head = |head: HeadNounAst| NounPhraseAst {
        determiner: None,
        adjectives: Vec::new(),
        head,
        qualifiers: Vec::new(),
    };
    let cp = stream.checkpoint();
    if stream.match_word("you") && !matches!(stream.peek_word(), Some("control" | "cast")) {
        return Ok(head(HeadNounAst::You));
    }
    stream.restore(cp);
    if stream.match_word("that") && stream.match_word("player") {
        return Ok(head(HeadNounAst::ThatPlayer));
    }
    stream.restore(cp);
    let _ = stream.match_word("the");
    if stream.match_word("defending") && stream.match_word("player") {
        return Ok(head(HeadNounAst::DefendingPlayer));
    }
    stream.restore(cp);
    if (stream.match_word("its")
        || (stream.match_word("that")
            && (stream.match_word("creature's")
                || stream.match_word("permanent's")
                || stream.match_word("spell's"))))
        && stream.match_word("controller")
    {
        return Ok(head(HeadNounAst::ItsController));
    }
    stream.restore(cp);
    parse_noun_phrase(stream)
}

/// Reads "can't be blocked this turn", "can't block this turn" and "can't attack this turn".
pub(crate) fn parse_turn_restriction(
    stream: &mut TokenStream,
) -> Option<(Vec<ContinuousModificationAst>, DurationAst)> {
    let cp = stream.checkpoint();
    if stream.match_word("can't") || stream.match_word("cannot") {
        let modification = if stream.match_word("be") && stream.match_word("blocked") {
            Some(ContinuousModificationAst::CantBeBlocked)
        } else if stream.match_word("block") {
            Some(ContinuousModificationAst::CantBlock)
        } else if stream.match_word("attack") {
            Some(ContinuousModificationAst::CantAttack)
        } else {
            None
        };
        if let Some(modification) = modification {
            let cp_dur = stream.checkpoint();
            if (stream.match_word("this") && stream.match_word("turn"))
                || (stream.match_word("until")
                    && stream.match_word("end")
                    && stream.match_word("of")
                    && stream.match_word("turn"))
            {
                return Some((vec![modification], DurationAst::UntilEndOfTurn));
            }
            stream.restore(cp_dur);
            let cp_next = stream.checkpoint();
            if stream.match_word("until")
                && stream.match_word("your")
                && stream.match_word("next")
                && stream.match_word("turn")
            {
                return Some((vec![modification], DurationAst::UntilYourNextTurn));
            }
            stream.restore(cp_next);
        }
    }
    stream.restore(cp);
    None
}

pub(crate) fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

/// Reads "a [red] source of your choice would deal [damage] to you [this turn]" (rule 609.7a).
/// It gives the properties the source must have and who the damage goes to. `amount_named` is
/// true when the amount was named before, so that the clause says "deal" and not "deal damage".
fn parse_chosen_source_clause(
    stream: &mut TokenStream,
    amount_named: bool,
) -> Option<(Option<mtg_ir::Filter>, mtg_ir::trigger::DamageTargetFilter)> {
    let cp = stream.checkpoint();
    if !stream.match_word("a") {
        return None;
    }
    let mut parts = Vec::new();
    while let Some(word) = stream.peek_word().map(str::to_string) {
        if let Some(color) = crate::registry::colors::parse_color(&word) {
            parts.push(mtg_ir::Filter::Color(color));
        } else if word == "creature" {
            parts.push(mtg_ir::Filter::HasType(mtg_ir::CardType::Creature));
        } else {
            break;
        }
        stream.next();
    }
    let ok = stream.match_word("source")
        && stream.match_word("of")
        && stream.match_word("your")
        && stream.match_word("choice")
        && stream.match_word("would")
        && stream.match_word("deal")
        && (amount_named || stream.match_word("damage"))
        && stream.match_word("to")
        && stream.match_word("you");
    if !ok {
        stream.restore(cp);
        return None;
    }
    let _ = stream.match_word("this") && stream.match_word("turn");
    let filter = match parts.len() {
        0 => None,
        1 => parts.pop(),
        _ => Some(mtg_ir::Filter::And(parts)),
    };
    Some((
        filter,
        mtg_ir::trigger::DamageTargetFilter::Player(mtg_ir::trigger::PlayerFilter::You),
    ))
}
/// Parses one die group such as "a d20", "two six-sided dice", "a 20-sided die", or "two d6s".
fn parse_die_chunk(stream: &mut TokenStream) -> Option<Vec<u32>> {
    let cp = stream.checkpoint();
    let count = if let Some(n) = stream.peek_token().and_then(|t| t.as_amount()) {
        stream.next();
        usize::try_from(n).ok()?
    } else {
        1
    };
    if count == 0 || count > 20 {
        stream.restore(cp);
        return None;
    }

    // Pattern 1: "d20" or "d6s"
    if let Some(w) = stream.peek_word() {
        let lower = w.to_lowercase();
        let trimmed = lower.strip_suffix('s').unwrap_or(&lower);
        if let Some(rest) = trimmed.strip_prefix('d')
            && let Ok(sides) = rest.parse::<u32>()
            && sides > 0
        {
            stream.next();
            return Some(vec![sides; count]);
        }
    }

    // Pattern 2: "<word>-sided die/dice" (e.g. "six-sided die")
    if let Some(w) = stream.peek_word() {
        let lower = w.to_lowercase();
        if let Some(num_word) = lower.strip_suffix("-sided")
            && let Some(n) = Token::Word(num_word.to_string()).as_amount()
            && let Ok(sides) = u32::try_from(n)
            && sides > 0
        {
            stream.next();
            if stream.match_word("die") || stream.match_word("dice") {
                return Some(vec![sides; count]);
            }
            stream.restore(cp);
            return None;
        }
    }

    // Pattern 3: "<Number> - sided die/dice" (e.g. "20-sided die")
    if let Some(Token::Number(n)) = stream.peek_token().cloned()
        && let Ok(sides) = u32::try_from(n)
        && sides > 0
    {
        stream.next();
        if stream.match_exact_token(&Token::Minus)
            && stream.match_word("sided")
            && (stream.match_word("die") || stream.match_word("dice"))
        {
            return Some(vec![sides; count]);
        }
    }

    stream.restore(cp);
    None
}

/// "without paying its mana cost" (or "their mana costs").
fn match_without_paying(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    if stream.match_word("without")
        && stream.match_word("paying")
        && (stream.match_word("its") || stream.match_word("their"))
        && stream.match_word("mana")
        && (stream.match_word("cost") || stream.match_word("costs"))
    {
        return true;
    }
    stream.restore(cp);
    if stream.match_word("for") && stream.match_word("free") {
        return true;
    }
    stream.restore(cp);
    false
}

/// Skips the rest of the sentence, up to its period.
fn skip_sentence(stream: &mut TokenStream) {
    while let Some(tok) = stream.peek_token() {
        if *tok == Token::Period {
            break;
        }
        stream.next();
    }
}

/// "in your graveyard" or "from your graveyard".
/// "[Create] a copy of the card with the noted name. You may cast the copy [without paying its
/// mana cost]." (rule 707.14). Leaves the stream alone when the text is anything else.
fn parse_noted_copy(stream: &mut TokenStream) -> Option<VerbAst> {
    let start = stream.checkpoint();
    let words =
        |stream: &mut TokenStream, text: &str| text.split(' ').all(|word| stream.match_word(word));
    if words(stream, "a copy of the card with the noted name")
        && stream.match_exact_token(&Token::Period)
        && words(stream, "you may cast the copy")
    {
        let without_paying = match_without_paying(stream);
        return Some(VerbAst::CastNotedCopy { without_paying });
    }
    stream.restore(start);
    None
}

fn match_in_your_graveyard(stream: &mut TokenStream) -> bool {
    let cp = stream.checkpoint();
    if (stream.match_word("in") || stream.match_word("from"))
        && stream.match_word("your")
        && stream.match_word("graveyard")
    {
        return true;
    }
    stream.restore(cp);
    false
}

/// "to its owner's hand", or "to their owners' hands" for several objects.
fn match_to_owners_hand(stream: &mut TokenStream) -> bool {
    let start = stream.checkpoint();
    let matched = stream.match_word("to")
        && if stream.match_word("its") {
            stream.match_word("owner's") && stream.match_word("hand")
        } else {
            stream.match_word("their")
                && (stream.match_word("owners'")
                    || (stream.match_word("owners")
                        && stream.match_exact_token(&Token::Symbol('\''))))
                && stream.match_word("hands")
        };
    if !matched {
        stream.restore(start);
    }
    matched
}

/// Reads "has base power and toughness 5/5 until end of turn" and "becomes 5/5 until end of turn"
/// (rules 208.4 and 613.4b).
fn parse_base_pt_change(stream: &mut TokenStream) -> Option<Vec<ContinuousModificationAst>> {
    let cp = stream.checkpoint();
    let lead = stream.match_word("becomes")
        || ((stream.match_word("has") || stream.match_word("have"))
            && stream.match_word("base")
            && stream.match_word("power")
            && stream.match_word("and")
            && stream.match_word("toughness"));
    if lead && let Some(crate::tokenize::Token::Pt(p, t)) = stream.peek_token().cloned() {
        stream.next();
        if stream.match_word("until")
            && stream.match_word("end")
            && stream.match_word("of")
            && stream.match_word("turn")
        {
            return Some(vec![ContinuousModificationAst::SetPt {
                power: ValueAst::Fixed(i64::from(p)),
                toughness: ValueAst::Fixed(i64::from(t)),
            }]);
        }
    }
    stream.restore(cp);
    None
}

/// Reads "becomes red until end of turn", "becomes red and blue in addition to its other colors
/// until end of turn" and "becomes colorless until end of turn" (rule 105.3).
fn parse_color_change(stream: &mut TokenStream) -> Option<Vec<ContinuousModificationAst>> {
    let cp = stream.checkpoint();
    if !(stream.match_word("becomes") || stream.match_word("become")) {
        return None;
    }
    let mut colors = Vec::new();
    let mut colorless = false;
    loop {
        let word = stream.peek_word().map(str::to_lowercase);
        match word.as_deref() {
            Some("colorless") => {
                colorless = true;
                stream.next();
            }
            Some("and") => {
                stream.next();
            }
            Some(w) => match crate::registry::parse_color(w) {
                Some(c) => {
                    colors.push(c);
                    stream.next();
                }
                None => break,
            },
            None => break,
        }
    }
    if colors.is_empty() && !colorless {
        stream.restore(cp);
        return None;
    }
    let additive = stream.match_word("in")
        && stream.match_word("addition")
        && stream.match_word("to")
        && (stream.match_word("its") || stream.match_word("their"))
        && stream.match_word("other")
        && stream.match_word("colors");
    if !(stream.match_word("until")
        && stream.match_word("end")
        && stream.match_word("of")
        && stream.match_word("turn"))
    {
        stream.restore(cp);
        return None;
    }
    if additive {
        return Some(
            colors
                .into_iter()
                .map(ContinuousModificationAst::AddColor)
                .collect(),
        );
    }
    Some(vec![ContinuousModificationAst::SetColors(colors)])
}

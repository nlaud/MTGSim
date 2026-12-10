//! Parser for the add-mana verb family.

use crate::ast::*;
use crate::error::ParseError;
use crate::grammar::object_phrase::parse_value;
use crate::grammar::stream::TokenStream;
use crate::tokenize::Token;
use mtg_ir::mana::ManaColor;
use mtg_ir::mana_production::ChoiceMode;

pub(crate) fn any_color_options() -> Vec<ManaColor> {
    vec![
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ]
}

/// Reads mana color symbols joined by "or", "and/or", "and" and commas: "{R} or {G}".
pub(crate) fn parse_symbol_options(stream: &mut TokenStream) -> Vec<ManaColor> {
    let mut options: Vec<ManaColor> = Vec::new();
    loop {
        let Some(Token::Mana(cost)) = stream.peek_token() else {
            break;
        };
        // Only a single symbol names one color to choose; "{W}{B}" is two mana.
        if cost.mana_value() != 1 || !cost.hybrid.is_empty() {
            break;
        }
        for col in cost.colors() {
            if let Some(mc) = col.to_mana_color()
                && !options.contains(&mc)
            {
                options.push(mc);
            }
        }
        stream.next();
        let cp = stream.checkpoint();
        let comma = stream.match_exact_token(&Token::Comma);
        let and = stream.match_word("and") || stream.match_word("and/or");
        let or = stream.match_word("or");
        let joined = comma || and || or;
        if !joined || !matches!(stream.peek_token(), Some(Token::Mana(_))) {
            stream.restore(cp);
            break;
        }
    }
    options
}

/// Parses what follows "Add": one general mana production.
///
/// - concrete symbols: "{B}{B}{B}"
/// - a choice of symbols: "{R} or {G}"
/// - "one mana of any color", "three mana of any one color"
/// - "two mana in any combination of colors", "... of {R} and/or {G}"
pub(crate) fn parse_add_mana(
    stream: &mut TokenStream,
    player: SubjectAst,
) -> Result<VerbAst, ParseError> {
    if let Some(Token::Mana(cost)) = stream.peek_token() {
        let cost = cost.clone();
        let cp = stream.checkpoint();
        let options = parse_symbol_options(stream);
        if options.len() > 1 {
            return Ok(VerbAst::AddMana {
                player,
                production: ManaProductionAst::Flexible {
                    amount: ValueAst::Fixed(1),
                    options,
                    mode: ChoiceMode::AnyCombination,
                },
            });
        }
        stream.restore(cp);
        stream.next();
        return Ok(VerbAst::AddMana {
            player,
            production: ManaProductionAst::Fixed(cost),
        });
    }

    let amount = parse_value(stream)?;
    let _ = stream.match_word("mana");

    let cp_chosen = stream.checkpoint();
    if stream.match_word("of")
        && stream.match_word("the")
        && stream.match_word("chosen")
        && stream.match_word("color")
    {
        return Ok(VerbAst::AddMana {
            player,
            production: ManaProductionAst::ChosenColor { amount },
        });
    }
    stream.restore(cp_chosen);
    // "one mana of either of the circled colors" / "one mana of either circled color" (rule 207.5)
    let cp_circled = stream.checkpoint();
    if stream.match_word("of")
        && stream.match_word("either")
        && ((stream.match_word("of")
            && stream.match_word("the")
            && stream.match_word("circled")
            && stream.match_word("colors"))
            || (stream.match_word("circled") && stream.match_word("color")))
    {
        return Ok(VerbAst::AddMana {
            player,
            production: ManaProductionAst::Circled,
        });
    }
    stream.restore(cp_circled);

    if stream.match_word("of") && stream.match_word("any") {
        let mode = if stream.match_exact_token(&Token::Number(1)) {
            ChoiceMode::Same
        } else {
            ChoiceMode::AnyCombination
        };
        // "any color that a land an opponent controls could produce" (rule 106.7)
        let cp_could = stream.checkpoint();
        let any_type = stream.peek_word() == Some("type");
        if (any_type || stream.peek_word() == Some("color")) && amount == ValueAst::Fixed(1) {
            stream.next();
            if stream.match_word("that") {
                if let Ok(filter) = crate::grammar::object_phrase::parse_noun_phrase(stream)
                    && stream.match_word("could")
                    && stream.match_word("produce")
                {
                    return Ok(VerbAst::AddMana {
                        player,
                        production: ManaProductionAst::CouldProduce { filter, any_type },
                    });
                }
            }
            stream.restore(cp_could);
        }
        if stream.match_word("color") {
            let cp_id = stream.checkpoint();
            if stream.match_word("in")
                && stream.match_word("your")
                && stream.match_word("commander's")
                && stream.match_word("color")
                && stream.match_word("identity")
            {
                return Ok(VerbAst::AddMana {
                    player,
                    production: ManaProductionAst::CommanderColorIdentity { amount, mode },
                });
            }
            stream.restore(cp_id);
            return Ok(VerbAst::AddMana {
                player,
                production: ManaProductionAst::Flexible {
                    amount,
                    options: any_color_options(),
                    mode,
                },
            });
        }
        return Err(ParseError::Unparsed(stream.remaining_span()));
    }

    if stream.match_word("in")
        && stream.match_word("any")
        && stream.match_word("combination")
        && stream.match_word("of")
    {
        if stream.match_word("colors") {
            return Ok(VerbAst::AddMana {
                player,
                production: ManaProductionAst::Flexible {
                    amount,
                    options: any_color_options(),
                    mode: ChoiceMode::AnyCombination,
                },
            });
        }
        let options = parse_symbol_options(stream);
        if !options.is_empty() {
            return Ok(VerbAst::AddMana {
                player,
                production: ManaProductionAst::Flexible {
                    amount,
                    options,
                    mode: ChoiceMode::AnyCombination,
                },
            });
        }
    }

    Err(ParseError::Unparsed(stream.remaining_span()))
}

use mtg_ir::CardFace;
use mtg_ir::ability::Ability;
use mtg_ir::keyword::KeywordId;

fn is_cleave_line(line: &str) -> bool {
    line.starts_with("Cleave ")
}

pub(crate) fn has_bracketed_text(oracle_text: &str) -> bool {
    oracle_text.contains('[') && oracle_text.lines().any(is_cleave_line)
}

fn without_brackets(text: &str) -> String {
    text.replace(['[', ']'], "")
}

pub(crate) fn printed_text(oracle_text: &str) -> String {
    without_brackets(oracle_text)
}

pub(crate) fn cleaved_text(oracle_text: &str) -> String {
    let mut kept = String::with_capacity(oracle_text.len());
    let mut depth = 0u32;
    for letter in oracle_text.chars() {
        match letter {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => {
                if letter == '.' && kept.ends_with(' ') {
                    kept.pop();
                }
                if letter != ' ' || !kept.ends_with([' ', '\n']) {
                    kept.push(letter);
                }
            }
            _ => {}
        }
    }
    kept.lines()
        .filter(|line| !is_cleave_line(line) && !line.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn join_cleaved(face: &mut CardFace, cleaved: Vec<Ability>, oracle_text: &str) -> bool {
    for text in &mut face.ability_texts {
        if let Some(line) = oracle_text
            .lines()
            .find(|line| line.contains('[') && without_brackets(line).trim() == text.trim())
        {
            *text = line.trim().to_string();
        }
    }
    crate::overload::join_for_cast(&mut face.abilities, cleaved, KeywordId::Cleave)
}

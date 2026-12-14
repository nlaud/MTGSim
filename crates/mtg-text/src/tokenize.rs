use crate::normalize::{GRANTER_PLACEHOLDER, SELF_PLACEHOLDER};
use mtg_ir::mana::ManaCost;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    Word(String),
    SelfRef,
    GranterRef,
    Mana(ManaCost),
    TapSymbol,
    UntapSymbol,
    BasePt(i32, i32),
    PtModifier(i32, i32),
    PtX {
        power: i32,
        power_is_x: bool,
        toughness: i32,
        toughness_is_x: bool,
    },
    Number(i64),
    Variable(char),
    Plus,
    Minus,
    Comma,
    Period,
    Colon,
    Semicolon,
    Symbol(char),
}

impl Token {
    pub fn as_amount(&self) -> Option<i64> {
        match self {
            Token::Number(n) => Some(*n),
            Token::Word(w) => match w.as_str() {
                "a" | "an" | "one" => Some(1),
                "two" => Some(2),
                "three" => Some(3),
                "four" => Some(4),
                "five" => Some(5),
                "six" => Some(6),
                "seven" => Some(7),
                "eight" => Some(8),
                "nine" => Some(9),
                "ten" => Some(10),
                "eleven" => Some(11),
                "twelve" => Some(12),
                "thirteen" => Some(13),
                "fourteen" => Some(14),
                "fifteen" => Some(15),
                "sixteen" => Some(16),
                "seventeen" => Some(17),
                "eighteen" => Some(18),
                "nineteen" => Some(19),
                "twenty" => Some(20),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Token::Word(s) => s.as_str(),
            Token::SelfRef => SELF_PLACEHOLDER,
            Token::GranterRef => GRANTER_PLACEHOLDER,
            Token::TapSymbol => "{T}",
            Token::UntapSymbol => "{Q}",
            Token::Comma => ",",
            Token::Period => ".",
            Token::Colon => ":",
            Token::Semicolon => ";",
            Token::Plus => "+",
            Token::Minus => "-",
            _ => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpannedToken {
    pub token: Token,
    pub start: usize,
    pub end: usize,
}

pub fn tokenize(input: &str) -> Vec<SpannedToken> {
    let mut tokens = Vec::new();
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        let b = bytes[i];

        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }

        let start = i;

        match b {
            b'~' => {
                if input[i..].starts_with(GRANTER_PLACEHOLDER)
                    && !bytes
                        .get(i + GRANTER_PLACEHOLDER.len())
                        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
                {
                    let end = start + GRANTER_PLACEHOLDER.len();
                    tokens.push(SpannedToken {
                        token: Token::GranterRef,
                        start,
                        end,
                    });
                    i = end;
                    continue;
                }
                tokens.push(SpannedToken {
                    token: Token::SelfRef,
                    start,
                    end: start + 1,
                });
                i += 1;
                continue;
            }
            b',' => {
                tokens.push(SpannedToken {
                    token: Token::Comma,
                    start,
                    end: start + 1,
                });
                i += 1;
                continue;
            }
            b'.' => {
                tokens.push(SpannedToken {
                    token: Token::Period,
                    start,
                    end: start + 1,
                });
                i += 1;
                continue;
            }
            b':' => {
                tokens.push(SpannedToken {
                    token: Token::Colon,
                    start,
                    end: start + 1,
                });
                i += 1;
                continue;
            }
            b';' => {
                tokens.push(SpannedToken {
                    token: Token::Semicolon,
                    start,
                    end: start + 1,
                });
                i += 1;
                continue;
            }
            _ => {}
        }

        if b == b'{' {
            let mut j = i;
            let mut mana_str = String::new();
            while j < len && bytes[j] == b'{' {
                if let Some(close_idx) = input[j..].find('}') {
                    let full_close = j + close_idx;
                    mana_str.push_str(&input[j..=full_close]);
                    j = full_close + 1;
                } else {
                    break;
                }
            }
            if !mana_str.is_empty() {
                if mana_str.eq_ignore_ascii_case("{T}") {
                    tokens.push(SpannedToken {
                        token: Token::TapSymbol,
                        start,
                        end: j,
                    });
                } else if mana_str.eq_ignore_ascii_case("{Q}") {
                    tokens.push(SpannedToken {
                        token: Token::UntapSymbol,
                        start,
                        end: j,
                    });
                } else if let Ok(Some(cost)) = crate::mana::parse_mana_cost(&mana_str) {
                    tokens.push(SpannedToken {
                        token: Token::Mana(cost),
                        start,
                        end: j,
                    });
                } else {
                    tokens.push(SpannedToken {
                        token: Token::Word(mana_str),
                        start,
                        end: j,
                    });
                }
                i = j;
                continue;
            }
        }

        if let Some((tok, consumed)) = try_parse_pt_x(&input[i..]) {
            tokens.push(SpannedToken {
                token: tok,
                start,
                end: start + consumed,
            });
            i += consumed;
            continue;
        }

        if let Some((pt, consumed)) = try_parse_pt(&input[i..]) {
            tokens.push(SpannedToken {
                token: pt,
                start,
                end: start + consumed,
            });
            i += consumed;
            continue;
        }

        if (b == b'X' || b == b'Y')
            && (i + 1 >= len || !bytes[i + 1].is_ascii_alphanumeric())
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
        {
            tokens.push(SpannedToken {
                token: Token::Variable(b as char),
                start,
                end: start + 1,
            });
            i += 1;
            continue;
        }

        if b.is_ascii_digit() {
            let mut j = i;
            while j < len && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if let Ok(num) = input[i..j].parse::<i64>() {
                tokens.push(SpannedToken {
                    token: Token::Number(num),
                    start,
                    end: j,
                });
                i = j;
                continue;
            }
        }

        if b == b'+' {
            tokens.push(SpannedToken {
                token: Token::Plus,
                start,
                end: start + 1,
            });
            i += 1;
            continue;
        }
        if b == b'-' || input[i..].starts_with('\u{2212}') {
            let ch_len = if b == b'-' { 1 } else { '\u{2212}'.len_utf8() };
            tokens.push(SpannedToken {
                token: Token::Minus,
                start,
                end: start + ch_len,
            });
            i += ch_len;
            continue;
        }

        if input[i..].starts_with("and/or")
            && input[i + 6..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_alphanumeric())
        {
            tokens.push(SpannedToken {
                token: Token::Word("and/or".to_string()),
                start,
                end: start + 6,
            });
            i += 6;
            continue;
        }

        let mut j = i;
        while j < len {
            let cur = bytes[j];
            if cur.is_ascii_alphanumeric()
                || cur == b'_'
                || (cur == b'\'' && j + 1 < len && bytes[j + 1].is_ascii_alphabetic())
                || (cur == b'-' && j + 1 < len && bytes[j + 1].is_ascii_alphabetic())
            {
                j += 1;
            } else {
                break;
            }
        }

        if j == i {
            let ch = input[i..].chars().next().unwrap();
            tokens.push(SpannedToken {
                token: Token::Symbol(ch),
                start,
                end: start + ch.len_utf8(),
            });
            i += ch.len_utf8();
            continue;
        }

        let word = input[i..j].to_lowercase();
        let tok = match word.as_str() {
            "one" => Token::Number(1),
            "two" => Token::Number(2),
            "three" => Token::Number(3),
            "four" => Token::Number(4),
            "five" => Token::Number(5),
            "six" => Token::Number(6),
            "seven" => Token::Number(7),
            "eight" => Token::Number(8),
            "nine" => Token::Number(9),
            "ten" => Token::Number(10),
            "eleven" => Token::Number(11),
            "twelve" => Token::Number(12),
            "thirteen" => Token::Number(13),
            "fourteen" => Token::Number(14),
            "fifteen" => Token::Number(15),
            "sixteen" => Token::Number(16),
            "seventeen" => Token::Number(17),
            "eighteen" => Token::Number(18),
            "nineteen" => Token::Number(19),
            "twenty" => Token::Number(20),
            _ => Token::Word(word),
        };

        tokens.push(SpannedToken {
            token: tok,
            start,
            end: j,
        });
        i = j;
    }

    tokens
}

fn pt_x_part(slice: &str) -> Option<(i32, bool, usize)> {
    let bytes = slice.as_bytes();
    let (sign, used) = match bytes.first() {
        Some(b'+') => (1, 1),
        Some(b'-') => (-1, 1),
        _ => return None,
    };
    if bytes.get(used) == Some(&b'X') {
        return Some((sign, true, used + 1));
    }
    let digits = bytes[used..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if digits == 0 {
        return None;
    }
    let value: i32 = slice[used..used + digits].parse().ok()?;
    Some((sign * value, false, used + digits))
}

fn try_parse_pt_x(slice: &str) -> Option<(Token, usize)> {
    let (power, power_is_x, used) = pt_x_part(slice)?;
    if slice.as_bytes().get(used) != Some(&b'/') {
        return None;
    }
    let (toughness, toughness_is_x, used_t) = pt_x_part(&slice[used + 1..])?;
    if !power_is_x && !toughness_is_x {
        return None;
    }
    let end = used + 1 + used_t;
    if slice[end..]
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric())
    {
        return None;
    }
    Some((
        Token::PtX {
            power,
            power_is_x,
            toughness,
            toughness_is_x,
        },
        end,
    ))
}

fn push_digit(number: i32, digit: char) -> Option<i32> {
    let digit = i32::try_from(digit.to_digit(10)?).ok()?;
    number.checked_mul(10)?.checked_add(digit)
}

fn try_parse_pt(slice: &str) -> Option<(Token, usize)> {
    let mut chars = slice.char_indices().peekable();

    let mut sign_p: i32 = 1;
    let mut has_sign_p = false;
    if let Some(&(_, '+')) = chars.peek() {
        chars.next();
        has_sign_p = true;
    } else if let Some(&(_, '-')) = chars.peek() {
        chars.next();
        sign_p = -1;
        has_sign_p = true;
    }

    let mut power_val = 0i32;
    let mut has_p_digits = false;
    while let Some(&(_, ch)) = chars.peek() {
        if ch.is_ascii_digit() {
            has_p_digits = true;
            power_val = push_digit(power_val, ch)?;
            chars.next();
        } else {
            break;
        }
    }

    if !has_p_digits {
        return None;
    }

    if let Some(&(_, '/')) = chars.peek() {
        chars.next();
    } else {
        return None;
    }

    let mut sign_t: i32 = 1;
    let mut has_sign_t = false;
    if let Some(&(_, '+')) = chars.peek() {
        chars.next();
        has_sign_t = true;
    } else if let Some(&(_, '-')) = chars.peek() {
        chars.next();
        sign_t = -1;
        has_sign_t = true;
    }

    let mut tough_val = 0i32;
    let mut has_t_digits = false;
    let mut end_idx = 0;
    while let Some((idx, ch)) = chars.peek() {
        if ch.is_ascii_digit() {
            has_t_digits = true;
            tough_val = push_digit(tough_val, *ch)?;
            end_idx = *idx + ch.len_utf8();
            chars.next();
        } else {
            break;
        }
    }

    if !has_t_digits {
        return None;
    }

    if let Some(&(_, next_ch)) = chars.peek() {
        if next_ch.is_alphanumeric() {
            return None;
        }
    }

    let p = power_val * sign_p;
    let t = tough_val * sign_t;

    let token = if has_sign_p && has_sign_t {
        Token::PtModifier(p, t)
    } else if !has_sign_p && !has_sign_t {
        Token::BasePt(p, t)
    } else {
        return None;
    };
    Some((token, end_idx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tokenize_simple() {
        let tokens = tokenize("Destroy target non-outlaw creature.");
        assert_eq!(tokens[0].token, Token::Word("destroy".to_string()));
        assert_eq!(tokens[1].token, Token::Word("target".to_string()));
        assert_eq!(tokens[2].token, Token::Word("non-outlaw".to_string()));
        assert_eq!(tokens[3].token, Token::Word("creature".to_string()));
        assert_eq!(tokens[4].token, Token::Period);
    }

    #[test]
    fn test_tokenize_pt_and_mana() {
        let tokens = tokenize("Target creature gets +3/+0 and {B}{B}{B}.");
        assert_eq!(tokens[3].token, Token::PtModifier(3, 0));
        assert!(matches!(tokens[5].token, Token::Mana(_)));

        let base = tokenize("Create a 3/3 Beast token.");
        assert_eq!(base[2].token, Token::BasePt(3, 3));
    }
}

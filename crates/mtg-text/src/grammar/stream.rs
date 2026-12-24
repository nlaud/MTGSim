use crate::error::ParseError;
use crate::tokenize::{SpannedToken, Token};

pub struct TokenStream<'a> {
    tokens: &'a [SpannedToken],
    pos: usize,
    source: &'a str,
    open_sentences: usize,
    asked_choice: Option<(usize, AskedChoice)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AskedChoice {
    Color,
    Sector,
}

impl<'a> TokenStream<'a> {
    pub fn new(tokens: &'a [SpannedToken], source: &'a str) -> Self {
        Self {
            tokens,
            pos: 0,
            source,
            open_sentences: 0,
            asked_choice: None,
        }
    }

    /// Reads "the color of your choice", which only a sentence can say: the sentence then
    /// asks for the color before its own effects.
    pub(crate) fn match_color_choice(&mut self) -> bool {
        self.match_asked_choice(
            &["the", "color", "of", "your", "choice"],
            AskedChoice::Color,
        )
    }

    pub(crate) fn match_sector_choice(&mut self) -> bool {
        self.match_asked_choice(
            &["in", "the", "sector", "of", "your", "choice"],
            AskedChoice::Sector,
        )
    }

    fn match_asked_choice(&mut self, phrase: &[&str], choice: AskedChoice) -> bool {
        let start = self.pos;
        if self.open_sentences > 0 && phrase.iter().all(|word| self.match_word(word)) {
            self.asked_choice = Some((start, choice));
            return true;
        }
        self.pos = start;
        false
    }

    pub(crate) fn open_sentence(&mut self) -> usize {
        self.open_sentences += 1;
        self.pos
    }

    /// The choice that the sentence that began at `start` still has to ask for.
    pub(crate) fn close_sentence(&mut self, start: usize) -> Option<AskedChoice> {
        self.open_sentences -= 1;
        self.asked_choice
            .take_if(|(at, _)| (start..self.pos).contains(at))
            .map(|(_, choice)| choice)
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn has_more(&self) -> bool {
        self.pos < self.tokens.len()
    }

    pub fn peek(&self) -> Option<&SpannedToken> {
        self.tokens.get(self.pos)
    }

    pub fn peek_source(&self) -> Option<&str> {
        self.peek().map(|t| &self.source[t.start..t.end])
    }

    pub fn peek_token(&self) -> Option<&Token> {
        self.tokens.get(self.pos).map(|st| &st.token)
    }

    pub fn peek_at(&self, offset: usize) -> Option<&SpannedToken> {
        self.tokens.get(self.pos + offset)
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<&SpannedToken> {
        if self.pos < self.tokens.len() {
            let tok = &self.tokens[self.pos];
            self.pos += 1;
            Some(tok)
        } else {
            None
        }
    }

    pub fn checkpoint(&self) -> usize {
        self.pos
    }

    pub fn restore(&mut self, pos: usize) {
        self.pos = pos;
    }

    pub fn match_word(&mut self, expected: &str) -> bool {
        if let Some(Token::Word(w)) = self.peek_token() {
            if w.eq_ignore_ascii_case(expected) {
                self.pos += 1;
                return true;
            }
        }
        false
    }

    pub fn peek_word(&self) -> Option<&str> {
        if let Some(Token::Word(w)) = self.peek_token() {
            Some(w.as_str())
        } else {
            None
        }
    }

    pub fn match_exact_token(&mut self, expected: &Token) -> bool {
        if let Some(tok) = self.peek_token() {
            if tok == expected {
                self.pos += 1;
                return true;
            }
        }
        false
    }

    pub fn expect_word(&mut self, expected: &str) -> Result<(), ParseError> {
        if self.match_word(expected) {
            Ok(())
        } else {
            Err(ParseError::Unparsed(self.remaining_span()))
        }
    }

    pub fn remaining_span(&self) -> String {
        let mut pos = self.pos;
        while pos < self.tokens.len() && matches!(self.tokens[pos].token, Token::Comma) {
            pos += 1;
        }
        let Some(first) = self.tokens.get(pos) else {
            return String::new();
        };
        let mut end = first.end;
        for tok in &self.tokens[pos..] {
            if tok.start > first.start {
                if let Token::Word(w) = &tok.token {
                    if w.eq_ignore_ascii_case("then") {
                        break;
                    }
                }
            }
            end = tok.end;
            if matches!(
                tok.token,
                Token::Period | Token::Colon | Token::Semicolon | Token::Comma
            ) {
                break;
            }
        }
        self.source[first.start..end].trim().to_string()
    }

    pub fn take_quoted(&mut self) -> Option<String> {
        if self.peek_token() != Some(&Token::Symbol('"')) {
            return None;
        }
        let open = self.pos;
        let close =
            (open + 1..self.tokens.len()).find(|&i| self.tokens[i].token == Token::Symbol('"'))?;
        let start = self.tokens[open].end;
        let end = self.tokens[close].start;
        self.pos = close + 1;
        Some(self.source[start..end].trim().to_string())
    }

    pub fn slice_from(&self, start_pos: usize) -> String {
        let start_byte = self
            .tokens
            .get(start_pos)
            .map(|t| t.start)
            .unwrap_or(self.source.len());
        let end_byte = if self.pos > 0 && self.pos <= self.tokens.len() {
            self.tokens[self.pos - 1].end
        } else {
            self.source.len()
        };
        if start_byte <= end_byte && end_byte <= self.source.len() {
            self.source[start_byte..end_byte].trim().to_string()
        } else {
            String::new()
        }
    }
}

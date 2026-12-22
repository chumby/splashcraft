//! Port of ASC's `Scanner`: a state machine that splits the input into tokens.
//!
//! The parser drives XML scanning by pushing and popping scanner states, as in ASC.

use crate::diag::{PR, Sink};
use crate::errors::*;
use crate::input::{InputBuffer, is_java_identifier_part};
use crate::token::T;
use crate::unicode::Cat;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Start,
    Error,
    Dot,
    Slash,
    A,
    Zero,
    DecimalInteger,
    Decimal,
    ExponentStart,
    Exponent,
    HexInteger,
    SlashRegexp,
    Regexp,
    BlockCommentStart,
    BlockComment,
    DocComment,
    DocCommentStar,
    DocCommentTag,
    XmlLiteral,
    EndXmlName,
    XmlCommentOrCdataStart,
    XmlCdata,
    XmlComment,
    XmlPi,
    XmlText,
}

#[derive(Debug)]
pub struct Scanner {
    pub input: InputBuffer,
    id: T,
    lookback: T,
    text: Option<Vec<u16>>,
    is_first_token_on_line: bool,
    save_comments: bool,
    pub state: State,
    level: i32,
    in_xml: i32,
    states: Vec<State>,
    levels: Vec<i32>,
}

const fn c(ch: char) -> u16 {
    ch as u16
}

impl Scanner {
    pub fn new(input: InputBuffer, save_comments: bool) -> Scanner {
        Scanner {
            input,
            id: T::Empty,
            lookback: T::Empty,
            text: None,
            is_first_token_on_line: false,
            save_comments,
            state: State::Start,
            level: 0,
            in_xml: 0,
            states: Vec::new(),
            levels: Vec::new(),
        }
    }

    fn nextchar(&mut self) -> u16 {
        self.input.nextchar()
    }

    pub fn retract(&mut self) {
        self.input.retract();
    }

    fn mark(&mut self) {
        self.input.text_mark();
    }

    fn pos(&self) -> usize {
        self.input.text_pos()
    }

    fn make_comment_token(&mut self, id: T, text: Vec<u16>) -> PR<T> {
        self.id = id;
        self.text = Some(text);
        Ok(id)
    }

    fn make_token_text(&mut self, id: T, text: Vec<u16>) -> PR<T> {
        self.id = id;
        self.lookback = id;
        self.text = Some(text);
        Ok(id)
    }

    fn make_token(&mut self, id: T) -> PR<T> {
        self.id = id;
        self.lookback = id;
        self.text = None;
        Ok(id)
    }

    /// Text of the current token (identifiers, literals). Empty if the token has none.
    pub fn current_token_text(&self) -> String {
        self.text.as_ref().map(|t| String::from_utf16_lossy(t)).unwrap_or_default()
    }

    pub fn current_token_has_text(&self) -> bool {
        self.text.is_some()
    }

    /// ASC's `getCurrentTokenTextOrTypeText`: the token text, or the class name of `id`.
    pub fn current_token_text_or_type_text(&self, id: T) -> String {
        match &self.text {
            Some(t) => String::from_utf16_lossy(t),
            None => id.class_name().to_string(),
        }
    }

    /// For a string literal token: the text without its quotes, and whether it was single quoted.
    pub fn current_string_token_text(&self) -> (String, bool) {
        let (t, single) = self.current_string_token_units();
        (String::from_utf16_lossy(&t), single)
    }

    /// [`Self::current_string_token_text`] as UTF-16 units.
    pub fn current_string_token_units(&self) -> (Vec<u16>, bool) {
        let t = self.text.as_deref().unwrap_or(&[]);
        let single = t.first() == Some(&c('\''));
        let inner = if t.len() >= 2 { &t[1..t.len() - 1] } else { &[][..] };
        (inner.to_vec(), single)
    }

    /// The current token's text as UTF-16 units, or the class name of `id` if it has none.
    pub fn current_token_units_or_type_text(&self, id: T) -> Vec<u16> {
        match &self.text {
            Some(t) => t.clone(),
            None => id.class_name().encode_utf16().collect(),
        }
    }

    pub fn follows_line_terminator(&self) -> bool {
        self.is_first_token_on_line
    }

    pub fn push_state(&mut self) {
        self.states.push(self.state);
        self.levels.push(self.level);
        self.state = State::Start;
        self.level = 0;
        self.in_xml += 1;
    }

    pub fn pop_state(&mut self) {
        self.state = self.states.pop().unwrap_or(State::Start);
        self.level = self.levels.pop().unwrap_or(0);
        if self.in_xml > 0 {
            self.in_xml -= 1;
        }
    }

    fn error(&mut self, sink: &mut Sink, kind: u32) {
        let pos = self.input.position_of_mark();
        sink.error_at(&mut self.input, pos, kind, &[]);
        self.skiperror(kind);
    }

    fn skiperror(&mut self, kind: u32) {
        match kind {
            kError_Lexical_General => {}
            kError_Lexical_LineTerminatorInSingleQuotedStringLiteral | kError_Lexical_LineTerminatorInDoubleQuotedStringLiteral => loop {
                let nc = self.nextchar();
                if nc == c('\'') || nc == 0 {
                    return;
                }
            },
            _ => loop {
                let nc = self.nextchar();
                if nc == c(';') || nc == c('\n') || nc == c('\r') || nc == 0 {
                    return;
                }
            },
        }
    }

    fn number(&mut self) -> PR<T> {
        self.state = State::Start;
        let t = self.input.copy()?;
        self.make_token_text(T::NumberLiteral, t)
    }

    /// Scan the next token. `reset_state` clears the "first token on line" flag (the parser
    /// passes false while skipping comments).
    pub fn next_token(&mut self, reset_state: bool, sink: &mut Sink) -> PR<T> {
        let mut doctagname: Vec<u16> = "description".encode_utf16().collect();
        let mut doctextbuf: Option<Vec<u16>> = None;
        let startofxml = self.pos();
        let mut blockcommentbuf: Vec<u16> = Vec::new();
        let mut regexp_flags: u8 = 0;
        let mut maybe_reserved = false;
        let mut ch: u16 = 0;

        if reset_state {
            self.is_first_token_on_line = false;
        }

        fn doc_buf(tag: &[u16]) -> Vec<u16> {
            let mut b: Vec<u16> = "<".encode_utf16().collect();
            b.extend_from_slice(tag);
            b.extend("><![CDATA[".encode_utf16());
            b
        }
        fn push_str(b: &mut Vec<u16>, s: &str) {
            b.extend(s.encode_utf16());
        }

        loop {
            match self.state {
                State::Start => {
                    ch = self.nextchar();
                    self.mark();
                    match ch {
                        0x61..=0x7a => {
                            maybe_reserved = true;
                            self.state = State::A;
                            continue;
                        }
                        0x41..=0x5a | 0x5f | 0x24 => {
                            self.state = State::A;
                            continue;
                        }
                        0xffef => {
                            // ASC compares the next char with 0xffffffbb, which a char never equals.
                            self.nextchar();
                            self.state = State::Error;
                            continue;
                        }
                        0x40 => return self.make_token(T::AtSign),
                        0x27 | 0x22 => {
                            let startquote = ch;
                            let mut needs_escape = false;
                            loop {
                                ch = self.nextchar();
                                if ch == startquote {
                                    break;
                                }
                                if ch == c('\\') {
                                    needs_escape = true;
                                    ch = self.nextchar();
                                    if ch == c('\r') {
                                        ch = self.nextchar();
                                    }
                                    if ch == c('\n') {
                                        continue;
                                    }
                                } else if ch == c('\r') || ch == c('\n') {
                                    if startquote == c('\'') {
                                        self.error(sink, kError_Lexical_LineTerminatorInSingleQuotedStringLiteral);
                                    } else {
                                        self.error(sink, kError_Lexical_LineTerminatorInDoubleQuotedStringLiteral);
                                    }
                                    break;
                                } else if ch == 0 {
                                    self.error(sink, kError_Lexical_EndOfStreamInStringLiteral);
                                    return self.make_token(T::Eos);
                                }
                            }
                            let t = self.input.copy_replace_string_escapes(needs_escape)?;
                            return self.make_token_text(T::StringLiteral, t);
                        }
                        0x2d => {
                            return match self.nextchar() {
                                0x2d => self.make_token(T::MinusMinus),
                                0x3d => self.make_token(T::MinusAssign),
                                _ => {
                                    self.retract();
                                    self.make_token(T::Minus)
                                }
                            };
                        }
                        0x21 => {
                            if self.nextchar() == c('=') {
                                if self.nextchar() == c('=') {
                                    return self.make_token(T::StrictNotEquals);
                                }
                                self.retract();
                                return self.make_token(T::NotEquals);
                            }
                            self.retract();
                            return self.make_token(T::Not);
                        }
                        0x25 => {
                            if self.nextchar() == c('=') {
                                return self.make_token(T::ModulusAssign);
                            }
                            self.retract();
                            return self.make_token(T::Modulus);
                        }
                        0x26 => {
                            ch = self.nextchar();
                            if ch == c('=') {
                                return self.make_token(T::BitwiseAndAssign);
                            }
                            if ch == c('&') {
                                if self.nextchar() == c('=') {
                                    return self.make_token(T::LogicalAndAssign);
                                }
                                self.retract();
                                return self.make_token(T::LogicalAnd);
                            }
                            self.retract();
                            return self.make_token(T::BitwiseAnd);
                        }
                        0x23 => {
                            // '#' pragmas are off in AS3 (HAS_HASHPRAGMAS)
                            self.state = State::Error;
                            continue;
                        }
                        0x28 => return self.make_token(T::LeftParen),
                        0x29 => return self.make_token(T::RightParen),
                        0x2a => {
                            if self.nextchar() == c('=') {
                                return self.make_token(T::MultAssign);
                            }
                            self.retract();
                            return self.make_token(T::Mult);
                        }
                        0x2c => return self.make_token(T::Comma),
                        0x2e => {
                            self.state = State::Dot;
                            continue;
                        }
                        0x2f => {
                            self.state = State::Slash;
                            continue;
                        }
                        0x3a => {
                            if self.nextchar() == c(':') {
                                return self.make_token(T::DoubleColon);
                            }
                            self.retract();
                            return self.make_token(T::Colon);
                        }
                        0x3b => return self.make_token(T::Semicolon),
                        0x3f => return self.make_token(T::QuestionMark),
                        0x5b => return self.make_token(T::LeftBracket),
                        0x5d => return self.make_token(T::RightBracket),
                        0x5e => {
                            if self.nextchar() == c('=') {
                                return self.make_token(T::BitwiseXorAssign);
                            }
                            self.retract();
                            return self.make_token(T::BitwiseXor);
                        }
                        0x7b => return self.make_token(T::LeftBrace),
                        0x7c => {
                            ch = self.nextchar();
                            if ch == c('=') {
                                return self.make_token(T::BitwiseOrAssign);
                            }
                            if ch == c('|') {
                                if self.nextchar() == c('=') {
                                    return self.make_token(T::LogicalOrAssign);
                                }
                                self.retract();
                                return self.make_token(T::LogicalOr);
                            }
                            self.retract();
                            return self.make_token(T::BitwiseOr);
                        }
                        0x7d => return self.make_token(T::RightBrace),
                        0x7e => return self.make_token(T::BitwiseNot),
                        0x2b => {
                            ch = self.nextchar();
                            if ch == c('+') {
                                return self.make_token(T::PlusPlus);
                            }
                            if ch == c('=') {
                                return self.make_token(T::PlusAssign);
                            }
                            self.retract();
                            return self.make_token(T::Plus);
                        }
                        0x3c => {
                            match self.nextchar() {
                                0x3c => {
                                    if self.nextchar() == c('=') {
                                        return self.make_token(T::LeftShiftAssign);
                                    }
                                    self.retract();
                                    return self.make_token(T::LeftShift);
                                }
                                0x3d => return self.make_token(T::LessThanOrEquals),
                                0x2f => return self.make_token(T::XmlTagStartEnd),
                                0x21 => {
                                    self.state = State::XmlCommentOrCdataStart;
                                    continue;
                                }
                                0x3f => {
                                    self.state = State::XmlPi;
                                    continue;
                                }
                                _ => {}
                            }
                            self.retract();
                            return self.make_token(T::LessThan);
                        }
                        0x3d => {
                            if self.nextchar() == c('=') {
                                if self.nextchar() == c('=') {
                                    return self.make_token(T::StrictEquals);
                                }
                                self.retract();
                                return self.make_token(T::Equals);
                            }
                            self.retract();
                            return self.make_token(T::Assign);
                        }
                        0x3e => {
                            self.state = State::Start;
                            match self.nextchar() {
                                0x3e => {
                                    return match self.nextchar() {
                                        0x3e => {
                                            if self.nextchar() == c('=') {
                                                return self.make_token(T::UnsignedRightShiftAssign);
                                            }
                                            self.retract();
                                            self.make_token(T::UnsignedRightShift)
                                        }
                                        0x3d => self.make_token(T::RightShiftAssign),
                                        _ => {
                                            self.retract();
                                            self.make_token(T::RightShift)
                                        }
                                    };
                                }
                                0x3d => return self.make_token(T::GreaterThanOrEquals),
                                _ => {}
                            }
                            self.retract();
                            return self.make_token(T::GreaterThan);
                        }
                        0x30 => {
                            self.state = State::Zero;
                            continue;
                        }
                        0x31..=0x39 => {
                            self.state = State::DecimalInteger;
                            continue;
                        }
                        0x20 | 0x09 | 0x0b | 0x0c | 0x85 | 0xa0 => continue,
                        0x0a | 0x0d => {
                            self.is_first_token_on_line = true;
                            continue;
                        }
                        0 => return self.make_token(T::Eos),
                        _ => match self.input.nextchar_class(ch, true)? {
                            Cat::Lu | Cat::Ll | Cat::Lt | Cat::Lm | Cat::Lo | Cat::Nl => {
                                maybe_reserved = false;
                                self.state = State::A;
                                continue;
                            }
                            Cat::Zs | Cat::Cc | Cat::Cf => continue,
                            Cat::Zl | Cat::Zp => {
                                self.is_first_token_on_line = true;
                                continue;
                            }
                            _ => {
                                self.state = State::Error;
                                continue;
                            }
                        },
                    }
                }

                State::A => {
                    let mut needs_escape = ch == c('\\');
                    loop {
                        ch = self.nextchar();
                        if (c('a')..=c('z')).contains(&ch) {
                            continue;
                        }
                        if (c('A')..=c('Z')).contains(&ch) || (c('0')..=c('9')).contains(&ch) || ch == c('$') || ch == c('_') {
                            maybe_reserved = false;
                            continue;
                        }
                        if ch <= 0x7f {
                            if ch == c('\\') {
                                needs_escape = true;
                            } else {
                                self.retract();
                                break;
                            }
                        }
                        match self.input.nextchar_class(ch, false)? {
                            Cat::Lu | Cat::Ll | Cat::Lt | Cat::Lm | Cat::Lo | Cat::Nl | Cat::Mn | Cat::Mc | Cat::Nd | Cat::Pc => {
                                maybe_reserved = false;
                                self.input.nextchar_class(ch, true)?;
                                continue;
                            }
                            _ => {}
                        }
                        self.retract();
                        break;
                    }
                    self.state = State::Start;
                    let s = self.input.copy_replace_unicode_escapes_if(needs_escape)?;
                    if maybe_reserved && let Some(t) = T::reserved(&s) {
                        return self.make_token(t);
                    }
                    return self.make_token_text(T::Identifier, s);
                }

                State::Zero => match self.nextchar() {
                    0x78 | 0x58 => {
                        match self.nextchar() {
                            0x30..=0x39 | 0x61..=0x66 | 0x41..=0x46 => self.state = State::HexInteger,
                            _ => {
                                self.state = State::Start;
                                self.error(sink, kError_Lexical_General);
                            }
                        }
                        continue;
                    }
                    0x2e => {
                        self.state = State::Decimal;
                        continue;
                    }
                    0x30..=0x39 => {
                        self.state = State::DecimalInteger;
                        continue;
                    }
                    0x45 | 0x65 => {
                        self.state = State::ExponentStart;
                        continue;
                    }
                    _ => {
                        // 'd' 'm' 'i' 'u' suffixes are es4_numerics only (off): retract
                        self.retract();
                        return self.number();
                    }
                },

                State::HexInteger => match self.nextchar() {
                    0x30..=0x39 | 0x61..=0x66 | 0x41..=0x46 => continue,
                    _ => {
                        self.retract();
                        return self.number();
                    }
                },

                State::Dot => match self.nextchar() {
                    0x30..=0x39 => {
                        self.state = State::Decimal;
                        continue;
                    }
                    0x2e => {
                        self.state = State::Start;
                        if self.nextchar() == c('.') {
                            return self.make_token(T::TripleDot);
                        }
                        self.retract();
                        return self.make_token(T::DoubleDot);
                    }
                    0x3c => {
                        self.state = State::Start;
                        return self.make_token(T::DotLessThan);
                    }
                    _ => {
                        self.retract();
                        self.state = State::Start;
                        return self.make_token(T::Dot);
                    }
                },

                State::DecimalInteger => match self.nextchar() {
                    0x30..=0x39 => continue,
                    0x2e => {
                        self.state = State::Decimal;
                        continue;
                    }
                    0x45 | 0x65 => {
                        self.state = State::ExponentStart;
                        continue;
                    }
                    _ => {
                        self.retract();
                        return self.number();
                    }
                },

                State::Decimal => match self.nextchar() {
                    0x30..=0x39 => continue,
                    0x45 | 0x65 => {
                        self.state = State::ExponentStart;
                        continue;
                    }
                    _ => {
                        self.retract();
                        return self.number();
                    }
                },

                State::ExponentStart => match self.nextchar() {
                    0x30..=0x39 | 0x2b | 0x2d => {
                        self.state = State::Exponent;
                        continue;
                    }
                    _ => {
                        self.error(sink, kError_Lexical_General);
                        self.state = State::Start;
                        continue;
                    }
                },

                State::Exponent => match self.nextchar() {
                    0x30..=0x39 => continue,
                    _ => {
                        self.retract();
                        return self.number();
                    }
                },

                State::Slash => {
                    ch = self.nextchar();
                    match ch {
                        0x2f => {
                            self.state = State::Start;
                            loop {
                                ch = self.nextchar();
                                if ch == 0 {
                                    break;
                                }
                                if ch == c('\r') || ch == c('\n') {
                                    self.is_first_token_on_line = true;
                                    if !self.save_comments {
                                        break;
                                    }
                                    self.retract();
                                    let t = self.input.copy_replace_unicode_escapes()?;
                                    return self.make_comment_token(T::SlashSlashComment, t);
                                }
                            }
                            continue;
                        }
                        0x2a => {
                            if !self.save_comments {
                                loop {
                                    ch = self.nextchar();
                                    if ch == 0 {
                                        break;
                                    }
                                    if ch == c('\r') || ch == c('\n') {
                                        self.is_first_token_on_line = true;
                                    }
                                    if ch == c('*') {
                                        ch = self.nextchar();
                                        if ch == c('/') {
                                            break;
                                        }
                                        self.retract();
                                    }
                                }
                                self.state = State::Start;
                            } else {
                                blockcommentbuf = "/*".encode_utf16().collect();
                                self.state = State::BlockCommentStart;
                            }
                            continue;
                        }
                        _ => {
                            if ch == c('>') && self.in_xml > 0 {
                                self.state = State::Start;
                                return self.make_token(T::XmlTagEndEnd);
                            }
                            let lb = self.lookback;
                            if matches!(lb, T::Identifier | T::NumberLiteral | T::RightParen | T::RightBrace | T::RightBracket) {
                                self.state = State::Start;
                                if ch == c('=') {
                                    return self.make_token(T::DivAssign);
                                }
                                self.retract();
                                return self.make_token(T::Div);
                            }
                            self.state = State::SlashRegexp;
                            self.retract();
                            continue;
                        }
                    }
                }

                State::SlashRegexp => match self.nextchar() {
                    0x5c => {
                        self.nextchar();
                        continue;
                    }
                    0x2f => {
                        regexp_flags = 0;
                        self.state = State::Regexp;
                        continue;
                    }
                    0 | 0x0a | 0x0d => {
                        self.error(sink, kError_Lexical_General);
                        self.state = State::Start;
                        continue;
                    }
                    _ => continue,
                },

                State::Regexp => {
                    ch = self.nextchar();
                    let bit = match ch {
                        0x67 => Some(0x01),
                        0x69 => Some(0x02),
                        0x6d => Some(0x04),
                        0x73 => Some(0x08),
                        0x78 => Some(0x10),
                        _ => None,
                    };
                    match bit {
                        Some(b) => {
                            if regexp_flags & b == 0 {
                                regexp_flags |= b;
                                continue;
                            }
                            self.error(sink, kError_Lexical_General);
                            self.state = State::Start;
                            continue;
                        }
                        None => {
                            // As in ASC, this includes NUL (end of input is "identifier
                            // ignorable" to Java), so a regexp at the very end of a file is an error.
                            if is_java_identifier_part(ch) {
                                self.error(sink, kError_Lexical_General);
                                self.state = State::Start;
                                continue;
                            }
                            self.retract();
                            self.state = State::Start;
                            let t = self.input.copy_replace_unicode_escapes()?;
                            return self.make_token_text(T::RegexpLiteral, t);
                        }
                    }
                }

                State::XmlCommentOrCdataStart => {
                    match self.nextchar() {
                        0x5b => {
                            let ok = self.nextchar() == c('C')
                                && self.nextchar() == c('D')
                                && self.nextchar() == c('A')
                                && self.nextchar() == c('T')
                                && self.nextchar() == c('A')
                                && self.nextchar() == c('[');
                            if ok {
                                self.state = State::XmlCdata;
                                continue;
                            }
                        }
                        0x2d => {
                            if self.nextchar() == c('-') {
                                self.state = State::XmlComment;
                                continue;
                            }
                        }
                        _ => {}
                    }
                    self.error(sink, kError_Lexical_General);
                    self.state = State::Start;
                    continue;
                }

                State::XmlCdata => {
                    match self.nextchar() {
                        0x5d => {
                            if self.nextchar() == c(']') && self.nextchar() == c('>') {
                                self.state = State::Start;
                                let t = self.input.substring_replace_unicode_escapes(startofxml, self.pos())?.unwrap_or_default();
                                return self.make_token_text(T::XmlMarkup, t);
                            }
                        }
                        0 => {
                            self.error(sink, kError_Lexical_General);
                            self.state = State::Start;
                        }
                        _ => {}
                    }
                    continue;
                }

                State::XmlComment => {
                    loop {
                        ch = self.nextchar();
                        if ch == c('-') || ch == 0 {
                            break;
                        }
                    }
                    if ch == c('-') && self.nextchar() != c('-') {
                        continue;
                    }
                    if self.nextchar() == c('>') {
                        self.state = State::Start;
                        let t = self.input.substring_replace_unicode_escapes(startofxml, self.pos())?.unwrap_or_default();
                        return self.make_token_text(T::XmlMarkup, t);
                    }
                    self.error(sink, kError_Lexical_General);
                    self.state = State::Start;
                    continue;
                }

                State::XmlPi => {
                    loop {
                        ch = self.nextchar();
                        if ch == c('?') || ch == 0 {
                            break;
                        }
                    }
                    if ch == c('?') && self.nextchar() == c('>') {
                        self.state = State::Start;
                        let t = self.input.substring_replace_unicode_escapes(startofxml, self.pos())?.unwrap_or_default();
                        return self.make_token_text(T::XmlMarkup, t);
                    }
                    if ch == 0 {
                        self.error(sink, kError_Lexical_General);
                        self.state = State::Start;
                    }
                    continue;
                }

                State::XmlText => match self.nextchar() {
                    0x3c | 0x7b => {
                        self.retract();
                        match self.input.substring_replace_unicode_escapes(startofxml, self.pos())? {
                            Some(t) => {
                                self.state = State::Start;
                                return self.make_token_text(T::XmlText, t);
                            }
                            None => match self.nextchar() {
                                0x3c => match self.nextchar() {
                                    0x2f => {
                                        self.state = State::Start;
                                        return self.make_token(T::XmlTagStartEnd);
                                    }
                                    0x21 => {
                                        self.state = State::XmlCommentOrCdataStart;
                                        continue;
                                    }
                                    0x3f => {
                                        self.state = State::XmlPi;
                                        continue;
                                    }
                                    _ => {
                                        self.retract();
                                        self.state = State::Start;
                                        return self.make_token(T::LessThan);
                                    }
                                },
                                _ => {
                                    self.state = State::Start;
                                    return self.make_token(T::LeftBrace);
                                }
                            },
                        }
                    }
                    0 => {
                        self.state = State::Start;
                        return self.make_token(T::Eos);
                    }
                    _ => continue,
                },

                State::XmlLiteral => match self.nextchar() {
                    0x7b => {
                        let t = self.input.substring_replace_unicode_escapes(startofxml, self.pos() - 1)?.unwrap_or_default();
                        return self.make_token_text(T::XmlPart, t);
                    }
                    0x3c => {
                        if self.nextchar() == c('/') {
                            self.level -= 1;
                            self.nextchar();
                            self.mark();
                            self.retract();
                            self.state = State::EndXmlName;
                        } else {
                            self.level += 1;
                        }
                        continue;
                    }
                    0x2f => {
                        if self.nextchar() == c('>') {
                            self.level -= 1;
                            if self.level == 0 {
                                self.state = State::Start;
                                let t = self.input.substring_replace_unicode_escapes(startofxml, self.pos() + 1)?.unwrap_or_default();
                                return self.make_token_text(T::XmlLiteral, t);
                            }
                        }
                        continue;
                    }
                    0 => {
                        self.retract();
                        self.error(sink, kError_Lexical_NoMatchingTag);
                        self.state = State::Start;
                        continue;
                    }
                    _ => continue,
                },

                State::EndXmlName => {
                    ch = self.nextchar();
                    if (is_java_identifier_part(ch) && ch != 0) || ch == c(':') {
                        continue;
                    }
                    match ch {
                        0x7b => {
                            let t = self.input.substring_replace_unicode_escapes(startofxml, self.pos() - 1)?.unwrap_or_default();
                            return self.make_token_text(T::XmlPart, t);
                        }
                        0x3e => {
                            self.retract();
                            self.nextchar();
                            if self.level == 0 {
                                let t = self.input.substring_replace_unicode_escapes(startofxml, self.pos() + 1)?.unwrap_or_default();
                                self.state = State::Start;
                                return self.make_token_text(T::XmlLiteral, t);
                            }
                            self.state = State::XmlLiteral;
                            continue;
                        }
                        _ => {
                            self.state = State::XmlLiteral;
                            continue;
                        }
                    }
                }

                State::BlockCommentStart => {
                    ch = self.nextchar();
                    blockcommentbuf.push(ch);
                    match ch {
                        0x2a => {
                            if self.nextchar() == c('/') {
                                self.state = State::Start;
                                return self.make_comment_token(T::BlockComment, Vec::new());
                            }
                            self.retract();
                            self.state = State::DocComment;
                            continue;
                        }
                        0 => {
                            self.error(sink, kError_BlockCommentNotTerminated);
                            self.state = State::Start;
                            continue;
                        }
                        0x0a | 0x0d => {
                            self.is_first_token_on_line = true;
                            self.state = State::BlockComment;
                            continue;
                        }
                        _ => {
                            self.state = State::BlockComment;
                            continue;
                        }
                    }
                }

                State::DocComment => {
                    ch = self.nextchar();
                    blockcommentbuf.push(ch);
                    match ch {
                        0x2a => {
                            self.state = State::DocCommentStar;
                            continue;
                        }
                        0x40 => {
                            let b = doctextbuf.get_or_insert_with(|| doc_buf(&doctagname));
                            if !doctagname.is_empty() {
                                push_str(b, "]]></");
                                b.extend_from_slice(&doctagname);
                                push_str(b, ">");
                            }
                            doctagname.clear();
                            self.state = State::DocCommentTag;
                            continue;
                        }
                        0x0d | 0x0a => {
                            self.is_first_token_on_line = true;
                            doctextbuf.get_or_insert_with(|| doc_buf(&doctagname)).push(c('\n'));
                            continue;
                        }
                        0 => {
                            self.error(sink, kError_BlockCommentNotTerminated);
                            self.state = State::Start;
                            continue;
                        }
                        _ => {
                            doctextbuf.get_or_insert_with(|| doc_buf(&doctagname)).push(ch);
                            continue;
                        }
                    }
                }

                State::DocCommentStar => {
                    ch = self.nextchar();
                    blockcommentbuf.push(ch);
                    match ch {
                        0x2f => {
                            let mut b = doctextbuf.take().unwrap_or_else(|| doc_buf(&doctagname));
                            if !doctagname.is_empty() {
                                push_str(&mut b, "]]></");
                                b.extend_from_slice(&doctagname);
                                push_str(&mut b, ">");
                            }
                            self.state = State::Start;
                            return self.make_comment_token(T::DocComment, b);
                        }
                        0x2a => continue,
                        0 => {
                            self.error(sink, kError_BlockCommentNotTerminated);
                            self.state = State::Start;
                            continue;
                        }
                        _ => {
                            self.state = State::DocComment;
                            continue;
                        }
                    }
                }

                State::DocCommentTag => {
                    ch = self.nextchar();
                    match ch {
                        0x2a => {
                            self.state = State::DocCommentStar;
                            continue;
                        }
                        0x20 | 0x09 | 0x0d | 0x0a => {
                            let b = doctextbuf.get_or_insert_with(|| doc_buf(&doctagname));
                            loop {
                                ch = self.input.nextchar();
                                if ch != c(' ') && ch != c('\t') {
                                    break;
                                }
                            }
                            self.input.retract();
                            if !doctagname.is_empty() {
                                push_str(b, "\n<");
                                b.extend_from_slice(&doctagname);
                                push_str(b, "><![CDATA[");
                            }
                            self.state = State::DocComment;
                            continue;
                        }
                        0 => {
                            self.error(sink, kError_BlockCommentNotTerminated);
                            self.state = State::Start;
                            continue;
                        }
                        _ => {
                            doctagname.push(ch);
                            continue;
                        }
                    }
                }

                State::BlockComment => {
                    ch = self.nextchar();
                    blockcommentbuf.push(ch);
                    match ch {
                        0x2a => {
                            ch = self.nextchar();
                            if ch == c('/') {
                                self.state = State::Start;
                                blockcommentbuf.push(ch);
                                let t = std::mem::take(&mut blockcommentbuf);
                                return self.make_comment_token(T::BlockComment, t);
                            }
                            self.retract();
                        }
                        0x0d | 0x0a => self.is_first_token_on_line = true,
                        0 => {
                            self.error(sink, kError_BlockCommentNotTerminated);
                            self.state = State::Start;
                        }
                        _ => {}
                    }
                    continue;
                }

                State::Error => {
                    self.error(sink, kError_Lexical_General);
                    self.state = State::Start;
                    continue;
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Identifier(String),
    Variable(String),
    Number(f64),
    String(String),
    Echo,
    Function,
    Return,
    If,
    Else,
    While,
    For,
    Foreach,
    As,
    True,
    False,
    Null,
    Plus,
    Minus,
    Star,
    Slash,
    Dot,
    Assign,
    Equal,
    Identical,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Bang,
    AndAnd,
    OrOr,
    LeftParen,
    LeftBracket,
    RightParen,
    RightBracket,
    LeftBrace,
    RightBrace,
    Semicolon,
    Comma,
    Eof,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
}

pub fn lex(source: &str) -> Result<Vec<Token>, String> {
    let source = source
        .replace("<?php", "")
        .replace("<?", "")
        .replace("?>", "");
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let (mut i, mut line) = (0, 1);
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        let start_line = line;
        let kind = match c {
            '$' => {
                i += 1;
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                if start == i {
                    return Err(format!("line {line}: expected variable name after '$'"));
                }
                TokenKind::Variable(chars[start..i].iter().collect())
            }
            '0'..='9' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                let raw: String = chars[start..i].iter().collect();
                TokenKind::Number(
                    raw.parse()
                        .map_err(|_| format!("line {line}: invalid number '{raw}'"))?,
                )
            }
            '\'' | '"' => {
                let quote = c;
                i += 1;
                let mut value = String::new();
                while i < chars.len() && chars[i] != quote {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 1;
                        value.push(match chars[i] {
                            'n' => '\n',
                            't' => '\t',
                            other => other,
                        });
                    } else {
                        if chars[i] == '\n' {
                            line += 1;
                        }
                        value.push(chars[i]);
                    }
                    i += 1;
                }
                if i == chars.len() {
                    return Err(format!("line {start_line}: unterminated string"));
                }
                i += 1;
                TokenKind::String(value)
            }
            'a'..='z' | 'A'..='Z' | '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                match word.to_ascii_lowercase().as_str() {
                    "echo" => TokenKind::Echo,
                    "function" => TokenKind::Function,
                    "return" => TokenKind::Return,
                    "if" => TokenKind::If,
                    "else" => TokenKind::Else,
                    "while" => TokenKind::While,
                    "for" => TokenKind::For,
                    "foreach" => TokenKind::Foreach,
                    "as" => TokenKind::As,
                    "true" => TokenKind::True,
                    "false" => TokenKind::False,
                    "null" => TokenKind::Null,
                    "php_eol" => TokenKind::String("\n".into()),
                    _ => TokenKind::Identifier(word),
                }
            }
            '=' if chars.get(i + 1) == Some(&'=') && chars.get(i + 2) == Some(&'=') => {
                i += 3;
                TokenKind::Identical
            }
            '=' if chars.get(i + 1) == Some(&'=') => {
                i += 2;
                TokenKind::Equal
            }
            '<' if chars.get(i + 1) == Some(&'=') => {
                i += 2;
                TokenKind::LessEqual
            }
            '>' if chars.get(i + 1) == Some(&'=') => {
                i += 2;
                TokenKind::GreaterEqual
            }
            '&' if chars.get(i + 1) == Some(&'&') => {
                i += 2;
                TokenKind::AndAnd
            }
            '|' if chars.get(i + 1) == Some(&'|') => {
                i += 2;
                TokenKind::OrOr
            }
            '+' => {
                i += 1;
                TokenKind::Plus
            }
            '-' => {
                i += 1;
                TokenKind::Minus
            }
            '*' => {
                i += 1;
                TokenKind::Star
            }
            '/' => {
                i += 1;
                TokenKind::Slash
            }
            '.' => {
                i += 1;
                TokenKind::Dot
            }
            '=' => {
                i += 1;
                TokenKind::Assign
            }
            '<' => {
                i += 1;
                TokenKind::Less
            }
            '>' => {
                i += 1;
                TokenKind::Greater
            }
            '!' => {
                i += 1;
                TokenKind::Bang
            }
            '[' => {
                i += 1;
                TokenKind::LeftBracket
            }
            ']' => {
                i += 1;
                TokenKind::RightBracket
            }
            '(' => {
                i += 1;
                TokenKind::LeftParen
            }
            ')' => {
                i += 1;
                TokenKind::RightParen
            }
            '{' => {
                i += 1;
                TokenKind::LeftBrace
            }
            '}' => {
                i += 1;
                TokenKind::RightBrace
            }
            ';' => {
                i += 1;
                TokenKind::Semicolon
            }
            ',' => {
                i += 1;
                TokenKind::Comma
            }
            _ => return Err(format!("line {line}: unexpected character '{c}'")),
        };
        tokens.push(Token {
            kind,
            line: start_line,
        });
    }
    tokens.push(Token {
        kind: TokenKind::Eof,
        line,
    });
    Ok(tokens)
}
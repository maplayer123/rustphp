#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Identifier(String),
    Variable(String),
    Number(f64),
    String(String),
    Echo,
    Function,
    Class,
    Namespace,
    Use,
    Declare,
    New,
    Fn,
    Include,
    IncludeOnce,
    Throw,
    Try,
    Switch,
    Case,
    Default,
    Catch,
    Finally,
    Instanceof,
    Require,
    RequireOnce,
    DirMagic,
    ClassMagic,
    Static,
    Public,
    Protected,
    Private,
    DoubleColon,
    Colon,
    Question,
    Ampersand,
    Pipe,
    Ellipsis,
    Arrow,
    FatArrow,
    Coalesce,
    CoalesceAssign,
    PlusAssign,
    MinusAssign,
    StarAssign,
    SlashAssign,
    DotAssign,
    Increment,
    Decrement,
    NotIdentical,
    NotEqual,
    Percent,
    Backslash,
    Return,
    If,
    Else,
    ElseIf,
    Break,
    Continue,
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

fn normalize_heredoc(source: &str) -> String {
    let mut lines = source.split_inclusive('\n').peekable();
    let mut output = String::new();
    while let Some(line) = lines.next() {
        let Some(marker) = line.find("<<<") else {
            output.push_str(line);
            continue;
        };
        let header = &line[marker + 3..];
        let header = header.trim();
        let label = header.trim_matches(|c: char| c == '\'' || c == '"').trim();
        if label.is_empty() || !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            output.push_str(line);
            continue;
        }
        output.push_str(&line[..marker]);
        let mut content = String::new();
        let mut found = false;
        while let Some(next) = lines.next() {
            let trimmed = next.trim();
            if trimmed.strip_prefix(label).is_some_and(|tail| {
                tail.trim_start().starts_with([',', ';', ')']) || tail.trim().is_empty()
            }) {
                let tail = trimmed.strip_prefix(label).unwrap();
                output.push('"');
                output.push_str(
                    &content
                        .replace('\\', "\\\\")
                        .replace('"', "\\\"")
                        .replace('\n', "\\n"),
                );
                output.push('"');
                output.push_str(tail);
                output.push('\n');
                found = true;
                break;
            }
            content.push_str(next);
        }
        if !found {
            return source.to_string();
        }
    }
    output
}

pub fn lex(source: &str) -> Result<Vec<Token>, String> {
    let normalized = normalize_heredoc(source);
    let source = normalized.as_str();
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
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            let start_line = line;
            let mut closed = false;
            while i + 1 < chars.len() {
                if chars[i] == '\n' {
                    line += 1;
                }
                if chars[i] == '*' && chars[i + 1] == '/' {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return Err(format!("line {start_line}: unterminated block comment"));
            }
            continue;
        }
        if c == '#' {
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
                        let escaped = chars[i];
                        match escaped {
                            'n' if quote == '"' => value.push('\n'),
                            'r' if quote == '"' => value.push('\r'),
                            't' if quote == '"' => value.push('\t'),
                            'v' if quote == '"' => value.push('\u{000b}'),
                            'f' if quote == '"' => value.push('\u{000c}'),
                            'e' if quote == '"' => value.push('\u{001b}'),
                            '\\' => value.push('\\'),
                            '\'' if quote == '\'' => value.push('\''),
                            '"' if quote == '"' => value.push('"'),
                            '$' if quote == '"' => value.push('$'),
                            other => {
                                value.push('\\');
                                value.push(other);
                            }
                        }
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
                    "class" => TokenKind::Class,
                    "namespace" => TokenKind::Namespace,
                    "use" => TokenKind::Use,
                    "declare" => TokenKind::Declare,
                    "new" => TokenKind::New,
                    "fn" => TokenKind::Fn,
                    "include" => TokenKind::Include,
                    "include_once" => TokenKind::IncludeOnce,
                    "throw" => TokenKind::Throw,
                    "try" => TokenKind::Try,
                    "switch" => TokenKind::Switch,
                    "case" => TokenKind::Case,
                    "default" => TokenKind::Default,
                    "catch" => TokenKind::Catch,
                    "finally" => TokenKind::Finally,
                    "instanceof" => TokenKind::Instanceof,
                    "require" => TokenKind::Require,
                    "require_once" => TokenKind::RequireOnce,
                    "__dir__" => TokenKind::DirMagic,
                    "__class__" => TokenKind::ClassMagic,
                    "static" => TokenKind::Static,
                    "public" => TokenKind::Public,
                    "protected" => TokenKind::Protected,
                    "private" => TokenKind::Private,
                    "return" => TokenKind::Return,
                    "if" => TokenKind::If,
                    "else" => TokenKind::Else,
                    "elseif" => TokenKind::ElseIf,
                    "break" => TokenKind::Break,
                    "continue" => TokenKind::Continue,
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
            '\\' => {
                i += 1;
                TokenKind::Backslash
            }
            '.' if chars.get(i + 1) == Some(&'.') && chars.get(i + 2) == Some(&'.') => {
                i += 3;
                TokenKind::Ellipsis
            }
            '-' if chars.get(i + 1) == Some(&'>') => {
                i += 2;
                TokenKind::Arrow
            }
            '=' if chars.get(i + 1) == Some(&'>') => {
                i += 2;
                TokenKind::FatArrow
            }
            '?' if chars.get(i + 1) == Some(&'-') && chars.get(i + 2) == Some(&'>') => {
                i += 3;
                TokenKind::Arrow
            }
            '?' if chars.get(i + 1) == Some(&'?') && chars.get(i + 2) == Some(&'=') => {
                i += 3;
                TokenKind::CoalesceAssign
            }
            '?' if chars.get(i + 1) == Some(&'?') => {
                i += 2;
                TokenKind::Coalesce
            }
            '%' => {
                i += 1;
                TokenKind::Percent
            }
            ':' if chars.get(i + 1) == Some(&':') => {
                i += 2;
                TokenKind::DoubleColon
            }
            ':' => {
                i += 1;
                TokenKind::Colon
            }
            '?' => {
                i += 1;
                TokenKind::Question
            }
            '&' if chars.get(i + 1) == Some(&'&') => {
                i += 2;
                TokenKind::AndAnd
            }
            '&' => {
                i += 1;
                TokenKind::Ampersand
            }
            '|' if chars.get(i + 1) == Some(&'|') => {
                i += 2;
                TokenKind::OrOr
            }
            '|' => {
                i += 1;
                TokenKind::Pipe
            }
            '!' if chars.get(i + 1) == Some(&'=') && chars.get(i + 2) == Some(&'=') => {
                i += 3;
                TokenKind::NotIdentical
            }
            '!' if chars.get(i + 1) == Some(&'=') => {
                i += 2;
                TokenKind::NotEqual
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
            '+' if chars.get(i + 1) == Some(&'+') => {
                i += 2;
                TokenKind::Increment
            }
            '+' if chars.get(i + 1) == Some(&'=') => {
                i += 2;
                TokenKind::PlusAssign
            }
            '+' => {
                i += 1;
                TokenKind::Plus
            }
            '-' if chars.get(i + 1) == Some(&'-') => {
                i += 2;
                TokenKind::Decrement
            }
            '-' if chars.get(i + 1) == Some(&'=') => {
                i += 2;
                TokenKind::MinusAssign
            }
            '-' => {
                i += 1;
                TokenKind::Minus
            }
            '*' if chars.get(i + 1) == Some(&'=') => {
                i += 2;
                TokenKind::StarAssign
            }
            '*' => {
                i += 1;
                TokenKind::Star
            }
            '/' if chars.get(i + 1) == Some(&'=') => {
                i += 2;
                TokenKind::SlashAssign
            }
            '/' => {
                i += 1;
                TokenKind::Slash
            }
            '.' if chars.get(i + 1) == Some(&'=') => {
                i += 2;
                TokenKind::DotAssign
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
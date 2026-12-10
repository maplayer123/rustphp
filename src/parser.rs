use crate::{
    ast::{Expr, Method, Op, PropertyDef, Stmt},
    token::{Token, TokenKind},
};
pub struct Parser {
    tokens: Vec<Token>,
    current: usize,
}
impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, current: 0 }
    }
    fn peek(&self) -> &TokenKind {
        &self.tokens[self.current].kind
    }
    fn line(&self) -> usize {
        self.tokens[self.current].line
    }
    fn advance(&mut self) -> TokenKind {
        let k = self.tokens[self.current].kind.clone();
        if !matches!(k, TokenKind::Eof) {
            self.current += 1;
        }
        k
    }
    fn take(&mut self, expected: &TokenKind, what: &str) -> Result<(), String> {
        if std::mem::discriminant(self.peek()) == std::mem::discriminant(expected) {
            self.advance();
            Ok(())
        } else {
            Err(format!("line {}: expected {what}", self.line()))
        }
    }
    pub fn parse(&mut self) -> Result<Vec<Stmt>, String> {
        let mut out = Vec::new();
        while !matches!(self.peek(), TokenKind::Eof) {
            out.push(self.statement()?);
        }
        Ok(out)
    }
    fn parameters(&mut self) -> Result<Vec<String>, String> {
        self.take(&TokenKind::LeftParen, "'('")?;
        let mut params = Vec::new();
        if !matches!(self.peek(), TokenKind::RightParen) {
            loop {
                let mut variadic = false;
                while !matches!(
                    self.peek(),
                    TokenKind::Variable(_) | TokenKind::RightParen | TokenKind::Eof
                ) {
                    if matches!(self.peek(), TokenKind::Ellipsis) {
                        variadic = true;
                    }
                    self.advance();
                }
                let mut param_name = match self.advance() {
                    TokenKind::Variable(param) => {
                        if variadic {
                            format!("...{param}")
                        } else {
                            param
                        }
                    }
                    other => {
                        return Err(format!(
                            "line {}: expected parameter variable, found {other:?}",
                            self.line()
                        ));
                    }
                };
                if matches!(self.peek(), TokenKind::Assign) {
                    self.advance();
                    let default = match self.peek() {
                        TokenKind::LeftBracket => {
                            self.advance();
                            self.take(&TokenKind::RightBracket, "']' in parameter default")?;
                            "array".to_string()
                        }
                        TokenKind::Null => {
                            self.advance();
                            "null".to_string()
                        }
                        TokenKind::True => {
                            self.advance();
                            "true".to_string()
                        }
                        TokenKind::False => {
                            self.advance();
                            "false".to_string()
                        }
                        TokenKind::Number(n) => {
                            let n = *n;
                            self.advance();
                            format!("number:{n}")
                        }
                        TokenKind::String(value) => {
                            let value = value.clone();
                            self.advance();
                            format!("string:{value}")
                        }
                        _ => {
                            while !matches!(
                                self.peek(),
                                TokenKind::Comma | TokenKind::RightParen | TokenKind::Eof
                            ) {
                                self.advance();
                            }
                            "null".to_string()
                        }
                    };
                    param_name.push_str(&format!("={default}"));
                }
                params.push(param_name);
                if !matches!(self.peek(), TokenKind::Comma) {
                    break;
                }
                self.advance();
            }
        }
        self.take(&TokenKind::RightParen, "')' after parameters")?;
        Ok(params)
    }
    fn skip_return_type(&mut self) {
        if matches!(self.peek(), TokenKind::Colon) {
            while !matches!(
                self.peek(),
                TokenKind::LeftBrace | TokenKind::FatArrow | TokenKind::Semicolon | TokenKind::Eof
            ) {
                self.advance();
            }
        }
    }
    fn block(&mut self) -> Result<Vec<Stmt>, String> {
        self.take(&TokenKind::LeftBrace, "'{'")?;
        let mut body = Vec::new();
        while !matches!(self.peek(), TokenKind::RightBrace | TokenKind::Eof) {
            body.push(self.statement()?);
        }
        self.take(&TokenKind::RightBrace, "'}'")?;
        Ok(body)
    }
    fn statement(&mut self) -> Result<Stmt, String> {
        if matches!(self.peek(), TokenKind::LeftBracket)
            && matches!(
                self.tokens.get(self.current + 1).map(|t| &t.kind),
                Some(TokenKind::Variable(_))
            )
        {
            self.advance();
            let mut names = Vec::new();
            loop {
                match self.advance() {
                    TokenKind::Variable(name) => names.push(name),
                    other => {
                        return Err(format!(
                            "line {}: expected destructuring variable, found {other:?}",
                            self.line()
                        ));
                    }
                }
                if !matches!(self.peek(), TokenKind::Comma) {
                    break;
                }
                self.advance();
            }
            self.take(
                &TokenKind::RightBracket,
                "']' after destructuring variables",
            )?;
            self.take(&TokenKind::Assign, "'=' after destructuring target")?;
            let value = self.expression(0)?;
            self.take(&TokenKind::Semicolon, "';' after destructuring assignment")?;
            return Ok(Stmt::Destructure(names, value));
        }
        if matches!(self.peek(), TokenKind::Namespace | TokenKind::Use) {
            let kind = self.advance();
            while !matches!(self.peek(), TokenKind::Semicolon | TokenKind::Eof) {
                self.advance();
            }
            self.take(&TokenKind::Semicolon, "';' after namespace/use declaration")?;
            let _ = kind;
            return Ok(Stmt::Expression(Expr::Null));
        }
        if matches!(self.peek(), TokenKind::Break | TokenKind::Continue) {
            let is_break = matches!(self.advance(), TokenKind::Break);
            self.take(&TokenKind::Semicolon, "';' after break/continue")?;
            return Ok(if is_break {
                Stmt::Break
            } else {
                Stmt::Continue
            });
        }
        if matches!(self.peek(), TokenKind::Switch) {
            self.advance();
            self.take(&TokenKind::LeftParen, "'(' after switch")?;
            let value = self.expression(0)?;
            self.take(&TokenKind::RightParen, "')' after switch value")?;
            self.take(&TokenKind::LeftBrace, "'{' after switch")?;
            let mut cases = Vec::new();
            let mut default = Vec::new();
            while !matches!(self.peek(), TokenKind::RightBrace | TokenKind::Eof) {
                if matches!(self.peek(), TokenKind::Case) {
                    self.advance();
                    let label = self.expression(0)?;
                    self.take(&TokenKind::Colon, "':' after case label")?;
                    let mut body = Vec::new();
                    while !matches!(
                        self.peek(),
                        TokenKind::Case
                            | TokenKind::Default
                            | TokenKind::RightBrace
                            | TokenKind::Eof
                    ) {
                        body.push(self.statement()?);
                    }
                    cases.push((label, body));
                } else if matches!(self.peek(), TokenKind::Default) {
                    self.advance();
                    self.take(&TokenKind::Colon, "':' after default")?;
                    while !matches!(
                        self.peek(),
                        TokenKind::Case | TokenKind::RightBrace | TokenKind::Eof
                    ) {
                        default.push(self.statement()?);
                    }
                } else {
                    return Err(format!(
                        "line {}: expected case/default in switch",
                        self.line()
                    ));
                }
            }
            self.take(&TokenKind::RightBrace, "'}' after switch")?;
            return Ok(Stmt::Switch(value, cases, default));
        }
        if matches!(self.peek(), TokenKind::Try) {
            self.advance();
            let body = self.block()?;
            self.take(&TokenKind::Catch, "catch after try block")?;
            self.take(&TokenKind::LeftParen, "'(' after catch")?;
            let mut exception_type = String::new();
            let mut variable = String::new();
            while !matches!(self.peek(), TokenKind::RightParen | TokenKind::Eof) {
                match self.advance() {
                    TokenKind::Variable(name) => variable = name,
                    TokenKind::Identifier(name) => exception_type = name,
                    _ => {}
                }
            }
            self.take(&TokenKind::RightParen, "')' after catch variable")?;
            let catcher = self.block()?;
            let finally_body = if matches!(self.peek(), TokenKind::Finally) {
                self.advance();
                self.block()?
            } else {
                Vec::new()
            };
            return Ok(Stmt::TryCatch(
                body,
                if variable.is_empty() {
                    exception_type
                } else {
                    variable
                },
                catcher,
                finally_body,
            ));
        }
        if matches!(self.peek(), TokenKind::Throw) {
            self.advance();
            let value = self.expression(0)?;
            self.take(&TokenKind::Semicolon, "';' after throw")?;
            return Ok(Stmt::Throw(value));
        }
        if matches!(
            self.peek(),
            TokenKind::Require
                | TokenKind::RequireOnce
                | TokenKind::Include
                | TokenKind::IncludeOnce
        ) {
            let token = self.advance();
            let once = matches!(token, TokenKind::RequireOnce | TokenKind::IncludeOnce);
            let path = self.expression(0)?;
            self.take(&TokenKind::Semicolon, "';' after include/require")?;
            return Ok(Stmt::Require(path, once));
        }
        if matches!(self.peek(), TokenKind::Declare) {
            self.advance();
            let mut depth = 0usize;
            loop {
                match self.advance() {
                    TokenKind::LeftParen => depth += 1,
                    TokenKind::RightParen => depth = depth.saturating_sub(1),
                    TokenKind::Semicolon if depth == 0 => break,
                    TokenKind::Eof => {
                        return Err(format!(
                            "line {}: unterminated declare statement",
                            self.line()
                        ));
                    }
                    _ => {}
                }
            }
            return Ok(Stmt::Expression(Expr::Null));
        }
        if matches!(self.peek(), TokenKind::Identifier(name) if name == "abstract" || name == "final")
        {
            self.advance();
        }
        if matches!(self.peek(), TokenKind::Static)
            && matches!(
                self.tokens.get(self.current + 1).map(|t| &t.kind),
                Some(TokenKind::Variable(_))
            )
        {
            self.advance();
            let name = match self.advance() {
                TokenKind::Variable(name) => name,
                _ => unreachable!(),
            };
            if matches!(self.peek(), TokenKind::Assign) {
                self.advance();
                let value = self.expression(0)?;
                self.take(&TokenKind::Semicolon, "';' after static variable")?;
                return Ok(Stmt::Assign(name, value));
            }
            self.take(&TokenKind::Semicolon, "';' after static variable")?;
            return Ok(Stmt::Assign(name, Expr::Null));
        }
        if matches!(self.peek(), TokenKind::Class) {
            self.advance();
            let name = match self.advance() {
                TokenKind::Identifier(name) => name,
                other => {
                    return Err(format!(
                        "line {}: expected class name, found {other:?}",
                        self.line()
                    ));
                }
            };
            while !matches!(self.peek(), TokenKind::LeftBrace | TokenKind::Eof) {
                self.advance();
            }
            self.take(&TokenKind::LeftBrace, "'{' after class declaration")?;
            let mut methods = Vec::new();
            let mut constants = Vec::new();
            let mut properties = Vec::new();
            while !matches!(self.peek(), TokenKind::RightBrace | TokenKind::Eof) {
                let mut is_static = false;
                loop {
                    match self.peek() {
                        TokenKind::Public | TokenKind::Protected | TokenKind::Private => {
                            self.advance();
                        }
                        TokenKind::Static => {
                            self.advance();
                            is_static = true;
                        }
                        _ => break,
                    }
                }
                if matches!(self.peek(), TokenKind::Identifier(word) if word.eq_ignore_ascii_case("const"))
                {
                    self.advance();
                    let constant = match self.advance() {
                        TokenKind::Identifier(name) => name,
                        other => {
                            return Err(format!(
                                "line {}: expected class constant name, found {other:?}",
                                self.line()
                            ));
                        }
                    };
                    self.take(&TokenKind::Assign, "'=' after class constant")?;
                    let value = self.expression(0)?;
                    self.take(&TokenKind::Semicolon, "';' after class constant")?;
                    constants.push((constant, value));
                    continue;
                }
                if !matches!(self.peek(), TokenKind::Function) {
                    let mut property_name = None;
                    while !matches!(
                        self.peek(),
                        TokenKind::Semicolon | TokenKind::RightBrace | TokenKind::Eof
                    ) {
                        if let TokenKind::Variable(name) = self.advance() {
                            property_name = Some(name);
                            break;
                        }
                    }
                    if let Some(name) = property_name {
                        let default = if matches!(self.peek(), TokenKind::Assign) {
                            self.advance();
                            Some(self.expression(0)?)
                        } else {
                            None
                        };
                        properties.push(PropertyDef {
                            name,
                            default,
                            is_static,
                        });
                    }
                    while !matches!(
                        self.peek(),
                        TokenKind::Semicolon | TokenKind::RightBrace | TokenKind::Eof
                    ) {
                        self.advance();
                    }
                    if matches!(self.peek(), TokenKind::Semicolon) {
                        self.advance();
                    }
                    continue;
                }
                self.advance();
                let method_name = match self.advance() {
                    TokenKind::Identifier(name) => name,
                    other => {
                        return Err(format!(
                            "line {}: expected method name, found {other:?}",
                            self.line()
                        ));
                    }
                };
                let params = self.parameters()?;
                self.skip_return_type();
                let body = self.block()?;
                methods.push(Method {
                    name: method_name,
                    params,
                    body,
                    is_static,
                });
            }
            self.take(&TokenKind::RightBrace, "'}' after class")?;
            return Ok(Stmt::Class(name, methods, constants, properties));
        }
        if matches!(self.peek(), TokenKind::Function) {
            self.advance();
            let name = match self.advance() {
                TokenKind::Identifier(name) => name,
                other => {
                    return Err(format!(
                        "line {}: expected function name, found {other:?}",
                        self.line()
                    ));
                }
            };
            let params = self.parameters()?;
            self.skip_return_type();
            return Ok(Stmt::Function(name, params, self.block()?));
        }
        if matches!(self.peek(), TokenKind::Return) {
            self.advance();
            let value = if matches!(self.peek(), TokenKind::Semicolon) {
                None
            } else {
                Some(self.expression(0)?)
            };
            self.take(&TokenKind::Semicolon, "';' after return")?;
            return Ok(Stmt::Return(value));
        }
        if matches!(self.peek(), TokenKind::Foreach) {
            self.advance();
            self.take(&TokenKind::LeftParen, "'(' after foreach")?;
            let iterable = self.expression(0)?;
            self.take(&TokenKind::As, "'as' in foreach")?;
            let first_variable = match self.advance() {
                TokenKind::Variable(name) => name,
                other => {
                    return Err(format!(
                        "line {}: expected foreach variable, found {other:?}",
                        self.line()
                    ));
                }
            };
            let (key_variable, variable) = if matches!(self.peek(), TokenKind::FatArrow) {
                self.advance();
                let value = match self.advance() {
                    TokenKind::Variable(name) => name,
                    other => {
                        return Err(format!(
                            "line {}: expected foreach value variable, found {other:?}",
                            self.line()
                        ));
                    }
                };
                (Some(first_variable), value)
            } else {
                (None, first_variable)
            };
            self.take(&TokenKind::RightParen, "')' after foreach")?;
            return Ok(Stmt::Foreach(
                iterable,
                key_variable,
                variable,
                self.block()?,
            ));
        }
        if matches!(self.peek(), TokenKind::While) {
            self.advance();
            self.take(&TokenKind::LeftParen, "'('")?;
            let condition = self.expression(0)?;
            self.take(&TokenKind::RightParen, "')'")?;
            return Ok(Stmt::While(condition, self.block()?));
        }
        if matches!(self.peek(), TokenKind::For) {
            self.advance();
            self.take(&TokenKind::LeftParen, "'('")?;
            let init = if matches!(self.peek(), TokenKind::Semicolon) {
                None
            } else {
                Some(Box::new(self.for_clause()?))
            };
            self.take(&TokenKind::Semicolon, "';'")?;
            let condition = if matches!(self.peek(), TokenKind::Semicolon) {
                None
            } else {
                Some(self.expression(0)?)
            };
            self.take(&TokenKind::Semicolon, "';'")?;
            let update = if matches!(self.peek(), TokenKind::RightParen) {
                None
            } else {
                Some(Box::new(self.for_clause()?))
            };
            self.take(&TokenKind::RightParen, "')'")?;
            return Ok(Stmt::For(init, condition, update, self.block()?));
        }
        if matches!(self.peek(), TokenKind::If) {
            self.advance();
            self.take(&TokenKind::LeftParen, "'('")?;
            let condition = self.expression(0)?;
            self.take(&TokenKind::RightParen, "')'")?;
            return self.if_tail(condition);
        }
        if matches!(self.peek(), TokenKind::Echo) {
            self.advance();
            let mut values = vec![self.expression(0)?];
            while matches!(self.peek(), TokenKind::Comma) {
                self.advance();
                values.push(self.expression(0)?);
            }
            self.take(&TokenKind::Semicolon, "';'")?;
            return Ok(Stmt::Echo(values));
        }
        if let TokenKind::Variable(name) = self.peek().clone() {
            if matches!(
                self.tokens.get(self.current + 1).map(|t| &t.kind),
                Some(TokenKind::Assign)
            ) {
                self.advance();
                self.advance();
                let value = self.expression(0)?;
                self.take(&TokenKind::Semicolon, "';'")?;
                return Ok(Stmt::Assign(name, value));
            }
        }
        if let TokenKind::Variable(name) = self.peek().clone() {
            if matches!(
                self.tokens.get(self.current + 1).map(|t| &t.kind),
                Some(TokenKind::LeftBracket)
            ) {
                self.advance();
                self.advance();
                if matches!(self.peek(), TokenKind::RightBracket) {
                    self.advance();
                    self.take(&TokenKind::Assign, "'=' after []")?;
                    let value = self.expression(0)?;
                    self.take(&TokenKind::Semicolon, "';'")?;
                    return Ok(Stmt::ArrayPush(name, value));
                }
                let index = self.expression(0)?;
                self.take(&TokenKind::RightBracket, "']'")?;
                let mut indexes = vec![index.clone()];
                while matches!(self.peek(), TokenKind::LeftBracket)
                    && !matches!(
                        self.tokens.get(self.current + 1).map(|t| &t.kind),
                        Some(TokenKind::RightBracket)
                    )
                {
                    self.advance();
                    indexes.push(self.expression(0)?);
                    self.take(&TokenKind::RightBracket, "']' after nested array index")?;
                }
                if indexes.len() > 1 {
                    let append = matches!(self.peek(), TokenKind::LeftBracket)
                        && matches!(
                            self.tokens.get(self.current + 1).map(|t| &t.kind),
                            Some(TokenKind::RightBracket)
                        );
                    if append {
                        self.advance();
                        self.advance();
                    }
                    self.take(&TokenKind::Assign, "'=' after nested array indexes")?;
                    let value = self.expression(0)?;
                    self.take(&TokenKind::Semicolon, "';'")?;
                    return Ok(if append {
                        Stmt::ArrayAppendPath(name, indexes, value)
                    } else {
                        Stmt::ArraySetPath(name, indexes, value)
                    });
                }
                if matches!(self.peek(), TokenKind::LeftBracket)
                    && matches!(
                        self.tokens.get(self.current + 1).map(|t| &t.kind),
                        Some(TokenKind::RightBracket)
                    )
                {
                    self.advance();
                    self.advance();
                    self.take(&TokenKind::Assign, "'=' after array append")?;
                    let value = self.expression(0)?;
                    self.take(&TokenKind::Semicolon, "';'")?;
                    return Ok(Stmt::ArrayAppendIndex(name, index, value));
                }
                self.take(&TokenKind::Assign, "'=' after array index")?;
                let value = self.expression(0)?;
                self.take(&TokenKind::Semicolon, "';'")?;
                return Ok(Stmt::ArraySet(name, index, value));
            }
        }
        let expr = self.expression(0)?;
        self.take(&TokenKind::Semicolon, "';'")?;
        Ok(Stmt::Expression(expr))
    }
    fn if_tail(&mut self, condition: Expr) -> Result<Stmt, String> {
        let yes = self.block()?;
        let no = if matches!(self.peek(), TokenKind::ElseIf) {
            self.advance();
            self.take(&TokenKind::LeftParen, "'(' after elseif")?;
            let next_condition = self.expression(0)?;
            self.take(&TokenKind::RightParen, "')' after elseif condition")?;
            vec![self.if_tail(next_condition)?]
        } else if matches!(self.peek(), TokenKind::Else) {
            self.advance();
            if matches!(self.peek(), TokenKind::If) {
                self.advance();
                self.take(&TokenKind::LeftParen, "'(' after else if")?;
                let next_condition = self.expression(0)?;
                self.take(&TokenKind::RightParen, "')' after else if condition")?;
                vec![self.if_tail(next_condition)?]
            } else {
                self.block()?
            }
        } else {
            Vec::new()
        };
        Ok(Stmt::If(condition, yes, no))
    }
    fn for_clause(&mut self) -> Result<Stmt, String> {
        if let TokenKind::Variable(name) = self.peek().clone() {
            if matches!(
                self.tokens.get(self.current + 1).map(|t| &t.kind),
                Some(TokenKind::Assign)
            ) {
                self.advance();
                self.advance();
                return Ok(Stmt::Assign(name, self.expression(0)?));
            }
        }
        Ok(Stmt::Expression(self.expression(0)?))
    }
    fn arguments(&mut self) -> Result<Vec<Expr>, String> {
        self.take(&TokenKind::LeftParen, "'('")?;
        let mut args = Vec::new();
        if !matches!(self.peek(), TokenKind::RightParen) {
            loop {
                let spread = matches!(self.peek(), TokenKind::Ellipsis);
                while matches!(self.peek(), TokenKind::Ellipsis | TokenKind::Ampersand) {
                    self.advance();
                }
                let expression = self.expression(0)?;
                args.push(if spread {
                    Expr::Spread(Box::new(expression))
                } else {
                    expression
                });
                if !matches!(self.peek(), TokenKind::Comma) {
                    break;
                }
                self.advance();
                if matches!(self.peek(), TokenKind::RightParen) {
                    break;
                }
            }
        }
        self.take(&TokenKind::RightParen, "')' after arguments")?;
        Ok(args)
    }
    fn closure_captures(&mut self) -> Result<Vec<String>, String> {
        let use_clause = matches!(self.peek(), TokenKind::Use)
            || matches!(self.peek(), TokenKind::Identifier(name) if name.eq_ignore_ascii_case("use"));
        if !use_clause {
            return Ok(Vec::new());
        }
        self.advance();
        self.take(&TokenKind::LeftParen, "'(' after closure use")?;
        let mut names = Vec::new();
        while !matches!(self.peek(), TokenKind::RightParen | TokenKind::Eof) {
            let by_reference = if matches!(self.peek(), TokenKind::Ampersand) {
                self.advance();
                true
            } else {
                false
            };
            match self.advance() {
                TokenKind::Variable(name) => names.push(if by_reference {
                    format!("&{name}")
                } else {
                    name
                }),
                other => {
                    return Err(format!(
                        "line {}: expected captured variable, found {other:?}",
                        self.line()
                    ));
                }
            }
            if !matches!(self.peek(), TokenKind::Comma) {
                break;
            }
            self.advance();
        }
        self.take(&TokenKind::RightParen, "')' after closure captures")?;
        Ok(names)
    }
    fn expression(&mut self, min_bp: u8) -> Result<Expr, String> {
        let mut lhs = match self.advance() {
            TokenKind::Number(n) => Expr::Number(n),
            TokenKind::String(s) => Expr::String(s),
            TokenKind::True => Expr::Bool(true),
            TokenKind::False => Expr::Bool(false),
            TokenKind::Null => Expr::Null,
            TokenKind::DirMagic => Expr::MagicDir,
            TokenKind::ClassMagic => Expr::ClassMagic,
            TokenKind::Variable(n) => Expr::Variable(n),
            TokenKind::LeftBracket => {
                let mut values = Vec::new();
                let mut keyed = Vec::new();
                let mut is_map = false;
                while !matches!(self.peek(), TokenKind::RightBracket | TokenKind::Eof) {
                    let first = self.expression(0)?;
                    if matches!(self.peek(), TokenKind::FatArrow) {
                        self.advance();
                        let value = self.expression(0)?;
                        keyed.push((first, value));
                        is_map = true;
                    } else {
                        values.push(first);
                    }
                    if !matches!(self.peek(), TokenKind::Comma) {
                        break;
                    }
                    self.advance();
                }
                self.take(&TokenKind::RightBracket, "']' after array values")?;
                if is_map {
                    for value in values {
                        keyed.push((Expr::Number(keyed.len() as f64), value));
                    }
                    Expr::Map(keyed)
                } else {
                    Expr::Array(values)
                }
            }
            TokenKind::Static if matches!(self.peek(), TokenKind::Fn) => {
                self.advance();
                let params = self.parameters()?;
                self.skip_return_type();
                self.take(
                    &TokenKind::FatArrow,
                    "'=>' after static arrow function parameters",
                )?;
                Expr::ArrowClosure(params, Box::new(self.expression(0)?))
            }
            TokenKind::Static if matches!(self.peek(), TokenKind::Function) => {
                self.advance();
                let params = self.parameters()?;
                let captures = self.closure_captures()?;
                self.skip_return_type();
                Expr::Closure(params, captures, self.block()?)
            }
            TokenKind::Fn => {
                let params = self.parameters()?;
                self.take(&TokenKind::FatArrow, "'=>' after arrow function parameters")?;
                Expr::ArrowClosure(params, Box::new(self.expression(0)?))
            }
            TokenKind::Function => {
                let params = self.parameters()?;
                let captures = self.closure_captures()?;
                self.skip_return_type();
                Expr::Closure(params, captures, self.block()?)
            }
            TokenKind::Backslash => {
                let name = match self.advance() {
                    TokenKind::Identifier(name) => name,
                    other => {
                        return Err(format!(
                            "line {}: expected global name, found {other:?}",
                            self.line()
                        ));
                    }
                };
                if matches!(self.peek(), TokenKind::LeftParen) {
                    Expr::Call(name, self.arguments()?)
                } else {
                    Expr::Constant(name)
                }
            }
            TokenKind::New => {
                let mut class_expr = self.advance();
                if matches!(class_expr, TokenKind::Backslash) {
                    class_expr = self.advance();
                }
                let args = if matches!(self.peek(), TokenKind::LeftParen) {
                    self.arguments()?
                } else {
                    Vec::new()
                };
                match class_expr {
                    TokenKind::Identifier(name) => Expr::New(name, args),
                    TokenKind::Variable(name) => {
                        Expr::NewDynamic(Box::new(Expr::Variable(name)), args)
                    }
                    other => {
                        return Err(format!(
                            "line {}: expected class name after new, found {other:?}",
                            self.line()
                        ));
                    }
                }
            }
            TokenKind::Identifier(name) if matches!(self.peek(), TokenKind::DoubleColon) => {
                self.advance();
                match self.advance() {
                    TokenKind::Variable(property) => Expr::StaticProperty(name, property),
                    TokenKind::Identifier(method)
                        if matches!(self.peek(), TokenKind::LeftParen) =>
                    {
                        Expr::StaticCall(name, method, self.arguments()?)
                    }
                    TokenKind::Identifier(constant) => Expr::ClassConst(name, constant),
                    TokenKind::Class => Expr::ClassName(name),
                    other => {
                        return Err(format!(
                            "line {}: expected static member name, found {other:?}",
                            self.line()
                        ));
                    }
                }
            }
            TokenKind::Identifier(name) if matches!(self.peek(), TokenKind::LeftParen) => {
                Expr::Call(name, self.arguments()?)
            }
            TokenKind::Identifier(name) => Expr::Constant(name),
            TokenKind::Increment => Expr::PrefixIncrement(Box::new(self.expression(9)?), true),
            TokenKind::Decrement => Expr::PrefixIncrement(Box::new(self.expression(9)?), false),
            TokenKind::Minus => Expr::UnaryMinus(Box::new(self.expression(9)?)),
            TokenKind::Bang => Expr::Not(Box::new(self.expression(9)?)),
            TokenKind::LeftParen if matches!(self.tokens.get(self.current).map(|t| &t.kind), Some(TokenKind::Identifier(name)) if ["bool", "boolean", "int", "integer", "float", "double", "string", "array", "object", "unset"].contains(&name.to_ascii_lowercase().as_str())) =>
            {
                let kind = match self.advance() {
                    TokenKind::Identifier(name) => name.to_ascii_lowercase(),
                    _ => unreachable!(),
                };
                self.take(&TokenKind::RightParen, "')' after cast")?;
                Expr::Cast(kind, Box::new(self.expression(9)?))
            }
            TokenKind::LeftParen => {
                let e = self.expression(0)?;
                self.take(&TokenKind::RightParen, "')'")?;
                e
            }
            other => {
                return Err(format!(
                    "line {}: expected expression, found {other:?}",
                    self.line()
                ));
            }
        };
        loop {
            if matches!(self.peek(), TokenKind::Increment | TokenKind::Decrement) {
                let increment = matches!(self.advance(), TokenKind::Increment);
                lhs = Expr::PostIncrement(Box::new(lhs), increment);
                continue;
            }
            if matches!(self.peek(), TokenKind::Arrow) {
                self.advance();
                if matches!(self.peek(), TokenKind::LeftBrace) {
                    self.advance();
                    let method_expr = self.expression(0)?;
                    self.take(&TokenKind::RightBrace, "'}' after dynamic method name")?;
                    if matches!(self.peek(), TokenKind::LeftParen) {
                        let args = self.arguments()?;
                        lhs = Expr::DynamicMethodCall(Box::new(lhs), Box::new(method_expr), args);
                    } else {
                        lhs = Expr::DynamicProperty(Box::new(lhs), Box::new(method_expr));
                    }
                } else {
                    let member = self.advance();
                    if let TokenKind::Variable(name) = member {
                        let args = if matches!(self.peek(), TokenKind::LeftParen) {
                            self.arguments()?
                        } else {
                            Vec::new()
                        };
                        lhs = Expr::DynamicMethodCall(
                            Box::new(lhs),
                            Box::new(Expr::Variable(name)),
                            args,
                        );
                    } else if let TokenKind::Identifier(method) = member {
                        if matches!(self.peek(), TokenKind::LeftParen) {
                            lhs = Expr::MethodCall(Box::new(lhs), method, self.arguments()?);
                        } else {
                            lhs = Expr::Property(Box::new(lhs), method);
                        }
                    } else {
                        return Err(format!(
                            "line {}: expected property or method name",
                            self.line()
                        ));
                    }
                }
                continue;
            }
            if matches!(self.peek(), TokenKind::LeftParen) {
                let args = self.arguments()?;
                lhs = Expr::Invoke(Box::new(lhs), args);
                continue;
            }
            if matches!(self.peek(), TokenKind::LeftBracket) {
                self.advance();
                if matches!(self.peek(), TokenKind::RightBracket) {
                    self.advance();
                    lhs = Expr::Append(Box::new(lhs));
                } else {
                    let index = self.expression(0)?;
                    self.take(&TokenKind::RightBracket, "']' after array index")?;
                    lhs = Expr::Index(Box::new(lhs), Box::new(index));
                }
                continue;
            }
            if matches!(self.peek(), TokenKind::Question) && min_bp <= 1 {
                self.advance();
                let yes = if matches!(self.peek(), TokenKind::Colon) {
                    lhs.clone()
                } else {
                    self.expression(0)?
                };
                self.take(&TokenKind::Colon, "':' in ternary expression")?;
                let no = self.expression(1)?;
                lhs = Expr::Ternary(Box::new(lhs), Box::new(yes), Box::new(no));
                continue;
            }
            if matches!(self.peek(), TokenKind::Instanceof) {
                if 7 < min_bp {
                    break;
                }
                self.advance();
                let class = match self.advance() {
                    TokenKind::Identifier(name) => name,
                    other => {
                        return Err(format!(
                            "line {}: expected class name after instanceof, found {other:?}",
                            self.line()
                        ));
                    }
                };
                lhs = Expr::InstanceOf(Box::new(lhs), class);
                continue;
            }
            let (l, r, op) = match self.peek() {
                TokenKind::PlusAssign
                | TokenKind::MinusAssign
                | TokenKind::StarAssign
                | TokenKind::SlashAssign
                | TokenKind::DotAssign => {
                    let token = self.advance();
                    let rhs = self.expression(0)?;
                    let op = match token {
                        TokenKind::PlusAssign => Op::Add,
                        TokenKind::MinusAssign => Op::Subtract,
                        TokenKind::StarAssign => Op::Multiply,
                        TokenKind::SlashAssign => Op::Divide,
                        _ => Op::Concat,
                    };
                    lhs = Expr::AssignExpr(
                        Box::new(lhs.clone()),
                        Box::new(Expr::Binary(Box::new(lhs), op, Box::new(rhs))),
                    );
                    continue;
                }
                TokenKind::CoalesceAssign => {
                    self.advance();
                    let rhs = self.expression(0)?;
                    lhs = Expr::AssignExpr(
                        Box::new(lhs.clone()),
                        Box::new(Expr::Coalesce(Box::new(lhs), Box::new(rhs))),
                    );
                    continue;
                }
                TokenKind::Assign => {
                    if 0 < min_bp {
                        break;
                    }
                    self.advance();
                    let rhs = self.expression(0)?;
                    lhs = Expr::AssignExpr(Box::new(lhs), Box::new(rhs));
                    continue;
                }
                TokenKind::Coalesce => (2, 2, Op::Coalesce),
                TokenKind::OrOr => (1, 2, Op::Or),
                TokenKind::AndAnd => (3, 4, Op::And),
                TokenKind::Equal => (5, 6, Op::Equal),
                TokenKind::Identical => (5, 6, Op::Identical),
                TokenKind::NotIdentical => (5, 6, Op::NotIdentical),
                TokenKind::NotEqual => (5, 6, Op::NotEqual),
                TokenKind::Ampersand => (6, 7, Op::BitAnd),
                TokenKind::Pipe => (1, 2, Op::BitOr),
                TokenKind::Less => (7, 8, Op::Less),
                TokenKind::LessEqual => (7, 8, Op::LessEqual),
                TokenKind::Greater => (7, 8, Op::Greater),
                TokenKind::GreaterEqual => (7, 8, Op::GreaterEqual),
                TokenKind::Dot => (9, 10, Op::Concat),
                TokenKind::Plus => (11, 12, Op::Add),
                TokenKind::Minus => (11, 12, Op::Subtract),
                TokenKind::Star => (13, 14, Op::Multiply),
                TokenKind::Slash => (13, 14, Op::Divide),
                TokenKind::Percent => (13, 14, Op::Modulo),
                _ => break,
            };
            if l < min_bp {
                break;
            }
            self.advance();
            let rhs = self.expression(r)?;
            lhs = Expr::Binary(Box::new(lhs), op, Box::new(rhs));
        }
        Ok(lhs)
    }
}
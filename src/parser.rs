use crate::{
    ast::{Expr, Op, Stmt},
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
            self.take(&TokenKind::LeftParen, "'(' after function name")?;
            let mut params = Vec::new();
            if !matches!(self.peek(), TokenKind::RightParen) {
                loop {
                    match self.advance() {
                        TokenKind::Variable(param) => params.push(param),
                        other => {
                            return Err(format!(
                                "line {}: expected parameter variable, found {other:?}",
                                self.line()
                            ));
                        }
                    }
                    if !matches!(self.peek(), TokenKind::Comma) {
                        break;
                    }
                    self.advance();
                }
            }
            self.take(&TokenKind::RightParen, "')' after parameters")?;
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
            let variable = match self.advance() {
                TokenKind::Variable(name) => name,
                other => {
                    return Err(format!(
                        "line {}: expected foreach variable, found {other:?}",
                        self.line()
                    ));
                }
            };
            self.take(&TokenKind::RightParen, "')' after foreach")?;
            return Ok(Stmt::Foreach(iterable, variable, self.block()?));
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
            let yes = self.block()?;
            let no = if matches!(self.peek(), TokenKind::Else) {
                self.advance();
                if matches!(self.peek(), TokenKind::If) {
                    vec![self.statement()?]
                } else {
                    self.block()?
                }
            } else {
                Vec::new()
            };
            return Ok(Stmt::If(condition, yes, no));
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
    fn expression(&mut self, min_bp: u8) -> Result<Expr, String> {
        let mut lhs = match self.advance() {
            TokenKind::Number(n) => Expr::Number(n),
            TokenKind::String(s) => Expr::String(s),
            TokenKind::True => Expr::Bool(true),
            TokenKind::False => Expr::Bool(false),
            TokenKind::Null => Expr::Null,
            TokenKind::Variable(n) => Expr::Variable(n),
            TokenKind::LeftBracket => {
                let mut values = Vec::new();
                if !matches!(self.peek(), TokenKind::RightBracket) {
                    values.push(self.expression(0)?);
                    while matches!(self.peek(), TokenKind::Comma) {
                        self.advance();
                        if matches!(self.peek(), TokenKind::RightBracket) {
                            break;
                        }
                        values.push(self.expression(0)?);
                    }
                }
                self.take(&TokenKind::RightBracket, "']' after array values")?;
                Expr::Array(values)
            }
            TokenKind::Identifier(name) => {
                self.take(&TokenKind::LeftParen, "'(' after function name")?;
                let mut args = Vec::new();
                if !matches!(self.peek(), TokenKind::RightParen) {
                    args.push(self.expression(0)?);
                    while matches!(self.peek(), TokenKind::Comma) {
                        self.advance();
                        args.push(self.expression(0)?);
                    }
                }
                self.take(&TokenKind::RightParen, "')' after function arguments")?;
                Expr::Call(name, args)
            }
            TokenKind::Minus => Expr::UnaryMinus(Box::new(self.expression(9)?)),
            TokenKind::Bang => Expr::Not(Box::new(self.expression(9)?)),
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
            if matches!(self.peek(), TokenKind::LeftBracket) {
                self.advance();
                let index = self.expression(0)?;
                self.take(&TokenKind::RightBracket, "']' after array index")?;
                lhs = Expr::Index(Box::new(lhs), Box::new(index));
                continue;
            }
            let (l, r, op) = match self.peek() {
                TokenKind::OrOr => (1, 2, Op::Or),
                TokenKind::AndAnd => (3, 4, Op::And),
                TokenKind::Equal => (5, 6, Op::Equal),
                TokenKind::Identical => (5, 6, Op::Identical),
                TokenKind::Less => (7, 8, Op::Less),
                TokenKind::LessEqual => (7, 8, Op::LessEqual),
                TokenKind::Greater => (7, 8, Op::Greater),
                TokenKind::GreaterEqual => (7, 8, Op::GreaterEqual),
                TokenKind::Dot => (9, 10, Op::Concat),
                TokenKind::Plus => (11, 12, Op::Add),
                TokenKind::Minus => (11, 12, Op::Subtract),
                TokenKind::Star => (13, 14, Op::Multiply),
                TokenKind::Slash => (13, 14, Op::Divide),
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
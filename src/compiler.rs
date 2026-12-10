use crate::ast::{Expr, Op, Stmt};

#[derive(Debug, Clone)]
pub enum Instruction {
    Constant(Constant),
    Load(String),
    Call(String, usize),
    MakeArray(usize),
    ArrayGet,
    ArrayLen,
    ArrayPush(String),
    ArraySet(String),
    Store(String),
    Negate,
    Not,
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    Concat,
    Equal,
    Identical,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Print,
    Pop,
    Dup,
    Jump(usize),
    JumpIfFalse(usize),
    Halt,
}
#[derive(Debug, Clone)]
pub enum Constant {
    Number(f64),
    String(String),
    Bool(bool),
    Null,
}

pub struct Compiler {
    code: Vec<Instruction>,
    temp_counter: usize,
}
impl Compiler {
    pub fn new() -> Self {
        Self {
            code: Vec::new(),
            temp_counter: 0,
        }
    }
    pub fn compile(mut self, statements: &[Stmt]) -> Vec<Instruction> {
        for statement in statements {
            self.statement(statement);
        }
        self.code.push(Instruction::Halt);
        self.code
    }
    fn emit(&mut self, instruction: Instruction) -> usize {
        let at = self.code.len();
        self.code.push(instruction);
        at
    }
    fn patch(&mut self, at: usize, target: usize) {
        match &mut self.code[at] {
            Instruction::Jump(to) | Instruction::JumpIfFalse(to) => *to = target,
            _ => unreachable!("patch target must be a jump"),
        }
    }
    fn statement(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Function(..)
            | Stmt::Class(..)
            | Stmt::Require(..)
            | Stmt::Throw(..)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::TryCatch(..)
            | Stmt::Switch(..)
            | Stmt::Destructure(..)
            | Stmt::ArraySetPath(..)
            | Stmt::ArrayAppendPath(..)
            | Stmt::Return(..) => {}
            Stmt::ArrayPush(name, expr) => {
                self.expression(expr);
                self.emit(Instruction::ArrayPush(name.clone()));
            }
            Stmt::ArrayAppendIndex(..) => {
                self.emit(Instruction::Constant(Constant::Null));
            }
            Stmt::ArraySet(name, index, expr) => {
                self.expression(index);
                self.expression(expr);
                self.emit(Instruction::ArraySet(name.clone()));
            }
            Stmt::Foreach(iterable, _key_variable, variable, body) => {
                let id = self.temp_counter;
                self.temp_counter += 1;
                let array_name = format!("__foreach_array_{id}");
                let index_name = format!("__foreach_index_{id}");
                self.expression(iterable);
                self.emit(Instruction::Store(array_name.clone()));
                self.emit(Instruction::Constant(Constant::Number(0.0)));
                self.emit(Instruction::Store(index_name.clone()));
                let start = self.code.len();
                self.emit(Instruction::Load(index_name.clone()));
                self.emit(Instruction::Load(array_name.clone()));
                self.emit(Instruction::ArrayLen);
                self.emit(Instruction::Less);
                let exit = self.emit(Instruction::JumpIfFalse(usize::MAX));
                self.emit(Instruction::Load(array_name));
                self.emit(Instruction::Load(index_name.clone()));
                self.emit(Instruction::ArrayGet);
                self.emit(Instruction::Store(variable.clone()));
                for statement in body {
                    self.statement(statement);
                }
                self.emit(Instruction::Load(index_name.clone()));
                self.emit(Instruction::Constant(Constant::Number(1.0)));
                self.emit(Instruction::Add);
                self.emit(Instruction::Store(index_name));
                self.emit(Instruction::Jump(start));
                self.patch(exit, self.code.len());
            }
            Stmt::Echo(expressions) => {
                for expr in expressions {
                    self.expression(expr);
                    self.emit(Instruction::Print);
                }
            }
            Stmt::Assign(name, expr) => {
                self.expression(expr);
                self.emit(Instruction::Store(name.clone()));
            }
            Stmt::Expression(expr) => {
                self.expression(expr);
                self.emit(Instruction::Pop);
            }
            Stmt::If(condition, yes, no) => {
                self.expression(condition);
                let branch = self.emit(Instruction::JumpIfFalse(usize::MAX));
                for s in yes {
                    self.statement(s);
                }
                if no.is_empty() {
                    self.patch(branch, self.code.len());
                } else {
                    let end = self.emit(Instruction::Jump(usize::MAX));
                    self.patch(branch, self.code.len());
                    for s in no {
                        self.statement(s);
                    }
                    self.patch(end, self.code.len());
                }
            }
            Stmt::While(condition, body) => {
                let start = self.code.len();
                self.expression(condition);
                let exit = self.emit(Instruction::JumpIfFalse(usize::MAX));
                for s in body {
                    self.statement(s);
                }
                self.emit(Instruction::Jump(start));
                self.patch(exit, self.code.len());
            }
            Stmt::For(init, condition, update, body) => {
                if let Some(init) = init {
                    self.statement(init);
                }
                let start = self.code.len();
                let exit = if let Some(condition) = condition {
                    self.expression(condition);
                    Some(self.emit(Instruction::JumpIfFalse(usize::MAX)))
                } else {
                    None
                };
                for s in body {
                    self.statement(s);
                }
                if let Some(update) = update {
                    self.statement(update);
                }
                self.emit(Instruction::Jump(start));
                if let Some(exit) = exit {
                    self.patch(exit, self.code.len());
                }
            }
        }
    }
    fn expression(&mut self, expr: &Expr) {
        match expr {
            Expr::Array(items) => {
                for item in items {
                    self.expression(item);
                }
                self.emit(Instruction::MakeArray(items.len()));
            }
            Expr::Map(items) => {
                for (_, value) in items {
                    self.expression(value);
                }
                self.emit(Instruction::MakeArray(items.len()));
            }
            Expr::Spread(value) => self.expression(value),
            Expr::Index(array, index) => {
                self.expression(array);
                self.expression(index);
                self.emit(Instruction::ArrayGet);
            }
            Expr::Append(_) => {
                self.emit(Instruction::Constant(Constant::Null));
            }
            Expr::Number(n) => {
                self.emit(Instruction::Constant(Constant::Number(*n)));
            }
            Expr::String(s) => {
                self.emit(Instruction::Constant(Constant::String(s.clone())));
            }
            Expr::Bool(b) => {
                self.emit(Instruction::Constant(Constant::Bool(*b)));
            }
            Expr::Null => {
                self.emit(Instruction::Constant(Constant::Null));
            }
            Expr::Variable(name) => {
                self.emit(Instruction::Load(name.clone()));
            }
            Expr::Call(name, args) => {
                for arg in args {
                    self.expression(arg);
                }
                self.emit(Instruction::Call(name.clone(), args.len()));
            }
            Expr::MethodCall(_, _, _)
            | Expr::DynamicMethodCall(_, _, _)
            | Expr::AssignExpr(_, _)
            | Expr::Coalesce(_, _)
            | Expr::Ternary(_, _, _) => {
                self.emit(Instruction::Constant(Constant::Null));
            }
            Expr::StaticCall(class, method, args) => {
                for arg in args {
                    self.expression(arg);
                }
                self.emit(Instruction::Call(format!("{class}::{method}"), args.len()));
            }
            Expr::Closure(..)
            | Expr::MagicDir
            | Expr::StaticProperty(..)
            | Expr::Property(..)
            | Expr::DynamicProperty(..)
            | Expr::New(..)
            | Expr::NewDynamic(..)
            | Expr::ClassName(..)
            | Expr::PostIncrement(..)
            | Expr::InstanceOf(..)
            | Expr::ClassMagic
            | Expr::Constant(..)
            | Expr::PrefixIncrement(..)
            | Expr::ClassConst(..)
            | Expr::Cast(..)
            | Expr::ArrowClosure(..) => {
                self.emit(Instruction::Constant(Constant::Null));
            }
            Expr::Invoke(callable, args) => {
                self.expression(callable);
                for arg in args {
                    self.expression(arg);
                }
                self.emit(Instruction::Call("__invoke".into(), args.len() + 1));
            }
            Expr::UnaryMinus(value) => {
                self.expression(value);
                self.emit(Instruction::Negate);
            }
            Expr::Not(value) => {
                self.expression(value);
                self.emit(Instruction::Not);
            }
            Expr::Binary(left, op, right) => {
                if matches!(op, Op::And) {
                    self.expression(left);
                    self.emit(Instruction::Dup);
                    let end = self.emit(Instruction::JumpIfFalse(usize::MAX));
                    self.emit(Instruction::Pop);
                    self.expression(right);
                    self.patch(end, self.code.len());
                    return;
                }
                if matches!(op, Op::Or) {
                    self.expression(left);
                    self.emit(Instruction::Dup);
                    let evaluate_right = self.emit(Instruction::JumpIfFalse(usize::MAX));
                    let end = self.emit(Instruction::Jump(usize::MAX));
                    self.patch(evaluate_right, self.code.len());
                    self.emit(Instruction::Pop);
                    self.expression(right);
                    self.patch(end, self.code.len());
                    return;
                }
                self.expression(left);
                self.expression(right);
                self.emit(match op {
                    Op::Add => Instruction::Add,
                    Op::Subtract => Instruction::Subtract,
                    Op::Multiply => Instruction::Multiply,
                    Op::Divide => Instruction::Divide,
                    Op::Modulo => Instruction::Modulo,
                    Op::Coalesce => Instruction::Pop,
                    Op::Concat => Instruction::Concat,
                    Op::Equal => Instruction::Equal,
                    Op::Identical | Op::NotIdentical | Op::NotEqual => Instruction::Identical,
                    Op::BitAnd | Op::BitOr => Instruction::Add,
                    Op::Less => Instruction::Less,
                    Op::LessEqual => Instruction::LessEqual,
                    Op::Greater => Instruction::Greater,
                    Op::GreaterEqual => Instruction::GreaterEqual,
                    Op::And | Op::Or => {
                        unreachable!("short-circuit ops handled above")
                    }
                });
            }
        }
    }
}

pub fn disassemble(code: &[Instruction]) -> String {
    let mut out = String::new();
    for (i, instruction) in code.iter().enumerate() {
        use std::fmt::Write;
        let _ = writeln!(&mut out, "{i:04}  {instruction:?}");
    }
    out
}
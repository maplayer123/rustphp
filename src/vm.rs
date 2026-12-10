use crate::compiler::{Constant, Instruction};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Number(f64),
    String(String),
    Bool(bool),
    Null,
    Array(Vec<Value>),
}
impl Value {
    fn number(&self) -> f64 {
        match self {
            Self::Number(n) => *n,
            Self::Bool(true) => 1.0,
            Self::Bool(false) | Self::Null => 0.0,
            Self::String(s) => s.parse().unwrap_or(f64::NAN),
            Self::Array(_) => f64::NAN,
        }
    }
    fn truthy(&self) -> bool {
        match self {
            Self::Null | Self::Bool(false) => false,
            Self::Number(n) => *n != 0.0,
            Self::String(s) => !s.is_empty() && s != "0",
            Self::Array(a) => !a.is_empty(),
            _ => true,
        }
    }
    fn display(&self) -> String {
        match self {
            Self::Number(n) if n.fract() == 0.0 => format!("{n:.0}"),
            Self::Number(n) => n.to_string(),
            Self::String(s) => s.clone(),
            Self::Bool(true) => "1".into(),
            Self::Bool(false) | Self::Null => String::new(),
            Self::Array(_) => "Array".into(),
        }
    }
    fn loose_eq(&self, rhs: &Self) -> bool {
        if matches!(self, Self::Bool(_) | Self::Null) || matches!(rhs, Self::Bool(_) | Self::Null) {
            return self.truthy() == rhs.truthy();
        }
        match (self, rhs) {
            (Self::Number(a), Self::Number(b)) => a == b,
            (Self::String(a), Self::String(b)) => a == b,
            (Self::Number(a), Self::String(b)) | (Self::String(b), Self::Number(a)) => {
                b.parse::<f64>().map(|n| *a == n).unwrap_or(false)
            }
            _ => false,
        }
    }
}
pub struct Vm {
    stack: Vec<Value>,
    variables: HashMap<String, Value>,
    output: String,
}
impl Vm {
    pub fn new() -> Self {
        Self {
            stack: Vec::new(),
            variables: HashMap::new(),
            output: String::new(),
        }
    }
    fn pop(&mut self) -> Result<Value, String> {
        self.stack
            .pop()
            .ok_or_else(|| "VM stack underflow (compiler bug)".into())
    }
    pub fn run(&mut self, code: &[Instruction]) -> Result<String, String> {
        let mut ip = 0usize;
        loop {
            let instruction = code
                .get(ip)
                .ok_or_else(|| "instruction pointer out of range".to_string())?
                .clone();
            ip += 1;
            match instruction {
                Instruction::Constant(c) => self.stack.push(match c {
                    Constant::Number(n) => Value::Number(n),
                    Constant::String(s) => Value::String(s),
                    Constant::Bool(b) => Value::Bool(b),
                    Constant::Null => Value::Null,
                }),
                Instruction::Load(name) => self.stack.push(
                    self.variables
                        .get(&name)
                        .cloned()
                        .ok_or_else(|| format!("undefined variable '${name}'"))?,
                ),
                Instruction::MakeArray(count) => {
                    if self.stack.len() < count {
                        return Err("VM stack underflow while building array".into());
                    }
                    let values = self.stack.split_off(self.stack.len() - count);
                    self.stack.push(Value::Array(values));
                }
                Instruction::ArrayGet => {
                    let index = self.pop()?.number();
                    let array = self.pop()?;
                    if index < 0.0 || index.fract() != 0.0 {
                        return Err("array index must be a non-negative integer".into());
                    }
                    match array {
                        Value::Array(items) => {
                            self.stack
                                .push(items.get(index as usize).cloned().ok_or_else(|| {
                                    format!("undefined array offset {}", index as usize)
                                })?)
                        }
                        _ => return Err("cannot access offset on non-array value".into()),
                    }
                }
                Instruction::ArrayLen => match self.pop()? {
                    Value::Array(items) => self.stack.push(Value::Number(items.len() as f64)),
                    _ => return Err("foreach() argument must be an array".into()),
                },
                Instruction::ArrayPush(name) => {
                    let value = self.pop()?;
                    match self.variables.get_mut(&name) {
                        Some(Value::Array(items)) => items.push(value),
                        _ => return Err(format!("cannot append to non-array variable {}", name)),
                    }
                }
                Instruction::ArraySet(name) => {
                    let value = self.pop()?;
                    let index = self.pop()?.number();
                    if index < 0.0 || index.fract() != 0.0 || index > 1000000.0 {
                        return Err("invalid array index".into());
                    }
                    match self.variables.get_mut(&name) {
                        Some(Value::Array(items)) => {
                            let index = index as usize;
                            if index >= items.len() {
                                items.resize(index + 1, Value::Null);
                            }
                            items[index] = value;
                        }
                        _ => {
                            return Err(format!(
                                "cannot assign offset on non-array variable {}",
                                name
                            ));
                        }
                    }
                }
                Instruction::Call(name, count) => {
                    if self.stack.len() < count {
                        return Err("VM stack underflow while calling function".into());
                    }
                    let args = self.stack.split_off(self.stack.len() - count);
                    self.stack.push(call_builtin(&name, &args)?);
                }
                Instruction::Store(name) => {
                    let value = self.pop()?;
                    self.variables.insert(name, value);
                }
                Instruction::Negate => {
                    let v = self.pop()?;
                    self.stack.push(Value::Number(-v.number()));
                }
                Instruction::Not => {
                    let v = self.pop()?;
                    self.stack.push(Value::Bool(!v.truthy()));
                }
                Instruction::Print => {
                    let v = self.pop()?;
                    self.output.push_str(&v.display());
                }
                Instruction::Pop => {
                    self.pop()?;
                }
                Instruction::Dup => {
                    let value = self
                        .stack
                        .last()
                        .cloned()
                        .ok_or_else(|| "VM stack underflow (compiler bug)".to_string())?;
                    self.stack.push(value);
                }
                Instruction::Jump(target) => ip = target,
                Instruction::JumpIfFalse(target) => {
                    if !self.pop()?.truthy() {
                        ip = target;
                    }
                }
                Instruction::Halt => return Ok(std::mem::take(&mut self.output)),
                op => {
                    let right = self.pop()?;
                    let left = self.pop()?;
                    let result = match op {
                        Instruction::Add => Value::Number(left.number() + right.number()),
                        Instruction::Subtract => Value::Number(left.number() - right.number()),
                        Instruction::Multiply => Value::Number(left.number() * right.number()),
                        Instruction::Divide => {
                            if right.number() == 0.0 {
                                return Err("division by zero".into());
                            }
                            Value::Number(left.number() / right.number())
                        }
                        Instruction::Concat => {
                            Value::String(format!("{}{}", left.display(), right.display()))
                        }
                        Instruction::Equal => Value::Bool(left.loose_eq(&right)),
                        Instruction::Identical => Value::Bool(left == right),
                        Instruction::Less => Value::Bool(left.number() < right.number()),
                        Instruction::LessEqual => Value::Bool(left.number() <= right.number()),
                        Instruction::Greater => Value::Bool(left.number() > right.number()),
                        Instruction::GreaterEqual => Value::Bool(left.number() >= right.number()),
                        _ => return Err("invalid VM instruction".into()),
                    };
                    self.stack.push(result);
                }
            }
        }
    }
}

fn call_builtin(name: &str, args: &[Value]) -> Result<Value, String> {
    let expected = match name.to_ascii_lowercase().as_str() {
        "strlen" | "strtolower" | "strtoupper" | "trim" | "abs" | "round" | "count"
        | "htmlspecialchars" | "is_string" | "is_bool" | "is_null" | "is_array" | "is_numeric" => 1,
        _ => return Err(format!("undefined function {name}()")),
    };
    if args.len() != expected {
        return Err(format!(
            "{name}() expects {expected} argument(s), {} given",
            args.len()
        ));
    }
    let value = &args[0];
    Ok(match name.to_ascii_lowercase().as_str() {
        "count" => match value {
            Value::Array(items) => Value::Number(items.len() as f64),
            _ => return Err("count(): argument must be an array".into()),
        },
        "is_string" => Value::Bool(matches!(value, Value::String(_))),
        "is_bool" => Value::Bool(matches!(value, Value::Bool(_))),
        "is_null" => Value::Bool(matches!(value, Value::Null)),
        "is_array" => Value::Bool(matches!(value, Value::Array(_))),
        "is_numeric" => Value::Bool(match value {
            Value::Number(_) => true,
            Value::String(s) => {
                !s.trim().is_empty()
                    && s.trim()
                        .parse::<f64>()
                        .map(|n| n.is_finite())
                        .unwrap_or(false)
            }
            _ => false,
        }),
        "htmlspecialchars" => Value::String(
            value
                .display()
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
                .replace("'", "&#039;"),
        ),
        "strlen" => Value::Number(value.display().len() as f64),
        "strtolower" => Value::String(value.display().to_lowercase()),
        "strtoupper" => Value::String(value.display().to_uppercase()),
        "trim" => Value::String(value.display().trim().to_string()),
        "abs" => Value::Number(value.number().abs()),
        "round" => Value::Number(value.number().round()),
        _ => unreachable!(),
    })
}

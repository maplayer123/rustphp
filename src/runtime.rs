use crate::ast::{Expr, Op, Stmt};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
#[derive(Debug, Clone, PartialEq)]
enum Value {
    Number(f64),
    String(String),
    Bool(bool),
    Null,
    Array(Vec<Value>),
    Map(HashMap<String, Value>),
    Closure(usize),
}
impl Value {
    fn display(&self) -> String {
        match self {
            Self::Number(n) if n.fract() == 0.0 => format!("{:.0}", n),
            Self::Number(n) => n.to_string(),
            Self::String(s) => s.clone(),
            Self::Bool(true) => "1".into(),
            Self::Bool(false) | Self::Null => String::new(),
            Self::Array(_) | Self::Map(_) => "Array".into(),
            Self::Closure(_) => "Closure".into(),
        }
    }
    fn number(&self) -> f64 {
        match self {
            Self::Number(n) => *n,
            Self::Bool(true) => 1.0,
            Self::Bool(false) | Self::Null => 0.0,
            Self::String(s) => s.parse().unwrap_or(f64::NAN),
            Self::Array(_) | Self::Map(_) | Self::Closure(_) => f64::NAN,
        }
    }
    fn truthy(&self) -> bool {
        match self {
            Self::Null | Self::Bool(false) => false,
            Self::Number(n) => *n != 0.0,
            Self::String(s) => !s.is_empty() && s != "0",
            Self::Array(a) => !a.is_empty(),
            Self::Map(a) => !a.is_empty(),
            Self::Closure(_) => true,
            _ => true,
        }
    }
    fn loose_eq(&self, o: &Self) -> bool {
        if matches!(self, Self::Bool(_) | Self::Null) || matches!(o, Self::Bool(_) | Self::Null) {
            return self.truthy() == o.truthy();
        }
        match (self, o) {
            (Self::Number(a), Self::Number(b)) => a == b,
            (Self::Number(a), Self::String(b)) | (Self::String(b), Self::Number(a)) => {
                b.parse::<f64>().map(|n| *a == n).unwrap_or(false)
            }
            (Self::String(a), Self::String(b)) => a == b,
            _ => false,
        }
    }
}
#[derive(Clone)]
struct UserFunction {
    params: Vec<String>,
    body: Vec<Stmt>,
}

pub struct Runtime {
    variables: HashMap<String, Value>,
    functions: HashMap<String, UserFunction>,
    classes: HashMap<String, HashMap<String, UserFunction>>,
    closures: HashMap<usize, UserFunction>,
    next_closure: usize,
    current_dir: PathBuf,
    included_files: HashSet<PathBuf>,
    request_method: String,
    request_path: String,
    output: String,
}
impl Runtime {
    pub fn new() -> Self {
        Self {
            variables: HashMap::new(),
            functions: HashMap::new(),
            classes: HashMap::new(),
            closures: HashMap::new(),
            next_closure: 1,
            current_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            included_files: HashSet::new(),
            request_method: "GET".into(),
            request_path: "/".into(),
            output: String::new(),
        }
    }
    pub fn with_script_path(path: &Path) -> Self {
        let mut runtime = Self::new();
        if let Some(parent) = path.parent() {
            runtime.current_dir = parent.to_path_buf();
        }
        runtime
    }
    #[allow(dead_code)]
    pub fn with_request(get: HashMap<String, String>, post: HashMap<String, String>) -> Self {
        Self::with_http_request(get, post, "GET", "/")
    }
    pub fn with_http_request(
        get: HashMap<String, String>,
        post: HashMap<String, String>,
        method: &str,
        path: &str,
    ) -> Self {
        let mut runtime = Self::new();
        runtime.request_method = method.to_ascii_uppercase();
        runtime.request_path = path.to_string();
        let to_values = |params: HashMap<String, String>| {
            params
                .into_iter()
                .map(|(k, v)| (k, Value::String(v)))
                .collect()
        };
        runtime
            .variables
            .insert("_GET".into(), Value::Map(to_values(get)));
        runtime
            .variables
            .insert("_POST".into(), Value::Map(to_values(post)));
        runtime
    }
    pub fn run(&mut self, ss: &[Stmt]) -> Result<String, String> {
        self.execute_program(ss)?;
        Ok(std::mem::take(&mut self.output))
    }
    fn execute_program(&mut self, ss: &[Stmt]) -> Result<(), String> {
        for s in ss {
            if let Stmt::Function(n, p, b) = s {
                let k = n.to_ascii_lowercase();
                if self.functions.contains_key(&k) {
                    return Err(format!("cannot redeclare function {}()", n));
                }
                self.functions.insert(
                    k,
                    UserFunction {
                        params: p.clone(),
                        body: b.clone(),
                    },
                );
            }
        }
        for s in ss {
            if let Stmt::Class(name, methods) = s {
                let mut class_methods = HashMap::new();
                for method in methods {
                    if method.is_static {
                        class_methods.insert(
                            method.name.to_ascii_lowercase(),
                            UserFunction {
                                params: method.params.clone(),
                                body: method.body.clone(),
                            },
                        );
                    }
                }
                self.classes
                    .insert(name.to_ascii_lowercase(), class_methods);
            }
        }
        for s in ss {
            if !matches!(s, Stmt::Function(..) | Stmt::Class(..)) {
                self.execute(s)?;
            }
        }
        Ok(())
    }
    fn execute(&mut self, s: &Stmt) -> Result<Option<Value>, String> {
        match s {
            Stmt::Function(..) | Stmt::Class(..) => {}
            Stmt::Break | Stmt::Continue => {}
            Stmt::Throw(expression) => {
                return Err(format!(
                    "uncaught exception: {}",
                    self.eval(expression)?.display()
                ));
            }
            Stmt::Switch(value, cases, default) => {
                let subject = self.eval(value)?;
                let mut matched = false;
                for (label, body) in cases {
                    if subject.loose_eq(&self.eval(label)?) {
                        matched = true;
                        for statement in body {
                            if let Some(result) = self.execute(statement)? {
                                return Ok(Some(result));
                            }
                        }
                        break;
                    }
                }
                if !matched {
                    for statement in default {
                        if let Some(result) = self.execute(statement)? {
                            return Ok(Some(result));
                        }
                    }
                }
            }
            Stmt::ArraySetPath(name, indexes, expression) => {
                let keys = indexes
                    .iter()
                    .map(|index| self.eval(index).map(|value| value.display()))
                    .collect::<Result<Vec<_>, _>>()?;
                let value = self.eval(expression)?;
                let mut current = self
                    .variables
                    .get_mut(name)
                    .ok_or_else(|| format!("undefined variable ${name}"))?;
                for key in &keys[..keys.len().saturating_sub(1)] {
                    current = match current {
                        Value::Map(map) => {
                            map.entry(key.clone()).or_insert(Value::Map(HashMap::new()))
                        }
                        Value::Array(items) => {
                            let index = key
                                .parse::<usize>()
                                .map_err(|_| "invalid array index".to_string())?;
                            if index >= items.len() {
                                items.resize(index + 1, Value::Null);
                            }
                            &mut items[index]
                        }
                        _ => return Err("nested offset is not an array".into()),
                    };
                }
                let last = keys
                    .last()
                    .ok_or_else(|| "empty array index path".to_string())?;
                match current {
                    Value::Map(map) => {
                        map.insert(last.clone(), value);
                    }
                    Value::Array(items) => {
                        let index = last
                            .parse::<usize>()
                            .map_err(|_| "invalid array index".to_string())?;
                        if index >= items.len() {
                            items.resize(index + 1, Value::Null);
                        }
                        items[index] = value;
                    }
                    _ => return Err("nested offset is not an array".into()),
                }
            }
            Stmt::ArrayAppendPath(name, indexes, expression) => {
                let keys = indexes
                    .iter()
                    .map(|index| self.eval(index).map(|value| value.display()))
                    .collect::<Result<Vec<_>, _>>()?;
                let value = self.eval(expression)?;
                let mut current = self
                    .variables
                    .get_mut(name)
                    .ok_or_else(|| format!("undefined variable ${name}"))?;
                for key in &keys[..keys.len().saturating_sub(1)] {
                    current = match current {
                        Value::Map(map) => {
                            map.entry(key.clone()).or_insert(Value::Map(HashMap::new()))
                        }
                        Value::Array(items) => {
                            let index = key
                                .parse::<usize>()
                                .map_err(|_| "invalid array index".to_string())?;
                            if index >= items.len() {
                                items.resize(index + 1, Value::Null);
                            }
                            &mut items[index]
                        }
                        _ => return Err("nested offset is not an array".into()),
                    };
                }
                let last = keys
                    .last()
                    .ok_or_else(|| "empty array index path".to_string())?;
                match current {
                    Value::Map(map) => match map.get_mut(last) {
                        Some(Value::Array(items)) => items.push(value),
                        Some(_) => return Err("cannot append to non-array offset".into()),
                        None => {
                            map.insert(last.clone(), Value::Array(vec![value]));
                        }
                    },
                    Value::Array(items) => {
                        let index = last
                            .parse::<usize>()
                            .map_err(|_| "invalid array index".to_string())?;
                        if index >= items.len() {
                            items.resize(index + 1, Value::Null);
                        }
                        match &mut items[index] {
                            Value::Array(values) => values.push(value),
                            Value::Null => items[index] = Value::Array(vec![value]),
                            _ => return Err("cannot append to non-array offset".into()),
                        }
                    }
                    _ => return Err("nested offset is not an array".into()),
                }
            }
            Stmt::TryCatch(body, variable, catcher, finally_body) => {
                let mut caught = None;
                for statement in body {
                    match self.execute(statement) {
                        Ok(Some(value)) => {
                            caught = Some(Ok(value));
                            break;
                        }
                        Ok(None) => {}
                        Err(error) => {
                            self.variables
                                .insert(variable.clone(), Value::String(error));
                            caught = Some(Err(()));
                            break;
                        }
                    }
                }
                if matches!(caught, Some(Err(()))) {
                    for statement in catcher {
                        self.execute(statement)?;
                    }
                }
                for statement in finally_body {
                    self.execute(statement)?;
                }
                if let Some(Ok(value)) = caught {
                    return Ok(Some(value));
                }
            }
            Stmt::Require(expression, once) => {
                let requested = self.eval(expression)?.display();
                let path = PathBuf::from(&requested);
                let path = if path.is_absolute() {
                    path
                } else {
                    self.current_dir.join(path)
                };
                let canonical = fs::canonicalize(&path)
                    .map_err(|error| format!("failed to require {}: {error}", path.display()))?;
                if *once && self.included_files.contains(&canonical) {
                    return Ok(None);
                }
                self.included_files.insert(canonical.clone());
                let source = fs::read_to_string(&canonical)
                    .map_err(|error| format!("failed to read {}: {error}", canonical.display()))?;
                let previous_dir = self.current_dir.clone();
                self.current_dir = canonical.parent().unwrap_or(Path::new(".")).to_path_buf();
                let result = (|| {
                    let statements =
                        crate::parser::Parser::new(crate::token::lex(&source)?).parse()?;
                    self.execute_program(&statements)
                })();
                self.current_dir = previous_dir;
                result?;
            }
            Stmt::Return(v) => {
                return Ok(Some(match v {
                    Some(e) => self.eval(e)?,
                    None => Value::Null,
                }));
            }
            Stmt::Echo(es) => {
                for e in es {
                    let v = self.eval(e)?;
                    self.output.push_str(&v.display());
                }
            }
            Stmt::ArrayPush(name, expr) => {
                let value = self.eval(expr)?;
                match self.variables.get_mut(name) {
                    Some(Value::Array(items)) => items.push(value),
                    Some(_) => {
                        return Err(format!("cannot use [] on non-array variable '$'{}", name));
                    }
                    None => return Err(format!("undefined variable '$'{}", name)),
                }
            }
            Stmt::ArrayAppendIndex(name, index, expr) => {
                let key = self.eval(index)?.display();
                let value = self.eval(expr)?;
                match self.variables.get_mut(name) {
                    Some(Value::Map(items)) => match items.get_mut(&key) {
                        Some(Value::Array(values)) => values.push(value),
                        Some(_) => return Err("cannot append to non-array offset".into()),
                        None => {
                            items.insert(key, Value::Array(vec![value]));
                        }
                    },
                    Some(Value::Array(items)) => {
                        let idx = key
                            .parse::<usize>()
                            .map_err(|_| "invalid array index".to_string())?;
                        if idx >= items.len() {
                            items.resize(idx + 1, Value::Null);
                        }
                        match &mut items[idx] {
                            Value::Array(values) => values.push(value),
                            Value::Null => items[idx] = Value::Array(vec![value]),
                            _ => return Err("cannot append to non-array offset".into()),
                        }
                    }
                    _ => return Err(format!("cannot append into variable ${name}")),
                }
            }
            Stmt::ArraySet(name, index, expr) => {
                let idx = self.eval(index)?.number();
                let value = self.eval(expr)?;
                if idx < 0.0 || idx.fract() != 0.0 {
                    return Err("array index must be a non-negative integer".into());
                }
                match self.variables.get_mut(name) {
                    Some(Value::Array(items)) => {
                        let idx = idx as usize;
                        if idx > 1000000 {
                            return Err("array index is too large".into());
                        }
                        if idx >= items.len() {
                            items.resize(idx + 1, Value::Null);
                        }
                        items[idx] = value;
                    }
                    Some(_) => {
                        return Err(format!(
                            "cannot assign offset on non-array variable '$'{}",
                            name
                        ));
                    }
                    None => return Err(format!("undefined variable '$'{}", name)),
                }
            }
            Stmt::Foreach(iterable, variable, body) => {
                let values = match self.eval(iterable)? {
                    Value::Array(items) => items,
                    _ => return Err("foreach() argument must be an array".into()),
                };
                for value in values {
                    self.variables.insert(variable.clone(), value);
                    for stmt in body {
                        if let Some(result) = self.execute(stmt)? {
                            return Ok(Some(result));
                        }
                    }
                }
            }
            Stmt::Assign(n, e) => {
                let v = self.eval(e)?;
                self.variables.insert(n.clone(), v);
            }
            Stmt::Expression(e) => {
                self.eval(e)?;
            }
            Stmt::If(c, y, n) => {
                let b = if self.eval(c)?.truthy() { y } else { n };
                for x in b {
                    if let Some(v) = self.execute(x)? {
                        return Ok(Some(v));
                    }
                }
            }
            Stmt::While(c, b) => {
                while self.eval(c)?.truthy() {
                    for x in b {
                        if let Some(v) = self.execute(x)? {
                            return Ok(Some(v));
                        }
                    }
                }
            }
            Stmt::For(i, c, u, b) => {
                if let Some(x) = i {
                    if let Some(v) = self.execute(x)? {
                        return Ok(Some(v));
                    }
                }
                loop {
                    if let Some(x) = c {
                        if !self.eval(x)?.truthy() {
                            break;
                        }
                    }
                    for x in b {
                        if let Some(v) = self.execute(x)? {
                            return Ok(Some(v));
                        }
                    }
                    if let Some(x) = u {
                        self.execute(x)?;
                    }
                }
            }
        }
        Ok(None)
    }
    fn invoke_function(&mut self, f: UserFunction, args: Vec<Value>) -> Result<Value, String> {
        if args.len() != f.params.len() {
            return Err(format!(
                "function expects {} argument(s), {} given",
                f.params.len(),
                args.len()
            ));
        }
        let globals = self
            .variables
            .iter()
            .filter(|(name, _)| name.starts_with('_'))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect::<Vec<_>>();
        let old = std::mem::take(&mut self.variables);
        for (name, value) in globals {
            self.variables.insert(name, value);
        }
        for (param, value) in f.params.iter().zip(args) {
            self.variables.insert(param.clone(), value);
        }
        let result = (|| {
            for stmt in &f.body {
                if let Some(value) = self.execute(stmt)? {
                    return Ok(value);
                }
            }
            Ok(Value::Null)
        })();
        self.variables = old;
        result
    }
    fn eval(&mut self, e: &Expr) -> Result<Value, String> {
        match e {
            Expr::Number(n) => Ok(Value::Number(*n)),
            Expr::String(s) => Ok(Value::String(s.clone())),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Null => Ok(Value::Null),
            Expr::MagicDir => Ok(Value::String(
                self.current_dir.to_string_lossy().to_string(),
            )),
            Expr::Variable(n) => self
                .variables
                .get(n)
                .cloned()
                .ok_or_else(|| "undefined variable $".to_owned() + n),
            Expr::Array(items) => Ok(Value::Array(
                items
                    .iter()
                    .map(|item| self.eval(item))
                    .collect::<Result<Vec<_>, _>>()?,
            )),
            Expr::Append(_) => {
                Err("append assignment target is not implemented for this value".into())
            }
            Expr::Index(array, index) => {
                let array = self.eval(array)?;
                let key = self.eval(index)?;
                match array {
                    Value::Array(items) => {
                        let idx = key.number();
                        if idx < 0.0 || idx.fract() != 0.0 {
                            return Err("array index must be a non-negative integer".into());
                        }
                        items
                            .get(idx as usize)
                            .cloned()
                            .ok_or_else(|| format!("undefined array offset {}", idx as usize))
                    }
                    Value::Map(items) => {
                        Ok(items.get(&key.display()).cloned().unwrap_or(Value::Null))
                    }
                    _ => Err("cannot access offset on non-array value".into()),
                }
            }
            Expr::Call(n, args) => {
                let vs = args
                    .iter()
                    .map(|a| self.eval(a))
                    .collect::<Result<Vec<_>, _>>()?;
                let k = n.to_ascii_lowercase();
                if let Some(f) = self.functions.get(&k).cloned() {
                    self.invoke_function(f, vs)
                } else {
                    call_builtin(n, &vs)
                }
            }
            Expr::StaticProperty(_, _)
            | Expr::Property(_, _)
            | Expr::MethodCall(_, _, _)
            | Expr::DynamicMethodCall(_, _, _)
            | Expr::New(_, _)
            | Expr::NewDynamic(_, _) => {
                Err("object members and object construction are not implemented yet".into())
            }
            Expr::ClassName(name) => Ok(Value::String(name.clone())),
            Expr::ClassMagic => Ok(Value::String(String::new())),
            Expr::ClassConst(class, constant) => Ok(Value::String(format!("{class}::{constant}"))),
            Expr::Cast(_, value) => self.eval(value),
            Expr::ArrowClosure(params, expression) => {
                let body = vec![Stmt::Return(Some((**expression).clone()))];
                let id = self.next_closure;
                self.next_closure += 1;
                self.closures.insert(
                    id,
                    UserFunction {
                        params: params.clone(),
                        body,
                    },
                );
                Ok(Value::Closure(id))
            }
            Expr::Constant(name) => Ok(Value::String(name.clone())),
            Expr::PrefixIncrement(target, increment) => match target.as_ref() {
                Expr::Variable(name) => {
                    let old = self
                        .variables
                        .get(name)
                        .cloned()
                        .ok_or_else(|| format!("undefined variable ${name}"))?;
                    let next = Value::Number(old.number() + if *increment { 1.0 } else { -1.0 });
                    self.variables.insert(name.clone(), next.clone());
                    Ok(next)
                }
                _ => Err("unsupported increment target".into()),
            },
            Expr::PostIncrement(target, increment) => match target.as_ref() {
                Expr::Variable(name) => {
                    let old = self
                        .variables
                        .get(name)
                        .cloned()
                        .ok_or_else(|| format!("undefined variable ${name}"))?;
                    self.variables.insert(
                        name.clone(),
                        Value::Number(old.number() + if *increment { 1.0 } else { -1.0 }),
                    );
                    Ok(old)
                }
                _ => Err("unsupported increment target".into()),
            },
            Expr::InstanceOf(_, _) => Ok(Value::Bool(false)),
            Expr::AssignExpr(left, right) => {
                let value = self.eval(right)?;
                match left.as_ref() {
                    Expr::Variable(name) => {
                        self.variables.insert(name.clone(), value.clone());
                        Ok(value)
                    }
                    _ => Err("unsupported assignment target".into()),
                }
            }
            Expr::Ternary(condition, yes, no) => {
                if self.eval(condition)?.truthy() {
                    self.eval(yes)
                } else {
                    self.eval(no)
                }
            }
            Expr::Coalesce(left, right) => {
                let value = self.eval(left)?;
                if matches!(value, Value::Null) {
                    self.eval(right)
                } else {
                    Ok(value)
                }
            }
            Expr::Closure(params, body) => {
                let id = self.next_closure;
                self.next_closure += 1;
                self.closures.insert(
                    id,
                    UserFunction {
                        params: params.clone(),
                        body: body.clone(),
                    },
                );
                Ok(Value::Closure(id))
            }
            Expr::StaticCall(class, method, args) => {
                let values = args
                    .iter()
                    .map(|arg| self.eval(arg))
                    .collect::<Result<Vec<_>, _>>()?;
                let class_key = class.to_ascii_lowercase();
                let method_key = method.to_ascii_lowercase();
                let function = self
                    .classes
                    .get(&class_key)
                    .and_then(|methods| methods.get(&method_key))
                    .cloned()
                    .ok_or_else(|| format!("undefined static method {}::{}()", class, method))?;
                self.invoke_function(function, values)
            }
            Expr::Invoke(callable, args) => {
                let callable = self.eval(callable)?;
                let values = args
                    .iter()
                    .map(|arg| self.eval(arg))
                    .collect::<Result<Vec<_>, _>>()?;
                match callable {
                    Value::Closure(id) => {
                        let function = self
                            .closures
                            .get(&id)
                            .cloned()
                            .ok_or_else(|| "invalid closure".to_string())?;
                        self.invoke_function(function, values)
                    }
                    _ => Err("value is not callable".into()),
                }
            }
            Expr::UnaryMinus(x) => Ok(Value::Number(-self.eval(x)?.number())),
            Expr::Not(x) => Ok(Value::Bool(!self.eval(x)?.truthy())),
            Expr::Binary(a, op, b) => {
                let l = self.eval(a)?;
                if matches!(op, Op::And) && !l.truthy() {
                    return Ok(Value::Bool(false));
                }
                if matches!(op, Op::Or) && l.truthy() {
                    return Ok(Value::Bool(true));
                }
                let r = self.eval(b)?;
                Ok(match op {
                    Op::Add => Value::Number(l.number() + r.number()),
                    Op::Subtract => Value::Number(l.number() - r.number()),
                    Op::Multiply => Value::Number(l.number() * r.number()),
                    Op::Divide => {
                        if r.number() == 0.0 {
                            return Err("division by zero".into());
                        }
                        Value::Number(l.number() / r.number())
                    }
                    Op::Concat => Value::String(format!("{}{}", l.display(), r.display())),
                    Op::Equal => Value::Bool(l.loose_eq(&r)),
                    Op::Identical => Value::Bool(l == r),
                    Op::NotIdentical | Op::NotEqual => Value::Bool(l != r),
                    Op::BitAnd => Value::Number((l.number() as i64 & r.number() as i64) as f64),
                    Op::BitOr => Value::Number((l.number() as i64 | r.number() as i64) as f64),
                    Op::Less => Value::Bool(l.number() < r.number()),
                    Op::LessEqual => Value::Bool(l.number() <= r.number()),
                    Op::Greater => Value::Bool(l.number() > r.number()),
                    Op::GreaterEqual => Value::Bool(l.number() >= r.number()),
                    Op::And => Value::Bool(l.truthy() && r.truthy()),
                    Op::Or => Value::Bool(l.truthy() || r.truthy()),
                    Op::Coalesce => {
                        if matches!(l, Value::Null) {
                            r
                        } else {
                            l
                        }
                    }
                    Op::Modulo => Value::Number(l.number() % r.number()),
                })
            }
        }
    }
}
fn call_builtin(n: &str, a: &[Value]) -> Result<Value, String> {
    let count = match n.to_ascii_lowercase().as_str() {
        "strlen" | "strtolower" | "strtoupper" | "trim" | "abs" | "round" | "count"
        | "htmlspecialchars" | "is_string" | "is_bool" | "is_null" | "is_array" | "is_numeric" => 1,
        _ => return Err(format!("undefined function {}()", n)),
    };
    if a.len() != count {
        return Err(format!(
            "{}() expects {} argument(s), {} given",
            n,
            count,
            a.len()
        ));
    }
    let v = &a[0];
    Ok(match n.to_ascii_lowercase().as_str() {
        "count" => match v {
            Value::Array(items) => Value::Number(items.len() as f64),
            Value::Map(items) => Value::Number(items.len() as f64),
            _ => return Err("count(): argument must be an array".into()),
        },
        "is_string" => Value::Bool(matches!(v, Value::String(_))),
        "is_bool" => Value::Bool(matches!(v, Value::Bool(_))),
        "is_null" => Value::Bool(matches!(v, Value::Null)),
        "is_array" => Value::Bool(matches!(v, Value::Array(_) | Value::Map(_))),
        "is_numeric" => Value::Bool(match v {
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
        "strlen" => Value::Number(v.display().len() as f64),
        "strtolower" => Value::String(v.display().to_lowercase()),
        "strtoupper" => Value::String(v.display().to_uppercase()),
        "trim" => Value::String(v.display().trim().to_string()),
        "abs" => Value::Number(v.number().abs()),
        "round" => Value::Number(v.number().round()),
        "htmlspecialchars" => Value::String(
            v.display()
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('\"', "&quot;")
                .replace("'", "&#039;"),
        ),
        _ => unreachable!(),
    })
}
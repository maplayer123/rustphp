use crate::ast::{Expr, Op, Stmt};
use std::collections::HashMap;
#[derive(Debug, Clone, PartialEq)]
enum Value {
    Number(f64),
    String(String),
    Bool(bool),
    Null,
    Array(Vec<Value>),
    Map(HashMap<String, Value>),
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
        }
    }
    fn number(&self) -> f64 {
        match self {
            Self::Number(n) => *n,
            Self::Bool(true) => 1.0,
            Self::Bool(false) | Self::Null => 0.0,
            Self::String(s) => s.parse().unwrap_or(f64::NAN),
            Self::Array(_) | Self::Map(_) => f64::NAN,
        }
    }
    fn truthy(&self) -> bool {
        match self {
            Self::Null | Self::Bool(false) => false,
            Self::Number(n) => *n != 0.0,
            Self::String(s) => !s.is_empty() && s != "0",
            Self::Array(a) => !a.is_empty(),
            Self::Map(a) => !a.is_empty(),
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
#[derive(Clone)]
struct Route {
    method: String,
    path: String,
    handler: String,
}
pub struct Runtime {
    variables: HashMap<String, Value>,
    functions: HashMap<String, UserFunction>,
    routes: Vec<Route>,
    request_method: String,
    request_path: String,
    output: String,
}
impl Runtime {
    pub fn new() -> Self {
        Self {
            variables: HashMap::new(),
            functions: HashMap::new(),
            routes: Vec::new(),
            request_method: "GET".into(),
            request_path: "/".into(),
            output: String::new(),
        }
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
            if !matches!(s, Stmt::Function(..)) {
                self.execute(s)?;
            }
        }
        Ok(std::mem::take(&mut self.output))
    }
    fn execute(&mut self, s: &Stmt) -> Result<Option<Value>, String> {
        match s {
            Stmt::Function(..) => {}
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
    fn eval(&mut self, e: &Expr) -> Result<Value, String> {
        match e {
            Expr::Number(n) => Ok(Value::Number(*n)),
            Expr::String(s) => Ok(Value::String(s.clone())),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Null => Ok(Value::Null),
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
                if k == "route" || k == "get" || k == "post" {
                    let (method, path, handler) = match (k.as_str(), vs.as_slice()) {
                        (
                            "route",
                            [
                                Value::String(method),
                                Value::String(path),
                                Value::String(handler),
                            ],
                        ) => (method.to_ascii_uppercase(), path.clone(), handler.clone()),
                        ("get", [Value::String(path), Value::String(handler)]) => {
                            ("GET".into(), path.clone(), handler.clone())
                        }
                        ("post", [Value::String(path), Value::String(handler)]) => {
                            ("POST".into(), path.clone(), handler.clone())
                        }
                        _ => return Err(format!("{n}() received invalid arguments")),
                    };
                    self.routes.push(Route {
                        method,
                        path,
                        handler,
                    });
                    Ok(Value::Null)
                } else if k == "dispatch" {
                    if !vs.is_empty() {
                        return Err("dispatch() expects 0 arguments".into());
                    }
                    let handler = self
                        .routes
                        .iter()
                        .find(|route| {
                            route.method == self.request_method && route.path == self.request_path
                        })
                        .map(|route| route.handler.clone());
                    if let Some(handler) = handler {
                        let function = self
                            .functions
                            .get(&handler.to_ascii_lowercase())
                            .cloned()
                            .ok_or_else(|| {
                            format!("route handler {handler}() is not defined")
                        })?;
                        if !function.params.is_empty() {
                            return Err(format!("route handler {handler}() expects no parameters"));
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
                        let result = (|| {
                            for statement in &function.body {
                                if let Some(value) = self.execute(statement)? {
                                    return Ok(value);
                                }
                            }
                            Ok(Value::Null)
                        })();
                        self.variables = old;
                        result
                    } else {
                        Err(format!(
                            "no route for {} {}",
                            self.request_method, self.request_path
                        ))
                    }
                } else if let Some(f) = self.functions.get(&k).cloned() {
                    if vs.len() != f.params.len() {
                        return Err(format!(
                            "{}() expects {} argument(s), {} given",
                            n,
                            f.params.len(),
                            vs.len()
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
                    for (p, v) in f.params.iter().zip(vs) {
                        self.variables.insert(p.clone(), v);
                    }
                    let result = (|| {
                        for s in &f.body {
                            if let Some(v) = self.execute(s)? {
                                return Ok(v);
                            }
                        }
                        Ok(Value::Null)
                    })();
                    self.variables = old;
                    result
                } else {
                    call_builtin(n, &vs)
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
                    Op::Less => Value::Bool(l.number() < r.number()),
                    Op::LessEqual => Value::Bool(l.number() <= r.number()),
                    Op::Greater => Value::Bool(l.number() > r.number()),
                    Op::GreaterEqual => Value::Bool(l.number() >= r.number()),
                    Op::And => Value::Bool(l.truthy() && r.truthy()),
                    Op::Or => Value::Bool(l.truthy() || r.truthy()),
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

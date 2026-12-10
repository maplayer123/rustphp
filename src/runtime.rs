use crate::ast::{Expr, Op, Stmt};
use regex::{Captures, Regex, RegexBuilder};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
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
    Object(usize),
    CallableMethod(usize, String),
    Break,
    Continue,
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
            Self::Object(_) => "Object".into(),
            Self::CallableMethod(_, _) => "Closure".into(),
            Self::Break | Self::Continue => String::new(),
        }
    }
    fn number(&self) -> f64 {
        match self {
            Self::Number(n) => *n,
            Self::Bool(true) => 1.0,
            Self::Bool(false) | Self::Null => 0.0,
            Self::String(s) => s.parse().unwrap_or(f64::NAN),
            Self::Array(_)
            | Self::Map(_)
            | Self::Closure(_)
            | Self::Object(_)
            | Self::CallableMethod(_, _)
            | Self::Break
            | Self::Continue => f64::NAN,
        }
    }
    fn truthy(&self) -> bool {
        match self {
            Self::Null | Self::Bool(false) => false,
            Self::Number(n) => *n != 0.0,
            Self::String(s) => !s.is_empty() && s != "0",
            Self::Array(a) => !a.is_empty(),
            Self::Map(a) => !a.is_empty(),
            Self::Closure(_) | Self::Object(_) | Self::CallableMethod(_, _) => true,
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
    owner_class: Option<String>,
    is_static: bool,
    captures: HashMap<String, Value>,
    reference_captures: HashSet<String>,
}
#[derive(Clone)]
struct ObjectData {
    class: String,
    properties: HashMap<String, Value>,
}
enum IndexStep {
    Key(String),
    Append,
}

pub struct Runtime {
    variables: HashMap<String, Value>,
    functions: HashMap<String, UserFunction>,
    classes: HashMap<String, HashMap<String, UserFunction>>,
    class_constants: HashMap<String, HashMap<String, Value>>,
    class_properties: HashMap<String, Vec<(String, Value, bool)>>,
    current_class: Option<String>,
    current_this: Option<usize>,
    objects: HashMap<usize, ObjectData>,
    next_object: usize,
    static_properties: HashMap<String, Value>,
    autoload_dirs: Vec<PathBuf>,
    autoload_enabled: bool,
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
        let mut variables = HashMap::new();
        for name in ["_GET", "_POST", "_REQUEST", "_COOKIE", "_FILES", "_ENV"] {
            variables.insert(name.to_string(), Value::Map(HashMap::new()));
        }
        let mut server = HashMap::new();
        server.insert("REQUEST_METHOD".into(), Value::String("GET".into()));
        server.insert("REQUEST_URI".into(), Value::String("/".into()));
        server.insert("PATH_INFO".into(), Value::String("/".into()));
        server.insert("SCRIPT_NAME".into(), Value::String("".into()));
        server.insert("PHP_SELF".into(), Value::String("".into()));
        server.insert("SERVER_PROTOCOL".into(), Value::String("CLI".into()));
        server.insert("SERVER_NAME".into(), Value::String("localhost".into()));
        server.insert("HTTP_HOST".into(), Value::String("localhost".into()));
        variables.insert("_SERVER".into(), Value::Map(server));
        Self {
            variables,
            functions: HashMap::new(),
            classes: HashMap::new(),
            class_constants: HashMap::new(),
            class_properties: HashMap::new(),
            current_class: None,
            current_this: None,
            objects: HashMap::new(),
            next_object: 1,
            static_properties: HashMap::new(),
            autoload_dirs: Vec::new(),
            autoload_enabled: false,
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
        let to_values = |params: HashMap<String, String>| -> HashMap<String, Value> {
            params
                .into_iter()
                .map(|(k, v)| (k, Value::String(v)))
                .collect()
        };
        let get_values = to_values(get.clone());
        let post_values = to_values(post.clone());
        runtime
            .variables
            .insert("_GET".into(), Value::Map(get_values.clone()));
        runtime
            .variables
            .insert("_POST".into(), Value::Map(post_values.clone()));
        let mut request_values = get_values.clone();
        for (key, value) in post_values {
            request_values.insert(key, value);
        }
        runtime
            .variables
            .insert("_REQUEST".into(), Value::Map(request_values));
        runtime
            .variables
            .insert("_COOKIE".into(), Value::Map(HashMap::new()));
        runtime
            .variables
            .insert("_FILES".into(), Value::Map(HashMap::new()));
        runtime
            .variables
            .insert("_ENV".into(), Value::Map(HashMap::new()));
        let uri = path.to_string();
        let path_only = uri.split('?').next().unwrap_or("/");
        let mut server = HashMap::new();
        server.insert(
            "REQUEST_METHOD".into(),
            Value::String(runtime.request_method.clone()),
        );
        server.insert("REQUEST_URI".into(), Value::String(uri.clone()));
        server.insert("PATH_INFO".into(), Value::String(path_only.to_string()));
        server.insert("SCRIPT_NAME".into(), Value::String("/index.php".into()));
        server.insert("PHP_SELF".into(), Value::String("/index.php".into()));
        server.insert("SERVER_PROTOCOL".into(), Value::String("HTTP/1.1".into()));
        server.insert("SERVER_NAME".into(), Value::String("localhost".into()));
        server.insert("HTTP_HOST".into(), Value::String("localhost".into()));
        server.insert(
            "QUERY_STRING".into(),
            Value::String(uri.split_once('?').map(|(_, q)| q).unwrap_or("").into()),
        );
        server.insert(
            "CONTENT_TYPE".into(),
            Value::String("application/x-www-form-urlencoded".into()),
        );
        server.insert(
            "CONTENT_LENGTH".into(),
            Value::String(post.len().to_string()),
        );
        runtime
            .variables
            .insert("_SERVER".into(), Value::Map(server));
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
                        owner_class: None,
                        is_static: false,
                        captures: HashMap::new(),
                        reference_captures: HashSet::new(),
                    },
                );
            }
        }
        for s in ss {
            if let Stmt::Class(name, methods, constants, properties) = s {
                let mut class_methods = HashMap::new();
                for method in methods {
                    {
                        class_methods.insert(
                            method.name.to_ascii_lowercase(),
                            UserFunction {
                                params: method.params.clone(),
                                body: method.body.clone(),
                                owner_class: Some(name.clone()),
                                is_static: method.is_static,
                                captures: HashMap::new(),
                                reference_captures: HashSet::new(),
                            },
                        );
                    }
                }
                self.classes
                    .insert(name.to_ascii_lowercase(), class_methods);
                let mut class_values = HashMap::new();
                for (constant, expression) in constants {
                    class_values.insert(constant.to_ascii_lowercase(), self.eval(expression)?);
                }
                self.class_constants
                    .insert(name.to_ascii_lowercase(), class_values);
                let mut property_values = Vec::new();
                for property in properties {
                    let default = match &property.default {
                        Some(expression) => self.eval(expression)?,
                        None => Value::Null,
                    };
                    if property.is_static {
                        self.static_properties.insert(
                            format!("{}::{}", name.to_ascii_lowercase(), property.name),
                            default.clone(),
                        );
                    } else {
                        property_values.push((property.name.clone(), default, false));
                    }
                }
                self.class_properties
                    .insert(name.to_ascii_lowercase(), property_values);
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
            Stmt::Break => return Ok(Some(Value::Break)),
            Stmt::Continue => return Ok(Some(Value::Continue)),
            Stmt::Throw(expression) => {
                let thrown = self.eval(expression)?;
                let message = match thrown {
                    Value::Object(id) => self
                        .objects
                        .get(&id)
                        .and_then(|o| o.properties.get("message"))
                        .map(Value::display)
                        .unwrap_or_else(|| "Object".into()),
                    other => other.display(),
                };
                return Err(format!("uncaught exception: {message}"));
            }
            Stmt::Switch(value, cases, default) => {
                let subject = self.eval(value)?;
                let mut matched = false;
                for (label, body) in cases {
                    if subject.loose_eq(&self.eval(label)?) {
                        matched = true;
                        for statement in body {
                            if let Some(result) = self.execute(statement)? {
                                match result {
                                    Value::Break => break,
                                    Value::Continue => return Ok(Some(Value::Continue)),
                                    other => return Ok(Some(other)),
                                }
                            }
                        }
                        break;
                    }
                }
                if !matched {
                    for statement in default {
                        if let Some(result) = self.execute(statement)? {
                            match result {
                                Value::Break => break,
                                Value::Continue => return Ok(Some(Value::Continue)),
                                other => return Ok(Some(other)),
                            }
                        }
                    }
                }
            }
            Stmt::Destructure(names, expression) => {
                let values = match self.eval(expression)? {
                    Value::Array(items) => items,
                    Value::Map(items) => {
                        let mut pairs: Vec<_> = items.into_iter().collect();
                        pairs.sort_by(|a, b| a.0.cmp(&b.0));
                        pairs.into_iter().map(|(_, v)| v).collect()
                    }
                    _ => Vec::new(),
                };
                for (index, name) in names.iter().enumerate() {
                    self.variables.insert(
                        name.clone(),
                        values.get(index).cloned().unwrap_or(Value::Null),
                    );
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
                    if matches!(current, Value::Array(_)) && key.parse::<usize>().is_err() {
                        let old = std::mem::replace(current, Value::Null);
                        if let Value::Array(items) = old {
                            *current = Value::Map(
                                items
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, v)| (i.to_string(), v))
                                    .collect(),
                            );
                        }
                    }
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
                if matches!(current, Value::Array(_)) && last.parse::<usize>().is_err() {
                    let old = std::mem::replace(current, Value::Null);
                    if let Value::Array(items) = old {
                        *current = Value::Map(
                            items
                                .into_iter()
                                .enumerate()
                                .map(|(i, v)| (i.to_string(), v))
                                .collect(),
                        );
                    }
                }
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
                    if matches!(current, Value::Array(_)) && key.parse::<usize>().is_err() {
                        let old = std::mem::replace(current, Value::Null);
                        if let Value::Array(items) = old {
                            *current = Value::Map(
                                items
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, v)| (i.to_string(), v))
                                    .collect(),
                            );
                        }
                    }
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
                if matches!(current, Value::Array(_)) && last.parse::<usize>().is_err() {
                    let old = std::mem::replace(current, Value::Null);
                    if let Value::Array(items) = old {
                        *current = Value::Map(
                            items
                                .into_iter()
                                .enumerate()
                                .map(|(i, v)| (i.to_string(), v))
                                .collect(),
                        );
                    }
                }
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
                let index_value = self.eval(index)?;
                let value = self.eval(expr)?;
                let old = self.variables.remove(name).unwrap_or(Value::Null);
                let updated = match (old, index_value) {
                    (Value::Array(mut items), Value::Number(number))
                        if number >= 0.0 && number.fract() == 0.0 =>
                    {
                        let index = number as usize;
                        if index > 1_000_000 {
                            return Err("array index is too large".into());
                        }
                        if index >= items.len() {
                            items.resize(index + 1, Value::Null);
                        }
                        items[index] = value;
                        Value::Array(items)
                    }
                    (Value::Array(items), key) => {
                        let mut map: HashMap<String, Value> = items
                            .into_iter()
                            .enumerate()
                            .map(|(i, v)| (i.to_string(), v))
                            .collect();
                        map.insert(key.display(), value);
                        Value::Map(map)
                    }
                    (Value::Map(mut map), key) => {
                        map.insert(key.display(), value);
                        Value::Map(map)
                    }
                    (Value::Null, Value::Number(number))
                        if number >= 0.0 && number.fract() == 0.0 =>
                    {
                        let index = number as usize;
                        if index > 1_000_000 {
                            return Err("array index is too large".into());
                        }
                        let mut items = vec![Value::Null; index + 1];
                        items[index] = value;
                        Value::Array(items)
                    }
                    (Value::Null, key) => {
                        let mut map = HashMap::new();
                        map.insert(key.display(), value);
                        Value::Map(map)
                    }
                    (_, _) => {
                        return Err(format!(
                            "cannot assign offset on non-array variable '$'{}",
                            name
                        ));
                    }
                };
                self.variables.insert(name.clone(), updated);
            }
            Stmt::Foreach(iterable, key_variable, variable, body) => {
                let iterable_value = self.eval(iterable)?;
                let entries: Vec<(Value, Value)> = match iterable_value.clone() {
                    Value::Array(items) => items
                        .into_iter()
                        .enumerate()
                        .map(|(i, value)| (Value::Number(i as f64), value))
                        .collect(),
                    Value::Map(items) => items
                        .into_iter()
                        .map(|(key, value)| (Value::String(key), value))
                        .collect(),
                    _ => {
                        return Err(format!(
                            "foreach() argument must be an array: {iterable_value:?}"
                        ));
                    }
                };
                'foreach_loop: for (key, value) in entries {
                    if let Some(name) = key_variable {
                        self.variables.insert(name.clone(), key);
                    }
                    self.variables.insert(variable.clone(), value);
                    for stmt in body {
                        if let Some(result) = self.execute(stmt)? {
                            match result {
                                Value::Break => break 'foreach_loop,
                                Value::Continue => break,
                                other => return Ok(Some(other)),
                            }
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
                'while_loop: while self.eval(c)?.truthy() {
                    for x in b {
                        if let Some(v) = self.execute(x)? {
                            match v {
                                Value::Break => break 'while_loop,
                                Value::Continue => break,
                                other => return Ok(Some(other)),
                            }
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
                    let mut should_break = false;
                    for x in b {
                        if let Some(v) = self.execute(x)? {
                            match v {
                                Value::Break => {
                                    should_break = true;
                                    break;
                                }
                                Value::Continue => break,
                                other => return Ok(Some(other)),
                            }
                        }
                    }
                    if should_break {
                        break;
                    }
                    if let Some(x) = u {
                        self.execute(x)?;
                    }
                }
            }
        }
        Ok(None)
    }
    fn invoke_object_method(
        &mut self,
        receiver: Value,
        method: &str,
        args: Vec<Value>,
    ) -> Result<Value, String> {
        let id = match receiver {
            Value::Object(id) => id,
            other => {
                return Err(format!(
                    "method call {} on non-object value {other:?} inside {}",
                    method,
                    self.current_class.clone().unwrap_or_default()
                ));
            }
        };
        let class = self
            .objects
            .get(&id)
            .ok_or("invalid object handle")?
            .class
            .clone();
        let method_key = method.to_ascii_lowercase();
        if class.eq_ignore_ascii_case("reflectionfunction") && method_key == "getnumberofparameters"
        {
            return Ok(self
                .objects
                .get(&id)
                .and_then(|o| o.properties.get("numberOfParameters"))
                .cloned()
                .unwrap_or(Value::Number(0.0)));
        }
        if class.eq_ignore_ascii_case("reflectionfunction")
            && method_key == "getnumberofrequiredparameters"
        {
            return Ok(self
                .objects
                .get(&id)
                .and_then(|o| o.properties.get("numberOfRequiredParameters"))
                .cloned()
                .unwrap_or(Value::Number(0.0)));
        }
        let function = self
            .classes
            .get(&class.to_ascii_lowercase())
            .and_then(|methods| methods.get(&method_key))
            .cloned();
        let function = if let Some(function) = function {
            function
        } else if let Some(magic) = self
            .classes
            .get(&class.to_ascii_lowercase())
            .and_then(|methods| methods.get("__call"))
            .cloned()
        {
            return {
                self.current_this = Some(id);
                let result = self.invoke_function(
                    magic,
                    vec![Value::String(method.to_string()), Value::Array(args)],
                );
                self.current_this = None;
                result
            };
        } else {
            return Err(format!("undefined method {}::{}()", class, method));
        };
        self.current_this = Some(id);
        let result = self.invoke_function(function, args);
        self.current_this = None;
        result
    }
    fn autoload_class(&mut self, class_name: &str) -> Result<(), String> {
        if !self.autoload_enabled {
            return Ok(());
        }
        let short = class_name.rsplit('\\').next().unwrap_or(class_name);
        let file_name = format!("{short}.php");
        let mut found = None;
        for dir in &self.autoload_dirs {
            let mut stack = vec![dir.clone()];
            while let Some(folder) = stack.pop() {
                let entries = match fs::read_dir(&folder) {
                    Ok(entries) => entries,
                    Err(_) => continue,
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if path
                        .file_name()
                        .is_some_and(|name| name == file_name.as_str())
                    {
                        found = Some(path);
                        break;
                    }
                }
                if found.is_some() {
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        if let Some(path) = found {
            let canonical = fs::canonicalize(&path).map_err(|e| e.to_string())?;
            if self.included_files.insert(canonical.clone()) {
                let source = fs::read_to_string(&canonical).map_err(|e| e.to_string())?;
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
        }
        Ok(())
    }
    fn invoke_function(&mut self, f: UserFunction, args: Vec<Value>) -> Result<Value, String> {
        let mut bound = Vec::new();
        for (index, param) in f.params.iter().enumerate() {
            if param.starts_with("...") {
                bound.push(Value::Array(args.iter().skip(index).cloned().collect()));
                break;
            }
            let default = param
                .split_once('=')
                .map(|(_, encoded)| match encoded {
                    "array" => Value::Array(Vec::new()),
                    "null" => Value::Null,
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    value if value.starts_with("number:") => {
                        Value::Number(value[7..].parse().unwrap_or(0.0))
                    }
                    value if value.starts_with("string:") => Value::String(value[7..].to_string()),
                    _ => Value::Null,
                })
                .unwrap_or(Value::Null);
            bound.push(args.get(index).cloned().unwrap_or(default));
        }
        let args = bound;
        let globals = self
            .variables
            .iter()
            .filter(|(name, _)| name.starts_with('_'))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect::<Vec<_>>();
        let old = std::mem::take(&mut self.variables);
        for (name, value) in &f.captures {
            self.variables.insert(name.clone(), value.clone());
        }
        for (name, value) in globals {
            self.variables.insert(name, value);
        }
        for (param, value) in f.params.iter().zip(args) {
            self.variables.insert(
                param
                    .split('=')
                    .next()
                    .unwrap_or(param)
                    .trim_start_matches("...")
                    .to_string(),
                value,
            );
        }
        let previous_class = self.current_class.clone();
        let previous_this = self.current_this;
        if f.owner_class.is_some() {
            self.current_class = f.owner_class.clone();
        }
        if let Some(object_id) = self.current_this {
            self.variables
                .insert("this".into(), Value::Object(object_id));
        }
        let result = (|| {
            for stmt in &f.body {
                if let Some(value) = self.execute(stmt)? {
                    return Ok(value);
                }
            }
            Ok(Value::Null)
        })();
        let reference_updates: Vec<(String, Value)> = f
            .reference_captures
            .iter()
            .filter_map(|name| {
                self.variables
                    .get(name)
                    .cloned()
                    .map(|value| (name.clone(), value))
            })
            .collect();
        self.variables = old;
        for (name, value) in reference_updates {
            self.variables.insert(name, value);
        }
        self.current_class = previous_class;
        self.current_this = previous_this;
        result
    }
    fn assign_lvalue(&mut self, target: &Expr, value: Value) -> Result<Value, String> {
        fn collect(
            runtime: &mut Runtime,
            expr: &Expr,
            steps: &mut Vec<IndexStep>,
        ) -> Result<Expr, String> {
            match expr {
                Expr::Index(base, key) => {
                    let key = runtime.eval(key)?.display();
                    let root = collect(runtime, base, steps)?;
                    steps.push(IndexStep::Key(key));
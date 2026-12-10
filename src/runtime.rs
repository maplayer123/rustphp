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
                    Ok(root)
                }
                Expr::Append(base) => {
                    let root = collect(runtime, base, steps)?;
                    steps.push(IndexStep::Append);
                    Ok(root)
                }
                other => Ok(other.clone()),
            }
        }
        fn update(current: &mut Value, steps: &[IndexStep], value: Value) -> Result<(), String> {
            if steps.is_empty() {
                *current = value;
                return Ok(());
            }
            match &steps[0] {
                IndexStep::Key(key) => {
                    let old = std::mem::replace(current, Value::Null);
                    match old {
                        Value::Map(mut map) => {
                            let mut child = map.remove(key).unwrap_or(Value::Null);
                            update(&mut child, &steps[1..], value)?;
                            map.insert(key.clone(), child);
                            *current = Value::Map(map);
                            Ok(())
                        }
                        Value::Array(mut items) => {
                            if let Ok(index) = key.parse::<usize>() {
                                if index >= items.len() {
                                    items.resize(index + 1, Value::Null);
                                }
                                update(&mut items[index], &steps[1..], value)?;
                                *current = Value::Array(items);
                            } else {
                                let mut map: HashMap<String, Value> = items
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, v)| (i.to_string(), v))
                                    .collect();
                                let mut child = map.remove(key).unwrap_or(Value::Null);
                                update(&mut child, &steps[1..], value)?;
                                map.insert(key.clone(), child);
                                *current = Value::Map(map);
                            }
                            Ok(())
                        }
                        Value::Null => {
                            let mut map = HashMap::new();
                            let mut child = Value::Null;
                            update(&mut child, &steps[1..], value)?;
                            map.insert(key.clone(), child);
                            *current = Value::Map(map);
                            Ok(())
                        }
                        _ => Err("cannot use offset on non-array value".into()),
                    }
                }
                IndexStep::Append => {
                    if matches!(current, Value::Null) {
                        *current = Value::Array(Vec::new());
                    }
                    match current {
                        Value::Array(items) => {
                            if steps.len() == 1 {
                                items.push(value);
                                Ok(())
                            } else {
                                items.push(Value::Null);
                                update(items.last_mut().unwrap(), &steps[1..], value)
                            }
                        }
                        Value::Map(map) => {
                            let next = (0..)
                                .map(|i| i.to_string())
                                .find(|k| !map.contains_key(k))
                                .unwrap();
                            if steps.len() == 1 {
                                map.insert(next, value);
                                Ok(())
                            } else {
                                let child = map.entry(next).or_insert(Value::Null);
                                update(child, &steps[1..], value)
                            }
                        }
                        _ => Err("cannot append to non-array value".into()),
                    }
                }
            }
        }
        let mut steps = Vec::new();
        let root = collect(self, target, &mut steps)?;
        let mut root_value = match &root {
            Expr::Variable(name) => self.variables.get(name).cloned().unwrap_or(Value::Null),
            Expr::Property(object, property) => match self.eval(object)? {
                Value::Object(id) => self
                    .objects
                    .get(&id)
                    .and_then(|o| o.properties.get(property))
                    .cloned()
                    .unwrap_or(Value::Null),
                _ => return Err("property assignment on non-object".into()),
            },
            Expr::DynamicProperty(object, property) => match self.eval(object)? {
                Value::Object(id) => {
                    let key = self.eval(property)?.display();
                    self.objects
                        .get(&id)
                        .and_then(|o| o.properties.get(&key))
                        .cloned()
                        .unwrap_or(Value::Null)
                }
                _ => return Err("dynamic property assignment on non-object".into()),
            },
            Expr::StaticProperty(class, property) => {
                let owner =
                    if class.eq_ignore_ascii_case("self") || class.eq_ignore_ascii_case("static") {
                        self.current_class.clone().unwrap_or_else(|| class.clone())
                    } else {
                        class.clone()
                    };
                self.static_properties
                    .get(&format!("{}::{property}", owner.to_ascii_lowercase()))
                    .cloned()
                    .unwrap_or(Value::Null)
            }
            _ => return Err(format!("unsupported assignment target: {target:?}")),
        };
        update(&mut root_value, &steps, value.clone())?;
        match root {
            Expr::Variable(name) => {
                self.variables.insert(name, root_value);
            }
            Expr::Property(object, property) => {
                if let Value::Object(id) = self.eval(&object)? {
                    self.objects
                        .get_mut(&id)
                        .ok_or("invalid object handle")?
                        .properties
                        .insert(property, root_value);
                }
            }
            Expr::DynamicProperty(object, property) => {
                if let Value::Object(id) = self.eval(&object)? {
                    let key = self.eval(&property)?.display();
                    self.objects
                        .get_mut(&id)
                        .ok_or("invalid object handle")?
                        .properties
                        .insert(key, root_value);
                }
            }
            Expr::StaticProperty(class, property) => {
                let owner =
                    if class.eq_ignore_ascii_case("self") || class.eq_ignore_ascii_case("static") {
                        self.current_class.clone().unwrap_or_else(|| class)
                    } else {
                        class
                    };
                self.static_properties.insert(
                    format!("{}::{property}", owner.to_ascii_lowercase()),
                    root_value,
                );
            }
            _ => {}
        }
        Ok(value)
    }
    fn compile_php_regex(pattern: &str) -> Result<Regex, String> {
        let mut chars = pattern.char_indices();
        let (_delimiter_pos, delimiter) = chars.next().ok_or("empty regular expression")?;
        if delimiter.is_ascii_alphanumeric() || delimiter.is_ascii_whitespace() || delimiter == '\\'
        {
            return Err("invalid regular expression delimiter".into());
        }
        let mut escaped = false;
        let mut end = None;
        for (index, ch) in chars {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if ch == delimiter {
                end = Some(index);
            }
        }
        let end = end.ok_or("unterminated regular expression")?;
        let body = &pattern[delimiter.len_utf8()..end];
        let flags = &pattern[end + delimiter.len_utf8()..];
        let mut builder = RegexBuilder::new(body);
        builder
            .case_insensitive(flags.contains('i'))
            .multi_line(flags.contains('m'))
            .dot_matches_new_line(flags.contains('s'))
            .unicode(true);
        builder
            .build()
            .map_err(|error| format!("invalid regular expression: {error}"))
    }
    fn regex_captures_value(regex: &Regex, captures: &Captures<'_>) -> Value {
        let mut values = HashMap::new();
        for index in 0..captures.len() {
            values.insert(
                index.to_string(),
                captures
                    .get(index)
                    .map(|m| Value::String(m.as_str().to_string()))
                    .unwrap_or(Value::Null),
            );
        }
        for name in regex.capture_names().flatten() {
            values.insert(
                name.to_string(),
                captures
                    .name(name)
                    .map(|m| Value::String(m.as_str().to_string()))
                    .unwrap_or(Value::Null),
            );
        }
        Value::Map(values)
    }
    fn invoke_callable_value(
        &mut self,
        callable: Value,
        args: Vec<Value>,
    ) -> Result<Value, String> {
        match callable {
            Value::Closure(id) => {
                let function = self
                    .closures
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| "invalid closure".to_string())?;
                self.invoke_function(function, args)
            }
            Value::CallableMethod(id, method) => {
                self.invoke_object_method(Value::Object(id), &method, args)
            }
            Value::Object(id) => self.invoke_object_method(Value::Object(id), "__invoke", args),
            Value::Array(items) if items.len() == 2 => {
                if let (Value::Object(id), Value::String(method)) = (&items[0], &items[1]) {
                    self.invoke_object_method(Value::Object(*id), method, args)
                } else {
                    Err("value is not callable".into())
                }
            }
            _ => Err("value is not callable".into()),
        }
    }
    fn eval_arguments(&mut self, args: &[Expr]) -> Result<Vec<Value>, String> {
        let mut values = Vec::new();
        for arg in args {
            match arg {
                Expr::Spread(inner) => match self.eval(inner)? {
                    Value::Array(items) => values.extend(items),
                    Value::Map(items) => values.extend(items.into_values()),
                    _ => return Err("only arrays and Traversables can be unpacked".into()),
                },
                other => values.push(self.eval(other)?),
            }
        }
        Ok(values)
    }
    fn eval(&mut self, e: &Expr) -> Result<Value, String> {
        match e {
            Expr::Number(n) => Ok(Value::Number(*n)),
            Expr::String(s) => {
                let mut out = String::new();
                let chars: Vec<char> = s.chars().collect();
                let mut i = 0;
                while i < chars.len() {
                    if chars[i] == '$' {
                        let mut j = i + 1;
                        while j < chars.len()
                            && (chars[j].is_ascii_alphanumeric() || chars[j] == '_')
                        {
                            j += 1;
                        }
                        if j > i + 1 {
                            let name: String = chars[i + 1..j].iter().collect();
                            out.push_str(
                                &self
                                    .variables
                                    .get(&name)
                                    .map(Value::display)
                                    .unwrap_or_default(),
                            );
                            i = j;
                            continue;
                        }
                    }
                    out.push(chars[i]);
                    i += 1;
                }
                Ok(Value::String(out))
            }
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Null => Ok(Value::Null),
            Expr::MagicDir => Ok(Value::String(
                self.current_dir.to_string_lossy().to_string(),
            )),
            Expr::Variable(n) => Ok(self.variables.get(n).cloned().unwrap_or(Value::Null)),
            Expr::Array(items) => Ok(Value::Array(
                items
                    .iter()
                    .map(|item| self.eval(item))
                    .collect::<Result<Vec<_>, _>>()?,
            )),
            Expr::Spread(_) => Err("argument unpacking is only valid in a call".into()),
            Expr::Map(items) => {
                let mut values = HashMap::new();
                for (key, value) in items {
                    values.insert(self.eval(key)?.display(), self.eval(value)?);
                }
                Ok(Value::Map(values))
            }
            Expr::Append(_) => {
                Err("append assignment target is not implemented for this value".into())
            }
            Expr::Index(array, index) => {
                let array = self.eval(array)?;
                let key = self.eval(index)?;
                match array {
                    Value::Array(items) => {
                        let index = match &key {
                            Value::String(text) => match text.parse::<usize>() {
                                Ok(index) => index,
                                Err(_) => return Ok(Value::Null),
                            },
                            _ => {
                                let n = key.number();
                                if n < 0.0 || n.fract() != 0.0 {
                                    return Ok(Value::Null);
                                }
                                n as usize
                            }
                        };
                        Ok(items.get(index).cloned().unwrap_or(Value::Null))
                    }
                    Value::Map(items) => {
                        Ok(items.get(&key.display()).cloned().unwrap_or(Value::Null))
                    }
                    Value::Null => Ok(Value::Null),
                    _ => Err("cannot access offset on non-array value".into()),
                }
            }
            Expr::Call(n, args) => {
                if n.eq_ignore_ascii_case("preg_replace_callback") {
                    if args.len() < 3 {
                        return Err("preg_replace_callback() expects at least 3 arguments".into());
                    }
                    let pattern = self.eval(&args[0])?.display();
                    let callback = self.eval(&args[1])?;
                    let subject = self.eval(&args[2])?.display();
                    let regex = Self::compile_php_regex(&pattern)?;
                    let mut callback_error = None;
                    let result = regex
                        .replace_all(&subject, |captures: &Captures<'_>| {
                            let values = Self::regex_captures_value(&regex, captures);
                            match self.invoke_callable_value(callback.clone(), vec![values]) {
                                Ok(value) => value.display(),
                                Err(error) => {
                                    callback_error = Some(error);
                                    String::new()
                                }
                            }
                        })
                        .into_owned();
                    if let Some(error) = callback_error {
                        return Err(error);
                    }
                    return Ok(Value::String(result));
                }
                if n.eq_ignore_ascii_case("preg_match") {
                    if args.len() < 2 {
                        return Err("preg_match() expects at least 2 arguments".into());
                    }
                    let pattern = self.eval(&args[0])?.display();
                    let subject = self.eval(&args[1])?.display();
                    let regex = Self::compile_php_regex(&pattern)?;
                    if let Some(captures) = regex.captures(&subject) {
                        if let Some(Expr::Variable(name)) = args.get(2) {
                            self.variables.insert(
                                name.clone(),
                                Self::regex_captures_value(&regex, &captures),
                            );
                        }
                        return Ok(Value::Number(1.0));
                    }
                    if let Some(Expr::Variable(name)) = args.get(2) {
                        self.variables
                            .insert(name.clone(), Value::Array(Vec::new()));
                    }
                    return Ok(Value::Number(0.0));
                }
                if n.eq_ignore_ascii_case("ksort") || n.eq_ignore_ascii_case("krsort") {
                    if let Some(Expr::Variable(name)) = args.first() {
                        if let Some(Value::Map(map)) = self.variables.get_mut(name) {
                            let mut entries: Vec<_> = std::mem::take(map).into_iter().collect();
                            entries.sort_by(|a, b| a.0.cmp(&b.0));
                            if n.eq_ignore_ascii_case("krsort") {
                                entries.reverse();
                            }
                            *map = entries.into_iter().collect();
                            return Ok(Value::Bool(true));
                        }
                    }
                    return Ok(Value::Bool(false));
                }
                if n.eq_ignore_ascii_case("unset") {
                    for target in args {
                        match target {
                            Expr::Variable(name) => {
                                self.variables.remove(name);
                            }
                            Expr::Property(object, property) => {
                                if let Value::Object(id) = self.eval(object)? {
                                    if let Some(data) = self.objects.get_mut(&id) {
                                        data.properties.remove(property);
                                    }
                                }
                            }
                            Expr::Index(base, index) => {
                                let key = self.eval(index)?.display();
                                match base.as_ref() {
                                    Expr::Variable(name) => {
                                        if let Some(value) = self.variables.get_mut(name) {
                                            if let Value::Map(map) = value {
                                                map.remove(&key);
                                            }
                                        }
                                    }
                                    Expr::Property(object, property) => {
                                        if let Value::Object(id) = self.eval(object)? {
                                            if let Some(Value::Map(map)) = self
                                                .objects
                                                .get_mut(&id)
                                                .and_then(|o| o.properties.get_mut(property))
                                            {
                                                map.remove(&key);
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            _ => {}
                        }
                    }
                    return Ok(Value::Null);
                }
                let vs = args
                    .iter()
                    .map(|a| self.eval(a))
                    .collect::<Result<Vec<_>, _>>()?;
                let k = n.to_ascii_lowercase();
                if matches!(
                    k.as_str(),
                    "set_error_handler"
                        | "restore_error_handler"
                        | "set_exception_handler"
                        | "restore_exception_handler"
                        | "register_shutdown_function"
                        | "error_reporting"
                        | "ob_start"
                        | "ob_end_clean"
                        | "ob_end_flush"
                        | "flush"
                        | "header"
                        | "header_remove"
                        | "set_time_limit"
                        | "ignore_user_abort"
                ) {
                    return Ok(match k.as_str() {
                        "ob_start" => Value::Bool(true),
                        "error_reporting" => vs.first().cloned().unwrap_or(Value::Number(0.0)),
                        _ => Value::Null,
                    });
                }
                if k == "headers_sent" {
                    return Ok(Value::Bool(false));
                }
                if k == "http_response_code" {
                    return Ok(vs.first().cloned().unwrap_or(Value::Number(200.0)));
                }
                if k == "ini_set" {
                    return Ok(vs.get(1).cloned().unwrap_or(Value::Null));
                }
                if k == "ini_get" {
                    return Ok(Value::Bool(false));
                }
                if k == "extension_loaded" {
                    return Ok(Value::Bool(false));
                }
                if k == "get_called_class" {
                    return Ok(Value::String(
                        self.current_class.clone().unwrap_or_default(),
                    ));
                }
                if k == "get_class" {
                    return Ok(match vs.first() {
                        Some(Value::Object(id)) => Value::String(
                            self.objects
                                .get(id)
                                .map(|o| o.class.clone())
                                .unwrap_or_default(),
                        ),
                        _ => Value::String(self.current_class.clone().unwrap_or_default()),
                    });
                }
                if k == "is_callable" {
                    let callable = vs.first().cloned().unwrap_or(Value::Null);
                    let yes = match callable {
                        Value::Object(_) => true,
                        Value::Array(items) if items.len() == 2 => {
                            matches!(items[0], Value::Object(_))
                                && matches!(items[1], Value::String(_))
                        }
                        Value::Closure(_) | Value::CallableMethod(_, _) => true,
                        _ => false,
                    };
                    return Ok(Value::Bool(yes));
                }
                if k == "spl_autoload_register" {
                    self.autoload_enabled = true;
                    Ok(Value::Bool(true))
                } else if k == "spl_autoload_unregister" {
                    self.autoload_enabled = false;
                    Ok(Value::Bool(true))
                } else if let Some(f) = self.functions.get(&k).cloned() {
                    self.invoke_function(f, vs)
                } else {
                    call_builtin(n, &vs)
                }
            }
            Expr::StaticProperty(class, property) => {
                let owner =
                    if class.eq_ignore_ascii_case("self") || class.eq_ignore_ascii_case("static") {
                        self.current_class.clone().unwrap_or_else(|| class.clone())
                    } else {
                        class.clone()
                    };
                Ok(self
                    .static_properties
                    .get(&format!("{}::{property}", owner.to_ascii_lowercase()))
                    .cloned()
                    .unwrap_or(Value::Null))
            }
            Expr::DynamicProperty(object, property) => {
                let receiver = self.eval(object)?;
                let name = self.eval(property)?.display();
                match receiver {
                    Value::Object(id) => Ok(self
                        .objects
                        .get(&id)
                        .and_then(|o| o.properties.get(&name))
                        .cloned()
                        .unwrap_or(Value::Null)),
                    _ => Err("attempt to read dynamic property on non-object".into()),
                }
            }
            Expr::Property(object, property) => {
                let value = self.eval(object)?;
                match value {
                    Value::Object(id) => Ok(self
                        .objects
                        .get(&id)
                        .and_then(|o| o.properties.get(property))
                        .cloned()
                        .unwrap_or(Value::Null)),
                    _ => Err("attempt to read property on non-object".into()),
                }
            }
            Expr::MethodCall(object, method, args) => {
                let receiver = self.eval(object)?;
                let values = self.eval_arguments(args)?;
                self.invoke_object_method(receiver, method, values)
            }
            Expr::DynamicMethodCall(object, method, args) => {
                let receiver = self.eval(object)?;
                let method_name = self.eval(method)?.display();
                let values = self.eval_arguments(args)?;
                self.invoke_object_method(receiver, &method_name, values)
            }
            Expr::New(class, args) => {
                let class =
                    if class.eq_ignore_ascii_case("self") || class.eq_ignore_ascii_case("static") {
                        self.current_class.clone().unwrap_or_else(|| class.clone())
                    } else {
                        class.clone()
                    };
                if !self.classes.contains_key(&class.to_ascii_lowercase()) {
                    self.autoload_class(&class)?;
                }
                let native_reflection = class.eq_ignore_ascii_case("ReflectionFunction");
                let native_exception = matches!(
                    class.to_ascii_lowercase().as_str(),
                    "exception"
                        | "errorexception"
                        | "invalidargumentexception"
                        | "outofboundsexception"
                        | "runtimeexception"
                        | "logicexception"
                        | "error"
                );
                if !self.classes.contains_key(&class.to_ascii_lowercase())
                    && !native_exception
                    && !native_reflection
                {
                    return Err(format!("class {} not found", class));
                }
                let id = self.next_object;
                self.next_object += 1;
                let properties = self
                    .class_properties
                    .get(&class.to_ascii_lowercase())
                    .map(|items| {
                        items
                            .iter()
                            .map(|(name, value, _)| (name.clone(), value.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                self.objects.insert(
                    id,
                    ObjectData {
                        class: class.clone(),
                        properties,
                    },
                );
                if native_reflection {
                    let callable = args
                        .first()
                        .map(|arg| self.eval(arg))
                        .transpose()?
                        .unwrap_or(Value::Null);
                    let count = match callable {
                        Value::Closure(closure_id) => self
                            .closures
                            .get(&closure_id)
                            .map(|f| f.params.len())
                            .unwrap_or(0),
                        Value::CallableMethod(_, _) => 0,
                        Value::Array(items) if items.len() == 2 => 0,
                        _ => 0,
                    };
                    if let Some(object) = self.objects.get_mut(&id) {
                        object
                            .properties
                            .insert("numberOfParameters".into(), Value::Number(count as f64));
                        object.properties.insert(
                            "numberOfRequiredParameters".into(),
                            Value::Number(count as f64),
                        );
                    }
                }
                if let Some(constructor) = self
                    .classes
                    .get(&class.to_ascii_lowercase())
                    .and_then(|methods| methods.get("__construct"))
                    .cloned()
                {
                    let values = args
                        .iter()
                        .map(|arg| self.eval(arg))
                        .collect::<Result<Vec<_>, _>>()?;
                    self.current_this = Some(id);
                    let result = self.invoke_function(constructor, values);
                    self.current_this = None;
                    result?;
                } else if native_exception {
                    let message = args
                        .first()
                        .map(|arg| self.eval(arg))
                        .transpose()?
                        .unwrap_or(Value::Null);
                    if let Some(object) = self.objects.get_mut(&id) {
                        object.properties.insert("message".into(), message);
                    }
                }
                Ok(Value::Object(id))
            }
            Expr::NewDynamic(class_expr, args) => {
                let class = self.eval(class_expr)?.display();
                if !self.classes.contains_key(&class.to_ascii_lowercase()) {
                    self.autoload_class(&class)?;
                }
                let native_exception = matches!(
                    class.to_ascii_lowercase().as_str(),
                    "exception"
                        | "errorexception"
                        | "invalidargumentexception"
                        | "outofboundsexception"
                        | "runtimeexception"
                        | "logicexception"
                        | "error"
                );
                if !self.classes.contains_key(&class.to_ascii_lowercase()) && !native_exception {
                    return Err(format!("class {} not found", class));
                }
                let id = self.next_object;
                self.next_object += 1;
                let properties = self
                    .class_properties
                    .get(&class.to_ascii_lowercase())
                    .map(|items| {
                        items
                            .iter()
                            .map(|(name, value, _)| (name.clone(), value.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                self.objects.insert(
                    id,
                    ObjectData {
                        class: class.clone(),
                        properties,
                    },
                );
                if let Some(constructor) = self
                    .classes
                    .get(&class.to_ascii_lowercase())
                    .and_then(|methods| methods.get("__construct"))
                    .cloned()
                {
                    let values = self.eval_arguments(args)?;
                    self.current_this = Some(id);
                    let result = self.invoke_function(constructor, values);
                    self.current_this = None;
                    result?;
                } else if native_exception {
                    let message = args
                        .first()
                        .map(|arg| self.eval(arg))
                        .transpose()?
                        .unwrap_or(Value::Null);
                    if let Some(object) = self.objects.get_mut(&id) {
                        object.properties.insert("message".into(), message);
                    }
                }
                Ok(Value::Object(id))
            }
            Expr::ClassName(name) => Ok(Value::String(name.clone())),
            Expr::ClassMagic => Ok(Value::String(
                self.current_class.clone().unwrap_or_default(),
            )),
            Expr::ClassConst(class, constant) => {
                let resolved =
                    if class.eq_ignore_ascii_case("self") || class.eq_ignore_ascii_case("static") {
                        self.current_class.clone().unwrap_or_else(|| class.clone())
                    } else {
                        class.clone()
                    };
                let key = resolved.to_ascii_lowercase();
                Ok(self
                    .class_constants
                    .get(&key)
                    .and_then(|values| values.get(&constant.to_ascii_lowercase()))
                    .cloned()
                    .unwrap_or(Value::Null))
            }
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
                        owner_class: None,
                        is_static: false,
                        captures: self.variables.clone(),
                        reference_captures: HashSet::new(),
                    },
                );
                Ok(Value::Closure(id))
            }
            Expr::Constant(name) => Ok(Value::String(name.clone())),
            Expr::PrefixIncrement(target, increment) => match target.as_ref() {
                Expr::Variable(name) => {
                    let old = self.variables.get(name).cloned().unwrap_or(Value::Null);
                    let next = Value::Number(old.number() + if *increment { 1.0 } else { -1.0 });
                    self.variables.insert(name.clone(), next.clone());
                    Ok(next)
                }
                Expr::Property(object, property) => {
                    let id = match self.eval(object)? {
                        Value::Object(id) => id,
                        _ => return Err("property increment on non-object".into()),
                    };
                    let old = self
                        .objects
                        .get(&id)
                        .and_then(|o| o.properties.get(property))
                        .cloned()
                        .unwrap_or(Value::Null);
                    let next = Value::Number(old.number() + if *increment { 1.0 } else { -1.0 });
                    self.objects
                        .get_mut(&id)
                        .ok_or("invalid object handle")?
                        .properties
                        .insert(property.clone(), next.clone());
                    Ok(next)
                }
                _ => Err("unsupported increment target".into()),
            },
            Expr::PostIncrement(target, increment) => match target.as_ref() {
                Expr::Variable(name) => {
                    let old = self.variables.get(name).cloned().unwrap_or(Value::Null);
                    self.variables.insert(
                        name.clone(),
                        Value::Number(old.number() + if *increment { 1.0 } else { -1.0 }),
                    );
                    Ok(old)
                }
                Expr::Property(object, property) => {
                    let id = match self.eval(object)? {
                        Value::Object(id) => id,
                        _ => return Err("property increment on non-object".into()),
                    };
                    let old = self
                        .objects
                        .get(&id)
                        .and_then(|o| o.properties.get(property))
                        .cloned()
                        .unwrap_or(Value::Null);
                    self.objects
                        .get_mut(&id)
                        .ok_or("invalid object handle")?
                        .properties
                        .insert(
                            property.clone(),
                            Value::Number(old.number() + if *increment { 1.0 } else { -1.0 }),
                        );
                    Ok(old)
                }
                _ => Err("unsupported increment target".into()),
            },
            Expr::InstanceOf(_, _) => Ok(Value::Bool(false)),
            Expr::AssignExpr(left, right) => {
                if let Expr::Binary(existing, Op::Coalesce, _) = left.as_ref() {
                    let current = self.eval(existing)?;
                    if !matches!(current, Value::Null) {
                        return Ok(current);
                    }
                    let value = self.eval(right)?;
                    return self.assign_lvalue(existing, value);
                }
                let value = self.eval(right)?;
                self.assign_lvalue(left, value)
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
            Expr::Closure(params, capture_names, body) => {
                let id = self.next_closure;
                self.next_closure += 1;
                self.closures.insert(
                    id,
                    UserFunction {
                        params: params.clone(),
                        body: body.clone(),
                        owner_class: None,
                        is_static: false,
                        captures: capture_names
                            .iter()
                            .filter_map(|name| {
                                let clean = name.trim_start_matches('&');
                                self.variables
                                    .get(clean)
                                    .cloned()
                                    .map(|value| (clean.to_string(), value))
                            })
                            .collect(),
                        reference_captures: capture_names
                            .iter()
                            .filter(|name| name.starts_with('&'))
                            .map(|name| name.trim_start_matches('&').to_string())
                            .collect(),
                    },
                );
                Ok(Value::Closure(id))
            }
            Expr::StaticCall(class, method, args) => {
                let values = self.eval_arguments(args)?;
                let resolved_class =
                    if class.eq_ignore_ascii_case("self") || class.eq_ignore_ascii_case("static") {
                        self.current_class.clone().unwrap_or_else(|| class.clone())
                    } else {
                        class.clone()
                    };
                let class_key = resolved_class.to_ascii_lowercase();
                let method_key = method.to_ascii_lowercase();
                if !self.classes.contains_key(&class_key) {
                    self.autoload_class(&resolved_class)?;
                }

                if class_key == "closure" && method_key == "fromcallable" {
                    let callable = values.first().cloned().unwrap_or(Value::Null);
                    return match callable {
                        Value::Closure(_) | Value::CallableMethod(_, _) => Ok(callable),
                        Value::Array(items) if items.len() == 2 => {
                            let object = items[0].clone();
                            let name = items[1].display();
                            if let Value::Object(id) = object {
                                Ok(Value::CallableMethod(id, name))
                            } else {
                                Err("Closure::fromCallable(): invalid callback".into())
                            }
                        }
                        _ => Err("Closure::fromCallable(): value is not callable".into()),
                    };
                }
                if class_key == "loader" && method_key == "adddirectory" {
                    if let Some(value) = values.first() {
                        match value {
                            Value::String(path) => {
                                let path = PathBuf::from(path);
                                if !self.autoload_dirs.contains(&path) {
                                    self.autoload_dirs.push(path);
                                }
                            }
                            Value::Array(paths) => {
                                for item in paths {
                                    let path = PathBuf::from(item.display());
                                    if !self.autoload_dirs.contains(&path) {
                                        self.autoload_dirs.push(path);
                                    }
                                }
                            }
                            Value::Map(paths) => {
                                for item in paths.values() {
                                    let path = PathBuf::from(item.display());
                                    if !self.autoload_dirs.contains(&path) {
                                        self.autoload_dirs.push(path);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    return Ok(Value::Null);
                }
                let function = self
                    .classes
                    .get(&class_key)
                    .and_then(|methods| methods.get(&method_key))
                    .cloned();
                if let Some(function) = function {
                    self.invoke_function(function, values)
                } else if let Some(magic) = self
                    .classes
                    .get(&class_key)
                    .and_then(|methods| methods.get("__callstatic"))
                    .cloned()
                {
                    self.invoke_function(
                        magic,
                        vec![Value::String(method.clone()), Value::Array(values)],
                    )
                } else {
                    Err(format!(
                        "undefined static method {}::{}()",
                        resolved_class, method
                    ))
                }
            }
            Expr::Invoke(callable, args) => {
                let callable = self.eval(callable)?;
                let values = self.eval_arguments(args)?;
                self.invoke_callable_value(callable, values)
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
                    Op::Add => match (&l, &r) {
                        (Value::Map(left), Value::Map(right)) => {
                            let mut merged = left.clone();
                            for (key, value) in right {
                                merged.entry(key.clone()).or_insert_with(|| value.clone());
                            }
                            Value::Map(merged)
                        }
                        (Value::Array(left), Value::Array(right)) => {
                            let mut merged: HashMap<String, Value> = left
                                .iter()
                                .enumerate()
                                .map(|(i, v)| (i.to_string(), v.clone()))
                                .collect();
                            for (i, value) in right.iter().enumerate() {
                                merged.entry(i.to_string()).or_insert_with(|| value.clone());
                            }
                            Value::Map(merged)
                        }
                        (Value::Map(left), Value::Array(right)) => {
                            let mut merged = left.clone();
                            for (i, value) in right.iter().enumerate() {
                                merged.entry(i.to_string()).or_insert_with(|| value.clone());
                            }
                            Value::Map(merged)
                        }
                        (Value::Array(left), Value::Map(right)) => {
                            let mut merged: HashMap<String, Value> = left
                                .iter()
                                .enumerate()
                                .map(|(i, v)| (i.to_string(), v.clone()))
                                .collect();
                            for (key, value) in right {
                                merged.entry(key.clone()).or_insert_with(|| value.clone());
                            }
                            Value::Map(merged)
                        }
                        _ => Value::Number(l.number() + r.number()),
                    },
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
    let name = n.to_ascii_lowercase();
    let (min, max) = match name.as_str() {
        "urlencode" | "rawurlencode" | "urldecode" | "rawurldecode" => (1, 1),
        "strlen" | "strtolower" | "strtoupper" | "trim" | "abs" | "round" | "count" | "intval"
        | "floatval" | "boolval" | "is_int" | "is_integer" | "is_float" | "is_object"
        | "is_resource" | "htmlspecialchars" | "is_string" | "is_bool" | "is_null" | "is_array"
        | "is_numeric" | "file_exists" | "is_file" | "is_dir" | "realpath" | "dirname"
        | "basename" | "is_iterable" | "is_callable" | "empty" | "isset" | "function_exists" => {
            (1, 1)
        }
        "class_exists" | "interface_exists" => (1, 2),
        "method_exists" | "property_exists" => (2, 2),
        "str_replace" => (3, 3),
        "sprintf" | "vsprintf" => (1, 100),
        "strpos" | "stripos" => (2, 3),
        "substr" => (2, 3),
        "str_contains" | "str_starts_with" | "str_ends_with" => (2, 2),
        "in_array" => (2, 3),
        "array_key_exists" => (2, 2),
        "array_intersect" | "array_diff" => (2, 2),
        "array_values" | "array_keys" => (1, 1),
        "array_merge" => (1, 100),
        "spl_autoload_register" | "spl_autoload_unregister" => (0, 2),
        "microtime" => (0, 1),
        "time" => (0, 0),
        "trigger_error" | "error_log" => (1, 3),
        _ => return Err(format!("undefined function {}()", n)),
    };
    if a.len() < min || a.len() > max {
        return Err(format!(
            "{}() expects {}..{} argument(s), {} given",
            n,
            min,
            max,
            a.len()
        ));
    }
    let v = a.first().unwrap_or(&Value::Null);
    Ok(match name.as_str() {
        "time" => Value::Number(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64()
                .floor(),
        ),
        "microtime" => {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64();
            if a.first().is_some_and(Value::truthy) {
                Value::Number(now)
            } else {
                let whole = now.floor();
                Value::String(format!(
                    "0.{:06} {:.0}",
                    ((now - whole) * 1_000_000.0) as u64,
                    whole
                ))
            }
        }
        "count" => match v {
            Value::Array(items) => Value::Number(items.len() as f64),
            Value::Map(items) => Value::Number(items.len() as f64),
            _ => return Err("count(): argument must be an array".into()),
        },
        "intval" => Value::Number(v.number().trunc()),
        "floatval" => Value::Number(v.number()),
        "boolval" => Value::Bool(v.truthy()),
        "is_int" | "is_integer" => Value::Bool(matches!(v, Value::Number(n) if n.fract()==0.0)),
        "is_float" => Value::Bool(matches!(v, Value::Number(n) if n.fract()!=0.0)),
        "is_object" => Value::Bool(matches!(v, Value::Object(_))),
        "is_resource" => Value::Bool(false),
        "trigger_error" | "error_log" => Value::Bool(true),
        "is_string" => Value::Bool(matches!(v, Value::String(_))),
        "is_bool" => Value::Bool(matches!(v, Value::Bool(_))),
        "is_null" => Value::Bool(matches!(v, Value::Null)),
        "is_array" => Value::Bool(matches!(v, Value::Array(_) | Value::Map(_))),
        "is_iterable" => Value::Bool(matches!(v, Value::Array(_) | Value::Map(_))),
        "is_callable" => Value::Bool(
            matches!(v, Value::Closure(_) | Value::CallableMethod(_, _))
                || matches!(v, Value::Array(items) if items.len()==2 && matches!(items[0], Value::Object(_)) && matches!(items[1], Value::String(_))),
        ),
        "empty" => Value::Bool(!v.truthy()),
        "isset" => Value::Bool(!matches!(v, Value::Null)),
        "function_exists" | "class_exists" | "interface_exists" | "method_exists"
        | "property_exists" => Value::Bool(false),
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
        "file_exists" => Value::Bool(Path::new(&v.display()).exists()),
        "is_file" => Value::Bool(Path::new(&v.display()).is_file()),
        "is_dir" => Value::Bool(Path::new(&v.display()).is_dir()),
        "realpath" => Value::String(
            fs::canonicalize(v.display())
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
        ),
        "dirname" => {
            let path_text = v.display();
            let path = Path::new(&path_text);
            let levels = a.get(1).map(|x| x.number().max(1.0) as usize).unwrap_or(1);
            let mut current = path;
            for _ in 0..levels {
                current = current.parent().unwrap_or(Path::new("."));
            }
            Value::String(current.to_string_lossy().to_string())
        }
        "basename" => Value::String(
            Path::new(&v.display())
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
        ),
        "urlencode" | "rawurlencode" => {
            let mut out = String::new();
            for byte in v.display().bytes() {
                if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                    out.push(byte as char);
                } else if byte == b' ' && name == "urlencode" {
                    out.push('+');
                } else {
                    out.push_str(&format!("%{byte:02X}"));
                }
            }
            Value::String(out)
        }
        "urldecode" | "rawurldecode" => {
            let text = v.display();
            let bytes = text.as_bytes();
            let mut out = Vec::new();
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i] == b'%' && i + 2 < bytes.len() {
                    if let Ok(value) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                        out.push(value);
                        i += 3;
                        continue;
                    }
                }
                if bytes[i] == b'+' && name == "urldecode" {
                    out.push(b' ');
                } else {
                    out.push(bytes[i]);
                }
                i += 1;
            }
            Value::String(String::from_utf8_lossy(&out).into_owned())
        }
        "strlen" => Value::Number(v.display().len() as f64),
        "strtolower" => Value::String(v.display().to_lowercase()),
        "strtoupper" => Value::String(v.display().to_uppercase()),
        "trim" => Value::String(v.display().trim().to_string()),
        "abs" => Value::Number(v.number().abs()),
        "round" => Value::Number(v.number().round()),
        "strpos" | "stripos" => {
            let haystack = v.display();
            let needle = a[1].display();
            let hay = if name == "stripos" {
                haystack.to_lowercase()
            } else {
                haystack
            };
            let ndl = if name == "stripos" {
                needle.to_lowercase()
            } else {
                needle
            };
            let offset = a.get(2).map(|x| x.number().max(0.0) as usize).unwrap_or(0);
            hay.get(offset..)
                .and_then(|part| part.find(&ndl))
                .map(|i| Value::Number((i + offset) as f64))
                .unwrap_or(Value::Bool(false))
        }
        "substr" => {
            let text = v.display();
            let start = a[1].number() as isize;
            let chars: Vec<char> = text.chars().collect();
            let start = if start < 0 {
                (chars.len() as isize + start).max(0) as usize
            } else {
                start as usize
            };
            let end = a
                .get(2)
                .map(|x| {
                    let len = x.number() as isize;
                    if len < 0 {
                        (chars.len() as isize + len).max(start as isize) as usize
                    } else {
                        (start as isize + len).max(0) as usize
                    }
                })
                .unwrap_or(chars.len())
                .min(chars.len());
            Value::String(
                chars
                    .get(start.min(chars.len())..end)
                    .unwrap_or(&[])
                    .iter()
                    .collect(),
            )
        }
        "str_contains" => Value::Bool(v.display().contains(&a[1].display())),
        "str_starts_with" => Value::Bool(v.display().starts_with(&a[1].display())),
        "str_ends_with" => Value::Bool(v.display().ends_with(&a[1].display())),
        "array_key_exists" => Value::Bool(match &a[1] {
            Value::Map(map) => map.contains_key(&a[0].display()),
            Value::Array(items) => a[0].number() >= 0.0 && (a[0].number() as usize) < items.len(),
            _ => false,
        }),
        "array_intersect" | "array_diff" => {
            let values = |value: &Value| -> Vec<Value> {
                match value {
                    Value::Array(items) => items.clone(),
                    Value::Map(items) => items.values().cloned().collect(),
                    _ => Vec::new(),
                }
            };
            let left = values(v);
            let right = values(&a[1]);
            Value::Array(
                left.into_iter()
                    .filter(|item| {
                        let found = right.iter().any(|other| item.loose_eq(other));
                        if name == "array_intersect" {
                            found
                        } else {
                            !found
                        }
                    })
                    .collect(),
            )
        }
        "array_merge" => {
            let mut numeric = Vec::new();
            let mut string_keys = HashMap::new();
            let mut has_map = false;
            for input in a {
                match input {
                    Value::Array(items) => numeric.extend(items.clone()),
                    Value::Map(items) => {
                        has_map = true;
                        for (key, value) in items {
                            if key.parse::<usize>().is_ok() {
                                numeric.push(value.clone());
                            } else {
                                string_keys.insert(key.clone(), value.clone());
                            }
                        }
                    }
                    _ => return Err("array_merge expects array arguments".into()),
                }
            }
            if has_map {
                for (index, value) in numeric.into_iter().enumerate() {
                    string_keys.insert(index.to_string(), value);
                }
                Value::Map(string_keys)
            } else {
                Value::Array(numeric)
            }
        }
        "array_values" => Value::Array(match v {
            Value::Array(items) => items.clone(),
            Value::Map(map) => map.values().cloned().collect(),
            _ => return Err("array_values expects an array".into()),
        }),
        "array_keys" => Value::Array(match v {
            Value::Array(items) => (0..items.len()).map(|i| Value::Number(i as f64)).collect(),
            Value::Map(map) => map.keys().cloned().map(Value::String).collect(),
            _ => return Err("array_keys expects an array".into()),
        }),
        "sprintf" | "vsprintf" => {
            let format = v.display();
            let values: Vec<Value> = if name == "vsprintf" {
                match a.get(1) {
                    Some(Value::Array(items)) => items.clone(),
                    Some(Value::Map(items)) => items.values().cloned().collect(),
                    _ => Vec::new(),
                }
            } else {
                a.iter().skip(1).cloned().collect()
            };
            let mut out = String::new();
            let mut chars = format.chars().peekable();
            let mut index = 0;
            while let Some(ch) = chars.next() {
                if ch != '%' {
                    out.push(ch);
                    continue;
                }
                if chars.peek() == Some(&'%') {
                    chars.next();
                    out.push('%');
                    continue;
                }
                let mut spec = String::new();
                while let Some(next) = chars.peek().copied() {
                    if next.is_ascii_alphabetic() {
                        spec.push(next);
                        chars.next();
                        break;
                    }
                    spec.push(next);
                    chars.next();
                }
                let value = values.get(index).cloned().unwrap_or(Value::Null);
                index += 1;
                let kind = spec.chars().last().unwrap_or('s');
                out.push_str(&match kind {
                    'd' | 'i' | 'u' => format!("{}", value.number() as i64),
                    'f' | 'F' => format!("{}", value.number()),
                    'x' => format!("{:x}", value.number() as i64),
                    'X' => format!("{:X}", value.number() as i64),
                    'o' => format!("{:o}", value.number() as i64),
                    'b' => format!("{:b}", value.number() as i64),
                    _ => value.display(),
                });
            }
            Value::String(out)
        }
        "str_replace" => {
            let search = a[0].display();
            let replace = a[1].display();
            let subject = a[2].display();
            Value::String(subject.replace(&search, &replace))
        }
        "in_array" => {
            let needle = &a[0];
            let haystack = &a[1];
            let strict = a.get(2).is_some_and(Value::truthy);
            let found = match haystack {
                Value::Array(items) => items.iter().any(|item| {
                    if strict {
                        item == needle
                    } else {
                        item.loose_eq(needle)
                    }
                }),
                Value::Map(items) => items.values().any(|item| {
                    if strict {
                        item == needle
                    } else {
                        item.loose_eq(needle)
                    }
                }),
                _ => false,
            };
            Value::Bool(found)
        }
        "spl_autoload_register" => Value::Bool(true),
        "spl_autoload_unregister" => Value::Bool(true),
        "htmlspecialchars" => Value::String(
            v.display()
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
                .replace("'", "&#039;"),
        ),
        _ => unreachable!(),
    })
}
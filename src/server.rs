use crate::{parser::Parser, runtime::Runtime, token::lex};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Component, Path, PathBuf},
    thread,
};

const MAX_HEADER: usize = 16 * 1024;
const MAX_BODY: usize = 64 * 1024;

pub fn serve(address: &str, document_root: &str) -> Result<(), String> {
    let root = fs::canonicalize(document_root)
        .map_err(|e| format!("cannot open document root '{document_root}': {e}"))?;
    if !root.is_dir() {
        return Err(format!(
            "document root is not a directory: {}",
            root.display()
        ));
    }
    let listener =
        TcpListener::bind(address).map_err(|e| format!("cannot bind to {address}: {e}"))?;
    println!("RustPHP development server");
    println!("Document root: {}", root.display());
    println!("Listening on http://{address}");
    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let root = root.clone();
                thread::spawn(move || {
                    if let Err(error) = handle_client(stream, &root) {
                        eprintln!("request error: {error}");
                    }
                });
            }
            Err(error) => eprintln!("connection error: {error}"),
        }
    }
    Ok(())
}

fn handle_client(mut stream: TcpStream, root: &Path) -> Result<(), String> {
    let mut request = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let header_end;
    loop {
        let count = stream.read(&mut chunk).map_err(|e| e.to_string())?;
        if count == 0 {
            return Ok(());
        }
        request.extend_from_slice(&chunk[..count]);
        if let Some(pos) = request.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if request.len() >= MAX_HEADER {
            return respond(
                &mut stream,
                431,
                "Request Header Fields Too Large",
                "text/plain; charset=utf-8",
                b"Request headers too large",
                false,
            );
        }
    }
    let header_text = String::from_utf8_lossy(&request[..header_end]);
    let content_length = header_text
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            if key.eq_ignore_ascii_case("content-length") {
                value.trim().parse::<usize>().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);
    if content_length > MAX_BODY {
        return respond(
            &mut stream,
            413,
            "Payload Too Large",
            "text/plain; charset=utf-8",
            b"Request body too large",
            false,
        );
    }
    while request.len() < header_end + content_length {
        let count = stream.read(&mut chunk).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        request.extend_from_slice(&chunk[..count]);
    }
    if request.len() < header_end + content_length {
        return respond(
            &mut stream,
            400,
            "Bad Request",
            "text/plain; charset=utf-8",
            b"Incomplete request body",
            false,
        );
    }
    let text = String::from_utf8_lossy(&request);
    let first = text.lines().next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let head_only = method == "HEAD";
    if method != "GET" && method != "POST" && !head_only {
        return respond(
            &mut stream,
            405,
            "Method Not Allowed",
            "text/plain; charset=utf-8",
            b"Only GET, POST and HEAD are supported",
            false,
        );
    }
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
    let body_bytes = &request[header_end..header_end + content_length];
    let body_text = String::from_utf8_lossy(body_bytes);
    let post = if method == "POST" {
        parse_query(&body_text)
    } else {
        std::collections::HashMap::new()
    };
    let raw_path = target.split('?').next().unwrap_or("/");
    let decoded = match percent_decode(raw_path) {
        Some(path) => path,
        None => {
            return respond(
                &mut stream,
                400,
                "Bad Request",
                "text/plain; charset=utf-8",
                b"Invalid URL encoding",
                head_only,
            );
        }
    };
    let relative = decoded.trim_start_matches('/');
    let mut path = PathBuf::new();
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(part) => path.push(part),
            Component::CurDir => {}
            _ => {
                return respond(
                    &mut stream,
                    403,
                    "Forbidden",
                    "text/plain; charset=utf-8",
                    b"Forbidden",
                    head_only,
                );
            }
        }
    }
    if relative.is_empty() {
        path.push("index.php");
    }
    let mut full = root.join(&path);
    if !full.exists() && full.extension().is_none() {
        let php_candidate = full.with_extension("php");
        if php_candidate.exists() {
            full = php_candidate;
        } else {
            let front_controller = root.join("index.php");
            if front_controller.exists() {
                full = front_controller;
            }
        }
    }
    let canonical = match fs::canonicalize(&full) {
        Ok(path) if path.starts_with(root) => path,
        _ => {
            return respond(
                &mut stream,
                404,
                "Not Found",
                "text/plain; charset=utf-8",
                b"Not Found",
                head_only,
            );
        }
    };
    if canonical.is_dir() {
        return respond(
            &mut stream,
            403,
            "Forbidden",
            "text/plain; charset=utf-8",
            b"Directory listing is disabled",
            head_only,
        );
    }
    let body = if canonical.extension().is_some_and(|ext| ext == "php") {
        let source = fs::read_to_string(&canonical).map_err(|e| e.to_string())?;
        match (|| {
            let tokens = lex(&source)?;
            let statements = Parser::new(tokens).parse()?;
            let params = parse_query(query);
            Runtime::with_http_request(params, post, method, &decoded).run(&statements)
        })() {
            Ok(output) => output.into_bytes(),
            Err(error) => {
                eprintln!("PHP error in {}: {error}", canonical.display());
                return respond(
                    &mut stream,
                    500,
                    "Internal Server Error",
                    "text/plain; charset=utf-8",
                    b"RustPHP runtime error",
                    head_only,
                );
            }
        }
    } else {
        match fs::read(&canonical) {
            Ok(bytes) => bytes,
            Err(_) => {
                return respond(
                    &mut stream,
                    404,
                    "Not Found",
                    "text/plain; charset=utf-8",
                    b"Not Found",
                    head_only,
                );
            }
        }
    };
    let content_type = match canonical.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        _ if canonical.extension().is_some_and(|e| e == "php") => "text/html; charset=utf-8",
        _ => "application/octet-stream",
    };
    respond(&mut stream, 200, "OK", content_type, &body, head_only)
}

fn parse_query(query: &str) -> std::collections::HashMap<String, String> {
    let mut params = std::collections::HashMap::new();
    for pair in query.split('&').filter(|part| !part.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = percent_decode(&key.replace('+', " "));
        let value = percent_decode(&value.replace('+', " "));
        if let (Some(key), Some(value)) = (key, value) {
            params.insert(key, value);
        }
    }
    params
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            output.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            output.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(output).ok()
}

fn respond(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
    head_only: bool,
) -> Result<(), String> {
    write!(stream, "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\n\r\n", body.len()).map_err(|e| e.to_string())?;
    if !head_only {
        stream.write_all(body).map_err(|e| e.to_string())?;
    }
    stream.flush().map_err(|e| e.to_string())
}

#[allow(dead_code)]
fn _thread_safety_marker(_: thread::ThreadId) {}

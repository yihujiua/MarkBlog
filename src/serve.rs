use crate::build::{build, preview_dir, BuildOptions};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

// 开发服务器的重建会替换产物目录，必须串行化"重建 + 读文件"，避免读到半途被删的文件
static REQUEST_LOCK: Mutex<()> = Mutex::new(());

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "txt" | "md" => "text/plain; charset=utf-8",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| -> Option<u8> {
                match b {
                    b'0'..=b'9' => Some(b - b'0'),
                    b'a'..=b'f' => Some(b - b'a' + 10),
                    b'A'..=b'F' => Some(b - b'A' + 10),
                    _ => None,
                }
            };
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn respond(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8], head_only: bool) {
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status, ctype, body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    if !head_only {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

pub(crate) fn resolve(dist: &Path, url_path: &str) -> Option<PathBuf> {
    let decoded = percent_decode(url_path);
    if decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    let mut rel = decoded.trim_start_matches('/').to_string();
    if rel.is_empty() || rel.ends_with('/') {
        rel.push_str("index.html");
    }
    let candidate = dist.join(&rel);
    // 白名单式路径检查：任何 .. 或非普通组件都直接拒绝
    for c in Path::new(&rel).components() {
        if !matches!(c, Component::Normal(_)) {
            return None;
        }
    }
    let base = fs::canonicalize(dist).ok()?;
    let file = fs::canonicalize(&candidate).ok()?;
    if !file.starts_with(&base) || !file.is_file() {
        return None;
    }
    Some(file)
}

fn handle(mut stream: TcpStream, root: &Path, out: &Path, base: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = [0u8; 8192];
    let n = match stream.read(&mut buf) {
        Ok(n) => n,
        Err(_) => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let first = req.lines().next().unwrap_or("");
    let mut it = first.split_whitespace();
    let method = it.next().unwrap_or("");
    let raw_path = it.next().unwrap_or("/");
    let url_path = raw_path.split('?').next().unwrap_or("/");
    let head_only = method == "HEAD";

    // 405 前移到重建之前：非 GET/HEAD 不该触发一次无谓的全量构建
    if method != "GET" && method != "HEAD" {
        respond(&mut stream, "405 Method Not Allowed", "text/plain; charset=utf-8", b"405", head_only);
        return;
    }

    // 锁只包住"重建 + 定位 + 读文件到内存"，响应写出在锁外。
    // 读请求与慢连接等待都在锁外，一条慢连接不再卡住整个服务。
    let outcome: Result<(String, Vec<u8>), ()> = {
        let _guard = REQUEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // 每次请求都调用 build：输入未变时增量短路几乎零成本，
        // 因此改 posts / 模板 / 主题 / i18n / 静态资源后刷新都能立即生效。
        if let Err(e) = build(root, BuildOptions {
            include_drafts: true,
            base_url: Some(base),
            out_dir: out,
            incremental: true,
        }) {
            eprintln!("[rebuild] {}", e);
        }
        match resolve(out, url_path) {
            Some(file) => match fs::read(&file) {
                Ok(body) => Ok((content_type(&file).to_string(), body)),
                Err(_) => Err(()),
            },
            None => Ok((String::new(), Vec::new())),
        }
    };

    match outcome {
        Ok((ct, body)) if !ct.is_empty() => respond(&mut stream, "200 OK", &ct, &body, head_only),
        Ok(_) => {
            let body = b"<!DOCTYPE html><meta charset=utf-8><h1>404</h1><p>Not found. <a href=\"/\">Home</a></p>";
            respond(&mut stream, "404 Not Found", "text/html; charset=utf-8", body, head_only);
        }
        Err(_) => respond(&mut stream, "500 Internal Server Error", "text/plain; charset=utf-8", b"500", head_only),
    }
}

pub fn serve(root: &Path, port: u16) -> Result<(), String> {
    let local = format!("http://127.0.0.1:{}", port);
    let out = preview_dir(root);
    // 预览产物独立目录，不再覆写 dist/：发布态与预览态彻底隔离
    build(root, BuildOptions {
        include_drafts: true,
        base_url: Some(&local),
        out_dir: &out,
        incremental: true,
    })?;
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("无法监听 127.0.0.1:{}: {}", port, e))?;
    println!("  -> http://127.0.0.1:{}/", port);
    println!("  -> 编辑 posts/*.md、模板、主题或 i18n 后刷新浏览器即可（草稿也会显示）");
    println!("  -> 预览产物在 preview/，不覆盖 dist/");
    println!("  -> Ctrl+C 停止\n");
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let root = root.to_path_buf();
                let out = out.clone();
                let base = local.clone();
                thread::spawn(move || handle(s, &root, &out, &base));
            }
            Err(e) => eprintln!("[accept] {}", e),
        }
    }
    Ok(())
}

//! Feedback to Wren's maker (the Feedback button: top bar, Settings, Help menu,
//! and the phone page through the phone link).
//!
//! The message goes to the receiver on Wren's website
//! (`https://wren.leangvakhim.com/api/feedback`, source in `website/feedback/`),
//! which turns it into an issue in a private GitHub repo. Wren sends only what
//! the form shows: the type, rating, message, the optional reply address, the
//! files the user attached, and (unless unticked) the technical info below.
//! Never chats, folders, account names or logins, and no install id.
//!
//! The rules for files match the receiver's: pictures, PDFs, text files and
//! zip files, at most 5 and 10 MB together, and only files the user attached
//! in Wren (private copies in the attachments folder).

use std::collections::BTreeMap;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::attachments;
use crate::providers::Provider;

pub const ENDPOINT: &str = "https://wren.leangvakhim.com/api/feedback";
pub const MAX_FILES: usize = 5;
pub const MAX_FILES_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_MESSAGE: usize = 10_000;

/// Shown in the form before sending, word for word what is sent.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Diagnostics {
    /// Wren's version.
    pub app: String,
    /// "macOS 26.2 (arm64)", "Windows 11 (build 26100, x86_64)", "Ubuntu 24.04.1 LTS (x86_64)".
    pub os: String,
    /// Each CLI's own `--version` line (None = not installed / didn't answer).
    pub clis: BTreeMap<String, Option<String>>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// "bug" | "idea" | "other"
    pub kind: String,
    /// 1..=5, or none.
    pub rating: Option<u8>,
    pub message: String,
    pub email: Option<String>,
    pub include_diagnostics: bool,
    /// Paths of private copies in Wren's attachments folder.
    #[serde(default)]
    pub files: Vec<String>,
    /// Set when the phone page sent it: e.g. "iPhone · Safari".
    pub from_phone: Option<String>,
}

/// The receiver's URL. Debug builds can point at a local test receiver.
pub fn endpoint() -> String {
    if cfg!(debug_assertions)
        && let Ok(u) = std::env::var("WREN_FEEDBACK_URL")
    {
        return u;
    }
    ENDPOINT.into()
}

// ---------------------------------------------------------------- diagnostics

static CACHE: Mutex<Option<(Instant, Diagnostics)>> = Mutex::new(None);

/// Wren's version, the system, and the CLIs' versions (kept for 5 minutes).
pub async fn diagnostics() -> Diagnostics {
    if let Some((at, d)) = CACHE.lock().unwrap().as_ref()
        && at.elapsed() < Duration::from_secs(300)
    {
        return d.clone();
    }
    let os = tokio::task::spawn_blocking(os_name).await.unwrap_or_else(|_| std::env::consts::OS.into());
    let found = tokio::task::spawn_blocking(crate::sessions::detect_clis).await.unwrap_or_default();
    let gh = tokio::task::spawn_blocking(crate::github::gh_path).await.ok().flatten();
    let mut bins: Vec<(String, Option<std::path::PathBuf>)> = [Provider::Claude, Provider::Codex, Provider::Antigravity]
        .into_iter()
        .map(|p| (p.binary().to_string(), found.get(&p).cloned().flatten().map(Into::into)))
        .collect();
    bins.push(("gh".into(), gh));
    let versions = futures_util::future::join_all(bins.iter().map(|(_, path)| async move {
        match path {
            Some(p) => version_of(p).await,
            None => None,
        }
    }))
    .await;
    let clis = bins.into_iter().map(|(name, _)| name).zip(versions).collect();
    let d = Diagnostics { app: env!("CARGO_PKG_VERSION").into(), os, clis };
    *CACHE.lock().unwrap() = Some((Instant::now(), d.clone()));
    d
}

/// The first line a CLI prints for `--version` (5 s at most).
async fn version_of(bin: &std::path::Path) -> Option<String> {
    let mut cmd = tokio::process::Command::new(bin);
    cmd.arg("--version")
        .env("PATH", crate::sessions::search_path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = tokio::time::timeout(Duration::from_secs(5), cmd.output()).await.ok()?.ok()?;
    first_line(&String::from_utf8_lossy(&out.stdout)).or_else(|| Some("installed (version unknown)".into()))
}

fn first_line(text: &str) -> Option<String> {
    let clean = strip_ansi_escapes::strip_str(text);
    let line = clean.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.chars().filter(|c| !c.is_control()).take(80).collect())
}

fn os_name() -> String {
    let arch = std::env::consts::ARCH;
    #[cfg(target_os = "macos")]
    {
        let v = std::process::Command::new("sw_vers").arg("-productVersion").output().ok();
        let v = v.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|v| !v.is_empty());
        format!("macOS {} ({})", v.as_deref().unwrap_or("?"), if arch == "aarch64" { "arm64" } else { arch })
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("cmd").args(["/C", "ver"]).creation_flags(0x0800_0000).output().ok();
        let text = out.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        windows_name(&text, arch)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let name = text
            .lines()
            .find_map(|l| l.strip_prefix("PRETTY_NAME="))
            .map(|v| v.trim_matches('"').to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| std::env::consts::OS.into());
        format!("{name} ({arch})")
    }
}

/// "Microsoft Windows [Version 10.0.26100.2894]" -> "Windows 11 (build 26100, x86_64)".
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_name(ver: &str, arch: &str) -> String {
    let nums: Vec<u32> = ver
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .find(|s| s.matches('.').count() >= 2)
        .map(|s| s.split('.').filter_map(|n| n.parse().ok()).collect())
        .unwrap_or_default();
    match nums.as_slice() {
        [10, 0, build, ..] => format!("Windows {} (build {build}, {arch})", if *build >= 22000 { 11 } else { 10 }),
        [major, minor, build, ..] => format!("Windows {major}.{minor} (build {build}, {arch})"),
        _ => format!("Windows ({arch})"),
    }
}

// ---------------------------------------------------------------- checking

/// The MIME type when feedback may carry this file (same rules as the receiver).
pub fn file_type(name: &str, bytes: &[u8]) -> Option<&'static str> {
    if let Some(m) = attachments::sniff_image(bytes) {
        return Some(m);
    }
    if bytes.starts_with(b"%PDF-") {
        return Some("application/pdf");
    }
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "zip" if bytes.starts_with(b"PK\x03\x04") => Some("application/zip"),
        "txt" | "log" | "md" | "csv" | "json" => {
            let text = std::str::from_utf8(bytes).ok()?;
            if text.contains('\0') {
                return None;
            }
            Some(if ext == "json" { "application/json" } else { "text/plain" })
        }
        _ => None,
    }
}

fn valid_email(e: &str) -> bool {
    let bad = |c: char| c.is_whitespace() || "<>()[]`".contains(c);
    let Some((user, host)) = e.split_once('@') else { return false };
    !user.is_empty() && !host.contains('@') && host.contains('.') && !host.starts_with('.') && !host.ends_with('.') && !e.chars().any(bad) && e.len() <= 200
}

/// Checks the report and builds the JSON the receiver expects.
pub fn payload(store: &attachments::Store, r: &Report, diag: Option<&Diagnostics>) -> Result<serde_json::Value, String> {
    let kind = r.kind.as_str();
    if !matches!(kind, "bug" | "idea" | "other") {
        return Err("Choose Bug, Idea or Something else.".into());
    }
    if r.rating.is_some_and(|n| !(1..=5).contains(&n)) {
        return Err("The rating must be 1 to 5.".into());
    }
    let message = r.message.trim();
    if message.is_empty() {
        return Err("Write a message first.".into());
    }
    if message.chars().count() > MAX_MESSAGE {
        return Err("The message is too long (at most 10,000 characters).".into());
    }
    let email = r.email.as_deref().map(str::trim).filter(|e| !e.is_empty());
    if email.is_some_and(|e| !valid_email(e)) {
        return Err("That doesn't look like an email address.".into());
    }
    if r.files.len() > MAX_FILES {
        return Err(format!("At most {MAX_FILES} files per message."));
    }
    let mut files = Vec::new();
    let mut total = 0u64;
    for p in &r.files {
        let path = store.check(p)?;
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
        total += std::fs::metadata(&path).map(|m| m.len()).map_err(|e| e.to_string())?;
        if total > MAX_FILES_BYTES {
            return Err("The files are larger than 10 MB together. Leave one out, or make the screenshot smaller.".into());
        }
        let bytes = std::fs::read(&path).map_err(|_| format!("\"{name}\" can't be read any more. Attach it again."))?;
        if file_type(&name, &bytes).is_none() {
            return Err(format!("\"{name}\" can't be sent with feedback. Attach pictures, PDFs, text files (txt, log, md, csv, json) or zip files."));
        }
        files.push(serde_json::json!({ "name": name, "data": base64::engine::general_purpose::STANDARD.encode(&bytes) }));
    }
    let diagnostics = diag.map(|d| {
        let from = match r.from_phone.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(p) => format!("phone ({})", p.chars().filter(|c| !c.is_control()).take(80).collect::<String>()),
            None => "desktop".into(),
        };
        serde_json::json!({ "app": d.app, "os": d.os, "from": from, "clis": d.clis })
    });
    Ok(serde_json::json!({
        "v": 1,
        "kind": kind,
        "rating": r.rating,
        "message": message,
        "email": email,
        "diagnostics": diagnostics,
        "files": files,
    }))
}

// ---------------------------------------------------------------- sending

/// Sends the report; returns the receiver's id for it.
pub async fn send(store: &attachments::Store, r: Report, url: &str) -> Result<String, String> {
    let diag = if r.include_diagnostics { Some(diagnostics().await) } else { None };
    let body = payload(store, &r, diag.as_ref())?;
    post(url, serde_json::to_vec(&body).map_err(|e| e.to_string())?).await
}

async fn post(url: &str, body: Vec<u8>) -> Result<String, String> {
    let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .user_agent(concat!("Wren/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let host = reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| "the feedback server".into());
    let resp = client
        .post(url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header("X-Wren-Feedback", "1")
        .body(body)
        .send()
        .await
        .map_err(|_| format!("Couldn't reach {host}. Check your internet connection and try again."))?;
    let status = resp.status().as_u16();
    let text = resp.bytes().await.map(|b| b.to_vec()).unwrap_or_default();
    let json: Option<serde_json::Value> = serde_json::from_slice(&text).ok();
    if status == 200
        && let Some(id) = json.as_ref().and_then(|j| j["id"].as_str())
    {
        return Ok(id.to_string());
    }
    if let Some(err) = json.as_ref().and_then(|j| j["error"].as_str()) {
        return Err(err.chars().take(300).collect());
    }
    Err(match status {
        404 | 405 => format!("Feedback isn't set up on {host} yet. Please try again after the next update."),
        413 => "The message is too large (at most 10 MB of files).".into(),
        429 => "You've sent several messages in a short time. Please try again in a few minutes.".into(),
        502..=504 => format!("The feedback server on {host} isn't answering right now. Please try again later."),
        _ => format!("The feedback server answered {status}. Please try again later."),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("wren-fb-{}-{}", std::process::id(), rand_suffix()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn rand_suffix() -> u64 {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).unwrap();
        u64::from_le_bytes(b)
    }

    fn report(files: Vec<String>) -> Report {
        Report {
            kind: "bug".into(),
            rating: Some(4),
            message: "  The pane froze.  ".into(),
            email: Some(" me@example.com ".into()),
            include_diagnostics: true,
            files,
            from_phone: None,
        }
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    #[test]
    fn file_rules_match_the_receiver() {
        assert_eq!(file_type("a.png", PNG), Some("image/png"));
        assert_eq!(file_type("doc.pdf", b"%PDF-1.7"), Some("application/pdf"));
        assert_eq!(file_type("wren.log", b"ok\n"), Some("text/plain"));
        assert_eq!(file_type("data.json", b"{}"), Some("application/json"));
        assert_eq!(file_type("logs.zip", b"PK\x03\x04rest"), Some("application/zip"));
        assert_eq!(file_type("logs.zip", b"not zip"), None);
        assert_eq!(file_type("logo.svg", b"<svg/>"), None);
        assert_eq!(file_type("sheet.xlsx", b"PK\x03\x04"), None);
        assert_eq!(file_type("bad.txt", b"\xff\xfe"), None);
        assert_eq!(file_type("run.sh", b"#!/bin/sh"), None);
    }

    #[test]
    fn windows_versions() {
        assert_eq!(windows_name("\r\nMicrosoft Windows [Version 10.0.26100.2894]\r\n", "x86_64"), "Windows 11 (build 26100, x86_64)");
        assert_eq!(windows_name("Microsoft Windows [Version 10.0.19045.5131]", "x86_64"), "Windows 10 (build 19045, x86_64)");
        assert_eq!(windows_name("", "aarch64"), "Windows (aarch64)");
        assert_eq!(first_line("\n\x1b[1m2.1.310 (Claude Code)\x1b[0m\nmore"), Some("2.1.310 (Claude Code)".into()));
        assert_eq!(first_line("  \n "), None);
    }

    #[test]
    fn payload_checks_and_shape() {
        let dir = tmp();
        let store = attachments::Store::new(&dir);
        let shot = store.save("shot.png", PNG).unwrap();
        let diag = Diagnostics { app: "0.2.9".into(), os: "macOS 26.2 (arm64)".into(), clis: [("claude".to_string(), Some("2.1.310".to_string())), ("agy".to_string(), None)].into() };
        let p = payload(&store, &report(vec![shot.path.clone()]), Some(&diag)).unwrap();
        assert_eq!(p["v"], 1);
        assert_eq!(p["message"], "The pane froze.");
        assert_eq!(p["email"], "me@example.com");
        assert_eq!(p["diagnostics"]["from"], "desktop");
        assert_eq!(p["diagnostics"]["clis"]["agy"], serde_json::Value::Null);
        assert_eq!(p["files"][0]["name"], "shot.png");
        assert_eq!(base64::engine::general_purpose::STANDARD.decode(p["files"][0]["data"].as_str().unwrap()).unwrap(), PNG);

        let mut r = report(vec![]);
        r.from_phone = Some("iPhone · Safari".into());
        assert_eq!(payload(&store, &r, Some(&diag)).unwrap()["diagnostics"]["from"], "phone (iPhone · Safari)");
        r.include_diagnostics = false;
        assert_eq!(payload(&store, &r, None).unwrap()["diagnostics"], serde_json::Value::Null);

        let refused = |r: Report| payload(&store, &r, None).unwrap_err();
        assert!(refused(Report { kind: "spam".into(), ..report(vec![]) }).contains("Bug, Idea"));
        assert!(refused(Report { rating: Some(6), ..report(vec![]) }).contains("1 to 5"));
        assert!(refused(Report { message: "   ".into(), ..report(vec![]) }).contains("Write a message"));
        assert!(refused(Report { email: Some("nope".into()), ..report(vec![]) }).contains("email"));
        assert!(payload(&store, &Report { email: Some("  ".into()), ..report(vec![]) }, None).is_ok());
        // Only Wren's own copies
        let outside = dir.join("outside.png");
        std::fs::write(&outside, PNG).unwrap();
        assert!(refused(report(vec![outside.to_string_lossy().to_string()])).contains("attached in Wren"));
        // Attachments allow spreadsheets; feedback doesn't
        let sheet = store.save("sheet.csv.xlsx", b"PK\x03\x04data").unwrap();
        assert!(refused(report(vec![sheet.path])).contains("can't be sent with feedback"));
        let many = (0..6).map(|_| shot.path.clone()).collect();
        assert!(refused(report(many)).contains("At most 5"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The real receiver (website/feedback/wren_feedback.py) takes what Wren
    /// sends. Needs python3: `WREN_FEEDBACK_E2E=1 cargo test real_receiver`.
    #[tokio::test]
    async fn real_receiver_takes_wrens_message() {
        if std::env::var("WREN_FEEDBACK_E2E").is_err() {
            return;
        }
        let dir = tmp();
        let spool = dir.join("spool");
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../website/feedback/wren_feedback.py");
        let mut child = std::process::Command::new("python3")
            .args(["-I", script])
            .env("WREN_FEEDBACK_PORT", port.to_string())
            .env("WREN_FEEDBACK_SPOOL", &spool)
            .env_remove("WREN_FEEDBACK_TOKEN")
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let url = format!("http://127.0.0.1:{port}/feedback");
        for _ in 0..50 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let store = attachments::Store::new(&dir);
        let shot = store.save("screen shot.png", PNG).unwrap();
        let log = store.save("wren.log", b"line\n").unwrap();
        let id = send(&store, report(vec![shot.path, log.path]), &url).await.unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(spool.join(format!("{id}.json"))).unwrap()).unwrap();
        assert_eq!(saved["message"], "The pane froze.");
        assert_eq!(saved["rating"], 4);
        assert_eq!(saved["files"][0]["name"], "screen shot.png");
        assert_eq!(saved["files"][1]["type"], "text/plain");
        assert_eq!(saved["diagnostics"]["app"], env!("CARGO_PKG_VERSION"));
        assert!(saved["diagnostics"]["os"].as_str().unwrap().len() > 3);
        // The receiver's own refusals come back as the error text.
        let err = post(&url, br#"{"v":1,"kind":"bug","message":"x","files":[{"name":"a.svg","data":"PHN2Zz4="}]}"#.to_vec()).await.unwrap_err();
        assert!(err.contains("can't be sent"), "{err}");
        // Nothing listening: a plain sentence.
        let _ = child.kill();
        let _ = child.wait();
        let err = post(&url, b"{}".to_vec()).await.unwrap_err();
        assert!(err.contains("Couldn't reach 127.0.0.1"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

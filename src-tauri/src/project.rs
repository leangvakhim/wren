//! Read-only views of a pane's project folder for the phone page: a file
//! browser, the changes since the last commit (git), and the visuals and
//! designs the AI made.
//!
//! The folder (`root`) is always chosen by Wren from the pane, never by the
//! phone. Inside it:
//! - only paths inside the folder (symlinks pointing out are refused);
//! - no hidden files or folders (`.env`, `.git`, `.ssh`, ...) and no key
//!   files (`*.pem`, `id_rsa`, ...), at any depth;
//! - text up to 1 MB, pictures up to 2 MB; nothing is ever written.

use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use base64::Engine;
use serde::Serialize;

pub const MAX_TEXT: u64 = 1024 * 1024;
pub const MAX_IMAGE: u64 = 2 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 2000;
pub const MAX_DIFF: usize = 1024 * 1024;
const MAX_CHANGES: usize = 500;
/// git's empty tree, for a repository without commits.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// Names that are never shown: hidden ones and files that usually hold keys.
pub fn private_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    name.starts_with('.')
        || matches!(lower.as_str(), "id_rsa" | "id_dsa" | "id_ecdsa" | "id_ed25519")
        || lower.starts_with("id_rsa") && lower.ends_with(".pub")
        || [".pem", ".key", ".p12", ".pfx", ".keystore", ".jks", ".kdbx", ".ppk", ".asc", ".gpg"]
            .iter()
            .any(|e| lower.ends_with(e))
}

/// The parts of a relative path ("src/app.ts"), refusing anything that could
/// leave the folder or reach a private name.
fn parts(rel: &str) -> Result<Vec<String>, String> {
    let rel = rel.trim().trim_matches('/');
    if rel.is_empty() {
        return Ok(vec![]);
    }
    let mut out = vec![];
    for c in Path::new(rel).components() {
        match c {
            Component::Normal(s) => {
                let s = s.to_string_lossy().to_string();
                if private_name(&s) {
                    return Err("That file isn't shown on the phone.".into());
                }
                out.push(s);
            }
            _ => return Err("That isn't a path inside the project.".into()),
        }
    }
    Ok(out)
}

fn root_dir(root: &str) -> Result<PathBuf, String> {
    let r = std::fs::canonicalize(root).map_err(|_| "The project folder isn't there any more.".to_string())?;
    if !r.is_dir() {
        return Err("The project folder isn't there any more.".into());
    }
    Ok(r)
}

/// An existing path inside `root` (after following symlinks).
pub fn resolve(root: &str, rel: &str) -> Result<(PathBuf, PathBuf), String> {
    let r = root_dir(root)?;
    let mut p = r.clone();
    for s in parts(rel)? {
        p.push(s);
    }
    let real = std::fs::canonicalize(&p).map_err(|_| "That file isn't there any more.".to_string())?;
    if !real.starts_with(&r) {
        return Err("That file is outside the project folder.".into());
    }
    Ok((r, real))
}

fn mtime_ms(m: &std::fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

// ---------------------------------------------------------------- browsing

#[derive(Serialize, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    pub mtime: u64,
}

#[derive(Serialize, Debug)]
pub struct Listing {
    /// The folder's path inside the project ("" = the project folder).
    pub path: String,
    pub entries: Vec<Entry>,
    /// More than 2000 entries: only the first ones are listed.
    pub truncated: bool,
}

pub fn list(root: &str, rel: &str) -> Result<Listing, String> {
    let (r, dir) = resolve(root, rel)?;
    if !dir.is_dir() {
        return Err("That isn't a folder.".into());
    }
    let mut entries = vec![];
    let mut truncated = false;
    for e in std::fs::read_dir(&dir).map_err(|_| "That folder can't be read.".to_string())?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if private_name(&name) {
            continue;
        }
        // Follow symlinks, but only to places inside the project.
        let Ok(real) = std::fs::canonicalize(e.path()) else { continue };
        if !real.starts_with(&r) {
            continue;
        }
        let Ok(m) = std::fs::metadata(&real) else { continue };
        if entries.len() >= MAX_ENTRIES {
            truncated = true;
            break;
        }
        entries.push(Entry { name, dir: m.is_dir(), size: if m.is_dir() { 0 } else { m.len() }, mtime: mtime_ms(&m) });
    }
    entries.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    let path = dir.strip_prefix(&r).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    Ok(Listing { path, entries, truncated })
}

#[derive(Serialize, Debug)]
pub struct FileView {
    /// "text" | "image" | "binary" | "too_big"
    pub kind: &'static str,
    pub name: String,
    pub path: String,
    pub size: u64,
    pub mtime: u64,
    pub text: Option<String>,
    /// `data:` URL (pictures only).
    pub data: Option<String>,
}

pub fn read(root: &str, rel: &str) -> Result<FileView, String> {
    let (r, file) = resolve(root, rel)?;
    let m = std::fs::metadata(&file).map_err(|e| e.to_string())?;
    if !m.is_file() {
        return Err("That isn't a file.".into());
    }
    let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let path = file.strip_prefix(&r).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    let mut v = FileView { kind: "binary", name, path, size: m.len(), mtime: mtime_ms(&m), text: None, data: None };
    let mut head = [0u8; 16];
    let n = {
        use std::io::Read;
        std::fs::File::open(&file).and_then(|mut f| f.read(&mut head)).map_err(|_| "That file can't be read.".to_string())?
    };
    if let Some(mime) = crate::attachments::sniff_image(&head[..n]) {
        if m.len() > MAX_IMAGE {
            v.kind = "too_big";
            return Ok(v);
        }
        let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
        v.kind = "image";
        v.data = Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)));
        return Ok(v);
    }
    if m.len() > MAX_TEXT {
        v.kind = "too_big";
        return Ok(v);
    }
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    if !bytes[..bytes.len().min(8192)].contains(&0)
        && let Ok(text) = String::from_utf8(bytes)
    {
        v.kind = "text";
        v.text = Some(text);
    }
    Ok(v)
}

// ---------------------------------------------------------------- git changes

#[derive(Serialize, Debug, PartialEq)]
pub struct Change {
    /// Path inside the project folder.
    pub path: String,
    /// "modified" | "added" | "deleted" | "renamed" | "untracked"
    pub status: &'static str,
    pub added: Option<u64>,
    pub removed: Option<u64>,
}

#[derive(Serialize, Debug)]
pub struct Changes {
    /// false = the folder isn't in a git repository.
    pub git: bool,
    pub files: Vec<Change>,
    pub truncated: bool,
}

fn git(dir: &Path, args: &[&str]) -> Result<(i32, Vec<u8>), String> {
    let bin = which::which_in("git", Some(crate::sessions::search_path()), std::env::temp_dir()).map_err(|_| "git isn't installed on the computer.".to_string())?;
    let mut cmd = std::process::Command::new(bin);
    cmd.current_dir(dir)
        .args(["-c", "core.quotepath=false", "-c", "color.ui=false", "-c", "diff.external=", "--no-pager"])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0") // never take the index lock the AI's own git may need
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let mut out = child.stdout.take().unwrap();
    // Read in a thread so a huge diff can't block the wait; stop after a limit.
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = vec![];
        let _ = (&mut out).take(MAX_DIFF as u64 * 4).read_to_end(&mut buf);
        buf
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("git took too long to answer.".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let buf = reader.join().unwrap_or_default();
    Ok((status.code().unwrap_or(-1), buf))
}

/// (the folder's path inside the repository ("" or "app/"), base commit) or None outside git.
fn repo(dir: &Path) -> Option<(String, &'static str)> {
    let (code, out) = git(dir, &["rev-parse", "--show-prefix"]).ok()?;
    if code != 0 {
        return None;
    }
    let prefix = String::from_utf8_lossy(&out).trim_end_matches(['\n', '\r']).to_string();
    let base = match git(dir, &["rev-parse", "--verify", "-q", "HEAD"]) {
        Ok((0, _)) => "HEAD",
        _ => EMPTY_TREE,
    };
    Some((prefix, base))
}

fn visible_path(p: &str) -> bool {
    p.split('/').all(|s| !s.is_empty() && !private_name(s))
}

pub fn changes(root: &str) -> Result<Changes, String> {
    let r = root_dir(root)?;
    let Some((prefix, base)) = repo(&r) else {
        return Ok(Changes { git: false, files: vec![], truncated: false });
    };
    let strip = |p: &str| p.strip_prefix(prefix.as_str()).map(String::from);
    let mut files: Vec<Change> = vec![];
    // Tracked changes against the last commit (staged or not), with line counts.
    let (_, out) = git(&r, &["diff", base, "--numstat", "-z", "-M", "--", "."])?;
    let fields: Vec<String> = String::from_utf8_lossy(&out).split('\0').map(String::from).collect();
    let mut i = 0;
    while i < fields.len() {
        let f = &fields[i];
        i += 1;
        if f.is_empty() {
            continue;
        }
        let mut cols = f.splitn(3, '\t');
        let (a, d, path) = (cols.next().unwrap_or(""), cols.next().unwrap_or(""), cols.next().unwrap_or(""));
        // A rename: "a\td\t" then the old and the new path as their own fields.
        let (path, renamed) = if path.is_empty() {
            i += 2;
            (fields.get(i - 1).cloned().unwrap_or_default(), true)
        } else {
            (path.to_string(), false)
        };
        files.push(Change { path, status: if renamed { "renamed" } else { "modified" }, added: a.parse().ok(), removed: d.parse().ok() });
    }
    // Which of them were added or deleted.
    let (_, out) = git(&r, &["diff", base, "--name-status", "-z", "--no-renames", "--", "."])?;
    let ns: Vec<String> = String::from_utf8_lossy(&out).split('\0').map(String::from).collect();
    for pair in ns.chunks(2) {
        if let [st, path] = pair {
            let status = match st.as_str() {
                "A" => "added",
                "D" => "deleted",
                _ => continue,
            };
            if let Some(c) = files.iter_mut().find(|c| &c.path == path && c.status == "modified") {
                c.status = status;
            }
        }
    }
    // New files git doesn't know yet (ignored ones stay out).
    let (_, out) = git(&r, &["ls-files", "--others", "--exclude-standard", "-z", "--full-name", "--", "."])?;
    for path in String::from_utf8_lossy(&out).split('\0').filter(|p| !p.is_empty()) {
        let lines = std::fs::read(r.join(path.strip_prefix(prefix.as_str()).unwrap_or(path)))
            .ok()
            .filter(|b| b.len() as u64 <= MAX_TEXT && !b.contains(&0))
            .map(|b| b.iter().filter(|&&c| c == b'\n').count() as u64 + u64::from(!b.is_empty() && !b.ends_with(b"\n")));
        files.push(Change { path: path.to_string(), status: "untracked", added: lines, removed: lines.map(|_| 0) });
    }
    let mut out: Vec<Change> = files
        .into_iter()
        .filter_map(|mut c| {
            c.path = strip(&c.path)?;
            visible_path(&c.path).then_some(c)
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    let truncated = out.len() > MAX_CHANGES;
    out.truncate(MAX_CHANGES);
    Ok(Changes { git: true, files: out, truncated })
}

/// The unified diff of one changed file (against the last commit), at most 1 MB.
pub fn diff(root: &str, rel: &str) -> Result<String, String> {
    let r = root_dir(root)?;
    let rel = parts(rel)?.join("/");
    if rel.is_empty() {
        return Err("Choose a file.".into());
    }
    let (_, base) = repo(&r).ok_or("This folder isn't a git project.")?;
    let (_, out) = git(&r, &["diff", base, "--no-color", "--no-ext-diff", "-M", "--", &rel])?;
    let mut text = String::from_utf8_lossy(&out).to_string();
    if text.trim().is_empty() {
        // Not tracked yet: everything in it is new.
        let real = std::fs::canonicalize(r.join(&rel)).map_err(|_| "That file isn't there any more.".to_string())?;
        if !real.starts_with(&r) {
            return Err("That file is outside the project folder.".into());
        }
        let (_, out) = git(&r, &["diff", "--no-index", "--no-color", "--no-ext-diff", "--", "/dev/null", &rel])?;
        text = String::from_utf8_lossy(&out).to_string();
    }
    if text.len() > MAX_DIFF {
        let mut cut = MAX_DIFF;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        text.push_str("\n… (the rest of this diff is too long for the phone)\n");
    }
    Ok(text)
}

// ---------------------------------------------------------------- visuals and designs

#[derive(Serialize, Debug, PartialEq)]
pub struct PreviewItem {
    /// Path inside the project ("visuals/sort.html", "designs/pricing.jsx").
    pub path: String,
    pub name: String,
    /// "visual" | "design"
    pub kind: &'static str,
    pub mtime: u64,
}

fn preview_kind(rel: &str) -> Option<(&'static str, &'static str)> {
    let (dir, file) = rel.split_once('/')?;
    if file.contains('/') || private_name(file) {
        return None;
    }
    let ext = file.rsplit_once('.')?.1.to_ascii_lowercase();
    match (dir, ext.as_str()) {
        ("visuals", "html" | "htm") => Some(("visual", "html")),
        ("designs", "html" | "htm") => Some(("design", "html")),
        ("designs", "jsx" | "tsx") => Some(("design", "react")),
        _ => None,
    }
}

/// The visuals and designs in the project, newest first (at most 100).
pub fn previews(root: &str) -> Result<Vec<PreviewItem>, String> {
    let r = root_dir(root)?;
    let mut out = vec![];
    for dir in ["visuals", "designs"] {
        let Ok(rd) = std::fs::read_dir(r.join(dir)) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let rel = format!("{dir}/{name}");
            let Some((kind, _)) = preview_kind(&rel) else { continue };
            let Ok(real) = std::fs::canonicalize(e.path()) else { continue };
            let Ok(m) = std::fs::metadata(&real) else { continue };
            if real.starts_with(&r) && m.is_file() {
                out.push(PreviewItem { path: rel, name, kind, mtime: mtime_ms(&m) });
            }
        }
    }
    out.sort_by_key(|p| std::cmp::Reverse(p.mtime));
    out.truncate(100);
    Ok(out)
}

#[derive(Serialize, Debug)]
pub struct Preview {
    /// "html" (a page) or "react" (a design component, rendered with Wren's design runtime).
    pub kind: &'static str,
    pub name: String,
    pub text: String,
}

pub fn preview(root: &str, rel: &str) -> Result<Preview, String> {
    let (_, kind) = preview_kind(rel.trim_matches('/')).ok_or("Only visuals and designs can be previewed.")?;
    let v = read(root, rel)?;
    match (v.kind, v.text) {
        ("text", Some(text)) => Ok(Preview { kind, name: v.name, text }),
        ("too_big", _) => Err("This page is too large to preview on the phone.".into()),
        _ => Err("This page can't be read.".into()),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).unwrap();
        let d = std::env::temp_dir().join(format!("wren-proj-{}", u64::from_le_bytes(b)));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::canonicalize(d).unwrap()
    }

    fn write(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn only_visible_files_inside_the_folder() {
        let d = tmp();
        let root = d.join("proj");
        write(&root.join("src/app.ts"), "export {}\n");
        write(&root.join(".env"), "SECRET=1");
        write(&root.join("server.pem"), "key");
        write(&root.join(".git/config"), "x");
        write(&d.join("outside.txt"), "nope");
        std::os::unix::fs::symlink(d.join("outside.txt"), root.join("link-out.txt")).unwrap();
        std::os::unix::fs::symlink(root.join("src/app.ts"), root.join("link-in.ts")).unwrap();
        let r = root.to_str().unwrap();

        let l = list(r, "").unwrap();
        let names: Vec<&str> = l.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["src", "link-in.ts"]);
        assert!(l.entries[0].dir);
        assert_eq!(list(r, "src").unwrap().entries[0].name, "app.ts");

        assert_eq!(read(r, "src/app.ts").unwrap().text.as_deref(), Some("export {}\n"));
        assert_eq!(read(r, "link-in.ts").unwrap().kind, "text");
        for bad in [".env", "server.pem", ".git/config", "../outside.txt", "link-out.txt", "/etc/passwd", "src/../../outside.txt"] {
            assert!(read(r, bad).is_err(), "{bad}");
        }
        assert!(list(r, "..").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn file_kinds() {
        let d = tmp();
        let r = d.to_str().unwrap();
        std::fs::write(d.join("logo.png"), b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
        std::fs::write(d.join("blob.bin"), [0u8, 1, 2, 3]).unwrap();
        std::fs::write(d.join("big.txt"), vec![b'a'; MAX_TEXT as usize + 1]).unwrap();
        let png = read(r, "logo.png").unwrap();
        assert_eq!(png.kind, "image");
        assert!(png.data.unwrap().starts_with("data:image/png;base64,"));
        assert_eq!(read(r, "blob.bin").unwrap().kind, "binary");
        assert_eq!(read(r, "big.txt").unwrap().kind, "too_big");
        std::fs::remove_dir_all(&d).unwrap();
    }

    fn sh(dir: &Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    #[test]
    fn git_changes_and_diffs() {
        let d = tmp();
        let r = d.to_str().unwrap();
        assert!(!changes(r).unwrap().git);
        sh(&d, &["init", "-q"]);
        // No commit yet: everything is untracked.
        write(&d.join("a.txt"), "one\n");
        let c = changes(r).unwrap();
        assert!(c.git);
        assert_eq!(c.files, [Change { path: "a.txt".into(), status: "untracked", added: Some(1), removed: Some(0) }]);
        write(&d.join("gone.txt"), "bye\n");
        write(&d.join("app/old.txt"), "same\nsame\nsame\n");
        sh(&d, &["add", "-A"]);
        sh(&d, &["commit", "-qm", "first"]);
        assert!(changes(r).unwrap().files.is_empty());

        write(&d.join("a.txt"), "one\ntwo\n");
        std::fs::remove_file(d.join("gone.txt")).unwrap();
        write(&d.join("new.md"), "# hi\n");
        write(&d.join(".env"), "SECRET=1\n");
        write(&d.join(".gitignore"), "build/\n");
        write(&d.join("build/out.js"), "x");
        sh(&d, &["mv", "app/old.txt", "app/new.txt"]);
        let c = changes(r).unwrap();
        let got: Vec<(&str, &str, Option<u64>, Option<u64>)> = c.files.iter().map(|f| (f.path.as_str(), f.status, f.added, f.removed)).collect();
        assert_eq!(
            got,
            [
                ("a.txt", "modified", Some(1), Some(0)),
                ("app/new.txt", "renamed", Some(0), Some(0)),
                ("gone.txt", "deleted", Some(0), Some(1)),
                ("new.md", "untracked", Some(1), Some(0)),
            ]
        );
        let dfa = diff(r, "a.txt").unwrap();
        assert!(dfa.contains("+two") && dfa.contains("--- a/a.txt"), "{dfa}");
        assert!(diff(r, "new.md").unwrap().contains("+# hi"));
        assert!(diff(r, "gone.txt").unwrap().contains("-bye"));
        assert!(diff(r, ".env").is_err());
        assert!(diff(r, "../x").is_err());

        // A sub-folder of the repository: paths are relative to it.
        let c = changes(d.join("app").to_str().unwrap()).unwrap();
        assert_eq!(c.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["new.txt"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn visuals_and_designs() {
        let d = tmp();
        let r = d.to_str().unwrap();
        write(&d.join("visuals/sort.html"), "<h1>sort</h1>");
        std::thread::sleep(Duration::from_millis(20));
        write(&d.join("designs/pricing.jsx"), "export default function App(){return null}");
        write(&d.join("designs/versions/pricing/v1.jsx"), "old");
        write(&d.join("designs/notes.md"), "x");
        write(&d.join("visuals/.draft.html"), "x");
        let p = previews(r).unwrap();
        assert_eq!(p.iter().map(|x| (x.path.as_str(), x.kind)).collect::<Vec<_>>(), [("designs/pricing.jsx", "design"), ("visuals/sort.html", "visual")]);
        let v = preview(r, "designs/pricing.jsx").unwrap();
        assert_eq!((v.kind, v.name.as_str()), ("react", "pricing.jsx"));
        assert_eq!(preview(r, "visuals/sort.html").unwrap().kind, "html");
        assert!(preview(r, "designs/notes.md").is_err());
        assert!(preview(r, "designs/versions/pricing/v1.jsx").is_err());
        assert!(preview(r, "src/x.html").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}

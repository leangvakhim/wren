//! What each answer changed in the project: a snapshot of the folder before the
//! message is sent, another one when the task ends, and the lines in between.
//!
//! Snapshots are git trees in a private git folder inside Wren's data folder
//! (`snapshots/`, emptied when Wren starts). The project's own `.git` is only
//! read (its index for speed, its objects so nothing is copied twice), never
//! written. Works for every AI and also for files changed by commands.
//! Folders without git work too when they are small enough.
//!
//! Undo / redo don't use the snapshots: they look for the changed lines in the
//! file as it is now, so your own later edits in the same file stay.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Files above this size are left out.
const MAX_FILE: u64 = 5 * 1024 * 1024;
/// More changed or new files than this in the folder: no snapshot.
const MAX_LIST: usize = 50_000;
/// A folder without git: at most this many files and bytes (files that are
/// left out anyway don't count as bytes).
const MAX_PLAIN_FILES: usize = 50_000;
const MAX_PLAIN_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// What one answer's block shows (it's saved with the chat).
const MAX_FILES: usize = 200;
const MAX_FILE_LINES: usize = 1_500;
const MAX_FILE_TEXT: usize = 100_000;
const MAX_TOTAL_TEXT: usize = 400_000;
const MAX_PATCH: u64 = 16 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);
/// Reading every file of a large folder for the first time.
const TIMEOUT_READ: Duration = Duration::from_secs(180);

/// Never in a snapshot (when untracked): secrets and downloaded packages.
const SKIP: &[&str] = &[".DS_Store", ".env", ".env.*", "*.pem", "*.key", "node_modules/", ".venv/", "__pycache__/"];
/// Without git there is no .gitignore to say what is build output.
const SKIP_PLAIN: &[&str] = &["target/", "venv/", "dist/", "build/", ".next/", ".svelte-kit/", ".gradle/", "Pods/", "DerivedData/", "vendor/"];

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    /// First line in the old / new file (1-based).
    pub old: u32,
    pub new: u32,
    /// The function or section git found above the lines.
    #[serde(default, rename = "where")]
    pub place: String,
    /// " same", "-removed", "+added".
    pub lines: Vec<String>,
    /// The old / new file has no line break at its end (and the hunk reaches it).
    #[serde(default)]
    pub no_eol_old: bool,
    #[serde(default)]
    pub no_eol_new: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    /// Path inside `root`, with `/`.
    pub path: String,
    /// "M" changed, "A" new, "D" deleted.
    pub kind: String,
    /// Not text: no lines to show.
    #[serde(default)]
    pub binary: bool,
    /// Too many lines to show here.
    #[serde(default)]
    pub big: bool,
    #[serde(default)]
    pub add: usize,
    #[serde(default)]
    pub del: usize,
    pub hunks: Vec<Hunk>,
}

#[derive(Serialize, Debug, Default)]
pub struct ChangeSet {
    pub files: Vec<FileChange>,
    /// Changed files that aren't in `files`.
    pub more: usize,
}

#[derive(Serialize, Debug, Clone)]
pub struct Snap {
    pub root: String,
    pub tree: String,
}

/// Why a folder can't be tracked. The chat says so under the answer
/// (`untrackedText` in changes.ts): a missing block must never be silent.
#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    /// git isn't installed.
    Git,
    /// The folder isn't there (any more).
    Gone,
    /// The home folder, or the whole disk.
    Home,
    /// A folder without git above the limits.
    Large,
    /// A repository with too many new or changed files.
    Many,
    /// git couldn't read the folder.
    Failed,
}

/// The answer to `changes_begin`: a snapshot, or why there is none.
#[derive(Serialize, Debug, Default)]
pub struct Begin {
    pub snap: Option<Snap>,
    pub why: Option<Why>,
}

impl From<Result<Snap, Why>> for Begin {
    fn from(r: Result<Snap, Why>) -> Self {
        match r {
            Ok(s) => Self { snap: Some(s), why: None },
            Err(w) => Self { snap: None, why: Some(w) },
        }
    }
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Failed {
    pub path: String,
    pub why: String,
}

/// The private git folders (one per project).
pub struct Snapshots {
    dir: PathBuf,
}

struct Repo {
    objects: PathBuf,
    index: PathBuf,
    exclude: PathBuf,
}

static COUNT: AtomicU64 = AtomicU64::new(0);

/// git, or None. On a Mac without the command line tools, /usr/bin/git only
/// opens an "install the tools" window, so it's not used then.
fn git_bin() -> Option<PathBuf> {
    static BIN: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    BIN.get_or_init(|| {
        let bin = which::which_in("git", Some(crate::sessions::search_path()), std::env::temp_dir()).ok()?;
        #[cfg(target_os = "macos")]
        if bin == Path::new("/usr/bin/git") {
            let tools = std::process::Command::new("/usr/bin/xcode-select").arg("-p").stdout(Stdio::null()).stderr(Stdio::null()).status();
            if !tools.is_ok_and(|s| s.success()) {
                return None;
            }
        }
        Some(bin)
    })
    .clone()
}

/// Run git in `dir`; Some(output) when it worked.
fn git(dir: &Path, env: &[(&str, &Path)], args: &[&str], input: Option<Vec<u8>>) -> Option<Vec<u8>> {
    git_within(TIMEOUT, dir, env, args, input)
}

fn git_within(limit: Duration, dir: &Path, env: &[(&str, &Path)], args: &[&str], input: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let mut cmd = std::process::Command::new(git_bin()?);
    cmd.current_dir(dir)
        .args(["-c", "core.quotepath=false", "-c", "core.fsmonitor=false", "-c", "core.safecrlf=false", "--no-pager"])
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    if let Some(bytes) = input {
        let mut stdin = child.stdin.take()?;
        std::thread::spawn(move || stdin.write_all(&bytes));
    }
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = vec![];
        let _ = (&mut out).take(MAX_PATCH).read_to_end(&mut buf);
        // Let git finish writing what is above the limit.
        let _ = std::io::copy(&mut out, &mut std::io::sink());
        buf
    });
    let deadline = Instant::now() + limit;
    let status = loop {
        if let Some(s) = child.try_wait().ok()? {
            break s;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let buf = reader.join().ok()?;
    status.success().then_some(buf)
}

fn text(out: Vec<u8>) -> String {
    String::from_utf8_lossy(&out).trim_end_matches(['\n', '\r']).to_string()
}

/// The repository `cwd` is in: its top folder and where git keeps things.
fn repo_of(cwd: &Path) -> Option<(PathBuf, Repo)> {
    let out = text(git(cwd, &[], &["rev-parse", "--show-toplevel", "--git-path", "objects", "--git-path", "index", "--git-path", "info/exclude"], None)?);
    let mut lines = out.lines();
    let root = PathBuf::from(lines.next()?);
    let mut at = || lines.next().map(|l| cwd.join(l));
    Some((root, Repo { objects: at()?, index: at()?, exclude: at()? }))
}

/// A folder without git: small enough to look at before every message?
fn small_enough(root: &Path, max_files: usize, max_bytes: u64) -> bool {
    let skip = |name: &str| name == ".git" || SKIP.iter().chain(SKIP_PLAIN).any(|s| s.strip_suffix('/') == Some(name));
    let (mut files, mut bytes) = (0usize, 0u64);
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                if !skip(&e.file_name().to_string_lossy()) {
                    todo.push(e.path());
                }
                continue;
            }
            files += 1;
            // Large data files are never in a snapshot, so they cost nothing.
            bytes += e.metadata().map(|m| m.len()).ok().filter(|n| *n <= MAX_FILE).unwrap_or(0);
            if files > max_files || bytes > max_bytes || todo.len() > max_files {
                return false;
            }
        }
    }
    true
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).and_then(|h| std::fs::canonicalize(h).ok())
}

impl Snapshots {
    /// Old snapshots are only needed while their task runs: start empty.
    pub fn new(data: &Path) -> Self {
        let dir = data.join("snapshots");
        if dir.is_dir() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        Self { dir }
    }

    /// The folder as it is now, or why it can't be tracked.
    pub fn take(&self, cwd: &str) -> Result<Snap, Why> {
        let cwd = std::fs::canonicalize(cwd).ok().filter(|p| p.is_dir()).ok_or(Why::Gone)?;
        if git_bin().is_none() {
            return Err(Why::Git);
        }
        let (root, repo) = match repo_of(&cwd) {
            Some((root, repo)) => (std::fs::canonicalize(root).map_err(|_| Why::Failed)?, Some(repo)),
            None => (cwd, None),
        };
        if home().is_some_and(|h| h == root) || root.parent().is_none() {
            return Err(Why::Home);
        }
        if repo.is_none() && !small_enough(&root, MAX_PLAIN_FILES, MAX_PLAIN_BYTES) {
            return Err(Why::Large);
        }
        let tree = self.tree(&root, repo.as_ref())?;
        Ok(Snap { root: root.to_string_lossy().to_string(), tree })
    }

    fn shadow(&self, root: &Path) -> PathBuf {
        let mut h = DefaultHasher::new();
        root.hash(&mut h);
        self.dir.join(format!("{:016x}.git", h.finish()))
    }

    fn prepare(&self, root: &Path, repo: Option<&Repo>) -> Option<PathBuf> {
        let dir = self.shadow(root);
        if !dir.join("HEAD").is_file() {
            std::fs::create_dir_all(&self.dir).ok()?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700));
            }
            git(&self.dir, &[], &["init", "-q", "--bare", &dir.to_string_lossy()], None)?;
            git(&self.dir, &[("GIT_DIR", &dir)], &["config", "core.bare", "false"], None)?;
        }
        let mut skip: Vec<String> = SKIP.iter().map(|s| s.to_string()).collect();
        if let Some(r) = repo {
            std::fs::create_dir_all(dir.join("objects/info")).ok()?;
            std::fs::write(dir.join("objects/info/alternates"), format!("{}\n", r.objects.to_string_lossy())).ok()?;
            skip.extend(std::fs::read_to_string(&r.exclude).unwrap_or_default().lines().map(String::from));
        } else {
            skip.extend(SKIP_PLAIN.iter().map(|s| s.to_string()));
        }
        std::fs::create_dir_all(dir.join("info")).ok()?;
        std::fs::write(dir.join("info/exclude"), skip.join("\n") + "\n").ok()?;
        Some(dir)
    }

    fn tree(&self, root: &Path, repo: Option<&Repo>) -> Result<String, Why> {
        let dir = self.prepare(root, repo).ok_or(Why::Failed)?;
        // Its own index file each time: two panes may work in one folder.
        let index = dir.join(format!("index-{}", COUNT.fetch_add(1, Ordering::Relaxed)));
        let base = repo.map(|r| r.index.clone()).unwrap_or_else(|| dir.join("base"));
        if base.is_file() {
            std::fs::copy(&base, &index).map_err(|_| Why::Failed)?;
        }
        let env: [(&str, &Path); 3] = [("GIT_DIR", &dir), ("GIT_WORK_TREE", root), ("GIT_INDEX_FILE", &index)];
        let tree = write_tree(root, &env).or_else(|_| {
            // A merge with conflicts, or an index Wren can't use alone: start from the last commit.
            let _ = std::fs::remove_file(&index);
            if repo.is_some()
                && let Some(head) = git(root, &[], &["rev-parse", "--verify", "-q", "HEAD^{tree}"], None)
            {
                git(root, &env, &["read-tree", &text(head)], None).ok_or(Why::Failed)?;
            }
            write_tree(root, &env)
        });
        if tree.is_ok() && repo.is_none() {
            let _ = std::fs::rename(&index, dir.join("base"));
        }
        let _ = std::fs::remove_file(&index);
        tree
    }

    /// Everything that changed in `snap.root` since `snap`.
    pub fn since(&self, snap: &Snap) -> Option<ChangeSet> {
        let root = PathBuf::from(&snap.root);
        let repo = repo_of(&root).map(|(_, r)| r);
        let now = self.tree(&root, repo.as_ref()).ok()?;
        if now == snap.tree {
            return Some(ChangeSet::default());
        }
        let dir = self.shadow(&root);
        let env: [(&str, &Path); 1] = [("GIT_DIR", &dir)];
        let names = git(&root, &env, &["diff-tree", "-r", "-z", "--no-renames", "--name-status", &snap.tree, &now], None)?;
        let patch = git(
            &root,
            &env,
            &["diff-tree", "-r", "-p", "-U3", "--no-renames", "--no-color", "--no-ext-diff", "--no-textconv", &snap.tree, &now],
            None,
        )?;
        Some(parse(&names, &String::from_utf8_lossy(&patch)))
    }
}

/// Bring the index up to date with the folder and write it as a tree.
fn write_tree(root: &Path, env: &[(&str, &Path)]) -> Result<String, Why> {
    // -m: changed or deleted, -o: new (not ignored)
    let list = git(root, env, &["ls-files", "-z", "-m", "-o", "--exclude-standard"], None).ok_or(Why::Failed)?;
    let mut paths: Vec<&[u8]> = list.split(|b| *b == 0).filter(|p| !p.is_empty() && !p.ends_with(b"/")).collect();
    paths.sort_unstable();
    paths.dedup();
    if paths.len() > MAX_LIST {
        return Err(Why::Many);
    }
    let mut input = vec![];
    for p in paths {
        let file = root.join(String::from_utf8_lossy(p).as_ref());
        if std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file() && m.len() > MAX_FILE) {
            continue;
        }
        input.extend_from_slice(p);
        input.push(0);
    }
    if !input.is_empty() {
        git_within(TIMEOUT_READ, root, env, &["update-index", "-z", "--add", "--remove", "--replace", "--stdin"], Some(input)).ok_or(Why::Failed)?;
    }
    git(root, env, &["write-tree"], None).map(text).filter(|t| !t.is_empty()).ok_or(Why::Failed)
}

/// Folders where Wren itself keeps copies.
fn wrens_own(path: &str) -> bool {
    ["designs/versions/", "images/versions/", "images/export/", ".wren/memory/backup/"].iter().any(|d| path.starts_with(d) || path.contains(&format!("/{d}")))
}

/// `names` = `--name-status -z`, `patch` = the same files in the same order.
fn parse(names: &[u8], patch: &str) -> ChangeSet {
    let mut fields = names.split(|b| *b == 0).filter(|f| !f.is_empty()).map(|f| String::from_utf8_lossy(f).to_string());
    let mut sections: Vec<Vec<&str>> = vec![];
    for line in patch.split('\n') {
        if line.starts_with("diff --git ") {
            sections.push(vec![]);
        } else if let Some(s) = sections.last_mut() {
            s.push(line);
        }
    }
    let mut out = ChangeSet::default();
    let mut total = 0;
    let mut sections = sections.into_iter();
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        let section = sections.next();
        if wrens_own(&path) {
            continue;
        }
        if out.files.len() >= MAX_FILES {
            out.more += 1;
            continue;
        }
        let kind = if status.starts_with('A') { "A" } else if status.starts_with('D') { "D" } else { "M" };
        let mut f = FileChange { path, kind: kind.into(), binary: false, big: section.is_none(), add: 0, del: 0, hunks: vec![] };
        read_section(&mut f, section.as_deref().unwrap_or_default());
        let lines: usize = f.hunks.iter().map(|h| h.lines.len()).sum();
        let size: usize = f.hunks.iter().flat_map(|h| &h.lines).map(|l| l.len() + 4).sum();
        if lines > MAX_FILE_LINES || size > MAX_FILE_TEXT || total + size > MAX_TOTAL_TEXT {
            f.big = true;
            f.hunks.clear();
        } else {
            total += size;
        }
        out.files.push(f);
    }
    out
}

fn read_section(f: &mut FileChange, lines: &[&str]) {
    for l in lines {
        if let Some(h) = l.strip_prefix("@@ ") {
            let (nums, place) = h.split_once(" @@").unwrap_or((h, ""));
            let start = |s: Option<&str>| s.and_then(|s| s[1..].split(',').next()?.parse().ok()).unwrap_or(0);
            let mut n = nums.split(' ');
            let old = start(n.next());
            let new = start(n.next());
            f.hunks.push(Hunk { old, new, place: place.trim().chars().take(80).collect(), lines: vec![], no_eol_old: false, no_eol_new: false });
            continue;
        }
        let Some(h) = f.hunks.last_mut() else {
            // A picture, or a submodule (its "lines" are commit ids).
            if l.starts_with("Binary files ") || l.starts_with("index ") && l.ends_with(" 160000") {
                f.binary = true;
            }
            continue;
        };
        match l.as_bytes().first() {
            Some(b'+') => f.add += 1,
            Some(b'-') => f.del += 1,
            Some(b' ') => {}
            Some(b'\\') => {
                let last = h.lines.last().and_then(|x| x.chars().next());
                h.no_eol_old |= last != Some('+');
                h.no_eol_new |= last != Some('-');
                continue;
            }
            _ => continue,
        }
        h.lines.push(l.strip_suffix('\r').unwrap_or(l).to_string());
    }
    if f.binary {
        f.hunks.clear();
        (f.add, f.del) = (0, 0);
    }
}

// ---------------------------------------------------------------- undo / redo

/// `path` inside `root`; the file itself may be missing, but nothing on the
/// way may lead out of the folder.
fn inside(root: &str, path: &str) -> Result<PathBuf, String> {
    let root = std::fs::canonicalize(root).map_err(|_| "The project folder isn't there any more.".to_string())?;
    let rel = Path::new(path);
    if path.is_empty() || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err("That isn't a file inside the project.".into());
    }
    let full = root.join(rel);
    let mut known = full.as_path();
    while std::fs::symlink_metadata(known).is_err() {
        known = known.parent().ok_or("That isn't a file inside the project.")?;
    }
    let real = std::fs::canonicalize(known).map_err(|e| e.to_string())?;
    if !real.starts_with(&root) {
        return Err("That file is outside the project folder.".into());
    }
    Ok(full)
}

fn side(h: &Hunk, new: bool) -> Vec<&str> {
    h.lines.iter().filter(|l| l.starts_with(' ') || l.starts_with(if new { '+' } else { '-' })).map(|l| &l[1..]).collect()
}

const MOVED_ON: &str = "these lines changed again after this answer";

/// Where `from` is in `lines`: the match nearest to `near`. With the lines
/// around the change first, then with fewer of them (only if it's the one match).
fn find(lines: &[String], h: &Hunk, undo: bool, near: usize) -> Option<(usize, Vec<String>, Vec<String>)> {
    let lead = h.lines.iter().take_while(|l| l.starts_with(' ')).count();
    let tail = h.lines.iter().rev().take_while(|l| l.starts_with(' ')).count();
    let own = |v: Vec<&str>| v.into_iter().map(String::from).collect::<Vec<_>>();
    let (from, to) = (own(side(h, undo)), own(side(h, !undo)));
    if from.is_empty() {
        return lines.is_empty().then_some((0, from, to));
    }
    for cut in 0..=lead.max(tail) {
        let (a, b) = (cut.min(lead), cut.min(tail));
        if a + b >= from.len() {
            return None;
        }
        let (f, t) = (&from[a..from.len() - b], &to[a..to.len() - b]);
        let at: Vec<usize> = (0..(lines.len() + 1).saturating_sub(f.len())).filter(|i| lines[*i..*i + f.len()] == *f).collect();
        let hit = if cut == 0 { at.into_iter().min_by_key(|i| i.abs_diff(near)) } else { (at.len() == 1).then(|| at[0]) };
        if let Some(i) = hit {
            return Some((i, f.to_vec(), t.to_vec()));
        }
    }
    None
}

enum Todo {
    Write(PathBuf, String),
    Remove(PathBuf),
}

fn plan(root: &str, f: &FileChange, undo: bool) -> Result<Todo, String> {
    if f.binary || f.big || f.hunks.is_empty() {
        return Err("Wren has no saved lines for this file".into());
    }
    let path = inside(root, &f.path)?;
    let now = match std::fs::read(&path) {
        Ok(b) => Some(String::from_utf8(b).map_err(|_| "it isn't a text file")?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    // A file that appears or disappears as a whole.
    let (whole, new) = (f.kind != "M", f.kind == "A");
    if whole {
        let h = &f.hunks[0];
        let mut full = side(h, new).join("\n");
        if !(if new { h.no_eol_new } else { h.no_eol_old }) {
            full.push('\n');
        }
        // Undoing a new file (or redoing a deletion) removes it.
        if new == undo {
            return match now {
                Some(n) if n.replace("\r\n", "\n") == full => Ok(Todo::Remove(path)),
                Some(_) => Err("the file changed after this answer, so Wren didn't delete it".into()),
                None => Err("the file isn't there any more".into()),
            };
        }
        return if now.is_some() { Err("a file with this name is there again".into()) } else { Ok(Todo::Write(path, full)) };
    }
    let now = now.ok_or("the file isn't there any more")?;
    let eol = if now.contains("\r\n") { "\r\n" } else { "\n" };
    let mut end = now.ends_with('\n');
    let mut lines: Vec<String> = now.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_string()).collect();
    if end || now.is_empty() {
        lines.pop();
    }
    let mut hunks: Vec<&Hunk> = f.hunks.iter().collect();
    hunks.sort_by_key(|h| std::cmp::Reverse(h.new));
    for h in hunks {
        let near = (if undo { h.new } else { h.old }).saturating_sub(1) as usize;
        let (at, from, to) = find(&lines, h, undo, near).ok_or(MOVED_ON)?;
        let last = at + from.len() == lines.len();
        lines.splice(at..at + from.len(), to);
        if last && (h.no_eol_old || h.no_eol_new) {
            end = !(if undo { h.no_eol_old } else { h.no_eol_new });
        } else if near == 0 && now.is_empty() {
            end = true;
        }
    }
    let mut out = lines.join(eol);
    if end && !lines.is_empty() {
        out.push_str(eol);
    }
    Ok(Todo::Write(path, out))
}

/// Undo (or redo) these lines. Each file changes completely or not at all;
/// the ones that can't are returned with the reason.
pub fn apply(root: &str, files: &[FileChange], undo: bool) -> Vec<Failed> {
    let mut failed = vec![];
    for f in files {
        let done = plan(root, f, undo).and_then(|t| {
            match t {
                Todo::Write(p, s) => {
                    if let Some(d) = p.parent() {
                        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                    }
                    std::fs::write(p, s)
                }
                Todo::Remove(p) => std::fs::remove_file(p),
            }
            .map_err(|e| e.to_string())
        });
        if let Err(why) = done {
            failed.push(Failed { path: f.path.clone(), why });
        }
    }
    failed
}

// ---------------------------------------------------------------- open in an editor

/// (setting, command, the command inside the Mac app, "-g" before file:line)
const EDITORS: &[(&str, &str, &str, bool)] = &[
    ("vscode", "code", "Visual Studio Code.app/Contents/Resources/app/bin/code", true),
    ("cursor", "cursor", "Cursor.app/Contents/Resources/app/bin/cursor", true),
    ("windsurf", "windsurf", "Windsurf.app/Contents/Resources/app/bin/windsurf", true),
    ("zed", "zed", "Zed.app/Contents/MacOS/cli", false),
    ("sublime", "subl", "Sublime Text.app/Contents/SharedSupport/bin/subl", false),
];

fn editor_bin(command: &str, in_app: &str) -> Option<PathBuf> {
    if let Ok(p) = which::which_in(command, Some(crate::sessions::search_path()), std::env::temp_dir()) {
        return Some(p);
    }
    if !cfg!(target_os = "macos") {
        return None;
    }
    [Some(PathBuf::from("/Applications")), home().map(|h| h.join("Applications"))].into_iter().flatten().map(|d| d.join(in_app)).find(|p| p.is_file())
}

/// Open a file of the project at a line. `editor`: a name from EDITORS,
/// "system" (the computer's text editor), or anything else = the first one found.
pub fn open_in_editor(root: &str, path: &str, line: u32, editor: &str) -> Result<(), String> {
    let file = inside(root, path)?;
    if !file.is_file() {
        return Err("That file isn't there any more.".into());
    }
    let named = EDITORS.iter().any(|e| e.0 == editor);
    if editor != "system" {
        for (_, command, in_app, goto) in EDITORS.iter().filter(|e| !named || e.0 == editor) {
            let Some(bin) = editor_bin(command, in_app) else { continue };
            let mut cmd = std::process::Command::new(bin);
            if *goto {
                cmd.arg("-g");
            }
            cmd.arg(format!("{}:{}", file.to_string_lossy(), line.max(1))).env("PATH", crate::sessions::search_path());
            return start(cmd);
        }
        if named {
            return Err("Wren couldn't find that editor. Choose another one in Settings → General.".into());
        }
    }
    #[cfg(target_os = "macos")]
    let cmd = {
        let mut c = std::process::Command::new("open");
        c.arg("-t").arg(&file);
        c
    };
    #[cfg(target_os = "linux")]
    let cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(&file);
        c
    };
    #[cfg(windows)]
    let cmd = {
        let mut c = std::process::Command::new("notepad");
        c.arg(&file);
        c
    };
    start(cmd)
}

fn start(mut cmd: std::process::Command) -> Result<(), String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| format!("Couldn't open the editor: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("wren-changes-{name}-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
            std::fs::create_dir_all(d.join("project")).unwrap();
            Self(std::fs::canonicalize(d).unwrap())
        }
        fn project(&self) -> PathBuf {
            self.0.join("project")
        }
        fn write(&self, p: &str, s: &str) {
            let f = self.project().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        }
        fn read(&self, p: &str) -> String {
            std::fs::read_to_string(self.project().join(p)).unwrap()
        }
        fn git(&self, args: &[&str]) {
            let ok = std::process::Command::new("git")
                .current_dir(self.project())
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .unwrap();
            assert!(ok.status.success(), "{args:?} {ok:?}");
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const TEN: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n20\n";

    /// Changes + undo + redo; the project's own git isn't touched.
    fn round_trip(t: &Tmp) {
        let s = Snapshots::new(&t.0);
        let root = t.project().to_string_lossy().to_string();
        let snap = s.take(&root).unwrap();
        assert!(s.since(&snap).unwrap().files.is_empty());
        t.write("a.txt", &TEN.replace("\n3\n", "\nthree\n").replace("\n18\n", "\n18\n18b\n"));
        t.write("new/file ü.txt", "hello\nthere");
        std::fs::remove_file(t.project().join("gone.txt")).unwrap();
        t.write("pic.bin", "\0\x01changed");
        t.write(".env", "SECRET=1\n");
        t.write("designs/versions/x/v1.html", "copy\n");
        let c = s.since(&snap).unwrap();
        let by = |p: &str| c.files.iter().find(|f| f.path == p).unwrap_or_else(|| panic!("{p}: {c:?}")).clone();
        assert_eq!(c.files.len(), 4, "{c:?}");
        let a = by("a.txt");
        assert_eq!((a.kind.as_str(), a.add, a.del, a.hunks.len()), ("M", 2, 1, 2));
        assert_eq!((a.hunks[0].old, a.hunks[0].new), (1, 1));
        assert!(by("pic.bin").binary);
        let n = by("new/file ü.txt");
        assert!(n.kind == "A" && n.hunks[0].no_eol_new, "{n:?}");
        assert_eq!(by("gone.txt").kind, "D");

        // One change only, with your own later edit in between.
        t.write("a.txt", &t.read("a.txt").replace("\n10\n", "\nmine\n"));
        let first = FileChange { hunks: vec![a.hunks[0].clone()], ..a.clone() };
        assert_eq!(apply(&root, std::slice::from_ref(&first), true), vec![]);
        assert_eq!(t.read("a.txt"), TEN.replace("\n10\n", "\nmine\n").replace("\n18\n", "\n18\n18b\n"));
        // Undoing it again finds nothing to undo; redo brings it back.
        assert_eq!(apply(&root, std::slice::from_ref(&first), true)[0].why, MOVED_ON);
        assert_eq!(apply(&root, &[first], false), vec![]);
        // Whole answer.
        assert_eq!(apply(&root, &[a.clone(), n.clone(), by("gone.txt")], true), vec![]);
        assert_eq!(t.read("a.txt"), TEN.replace("\n10\n", "\nmine\n"));
        assert!(!t.project().join("new/file ü.txt").exists());
        assert_eq!(t.read("gone.txt"), "bye\n");
        assert_eq!(apply(&root, &[a, n.clone(), by("gone.txt")], false), vec![]);
        assert_eq!(t.read("new/file ü.txt"), "hello\nthere");
        assert!(!t.project().join("gone.txt").exists());
        // A new file you edited isn't deleted.
        t.write("new/file ü.txt", "hello\nyou");
        assert_eq!(apply(&root, &[n], true).len(), 1);
        assert_eq!(t.read("new/file ü.txt"), "hello\nyou");
    }

    #[test]
    fn changes_in_a_repository() {
        let t = Tmp::new("git");
        t.git(&["init", "-q"]);
        t.write("a.txt", TEN);
        t.write("gone.txt", "bye\n");
        t.write("pic.bin", "\0\x01");
        t.write(".gitignore", "ignored/\n");
        t.git(&["add", "."]);
        t.git(&["commit", "-qm", "one"]);
        // Work from before the message isn't part of the answer.
        t.write("before.txt", "already here\n");
        t.write("ignored/x", "no\n");
        let own = |t: &Tmp| std::process::Command::new("git").current_dir(t.project()).args(["count-objects"]).output().unwrap().stdout;
        let index = std::fs::read(t.project().join(".git/index")).unwrap();
        let objects = own(&t);
        round_trip(&t);
        assert_eq!(own(&t), objects, "nothing is written to the project's .git");
        assert_eq!(std::fs::read(t.project().join(".git/index")).unwrap(), index);
    }

    #[test]
    fn changes_without_git() {
        let t = Tmp::new("plain");
        t.write("a.txt", TEN);
        t.write("gone.txt", "bye\n");
        t.write("pic.bin", "\0\x01");
        t.write("node_modules/x/y.js", "no\n");
        round_trip(&t);
    }

    #[test]
    fn every_missing_snapshot_has_a_reason() {
        let t = Tmp::new("why");
        let s = Snapshots::new(&t.0);
        assert_eq!(s.take(&t.0.join("not there").to_string_lossy()).unwrap_err(), Why::Gone);
        if let Some(h) = home() {
            assert_eq!(s.take(&h.to_string_lossy()).unwrap_err(), Why::Home);
        }
        let begin = |r| serde_json::to_string(&Begin::from(r)).unwrap();
        assert_eq!(begin(Err(Why::Large)), r#"{"snap":null,"why":"large"}"#);
        assert_eq!(begin(Ok(Snap { root: "/p".into(), tree: "a".into() })), r#"{"snap":{"root":"/p","tree":"a"},"why":null}"#);
    }

    /// The bug of 0.4.1: big data files, which are never in a snapshot, used
    /// up the size limit of a folder without git, and its block disappeared.
    #[test]
    fn big_data_files_dont_stop_tracking() {
        let t = Tmp::new("data");
        t.write("a.py", TEN);
        for i in 0..30 {
            // Sparse files: 30 x 6 MB without using the disk.
            std::fs::File::create(t.project().join(format!("data{i}.bin"))).unwrap().set_len(MAX_FILE + 1024 * 1024).unwrap();
        }
        assert!(small_enough(&t.project(), 31, 1000), "only a.py counts");
        assert!(!small_enough(&t.project(), 30, 1000), "too many files");
        assert!(!small_enough(&t.project(), 31, 10), "too many bytes");
        let s = Snapshots::new(&t.0);
        let snap = s.take(&t.project().to_string_lossy()).unwrap();
        t.write("notes.md", "# new\n");
        let c = s.since(&snap).unwrap();
        assert_eq!(c.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["notes.md"]);
    }

    /// Can Wren track a real folder, and how fast? (Only reads it.)
    /// `WREN_TRACK_DIR=<folder> cargo test track_a_folder -- --nocapture`
    #[test]
    fn track_a_folder() {
        let Ok(dir) = std::env::var("WREN_TRACK_DIR") else { return };
        let t = Tmp::new("real");
        let s = Snapshots::new(&t.0);
        for round in ["first", "again"] {
            let start = Instant::now();
            let r = s.take(&dir);
            println!("{round}: {:?} in {:?}", r.as_ref().map(|s| &s.tree), start.elapsed());
            let changed = r.ok().and_then(|snap| s.since(&snap)).map(|c| c.files.len() + c.more);
            println!("  changed meanwhile: {changed:?}");
        }
    }

    #[test]
    fn windows_line_ends_stay() {
        let t = Tmp::new("crlf");
        let crlf = TEN.replace('\n', "\r\n");
        t.write("a.txt", &crlf);
        let s = Snapshots::new(&t.0);
        let root = t.project().to_string_lossy().to_string();
        let snap = s.take(&root).unwrap();
        t.write("a.txt", &crlf.replace("\r\n5\r\n", "\r\nfive\r\n"));
        let c = s.since(&snap).unwrap();
        assert_eq!(apply(&root, &c.files, true), vec![]);
        assert_eq!(t.read("a.txt"), crlf);
    }

    #[test]
    fn only_files_inside_the_project() {
        let t = Tmp::new("inside");
        let root = t.project().to_string_lossy().to_string();
        std::fs::write(t.0.join("secret"), "x\n").unwrap();
        let f = |p: &str| FileChange {
            path: p.into(),
            kind: "A".into(),
            binary: false,
            big: false,
            add: 1,
            del: 0,
            hunks: vec![Hunk { old: 0, new: 1, place: String::new(), lines: vec!["+x".into()], no_eol_old: false, no_eol_new: false }],
        };
        assert_eq!(apply(&root, &[f("../secret"), f("/etc/hosts"), f("")], true).len(), 3);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&t.0, t.project().join("out")).unwrap();
            assert_eq!(apply(&root, &[f("out/secret")], true).len(), 1);
        }
        assert!(t.0.join("secret").exists());
        assert!(open_in_editor(&root, "../secret", 1, "auto").is_err());
    }
}

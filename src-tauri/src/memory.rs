//! Lean project memory (Settings -> "Lean project memory", on by default):
//! the project's notes live in small topic files under `.wren/memory/`, with
//! CLAUDE.md and AGENTS.md as short pointers, so an AI reads only what a task
//! needs. Wren makes the starter files in a project that has no memory yet;
//! for a project with one big CLAUDE.md / AGENTS.md (or large test files) the
//! pane offers "Split" once, and the AI does the split in a normal turn after
//! Wren keeps a backup here.

use std::path::{Path, PathBuf};

use serde::Serialize;

pub const DIR: &str = ".wren/memory";
/// The memory files the CLIs read at the top of a project.
const MEMORY_FILES: [&str; 3] = ["CLAUDE.md", "AGENTS.md", "GEMINI.md"];
/// A test file longer than this is offered for splitting.
pub const BIG_TEST_LINES: usize = 400;
/// Folders never searched for tests (plus every hidden folder).
const SKIP_DIRS: [&str; 14] = [
    "node_modules", "target", "dist", "build", "out", "vendor", "venv", "env", "__pycache__", "Pods", "DerivedData", "coverage", "site-packages", "bower_components",
];
const MAX_ENTRIES: usize = 20_000;
const MAX_DEPTH: usize = 8;
const MAX_TEST_BYTES: u64 = 2_000_000;

#[derive(Serialize, Debug, PartialEq, Eq, Clone)]
pub struct FileLines {
    /// Relative to the project folder, with `/`.
    pub path: String,
    pub lines: usize,
}

#[derive(Serialize, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Wren leaves this folder alone (the home folder, a drive's root, not a folder).
    pub skip: bool,
    /// `.wren/memory/index.md` exists.
    pub lean: bool,
    /// CLAUDE.md / AGENTS.md / GEMINI.md at the top of the project.
    pub files: Vec<FileLines>,
    /// Test files longer than `BIG_TEST_LINES`, longest first (at most 20).
    pub big_tests: Vec<FileLines>,
}

fn skip_folder(dir: &Path) -> bool {
    !dir.is_dir() || dir.parent().is_none() || dir == crate::login::home_dir().as_path()
}

fn count_lines(p: &Path) -> usize {
    std::fs::read(p).map(|b| b.iter().filter(|&&c| c == b'\n').count() + usize::from(b.last().is_some_and(|&c| c != b'\n'))).unwrap_or(0)
}

/// The project's top-level memory files (real names; the file system may
/// ignore case).
fn memory_files(dir: &Path) -> Vec<FileLines> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<FileLines> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            MEMORY_FILES.iter().any(|m| m.eq_ignore_ascii_case(&name)).then(|| FileLines { lines: count_lines(&e.path()), path: name })
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Test files by name or folder, for the common languages.
pub fn is_test_file(rel: &str) -> bool {
    let rel = rel.replace('\\', "/");
    let name = rel.rsplit('/').next().unwrap_or(&rel);
    let Some((stem, ext)) = name.rsplit_once('.') else { return false };
    const CODE: [&str; 20] = ["ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "rs", "go", "java", "kt", "swift", "rb", "php", "cs", "dart", "c", "cc", "cpp", "svelte"];
    if !CODE.contains(&ext) {
        return false;
    }
    let by_name = stem.ends_with(".test")
        || stem.ends_with(".spec")
        || stem.ends_with("_test")
        || stem.ends_with("_spec")
        || stem.starts_with("test_")
        || stem.ends_with("Test")
        || stem.ends_with("Tests")
        || stem.ends_with("Spec");
    let in_folder = rel.split('/').rev().skip(1).any(|d| matches!(d, "tests" | "test" | "__tests__" | "spec" | "e2e"));
    by_name || in_folder
}

fn big_tests(dir: &Path) -> Vec<FileLines> {
    let mut found = vec![];
    let mut stack: Vec<(PathBuf, usize)> = vec![(dir.to_path_buf(), 0)];
    let mut seen = 0usize;
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                break;
            }
            let Ok(t) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().to_string();
            let path = e.path();
            if t.is_dir() {
                if depth < MAX_DEPTH && !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push((path, depth + 1));
                }
            } else if t.is_file() {
                let rel = path.strip_prefix(dir).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                if is_test_file(&rel) && e.metadata().is_ok_and(|m| m.len() <= MAX_TEST_BYTES) {
                    let lines = count_lines(&path);
                    if lines > BIG_TEST_LINES {
                        found.push(FileLines { path: rel, lines });
                    }
                }
            }
        }
    }
    found.sort_by(|a, b| b.lines.cmp(&a.lines).then(a.path.cmp(&b.path)));
    found.truncate(20);
    found
}

pub fn status(dir: &Path) -> Status {
    if skip_folder(dir) {
        return Status { skip: true, ..Default::default() };
    }
    Status { skip: false, lean: dir.join(DIR).join("index.md").is_file(), files: memory_files(dir), big_tests: big_tests(dir) }
}

const INDEX: &str = "# Project memory (index)

Kept small on purpose to save tokens. Read this file first, then open only the
file(s) below that relate to the task. Keep each file under about 60 lines:
split one that grows past that (one file per part or phase of the project) and
add it to the table.

| File | Read it when the task is about |
|---|---|
| `status.md` | What is done, what is next, what is unverified |
| `tests.md` | Which tests cover which feature, and the command that runs only those |

Session history goes in `log-YYYY-MM.md` (one line per session, a new file each month).
";

const STATUS: &str = "# Status

## Done

## Next

## Not verified yet
";

const TESTS: &str = "# Test map

Run only the tests for what you changed. Keep tests in small files per feature.

| Feature | Test files | Command (runs only these) |
|---|---|---|
";

const CLAUDE_MD: &str = "# Project memory

@.wren/memory/index.md

This project's memory is split into small topic files in `.wren/memory/` to
save tokens: read the index above, then open only the files the task needs.
Tests: run only the ones for what you changed (see `.wren/memory/tests.md`).
";

const AGENTS_MD: &str = "# Project memory

This project's memory is split into small topic files in `.wren/memory/` to
save tokens. Read `.wren/memory/index.md` first, then open only the files the
task needs. Tests: run only the ones for what you changed (see
`.wren/memory/tests.md`).
";

/// Write `text` to `path` unless something is already there.
fn write_new(path: &Path, text: &str) -> Result<bool, String> {
    if path.exists() {
        return Ok(false);
    }
    std::fs::write(path, text).map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
    Ok(true)
}

/// A project with no memory yet gets the starter files. Returns whether
/// anything was made (nothing when the project already has memory files or
/// lean memory, or is a folder Wren leaves alone).
pub fn start(dir: &Path) -> Result<bool, String> {
    let st = status(dir);
    if st.skip || st.lean || !st.files.is_empty() {
        return Ok(false);
    }
    let mem = dir.join(DIR);
    std::fs::create_dir_all(&mem).map_err(|e| format!("Couldn't make {}: {e}", mem.display()))?;
    write_new(&mem.join("index.md"), INDEX)?;
    write_new(&mem.join("status.md"), STATUS)?;
    write_new(&mem.join("tests.md"), TESTS)?;
    write_new(&dir.join("CLAUDE.md"), CLAUDE_MD)?;
    write_new(&dir.join("AGENTS.md"), AGENTS_MD)?;
    Ok(true)
}

/// Before the AI splits the memory: copy each memory file to
/// `.wren/memory/backup/<NAME>-<stamp>.md` (never over an older backup).
/// Returns the backups' paths relative to the project.
pub fn backup(dir: &Path, stamp: &str) -> Result<Vec<String>, String> {
    if skip_folder(dir) {
        return Err("Wren doesn't change this folder.".into());
    }
    if stamp.is_empty() || stamp.len() > 32 || !stamp.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("bad stamp".into());
    }
    let to = dir.join(DIR).join("backup");
    let files = memory_files(dir);
    if !files.is_empty() {
        std::fs::create_dir_all(&to).map_err(|e| format!("Couldn't make {}: {e}", to.display()))?;
    }
    let mut out = vec![];
    for f in files {
        let stem = f.path.trim_end_matches(".md").trim_end_matches(".MD");
        let mut n = 1;
        let target = loop {
            let name = if n == 1 { format!("{stem}-{stamp}.md") } else { format!("{stem}-{stamp}-{n}.md") };
            if !to.join(&name).exists() {
                break name;
            }
            n += 1;
        };
        std::fs::copy(dir.join(&f.path), to.join(&target)).map_err(|e| format!("Couldn't back up {}: {e}", f.path))?;
        out.push(format!("{DIR}/backup/{target}"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wren-mem-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn test_file_names() {
        for yes in ["src/a.test.ts", "b.spec.js", "tests/api.rs", "pkg/x_test.go", "test_io.py", "app/FooTest.java", "web/__tests__/c.tsx", "Sources/AppTests.swift"] {
            assert!(is_test_file(yes), "{yes}");
        }
        for no in ["src/lib.rs", "tests/data.json", "README.md", "contest.ts", "latest.py"] {
            assert!(!is_test_file(no), "{no}");
        }
    }

    #[test]
    fn new_project_gets_starter_files_once() {
        let d = tmp("start");
        assert_eq!(status(&d), Status::default());
        assert!(start(&d).unwrap());
        let st = status(&d);
        assert!(st.lean);
        assert_eq!(st.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["AGENTS.md", "CLAUDE.md"]);
        assert!(std::fs::read_to_string(d.join("CLAUDE.md")).unwrap().contains("@.wren/memory/index.md"));
        for f in ["index.md", "status.md", "tests.md"] {
            assert!(d.join(DIR).join(f).is_file(), "{f}");
        }
        // Edits are kept: a second start changes nothing.
        std::fs::write(d.join(DIR).join("status.md"), "mine").unwrap();
        assert!(!start(&d).unwrap());
        assert_eq!(std::fs::read_to_string(d.join(DIR).join("status.md")).unwrap(), "mine");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn existing_memory_is_left_alone_and_backed_up() {
        let d = tmp("existing");
        std::fs::write(d.join("CLAUDE.md"), "# Notes\n".repeat(120)).unwrap();
        std::fs::create_dir_all(d.join("src/__tests__")).unwrap();
        std::fs::write(d.join("src/__tests__/big.test.ts"), "it('x')\n".repeat(BIG_TEST_LINES + 1)).unwrap();
        std::fs::write(d.join("src/small.test.ts"), "it('x')\n".repeat(10)).unwrap();
        std::fs::create_dir_all(d.join("node_modules/p")).unwrap();
        std::fs::write(d.join("node_modules/p/huge.test.js"), "x\n".repeat(5000)).unwrap();
        let st = status(&d);
        assert!(!st.skip && !st.lean);
        assert_eq!(st.files, vec![FileLines { path: "CLAUDE.md".into(), lines: 120 }]);
        assert_eq!(st.big_tests, vec![FileLines { path: "src/__tests__/big.test.ts".into(), lines: BIG_TEST_LINES + 1 }]);
        assert!(!start(&d).unwrap(), "no starter over existing memory");
        assert!(!d.join(DIR).exists());

        let b = backup(&d, "2026-12-12").unwrap();
        assert_eq!(b, [format!("{DIR}/backup/CLAUDE-2026-12-12.md")]);
        let b2 = backup(&d, "2026-12-12").unwrap();
        assert_eq!(b2, [format!("{DIR}/backup/CLAUDE-2026-12-12-2.md")]);
        assert_eq!(std::fs::read_to_string(d.join(&b2[0])).unwrap(), "# Notes\n".repeat(120));
        assert!(backup(&d, "../x").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn home_and_root_are_skipped() {
        assert!(status(&crate::login::home_dir()).skip);
        assert!(status(Path::new("/")).skip);
        assert!(status(Path::new("/no/such/folder/wren")).skip);
        assert!(!start(&crate::login::home_dir()).unwrap());
    }
}

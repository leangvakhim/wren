//! Design mode: the pages and React components the AI designs in
//! `<project>/designs/` (one file per design: `<name>.html` or
//! `<name>.jsx` / `.tsx`), and the versions Wren keeps of them.
//!
//! The AI always edits the design file itself. After each AI turn Wren copies
//! every design that changed to `designs/versions/<name>/v<N>.<ext>`, so the
//! browser panel can step back through them (‹ v2 of 5 ›) and restore one.
//! Your own edits in the Code tab change the design file only; they become
//! part of the next version the AI makes.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;

pub const DESIGNS_DIR: &str = "designs";
pub const VERSIONS_DIR: &str = "versions";
/// Design files: pages and React components.
const EXTS: &[&str] = &["html", "htm", "jsx", "tsx"];
/// Designs bigger than this aren't versioned (they aren't hand-made pages).
const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// More versions than this per design: the oldest go.
const MAX_VERSIONS: usize = 200;

fn ext_of(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

pub fn is_design(p: &Path) -> bool {
    EXTS.contains(&ext_of(p).as_str())
}

/// React designs (rendered by Wren's design runtime).
pub fn is_react(p: &Path) -> bool {
    matches!(ext_of(p).as_str(), "jsx" | "tsx")
}

fn stem_of(p: &Path) -> Option<String> {
    let s = p.file_stem()?.to_str()?;
    (!s.is_empty() && !s.starts_with('.')).then(|| s.to_string())
}

fn mtime_ms(p: &Path) -> u64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or_default()
}

/// "v12.jsx" -> 12
fn version_number(p: &Path) -> Option<u32> {
    if !is_design(p) {
        return None;
    }
    p.file_stem()?.to_str()?.strip_prefix('v')?.parse().ok().filter(|n| *n > 0)
}

/// The saved versions of design `stem`, oldest first.
fn versions_of(designs: &Path, stem: &str) -> Vec<(u32, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(designs.join(VERSIONS_DIR).join(stem)) else { return vec![] };
    let mut v: Vec<(u32, PathBuf)> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).filter_map(|p| Some((version_number(&p)?, p))).collect();
    v.sort_by_key(|(n, _)| *n);
    v
}

/// The design file of `stem` (any design extension), newest first if several.
fn current_of(designs: &Path, stem: &str) -> Option<PathBuf> {
    EXTS.iter().map(|e| designs.join(format!("{stem}.{e}"))).filter(|p| p.is_file()).max_by_key(|p| mtime_ms(p))
}

/// Where a file sits in Design mode.
#[derive(Debug, PartialEq)]
pub enum Place {
    /// `designs/<stem>.<ext>`: the design itself.
    Current { designs: PathBuf, stem: String },
    /// `designs/versions/<stem>/v<n>.<ext>`: a version Wren kept.
    Version { designs: PathBuf, stem: String, n: u32 },
}

pub fn place(file: &Path) -> Option<Place> {
    let file = std::fs::canonicalize(file).ok()?;
    if !is_design(&file) {
        return None;
    }
    let parent = file.parent()?;
    let name = |p: &Path| p.file_name().and_then(|n| n.to_str()).map(str::to_string);
    if name(parent).as_deref() == Some(DESIGNS_DIR) {
        return Some(Place::Current { designs: parent.to_path_buf(), stem: stem_of(&file)? });
    }
    let n = version_number(&file)?;
    let stem = name(parent)?;
    let versions = parent.parent()?;
    let designs = versions.parent()?;
    (name(versions).as_deref() == Some(VERSIONS_DIR) && name(designs).as_deref() == Some(DESIGNS_DIR)).then(|| Place::Version { designs: designs.to_path_buf(), stem, n })
}

/// Save `file` as the next version of design `stem`, unless the newest
/// version already has the same content. Returns (its version, how many).
fn keep_version(designs: &Path, stem: &str, file: &Path) -> Result<(u32, usize), String> {
    let data = std::fs::read(file).map_err(|e| format!("Couldn't read {}: {e}", file.display()))?;
    let mut versions = versions_of(designs, stem);
    if let Some((n, last)) = versions.last()
        && std::fs::read(last).ok().as_deref() == Some(&data[..])
    {
        return Ok((*n, versions.len()));
    }
    let dir = designs.join(VERSIONS_DIR).join(stem);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't keep a version of {stem}: {e}"))?;
    let n = versions.last().map(|(n, _)| n + 1).unwrap_or(1);
    let ext = ext_of(file);
    let target = dir.join(format!("v{n}.{ext}"));
    let tmp = dir.join(format!(".v{n}.{ext}.wren-save"));
    std::fs::write(&tmp, &data).and_then(|_| std::fs::rename(&tmp, &target)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Couldn't keep a version of {stem}: {e}")
    })?;
    versions.push((n, target));
    while versions.len() > MAX_VERSIONS {
        let (_, old) = versions.remove(0);
        let _ = std::fs::remove_file(old);
    }
    Ok((n, versions.len()))
}

/// A design that just got a new version.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Snap {
    /// The design file (`<cwd>/designs/<file>`, as given, not resolved).
    pub path: String,
    pub file: String,
    pub version: u32,
    pub count: usize,
}

/// After an AI turn: keep a version of every design changed at or after
/// `since_ms`. Newest change first.
pub fn snapshot(cwd: &str, since_ms: u64) -> Vec<Snap> {
    let designs = Path::new(cwd).join(DESIGNS_DIR);
    let Ok(entries) = std::fs::read_dir(&designs) else { return vec![] };
    let mut changed: Vec<(u64, PathBuf)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_design(p) && stem_of(p).is_some())
        .filter(|p| std::fs::metadata(p).map(|m| m.len() <= MAX_BYTES).unwrap_or(false))
        .map(|p| (mtime_ms(&p), p))
        .filter(|(t, _)| *t >= since_ms)
        .collect();
    changed.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
    let mut out = Vec::new();
    for (_, p) in changed {
        let Some(stem) = stem_of(&p) else { continue };
        let before = versions_of(&designs, &stem).last().map(|(n, _)| *n);
        let Ok((version, count)) = keep_version(&designs, &stem, &p) else { continue };
        if before == Some(version) {
            continue; // touched, but nothing new
        }
        let file = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        out.push(Snap { path: p.to_string_lossy().to_string(), file, version, count });
    }
    out
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub n: u32,
    pub path: PathBuf,
    /// When it was kept (ms).
    pub at: u64,
}

/// What the browser panel shows for a design.
#[derive(Debug)]
pub struct Info {
    pub designs: PathBuf,
    pub name: String,
    /// The design file (None if it was deleted; restoring makes it again).
    pub current: Option<PathBuf>,
    pub versions: Vec<VersionInfo>,
    /// The version this file is (None = the design file itself).
    pub shown: Option<u32>,
    /// The design file differs from its newest version (edited since).
    pub edited: bool,
}

pub fn info(file: &Path) -> Option<Info> {
    let (designs, stem, shown) = match place(file)? {
        Place::Current { designs, stem } => (designs, stem, None),
        Place::Version { designs, stem, n } => (designs, stem, Some(n)),
    };
    let versions: Vec<VersionInfo> = versions_of(&designs, &stem).into_iter().map(|(n, p)| VersionInfo { n, at: mtime_ms(&p), path: p }).collect();
    let current = current_of(&designs, &stem);
    let edited = match (&current, versions.last()) {
        (Some(c), Some(v)) => std::fs::read(c).ok() != std::fs::read(&v.path).ok(),
        _ => false,
    };
    Some(Info { designs, name: stem, current, versions, shown, edited })
}

/// Make version `file` the design again (as a new version, like going back
/// in an artifact: nothing is lost). Returns the design file.
pub fn restore(file: &Path) -> Result<PathBuf, String> {
    let Some(Place::Version { designs, stem, n }) = place(file) else {
        return Err("This isn't a saved version of a design.".into());
    };
    let data = std::fs::read(file).map_err(|e| format!("Couldn't read version {n}: {e}"))?;
    let target = designs.join(format!("{stem}.{}", ext_of(file)));
    if let Some(current) = current_of(&designs, &stem) {
        // Whatever the design holds now is kept first.
        keep_version(&designs, &stem, &current)?;
        if current != target {
            // The version is in another format (e.g. .html, now .jsx): the
            // design becomes that format; the other file is a version now.
            std::fs::remove_file(&current).map_err(|e| format!("Couldn't replace {}: {e}", current.display()))?;
        }
    }
    let tmp = designs.join(format!(".{stem}.wren-restore"));
    std::fs::write(&tmp, &data).and_then(|_| std::fs::rename(&tmp, &target)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Couldn't restore version {n}: {e}")
    })?;
    keep_version(&designs, &stem, &target)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wren-designs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(DESIGNS_DIR)).unwrap();
        std::fs::canonicalize(d).unwrap()
    }

    #[test]
    fn versions_are_kept_per_turn_and_restored() {
        let cwd = tmp("versions");
        let cwd_s = cwd.to_string_lossy().to_string();
        let page = cwd.join("designs/pricing.jsx");
        std::fs::write(&page, "export default () => 'one'").unwrap();
        std::fs::write(cwd.join("designs/notes.md"), "not a design").unwrap();

        let s = snapshot(&cwd_s, 0);
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].file.as_str(), s[0].version, s[0].count), ("pricing.jsx", 1, 1));
        assert!(cwd.join("designs/versions/pricing/v1.jsx").is_file());
        // Same content again: no new version.
        assert!(snapshot(&cwd_s, 0).is_empty());

        std::fs::write(&page, "export default () => 'two'").unwrap();
        let s = snapshot(&cwd_s, 0);
        assert_eq!((s[0].version, s[0].count), (2, 2));
        // Files changed before the turn aren't looked at.
        std::fs::write(&page, "export default () => 'three'").unwrap();
        assert!(snapshot(&cwd_s, mtime_ms(&page) + 1).is_empty());

        // The design file, edited since v2.
        let i = info(&page).unwrap();
        assert_eq!((i.name.as_str(), i.shown, i.versions.len(), i.edited), ("pricing", None, 2, true));
        let v1 = cwd.join("designs/versions/pricing/v1.jsx");
        let i = info(&v1).unwrap();
        assert_eq!(i.shown, Some(1));
        assert_eq!(i.current.as_deref(), Some(page.as_path()));

        // Restoring v1 keeps the edited text (v3) and adds v1's text as v4.
        assert_eq!(restore(&v1).unwrap(), page);
        assert_eq!(std::fs::read_to_string(&page).unwrap(), "export default () => 'one'");
        let i = info(&page).unwrap();
        assert_eq!(i.versions.iter().map(|v| v.n).collect::<Vec<_>>(), vec![1, 2, 3, 4]);
        assert_eq!(std::fs::read_to_string(&i.versions[2].path).unwrap(), "export default () => 'three'");
        assert!(!i.edited);
        assert!(restore(&page).is_err(), "only versions can be restored");
        let _ = std::fs::remove_dir_all(cwd);
    }

    #[test]
    fn a_version_in_another_format_becomes_the_design() {
        let cwd = tmp("format");
        let cwd_s = cwd.to_string_lossy().to_string();
        std::fs::write(cwd.join("designs/home.html"), "<p>html</p>").unwrap();
        snapshot(&cwd_s, 0);
        std::fs::remove_file(cwd.join("designs/home.html")).unwrap();
        std::fs::write(cwd.join("designs/home.jsx"), "export default () => null").unwrap();
        assert_eq!(snapshot(&cwd_s, 0)[0].version, 2);
        let back = restore(&cwd.join("designs/versions/home/v1.html")).unwrap();
        assert_eq!(back, cwd.join("designs/home.html"));
        assert!(!cwd.join("designs/home.jsx").exists());
        assert_eq!(info(&back).unwrap().versions.len(), 3);
        let _ = std::fs::remove_dir_all(cwd);
    }

    #[test]
    fn only_design_places_count() {
        let cwd = tmp("place");
        std::fs::create_dir_all(cwd.join("designs/versions/a")).unwrap();
        std::fs::create_dir_all(cwd.join("visuals")).unwrap();
        for f in ["designs/a.html", "designs/versions/a/v3.html", "designs/versions/a/notes.html", "visuals/a.html", "designs/a.css"] {
            std::fs::write(cwd.join(f), "x").unwrap();
        }
        let d = cwd.join("designs");
        assert_eq!(place(&cwd.join("designs/a.html")), Some(Place::Current { designs: d.clone(), stem: "a".into() }));
        assert_eq!(place(&cwd.join("designs/versions/a/v3.html")), Some(Place::Version { designs: d, stem: "a".into(), n: 3 }));
        assert_eq!(place(&cwd.join("designs/versions/a/notes.html")), None);
        assert_eq!(place(&cwd.join("visuals/a.html")), None);
        assert_eq!(place(&cwd.join("designs/a.css")), None);
        let _ = std::fs::remove_dir_all(cwd);
    }
}

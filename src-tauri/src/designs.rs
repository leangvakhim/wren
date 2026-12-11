//! Files the AI makes that Wren keeps versions of ("shelves"):
//! - Design mode: pages and React components in `<project>/designs/` (one
//!   file per design: `<name>.html` or `<name>.jsx` / `.tsx`);
//! - Illustrate mode: images in `<project>/images/` (`<name>.svg`, or a
//!   picture file `<name>.png|jpg|webp`), see `images.rs`.
//!
//! The AI always edits the file itself. After each AI turn Wren copies every
//! file that changed to `<shelf>/versions/<name>/v<N>.<ext>`, so the browser
//! panel can step back through them (‹ v2 of 5 ›) and restore one. Your own
//! edits in the Code tab change the file only; they become part of the next
//! version the AI makes.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;

pub const VERSIONS_DIR: &str = "versions";

/// A folder whose files get versions.
#[derive(Debug)]
pub struct Shelf {
    /// The folder's name inside the project.
    pub dir: &'static str,
    /// What the files are called in messages ("design", "image").
    pub noun: &'static str,
    /// File types that count, the preferred one first.
    exts: &'static [&'static str],
    /// Several files with one name (e.g. `a.svg` and `a.png`): the first type
    /// in `exts` wins instead of the newest file.
    by_type: bool,
    /// Bigger files aren't versioned.
    max_bytes: u64,
    /// More versions than this per file: the oldest go.
    max_versions: usize,
    /// What a version holds (e.g. an SVG with its pictures built in).
    prepare: fn(&Path, Vec<u8>) -> Vec<u8>,
}

impl PartialEq for Shelf {
    fn eq(&self, other: &Self) -> bool {
        self.dir == other.dir
    }
}

fn as_is(_: &Path, data: Vec<u8>) -> Vec<u8> {
    data
}

pub const DESIGNS: Shelf = Shelf { dir: "designs", noun: "design", exts: &["html", "htm", "jsx", "tsx"], by_type: false, max_bytes: 5 * 1024 * 1024, max_versions: 200, prepare: as_is };
pub const IMAGES: Shelf = Shelf {
    dir: "images",
    noun: "image",
    exts: &["svg", "png", "jpg", "jpeg", "webp"],
    by_type: true,
    max_bytes: 40 * 1024 * 1024,
    max_versions: 60,
    prepare: crate::images::self_contained,
};
const SHELVES: [&Shelf; 2] = [&DESIGNS, &IMAGES];

fn ext_of(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

impl Shelf {
    fn holds(&self, p: &Path) -> bool {
        self.exts.contains(&ext_of(p).as_str())
    }
}

#[cfg(test)]
pub fn is_design(p: &Path) -> bool {
    DESIGNS.holds(p)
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
fn version_number(shelf: &Shelf, p: &Path) -> Option<u32> {
    if !shelf.holds(p) {
        return None;
    }
    p.file_stem()?.to_str()?.strip_prefix('v')?.parse().ok().filter(|n| *n > 0)
}

/// The saved versions of `stem`, oldest first.
fn versions_of(shelf: &Shelf, designs: &Path, stem: &str) -> Vec<(u32, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(designs.join(VERSIONS_DIR).join(stem)) else { return vec![] };
    let mut v: Vec<(u32, PathBuf)> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).filter_map(|p| Some((version_number(shelf, &p)?, p))).collect();
    v.sort_by_key(|(n, _)| *n);
    v
}

/// The file of `stem` (any of the shelf's types): the newest, or for
/// `by_type` shelves the preferred type.
fn current_of(shelf: &Shelf, designs: &Path, stem: &str) -> Option<PathBuf> {
    let mut files = shelf.exts.iter().map(|e| designs.join(format!("{stem}.{e}"))).filter(|p| p.is_file());
    if shelf.by_type { files.next() } else { files.max_by_key(|p| mtime_ms(p)) }
}

/// Where a file sits on a shelf.
#[derive(Debug, PartialEq)]
pub enum Place {
    /// `<shelf>/<stem>.<ext>`: the file itself.
    Current { shelf: &'static Shelf, designs: PathBuf, stem: String },
    /// `<shelf>/versions/<stem>/v<n>.<ext>`: a version Wren kept.
    Version { shelf: &'static Shelf, designs: PathBuf, stem: String, n: u32 },
}

pub fn place(file: &Path) -> Option<Place> {
    let file = std::fs::canonicalize(file).ok()?;
    let parent = file.parent()?;
    let name = |p: &Path| p.file_name().and_then(|n| n.to_str()).map(str::to_string);
    let shelf = |dir: Option<String>| SHELVES.into_iter().find(|s| dir.as_deref() == Some(s.dir) && s.holds(&file));
    if let Some(shelf) = shelf(name(parent)) {
        return Some(Place::Current { shelf, designs: parent.to_path_buf(), stem: stem_of(&file)? });
    }
    let stem = name(parent)?;
    let versions = parent.parent()?;
    let designs = versions.parent()?;
    let shelf = shelf(name(designs))?;
    let n = version_number(shelf, &file)?;
    (name(versions).as_deref() == Some(VERSIONS_DIR)).then(|| Place::Version { shelf, designs: designs.to_path_buf(), stem, n })
}

/// Save `file` as the next version of `stem`, unless the newest version
/// already has the same content. Returns (its version, how many).
fn keep_version(shelf: &Shelf, designs: &Path, stem: &str, file: &Path) -> Result<(u32, usize), String> {
    let data = (shelf.prepare)(file, std::fs::read(file).map_err(|e| format!("Couldn't read {}: {e}", file.display()))?);
    let mut versions = versions_of(shelf, designs, stem);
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
    while versions.len() > shelf.max_versions {
        let (_, old) = versions.remove(0);
        let _ = std::fs::remove_file(old);
    }
    Ok((n, versions.len()))
}

/// A file that just got a new version.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Snap {
    /// The file (`<cwd>/<shelf>/<file>`, as given, not resolved).
    pub path: String,
    pub file: String,
    pub version: u32,
    pub count: usize,
}

/// After an AI turn: keep a version of every file on `shelf` changed at or
/// after `since_ms`. Newest change first.
pub fn snapshot(shelf: &Shelf, cwd: &str, since_ms: u64) -> Vec<Snap> {
    let designs = Path::new(cwd).join(shelf.dir);
    let Ok(entries) = std::fs::read_dir(&designs) else { return vec![] };
    let mut changed: Vec<(u64, PathBuf)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && shelf.holds(p))
        // `a.png` next to `a.svg` is a preview of it, not an image of its own.
        .filter(|p| stem_of(p).is_some_and(|s| current_of(shelf, &designs, &s).as_deref() == Some(p.as_path())))
        .filter(|p| std::fs::metadata(p).map(|m| m.len() <= shelf.max_bytes).unwrap_or(false))
        .map(|p| (mtime_ms(&p), p))
        .filter(|(t, _)| *t >= since_ms)
        .collect();
    changed.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
    let mut out = Vec::new();
    for (_, p) in changed {
        let Some(stem) = stem_of(&p) else { continue };
        let before = versions_of(shelf, &designs, &stem).last().map(|(n, _)| *n);
        let Ok((version, count)) = keep_version(shelf, &designs, &stem, &p) else { continue };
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

/// What the browser panel shows for a design or image.
#[derive(Debug)]
pub struct Info {
    pub shelf: &'static Shelf,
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
    let (shelf, designs, stem, shown) = match place(file)? {
        Place::Current { shelf, designs, stem } => (shelf, designs, stem, None),
        Place::Version { shelf, designs, stem, n } => (shelf, designs, stem, Some(n)),
    };
    let versions: Vec<VersionInfo> = versions_of(shelf, &designs, &stem).into_iter().map(|(n, p)| VersionInfo { n, at: mtime_ms(&p), path: p }).collect();
    let current = current_of(shelf, &designs, &stem);
    let edited = match (&current, versions.last()) {
        (Some(c), Some(v)) => std::fs::read(c).ok().map(|d| (shelf.prepare)(c, d)) != std::fs::read(&v.path).ok(),
        _ => false,
    };
    Some(Info { shelf, designs, name: stem, current, versions, shown, edited })
}

/// Make version `file` the design or image again (as a new version, like
/// going back in an artifact: nothing is lost). Returns the file.
pub fn restore(file: &Path) -> Result<PathBuf, String> {
    let Some(Place::Version { shelf, designs, stem, n }) = place(file) else {
        return Err("This isn't a saved version of a design or image.".into());
    };
    let data = std::fs::read(file).map_err(|e| format!("Couldn't read version {n}: {e}"))?;
    let target = designs.join(format!("{stem}.{}", ext_of(file)));
    if let Some(current) = current_of(shelf, &designs, &stem) {
        // Whatever the file holds now is kept first.
        keep_version(shelf, &designs, &stem, &current)?;
        if current != target {
            // The version is in another format (e.g. .html, now .jsx): the
            // file becomes that format; the other file is a version now.
            std::fs::remove_file(&current).map_err(|e| format!("Couldn't replace {}: {e}", current.display()))?;
        }
    }
    let tmp = designs.join(format!(".{stem}.wren-restore"));
    std::fs::write(&tmp, &data).and_then(|_| std::fs::rename(&tmp, &target)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Couldn't restore version {n}: {e}")
    })?;
    keep_version(shelf, &designs, &stem, &target)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wren-designs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(DESIGNS.dir)).unwrap();
        std::fs::canonicalize(d).unwrap()
    }

    #[test]
    fn versions_are_kept_per_turn_and_restored() {
        let cwd = tmp("versions");
        let cwd_s = cwd.to_string_lossy().to_string();
        let page = cwd.join("designs/pricing.jsx");
        std::fs::write(&page, "export default () => 'one'").unwrap();
        std::fs::write(cwd.join("designs/notes.md"), "not a design").unwrap();

        let s = snapshot(&DESIGNS, &cwd_s, 0);
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].file.as_str(), s[0].version, s[0].count), ("pricing.jsx", 1, 1));
        assert!(cwd.join("designs/versions/pricing/v1.jsx").is_file());
        // Same content again: no new version.
        assert!(snapshot(&DESIGNS, &cwd_s, 0).is_empty());

        std::fs::write(&page, "export default () => 'two'").unwrap();
        let s = snapshot(&DESIGNS, &cwd_s, 0);
        assert_eq!((s[0].version, s[0].count), (2, 2));
        // Files changed before the turn aren't looked at.
        std::fs::write(&page, "export default () => 'three'").unwrap();
        assert!(snapshot(&DESIGNS, &cwd_s, mtime_ms(&page) + 1).is_empty());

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
        snapshot(&DESIGNS, &cwd_s, 0);
        std::fs::remove_file(cwd.join("designs/home.html")).unwrap();
        std::fs::write(cwd.join("designs/home.jsx"), "export default () => null").unwrap();
        assert_eq!(snapshot(&DESIGNS, &cwd_s, 0)[0].version, 2);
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
        assert_eq!(place(&cwd.join("designs/a.html")), Some(Place::Current { shelf: &DESIGNS, designs: d.clone(), stem: "a".into() }));
        assert_eq!(place(&cwd.join("designs/versions/a/v3.html")), Some(Place::Version { shelf: &DESIGNS, designs: d, stem: "a".into(), n: 3 }));
        assert_eq!(place(&cwd.join("designs/versions/a/notes.html")), None);
        assert_eq!(place(&cwd.join("visuals/a.html")), None);
        assert_eq!(place(&cwd.join("designs/a.css")), None);
        let _ = std::fs::remove_dir_all(cwd);
    }
}

//! Illustrate mode: the images the AI makes in `<project>/images/`.
//!
//! - The master is `images/<name>.svg` (layout, text and arrows as vector, so
//!   labels are always spelled right), or a picture file `images/<name>.png`
//!   / `.jpg` / `.webp` for photo-style images. Pictures an image model made
//!   for an SVG live in `images/assets/` and are linked from it.
//! - Versions are kept by `designs.rs` (the IMAGES shelf). A kept SVG has its
//!   pictures built in (`self_contained`), so an old version still shows the
//!   pictures it had even after `assets/` changes.
//! - After each turn Wren exports every new version to `images/export/`:
//!   PNG and TIFF at the image's dpi (stored in the files), a vector PDF, and
//!   the self-contained SVG for editing in Illustrator / Inkscape / Figma.

use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use base64::Engine;
use serde::Serialize;

use crate::designs::{self, IMAGES};
use resvg::usvg;

pub const ASSETS_DIR: &str = "assets";
pub const EXPORT_DIR: &str = "export";
/// Pictures bigger than this aren't built into an SVG or copied.
const MAX_PICTURE_BYTES: u64 = 25 * 1024 * 1024;
/// Exports bigger than this (pixels) get a lower dpi.
const MAX_PIXELS: f64 = 80_000_000.0;
/// dpi when the image doesn't say.
const DEFAULT_DPI: f64 = 300.0;

/// The type of a picture, by its first bytes.
fn picture_mime(data: &[u8]) -> Option<&'static str> {
    match data {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

fn is_svg(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

/// An SVG with every picture it links from its own folder (e.g.
/// `assets/cell.png`) built in as a data address. Anything else is returned
/// as it is. Links that leave the folder, web addresses and non-pictures are
/// left alone.
pub fn self_contained(path: &Path, data: Vec<u8>) -> Vec<u8> {
    if !is_svg(path) {
        return data;
    }
    let Ok(text) = String::from_utf8(data) else { return Vec::new() };
    let Some(dir) = path.parent().and_then(|d| std::fs::canonicalize(d).ok()) else { return text.into_bytes() };
    static HREF: OnceLock<regex::Regex> = OnceLock::new();
    let re = HREF.get_or_init(|| regex::Regex::new(r#"((?:xlink:)?href\s*=\s*)(["'])([^"'#][^"']*)(["'])"#).unwrap());
    re.replace_all(&text, |c: &regex::Captures| {
        let keep = c[0].to_string();
        let link = &c[3];
        if link.contains(':') || link.starts_with('/') || link.starts_with('\\') {
            return keep; // data:, http:, absolute paths
        }
        let Some(file) = std::fs::canonicalize(dir.join(link.replace("%20", " "))).ok().filter(|f| f.starts_with(&dir) && f.is_file()) else { return keep };
        if std::fs::metadata(&file).map(|m| m.len() > MAX_PICTURE_BYTES).unwrap_or(true) {
            return keep;
        }
        let Ok(bytes) = std::fs::read(&file) else { return keep };
        let Some(mime) = picture_mime(&bytes) else { return keep };
        format!("{}{}data:{mime};base64,{}{}", &c[1], &c[2], base64::engine::general_purpose::STANDARD.encode(&bytes), &c[4])
    })
    .into_owned()
    .into_bytes()
}

// ---------------------------------------------------------------- pictures an image model made

/// Pictures Codex's image tool saved (its `generated_images` folder) are
/// copied into `<cwd>/images/assets/`, in case the AI didn't copy them itself.
/// Returns the names they got there.
pub fn collect_generated(cwd: &str, paths: &[String]) -> Vec<String> {
    let assets = Path::new(cwd).join(IMAGES.dir).join(ASSETS_DIR);
    let mut out = Vec::new();
    for p in paths {
        let Ok(src) = std::fs::canonicalize(p) else { continue };
        // Only files from an image tool's own folder, never anything else.
        if !src.components().any(|c| c.as_os_str() == "generated_images") || !src.is_file() {
            continue;
        }
        if std::fs::metadata(&src).map(|m| m.len() > MAX_PICTURE_BYTES).unwrap_or(true) {
            continue;
        }
        let Ok(data) = std::fs::read(&src) else { continue };
        let Some(mime) = picture_mime(&data) else { continue };
        let ext = &mime["image/".len()..].replace("jpeg", "jpg");
        let stem: String = src.file_stem().and_then(|s| s.to_str()).unwrap_or("picture").chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).take(60).collect();
        let stem = if stem.is_empty() { "picture".to_string() } else { stem };
        if std::fs::create_dir_all(&assets).is_err() {
            break;
        }
        // The same picture already there: nothing to do.
        let mut n = 1;
        let target = loop {
            let name = if n == 1 { format!("{stem}.{ext}") } else { format!("{stem}-{n}.{ext}") };
            let t = assets.join(&name);
            match std::fs::read(&t) {
                Ok(old) if old == data => break None,
                Ok(_) => n += 1,
                Err(_) => break Some((t, name)),
            }
        };
        if let Some((t, name)) = target
            && std::fs::write(&t, &data).is_ok()
        {
            out.push(name);
        }
    }
    out
}

// ---------------------------------------------------------------- export

/// What one export wrote.
#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    /// `<cwd>/images/export`.
    pub dir: String,
    /// File names inside `dir`.
    pub files: Vec<String>,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    /// Something worth telling (e.g. the dpi had to be lowered).
    pub note: Option<String>,
}

fn fonts() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        // Generic names in SVGs ("sans-serif") get the journals' usual fonts.
        db.set_sans_serif_family(if cfg!(windows) || cfg!(target_os = "macos") { "Arial" } else { "Liberation Sans" });
        db.set_serif_family(if cfg!(windows) || cfg!(target_os = "macos") { "Times New Roman" } else { "Liberation Serif" });
        Arc::new(db)
    })
    .clone()
}

/// A length like "4.43in", "120mm", "300" in inches (None: no physical unit).
fn inches(v: &str) -> Option<f64> {
    let v = v.trim();
    let split = v.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(v.len());
    let n: f64 = v[..split].trim().parse().ok()?;
    let per_inch = match v[split..].trim() {
        "in" => 1.0,
        "mm" => 25.4,
        "cm" => 2.54,
        "pt" => 72.0,
        "pc" => 6.0,
        _ => return None,
    };
    (n > 0.0).then_some(n / per_inch)
}

/// The physical width (inches) and viewBox width the root `<svg>` declares.
fn declared(svg: &str) -> (Option<f64>, Option<f64>) {
    let Ok(doc) = roxmltree::Document::parse_with_options(svg, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }) else { return (None, None) };
    let root = doc.root_element();
    let w = root.attribute("width").and_then(inches);
    let vb = root.attribute("viewBox").and_then(|v| v.split([' ', ',']).filter(|s| !s.is_empty()).nth(2)?.parse::<f64>().ok()).filter(|w| *w > 0.0);
    (w, vb)
}

/// The SVG a master stands for (a picture is wrapped in one at 300 dpi).
fn master_svg(master: &Path) -> Result<String, String> {
    let data = std::fs::read(master).map_err(|e| format!("Couldn't read {}: {e}", master.display()))?;
    if is_svg(master) {
        return String::from_utf8(self_contained(master, data)).map_err(|_| "The SVG isn't UTF-8 text.".to_string());
    }
    let mime = picture_mime(&data).ok_or("Only PNG, JPEG, GIF and WebP pictures can be exported.")?;
    let size = imagesize::blob_size(&data).map_err(|e| format!("Couldn't read the picture's size: {e}"))?;
    let (w, h) = (size.width as f64, size.height as f64);
    Ok(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}in" height="{}in" viewBox="0 0 {w} {h}"><image width="{w}" height="{h}" href="data:{mime};base64,{}"/></svg>"#,
        w / DEFAULT_DPI,
        h / DEFAULT_DPI,
        base64::engine::general_purpose::STANDARD.encode(&data)
    ))
}

fn write_atomic(target: &Path, write: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    let tmp = target.with_file_name(format!(".{}.wren-export", target.file_name().and_then(|n| n.to_str()).unwrap_or("x")));
    write(&tmp).and_then(|_| std::fs::rename(&tmp, target).map_err(|e| e.to_string())).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Export `master` (an image on the images shelf) to `images/export/`.
pub fn export(master: &Path) -> Result<Export, String> {
    let Some(designs::Place::Current { shelf, designs: dir, stem }) = designs::place(master) else {
        return Err("Only images in the project's images/ folder can be exported.".into());
    };
    if *shelf != IMAGES {
        return Err("Only images in the project's images/ folder can be exported.".into());
    }
    let svg = master_svg(master)?;
    let opt = usvg::Options { resources_dir: Some(dir.clone()), fontdb: fonts(), font_family: "Arial".into(), ..Default::default() };
    let tree = usvg::Tree::from_str(&svg, &opt).map_err(|e| format!("The SVG couldn't be read: {e}"))?;
    let (sw, sh): (f64, f64) = (tree.size().width().into(), tree.size().height().into());

    // Output pixels and dpi: a physical width (e.g. width="4.43in") with a
    // viewBox in output pixels gives both; otherwise 300 dpi with at least
    // ~2400 px on the long side.
    let (phys, vb) = declared(&svg);
    let (mut scale, mut dpi) = match phys {
        Some(win) => {
            let mut dpi = vb.unwrap_or(sw) / win;
            if !(72.0..=1200.0).contains(&dpi) {
                dpi = DEFAULT_DPI;
            }
            ((win * dpi) / sw, dpi)
        }
        None => ((2400.0 / sw.max(sh)).clamp(1.0, DEFAULT_DPI / 96.0), DEFAULT_DPI),
    };
    let mut note = None;
    if sw * sh * scale * scale > MAX_PIXELS {
        let f = (MAX_PIXELS / (sw * sh * scale * scale)).sqrt();
        scale *= f;
        dpi *= f;
        note = Some(format!("The PNG and TIFF use {} dpi to stay under 80 megapixels.", dpi.round()));
    }
    let (w, h) = ((sw * scale).round().max(1.0) as u32, (sh * scale).round().max(1.0) as u32);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).ok_or("The image is too big to export.")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale((w as f64 / sw) as f32, (h as f64 / sh) as f32), &mut pixmap.as_mut());
    let rgba: Vec<u8> = pixmap.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }).collect();
    let dpi_n = dpi.round().max(1.0) as u32;

    let out = dir.join(EXPORT_DIR);
    std::fs::create_dir_all(&out).map_err(|e| format!("Couldn't make {}: {e}", out.display()))?;
    let mut files = Vec::new();

    let png = format!("{stem}.png");
    write_atomic(&out.join(&png), |t| {
        let f = std::fs::File::create(t).map_err(|e| e.to_string())?;
        let mut enc = png::Encoder::new(BufWriter::new(f), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let ppm = (dpi_n as f64 / 0.0254).round() as u32;
        enc.set_pixel_dims(Some(png::PixelDimensions { xppu: ppm, yppu: ppm, unit: png::Unit::Meter }));
        enc.write_header().and_then(|mut wr| wr.write_image_data(&rgba)).map_err(|e| format!("Couldn't write the PNG: {e}"))
    })?;
    files.push(png);

    let tif = format!("{stem}.tiff");
    write_atomic(&out.join(&tif), |t| {
        use tiff::encoder::{colortype::RGBA8, Compression, DeflateLevel, Rational, TiffEncoder};
        let f = std::fs::File::create(t).map_err(|e| e.to_string())?;
        let err = |e: tiff::TiffError| format!("Couldn't write the TIFF: {e}");
        let mut enc = TiffEncoder::new(BufWriter::new(f)).map_err(err)?.with_compression(Compression::Deflate(DeflateLevel::Balanced));
        let mut img = enc.new_image::<RGBA8>(w, h).map_err(err)?;
        img.resolution(tiff::tags::ResolutionUnit::Inch, Rational { n: dpi_n, d: 1 });
        img.write_data(&rgba).map_err(err)
    })?;
    files.push(tif);

    let pdf = format!("{stem}.pdf");
    let bytes = svg2pdf::to_pdf(&tree, svg2pdf::ConversionOptions::default(), svg2pdf::PageOptions { dpi: 96.0 }).map_err(|e| format!("Couldn't make the PDF: {e}"))?;
    write_atomic(&out.join(&pdf), |t| std::fs::write(t, &bytes).map_err(|e| e.to_string()))?;
    files.push(pdf);

    if is_svg(master) {
        let name = format!("{stem}.svg");
        write_atomic(&out.join(&name), |t| std::fs::write(t, svg.as_bytes()).map_err(|e| e.to_string()))?;
        files.push(name);
    }
    Ok(Export { dir: out.to_string_lossy().to_string(), files, width: w, height: h, dpi: dpi_n, note })
}

/// An image that got a new version after a turn, and its export.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ImageSnap {
    #[serde(flatten)]
    pub snap: designs::Snap,
    pub export: Option<Export>,
    pub error: Option<String>,
}

/// After an AI turn: copy the pictures an image tool made, keep a version of
/// every image changed since `since_ms`, and export each.
pub fn snapshot(cwd: &str, since_ms: u64, generated: &[String]) -> Vec<ImageSnap> {
    collect_generated(cwd, generated);
    designs::snapshot(&IMAGES, cwd, since_ms)
        .into_iter()
        .map(|snap| {
            let (export, error) = match export(&PathBuf::from(&snap.path)) {
                Ok(e) => (Some(e), None),
                Err(e) => (None, Some(e)),
            };
            ImageSnap { snap, export, error }
        })
        .collect()
}

/// The page Wren's browser panel shows for an image: the picture fitted to
/// the panel on a neutral ground; click = actual size.
pub fn image_page(file: &Path) -> String {
    let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let src: String = name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{t}</title>\n<style>:root{{color-scheme:light dark}}html,body{{margin:0;height:100%}}body{{display:grid;place-items:center;background-color:Canvas;background-image:conic-gradient(#8882 25%,transparent 0 50%,#8882 0 75%,transparent 0);background-size:20px 20px}}img{{display:block;max-width:calc(100vw - 32px);max-height:calc(100vh - 32px);background:#fff;box-shadow:0 1px 3px #0003,0 10px 30px #0002;cursor:zoom-in}}body.full{{display:block;overflow:auto}}body.full img{{max-width:none;max-height:none;margin:16px;cursor:zoom-out}}</style>\n</head>\n<body>\n<img src=\"{src}?view\" alt=\"{t}\" title=\"Click for actual size\">\n<script>document.querySelector('img').addEventListener('click',()=>document.body.classList.toggle('full'))</script>\n</body>\n</html>\n",
        t = esc(&name)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_1px() -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, 1, 1);
        enc.set_color(png::ColorType::Rgba);
        enc.write_header().unwrap().write_image_data(&[255, 0, 0, 255]).unwrap();
        out
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wren-images-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("images/assets")).unwrap();
        std::fs::canonicalize(d).unwrap()
    }

    #[test]
    fn units_and_declared_size() {
        assert_eq!(inches("2in"), Some(2.0));
        assert!((inches("25.4mm").unwrap() - 1.0).abs() < 1e-9);
        assert_eq!(inches("300"), None);
        assert_eq!(inches("50%"), None);
        assert_eq!(declared(r#"<svg xmlns="http://www.w3.org/2000/svg" width="4in" height="4in" viewBox="0 0 1200 1200"/>"#), (Some(4.0), Some(1200.0)));
    }

    #[test]
    fn versions_carry_their_pictures_and_exports_have_the_dpi() {
        let cwd = tmp("export");
        let cwd_s = cwd.to_string_lossy().to_string();
        std::fs::write(cwd.join("images/assets/cell.png"), png_1px()).unwrap();
        std::fs::write(cwd.join("images/assets/notes.txt"), "not a picture").unwrap();
        std::fs::write(cwd.join("secret.png"), png_1px()).unwrap();
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4in" height="2in" viewBox="0 0 1200 600"><rect width="1200" height="600" fill="#fff"/><image href="assets/cell.png" width="100" height="100"/><image xlink:href="../secret.png" width="1" height="1"/><image href="assets/notes.txt"/><text x="20" y="80" font-size="50">Hi</text></svg>"##;
        std::fs::write(cwd.join("images/abstract.svg"), svg).unwrap();
        // A preview next to the master isn't an image of its own.
        std::fs::write(cwd.join("images/abstract.png"), png_1px()).unwrap();

        let snaps = snapshot(&cwd_s, 0, &[]);
        assert_eq!(snaps.len(), 1, "{snaps:?}");
        assert_eq!(snaps[0].snap.file, "abstract.svg");
        let kept = std::fs::read_to_string(cwd.join("images/versions/abstract/v1.svg")).unwrap();
        assert!(kept.contains("data:image/png;base64,"), "{kept}");
        assert!(kept.contains(r#"xlink:href="../secret.png""#), "outside the folder stays a link");
        assert!(kept.contains(r#"href="assets/notes.txt""#), "non-pictures stay links");
        // Nothing changed: no new version.
        assert!(snapshot(&cwd_s, 0, &[]).is_empty());

        let e = snaps[0].export.as_ref().unwrap();
        assert_eq!((e.width, e.height, e.dpi), (1200, 600, 300));
        assert_eq!(e.files, vec!["abstract.png", "abstract.tiff", "abstract.pdf", "abstract.svg"]);
        let png = std::fs::read(cwd.join("images/export/abstract.png")).unwrap();
        let dec = png::Decoder::new(std::io::Cursor::new(&png)).read_info().unwrap();
        let dims = dec.info().pixel_dims.unwrap();
        assert_eq!((dec.info().width, dims.xppu), (1200, 11811));
        assert!(std::fs::read(cwd.join("images/export/abstract.pdf")).unwrap().starts_with(b"%PDF"));
        let tif = std::fs::read(cwd.join("images/export/abstract.tiff")).unwrap();
        assert!(tif.starts_with(b"II*\0") || tif.starts_with(b"MM\0*"));
        let _ = std::fs::remove_dir_all(cwd);
    }

    #[test]
    fn a_picture_master_is_exported_at_300_dpi() {
        let cwd = tmp("picture");
        std::fs::write(cwd.join("images/cover.png"), png_1px()).unwrap();
        let e = export(&cwd.join("images/cover.png")).unwrap();
        assert_eq!((e.width, e.dpi), (1, 300));
        assert_eq!(e.files, vec!["cover.png", "cover.tiff", "cover.pdf"]);
        assert!(export(&cwd.join("images/assets/../../images/assets")).is_err());
        let _ = std::fs::remove_dir_all(cwd);
    }

    #[test]
    fn only_image_tool_pictures_are_collected() {
        let cwd = tmp("collect");
        let made = cwd.join("home/generated_images/t1");
        std::fs::create_dir_all(&made).unwrap();
        std::fs::write(made.join("ig_1.png"), png_1px()).unwrap();
        std::fs::write(made.join("evil.txt"), "x").unwrap();
        std::fs::write(cwd.join("elsewhere.png"), png_1px()).unwrap();
        let paths: Vec<String> = [made.join("ig_1.png"), made.join("evil.txt"), cwd.join("elsewhere.png")].iter().map(|p| p.to_string_lossy().to_string()).collect();
        let cwd_s = cwd.to_string_lossy().to_string();
        assert_eq!(collect_generated(&cwd_s, &paths), vec!["ig_1.png"]);
        assert!(collect_generated(&cwd_s, &paths).is_empty(), "same picture twice is copied once");
        let _ = std::fs::remove_dir_all(cwd);
    }

    /// Manual check of the exporter: `WREN_EXPORT_SVG=<project>/images/x.svg
    /// cargo test export_a_file -- --nocapture` writes images/export/x.*.
    #[test]
    fn export_a_file() {
        let Ok(f) = std::env::var("WREN_EXPORT_SVG") else { return };
        println!("{:?}", export(Path::new(&f)));
    }

    #[test]
    fn the_viewer_page_escapes_the_name() {
        let p = image_page(Path::new("a<b>\".svg"));
        assert!(p.contains("a%3Cb%3E%22.svg?view") && p.contains("a&lt;b&gt;&quot;.svg") && !p.contains("a<b>"));
    }
}

//! Writing artwork into userdata/<id>/config/grid using Steam's naming.
use crate::model::{ArtKind, LogoPin};
use anyhow::{Context, Result};
use image::ImageFormat;
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// Extensions Steam picks up, in lookup priority order.
const EXTS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "ico", "gif"];

/// File stem for a slot, e.g. "123p", "123", "123_hero", "123_logo", "123_icon".
pub fn stem(appid: u32, kind: ArtKind) -> String {
    match kind {
        ArtKind::Grid => format!("{appid}p"),
        ArtKind::WideGrid => format!("{appid}"),
        ArtKind::Hero => format!("{appid}_hero"),
        ArtKind::Logo => format!("{appid}_logo"),
        ArtKind::Icon => format!("{appid}_icon"),
    }
}

/// Existing local file for the slot (any of png/jpg/jpeg/webp/ico), if any.
pub fn existing(grid_dir: &Path, appid: u32, kind: ArtKind) -> Option<PathBuf> {
    let s = stem(appid, kind);
    EXTS.iter().map(|e| grid_dir.join(format!("{s}.{e}"))).find(|p| p.is_file())
}

fn mime_format(mime: &str) -> Option<ImageFormat> {
    match mime.to_ascii_lowercase().as_str() {
        "image/png" | "image/apng" => Some(ImageFormat::Png),
        "image/jpeg" | "image/jpg" => Some(ImageFormat::Jpeg),
        "image/webp" => Some(ImageFormat::WebP),
        "image/gif" => Some(ImageFormat::Gif),
        "image/vnd.microsoft.icon" | "image/x-icon" => Some(ImageFormat::Ico),
        _ => None,
    }
}

fn to_png(bytes: &[u8], fmt: Option<ImageFormat>) -> Result<Vec<u8>> {
    let img = match fmt {
        Some(f) => image::load_from_memory_with_format(bytes, f),
        None => image::load_from_memory(bytes),
    }
    .context("decoding downloaded image")?;
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).context("encoding png")?;
    Ok(out)
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!(
        "{}.frostshelf-tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or("")
    ));
    std::fs::write(&tmp, data).with_context(|| format!("writing {}", tmp.display()))?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("renaming into {}", path.display()));
    }
    Ok(())
}

/// Save downloaded bytes into the slot. Removes other-extension files for that slot.
/// Static webp/ico/gif are converted to png; animated assets are kept as-is.
/// Logo and Icon are always png. Returns the written path.
pub fn save(grid_dir: &Path, appid: u32, kind: ArtKind, bytes: &[u8], mime: &str, animated: bool) -> Result<PathBuf> {
    std::fs::create_dir_all(grid_dir).with_context(|| format!("creating {}", grid_dir.display()))?;
    let fmt = image::guess_format(bytes).ok().or_else(|| mime_format(mime));
    let always_png = matches!(kind, ArtKind::Logo | ArtKind::Icon);

    let (ext, data): (&str, Vec<u8>) = match fmt {
        // Animated assets keep their bytes (APNG / animated webp / gif) — Steam plays them.
        Some(ImageFormat::Png) if animated || always_png => ("png", bytes.to_vec()),
        Some(ImageFormat::WebP) if animated && !always_png => ("webp", bytes.to_vec()),
        Some(ImageFormat::Gif) if animated && !always_png => ("gif", bytes.to_vec()),
        Some(ImageFormat::Png) => ("png", bytes.to_vec()),
        Some(ImageFormat::Jpeg) if !always_png => ("jpg", bytes.to_vec()),
        other => ("png", to_png(bytes, other)?),
    };

    let s = stem(appid, kind);
    let target = grid_dir.join(format!("{s}.{ext}"));
    for e in EXTS.iter().filter(|e| **e != ext) {
        let p = grid_dir.join(format!("{s}.{e}"));
        if p.is_file() {
            std::fs::remove_file(&p).with_context(|| format!("removing {}", p.display()))?;
        }
    }
    write_atomic(&target, &data)?;
    Ok(target)
}

/// Delete the slot's file(s).
pub fn remove(grid_dir: &Path, appid: u32, kind: ArtKind) -> Result<()> {
    let s = stem(appid, kind);
    for e in EXTS {
        let p = grid_dir.join(format!("{s}.{e}"));
        if p.is_file() {
            std::fs::remove_file(&p).with_context(|| format!("removing {}", p.display()))?;
        }
    }
    Ok(())
}

fn pin_name(pin: LogoPin) -> &'static str {
    match pin {
        LogoPin::BottomLeft => "BottomLeft",
        LogoPin::UpperLeft => "UpperLeft",
        LogoPin::CenterCenter => "CenterCenter",
        LogoPin::UpperCenter => "UpperCenter",
        LogoPin::BottomCenter => "BottomCenter",
    }
}

/// Write {appid}.json logo placement used by the library hero.
pub fn write_logo_position(grid_dir: &Path, appid: u32, pin: LogoPin, width_pct: f32) -> Result<()> {
    std::fs::create_dir_all(grid_dir).with_context(|| format!("creating {}", grid_dir.display()))?;
    let v = serde_json::json!({
        "nVersion": 1,
        "logoPosition": {
            "pinnedPosition": pin_name(pin),
            "nWidthPct": width_pct as f64,
            "nHeightPct": 100.0,
        }
    });
    let data = serde_json::to_vec(&v)?;
    write_atomic(&grid_dir.join(format!("{appid}.json")), &data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn tmp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("frostshelf-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn encode(fmt: ImageFormat) -> Vec<u8> {
        let img = RgbaImage::from_fn(6, 9, |x, y| Rgba([x as u8 * 40, y as u8 * 25, 128, 255]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img).write_to(&mut Cursor::new(&mut out), fmt).unwrap();
        out
    }

    #[test]
    fn stems() {
        assert_eq!(stem(42, ArtKind::Grid), "42p");
        assert_eq!(stem(42, ArtKind::WideGrid), "42");
        assert_eq!(stem(42, ArtKind::Hero), "42_hero");
        assert_eq!(stem(42, ArtKind::Logo), "42_logo");
        assert_eq!(stem(42, ArtKind::Icon), "42_icon");
    }

    #[test]
    fn save_replace_and_convert() {
        let d = tmp_dir("save");
        let png = encode(ImageFormat::Png);
        let webp = encode(ImageFormat::WebP);

        let p = save(&d, 1234, ArtKind::Grid, &png, "image/png", false).unwrap();
        assert_eq!(p, d.join("1234p.png"));
        assert_eq!(existing(&d, 1234, ArtKind::Grid), Some(p.clone()));
        assert_eq!(std::fs::read(&p).unwrap(), png);

        // Animated webp kept as-is, old png removed.
        let p2 = save(&d, 1234, ArtKind::Grid, &webp, "image/png", true).unwrap();
        assert_eq!(p2, d.join("1234p.webp"));
        assert!(!d.join("1234p.png").exists());
        assert_eq!(std::fs::read(&p2).unwrap(), webp);

        // Static webp (mislabelled mime) is detected and converted to png; webp removed.
        let p3 = save(&d, 1234, ArtKind::Grid, &webp, "image/jpeg", false).unwrap();
        assert_eq!(p3, d.join("1234p.png"));
        assert!(!d.join("1234p.webp").exists());
        let back = image::load_from_memory(&std::fs::read(&p3).unwrap()).unwrap();
        assert_eq!((back.width(), back.height()), (6, 9));
        assert_eq!(image::guess_format(&std::fs::read(&p3).unwrap()).unwrap(), ImageFormat::Png);

        // Jpeg kept as .jpg.
        let jpg = encode(ImageFormat::Jpeg);
        let p4 = save(&d, 1234, ArtKind::Hero, &jpg, "image/jpeg", false).unwrap();
        assert_eq!(p4, d.join("1234_hero.jpg"));

        // Logo: even animated webp / jpeg ends up as png.
        let p5 = save(&d, 1234, ArtKind::Logo, &webp, "image/webp", true).unwrap();
        assert_eq!(p5, d.join("1234_logo.png"));
        let p6 = save(&d, 1234, ArtKind::Icon, &jpg, "image/jpeg", false).unwrap();
        assert_eq!(p6, d.join("1234_icon.png"));

        remove(&d, 1234, ArtKind::Grid).unwrap();
        assert_eq!(existing(&d, 1234, ArtKind::Grid), None);
        assert!(existing(&d, 1234, ArtKind::Hero).is_some());

        // No temp files left behind.
        let leftovers: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("frostshelf-tmp"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn logo_json() {
        let d = tmp_dir("logo");
        write_logo_position(&d, 777, LogoPin::UpperCenter, 42.5).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(d.join("777.json")).unwrap()).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"nVersion":1,"logoPosition":{"pinnedPosition":"UpperCenter","nWidthPct":42.5,"nHeightPct":100.0}})
        );
        write_logo_position(&d, 777, LogoPin::BottomLeft, 50.0).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(d.join("777.json")).unwrap()).unwrap();
        assert_eq!(v["logoPosition"]["pinnedPosition"], "BottomLeft");
        let _ = std::fs::remove_dir_all(&d);
    }
}

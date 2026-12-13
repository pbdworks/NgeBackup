use crate::classify::{is_heic_ext, is_photo_ext, is_raw_ext, is_video_ext, scan_and_classify, MediaKind};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use xxhash_rust::xxh3::xxh3_64;

const THUMB_WIDTH: u32 = 320;
const EXIF_THUMB_SCAN_LIMIT: usize = 128 * 1024; // 128 KiB
const RAW_FAST_SCAN_LIMIT: usize = 512 * 1024; // 512 KiB
const RAW_SCAN_LIMIT: usize = 4 * 1024 * 1024; // 4 MiB
const EMBEDDED_PASSTHROUGH_LIMIT: usize = 192 * 1024; // 192 KiB

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaItem {
    pub path: PathBuf,
    pub name: String,
    pub kind: MediaKind,
    pub size: u64,
    pub mtime_secs: i64,
    pub duration_secs: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// Single-pass scan returning `(photo_count, video_count, media_bytes, media_items)`.
pub fn scan_card_media(card_root: &Path) -> Result<(usize, usize, u64, Vec<MediaItem>)> {
    let planned = scan_and_classify(card_root)?;
    let mut photos = 0usize;
    let mut videos = 0usize;
    let mut media_bytes = 0u64;
    let mut items = Vec::with_capacity(planned.len());

    for pf in planned {
        media_bytes = media_bytes.saturating_add(pf.size);
        if pf.sidecar_of.is_some() {
            continue;
        }
        match pf.kind {
            MediaKind::Photo => photos += 1,
            MediaKind::Video => videos += 1,
        }
        let name = pf
            .src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
            .to_string();
        items.push(MediaItem {
            path: pf.src,
            name,
            kind: pf.kind,
            size: pf.size,
            mtime_secs: pf.mtime_secs,
            duration_secs: None,
            width: None,
            height: None,
        });
    }
    Ok((photos, videos, media_bytes, items))
}

pub fn list_media_items(card_root: &Path) -> Result<Vec<MediaItem>> {
    Ok(scan_card_media(card_root)?.3)
}

#[derive(Debug, Deserialize)]
struct FfprobeOutput {
    streams: Option<Vec<FfprobeStream>>,
    format: Option<FfprobeFormat>,
}

#[derive(Debug, Deserialize)]
struct FfprobeStream {
    width: Option<u32>,
    height: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct FfprobeFormat {
    duration: Option<String>,
}

pub fn probe_video_metadata(path: &Path) -> Option<(Option<f64>, Option<u32>, Option<u32>)> {
    let out = Command::new("ffprobe")
        .args(["-v", "quiet", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let parsed: FfprobeOutput = serde_json::from_slice(&out.stdout).ok()?;
    let duration = parsed
        .format
        .and_then(|f| f.duration)
        .and_then(|s| s.parse::<f64>().ok());
    let (width, height) = parsed
        .streams
        .unwrap_or_default()
        .into_iter()
        .find_map(|s| match (s.width, s.height) {
            (Some(w), Some(h)) => Some((Some(w), Some(h))),
            _ => None,
        })
        .unwrap_or((None, None));
    Some((duration, width, height))
}

pub struct Thumbnailer {
    thumbs_dir: PathBuf,
}

impl Thumbnailer {
    pub fn new(cache_dir: &Path) -> Self {
        let thumbs_dir = cache_dir.join("thumbs");
        let _ = fs::create_dir_all(&thumbs_dir);
        Self { thumbs_dir }
    }

    pub fn cache_path_for(&self, path: &Path) -> Option<PathBuf> {
        let meta = fs::metadata(path).ok()?;
        let size = meta.len();
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let key_input = format!("{}|{}|{}", path.to_string_lossy(), size, mtime);
        let key = format!("{:016x}", xxh3_64(key_input.as_bytes()));
        Some(self.thumbs_dir.join(format!("{key}.jpg")))
    }

    pub fn get_thumbnail(&self, path: &Path) -> Option<PathBuf> {
        let out_path = self.cache_path_for(path)?;
        if out_path.exists() {
            return Some(out_path);
        }

        let _ = fs::create_dir_all(&self.thumbs_dir);
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())?;

        if is_heic_ext(&ext) {
            return None;
        } else if is_raw_ext(&ext) {
            generate_raw_thumb(path, &out_path)?;
        } else if is_photo_ext(&ext) {
            generate_image_thumb(path, &ext, &out_path)?;
        } else if is_video_ext(&ext) {
            generate_video_thumb(path, &out_path)?;
        } else {
            return None;
        }

        if out_path.exists() {
            Some(out_path)
        } else {
            None
        }
    }
}

pub fn write_jpeg_bytes_atomic(bytes: &[u8], out_path: &Path) -> Option<()> {
    if !bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return None;
    }
    if let Some(parent) = out_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = out_path.with_extension("tmp.jpg");
    if fs::write(&tmp, bytes).is_ok() {
        if fs::rename(&tmp, out_path).is_ok() {
            return Some(());
        }
        let _ = fs::remove_file(&tmp);
    }
    None
}

fn read_prefix(path: &Path, limit: usize) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let mut buf = vec![0u8; limit];
    let mut total = 0usize;
    while total < limit {
        let n = file.read(&mut buf[total..]).ok()?;
        if n == 0 {
            break;
        }
        total += n;
    }
    buf.truncate(total);
    Some(buf)
}

fn extract_embedded_jpeg(data: &[u8], start_offset: usize, min_len: usize) -> Option<&[u8]> {
    let mut i = start_offset;
    while i + 3 < data.len() {
        if data[i] == 0xFF && data[i + 1] == 0xD8 && data[i + 2] == 0xFF {
            let mut j = i + 3;
            while j + 1 < data.len() {
                if data[j] == 0xFF && data[j + 1] == 0xD9 {
                    let slice = &data[i..=j + 1];
                    if slice.len() >= min_len
                        && image::load_from_memory_with_format(slice, image::ImageFormat::Jpeg)
                            .is_ok()
                    {
                        return Some(slice);
                    }
                }
                j += 1;
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    None
}

fn find_largest_embedded_jpeg(data: &[u8], min_len: usize) -> Option<(&[u8], image::DynamicImage)> {
    let mut best: Option<(&[u8], image::DynamicImage)> = None;
    let mut best_pixels = 0u64;

    let mut i = 0usize;
    while i + 3 < data.len() {
        if data[i] == 0xFF && data[i + 1] == 0xD8 && data[i + 2] == 0xFF {
            let mut j = i + 3;
            while j + 1 < data.len() {
                if data[j] == 0xFF && data[j + 1] == 0xD9 {
                    let slice = &data[i..=j + 1];
                    if slice.len() >= min_len {
                        if let Ok(img) =
                            image::load_from_memory_with_format(slice, image::ImageFormat::Jpeg)
                        {
                            let pixels = (img.width() as u64) * (img.height() as u64);
                            if pixels > best_pixels {
                                best_pixels = pixels;
                                best = Some((slice, img));
                            }
                            break;
                        }
                    }
                }
                j += 1;
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    best
}

fn save_resized_jpeg(img: image::DynamicImage, out_path: &Path) -> Option<()> {
    let resized = if img.width() > THUMB_WIDTH || img.height() > THUMB_WIDTH {
        img.resize(THUMB_WIDTH, THUMB_WIDTH, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let tmp = out_path.with_extension("tmp.jpg");
    if resized.to_rgb8().save_with_format(&tmp, image::ImageFormat::Jpeg).is_ok() {
        if fs::rename(&tmp, out_path).is_ok() {
            return Some(());
        }
        let _ = fs::remove_file(&tmp);
    }
    None
}

fn generate_image_thumb(path: &Path, ext: &str, out_path: &Path) -> Option<()> {
    if matches!(ext, "jpg" | "jpeg") {
        if let Some(head) = read_prefix(path, EXIF_THUMB_SCAN_LIMIT) {
            if let Some(embedded) = extract_embedded_jpeg(&head, 2, 1024) {
                if write_jpeg_bytes_atomic(embedded, out_path).is_some() {
                    return Some(());
                }
            }
        }
    }
    let img = image::open(path).ok()?;
    save_resized_jpeg(img, out_path)
}

fn generate_raw_thumb(path: &Path, out_path: &Path) -> Option<()> {
    let fast_buf = read_prefix(path, RAW_FAST_SCAN_LIMIT)?;
    if let Some((slice, img)) = find_largest_embedded_jpeg(&fast_buf, 4096) {
        if slice.len() <= EMBEDDED_PASSTHROUGH_LIMIT {
            if write_jpeg_bytes_atomic(slice, out_path).is_some() {
                return Some(());
            }
        }
        return save_resized_jpeg(img, out_path);
    }

    if fast_buf.len() < RAW_FAST_SCAN_LIMIT {
        return None;
    }

    let full_buf = read_prefix(path, RAW_SCAN_LIMIT)?;
    let (slice, img) = find_largest_embedded_jpeg(&full_buf, 4096)?;
    if slice.len() <= EMBEDDED_PASSTHROUGH_LIMIT {
        if write_jpeg_bytes_atomic(slice, out_path).is_some() {
            return Some(());
        }
    }
    save_resized_jpeg(img, out_path)
}

fn run_ffmpeg_thumb(path: &Path, out_path: &Path, seek_secs: &str) -> bool {
    let tmp = out_path.with_extension("tmp.jpg");
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-ss",
            seek_secs,
            "-i",
        ])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=320:-1",
            "-f",
            "image2",
        ])
        .arg(&tmp)
        .output();

    match status {
        Ok(output) if output.status.success() && tmp.exists() => {
            if fs::rename(&tmp, out_path).is_ok() {
                true
            } else {
                let _ = fs::remove_file(&tmp);
                false
            }
        }
        _ => {
            let _ = fs::remove_file(&tmp);
            false
        }
    }
}

fn generate_video_thumb(path: &Path, out_path: &Path) -> Option<()> {
    if run_ffmpeg_thumb(path, out_path, "1") || run_ffmpeg_thumb(path, out_path, "0") {
        Some(())
    } else {
        None
    }
}

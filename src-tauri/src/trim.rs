//! Video › Trim & crop and Audio › Trim: a window (ui/trim-editor.html) where parts
//! of a video or a sound file are marked to keep, or to cut out, and saved as
//! new files next to the original (which is never changed).
//!
//! * Several parts at once: each saved as its own file ("clip - 1.mp4"), or
//!   joined into one ("clip (trimmed).mp4"). "Cut out" keeps everything else.
//! * Crop (video): the same rectangle on every part.
//! * Saving is quick and leaves the picture untouched where it can (smart
//!   cut, as Trimothy does it): only the frames from a cut to the next
//!   keyframe are re-encoded, the rest is copied. A result that doesn't check
//!   out (length, decoding across each seam) is made again by re-encoding.
//!   Crop, another format, or a codec that can't be cut in place re-encode.
//! * Sound files are cut in place (nothing re-encoded) unless the format changes.
//!
//! The window asks `trim_plan` for what will be saved after every change, and
//! Save runs `steps` from the same plan, so what it says is what happens.
//! The command line and MCP use the same plan (`--to trim --parts …`).

use crate::convert::{self, s, Op, Step, TempDir};
use crate::tools::{self, Tool};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};

/// An in-point this close to a keyframe is cut there without re-encoding.
const KEY_TOL: f64 = 0.04;
/// Parts shorter than this are dropped.
const MIN_PART: f64 = 0.1;
/// Containers the picture can be copied into as it is.
const COPY_CONTAINERS: &[&str] = &["mp4", "m4v", "mov", "mkv"];
/// Video codecs the smart cut can re-encode a head for.
const SMART_CODECS: &[&str] = &["h264", "hevc"];
/// Video containers "Same as original" keeps (others become MP4).
const VIDEO_SAME: &[&str] = &["mp4", "m4v", "mov", "mkv", "webm"];

// ---------- what is asked ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// The parts are kept.
    #[default]
    Keep,
    /// The parts are cut out; the rest is kept and joined.
    Cut,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Part {
    /// Seconds from the start.
    pub a: f64,
    pub b: f64,
    /// File name for this part (separate files); empty: "<name> - N".
    #[serde(default)]
    pub name: String,
}

/// A crop in the shown picture's pixels (after any turn the camera recorded).
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// What to save, from the window, the command line or MCP.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    #[serde(default)]
    pub mode: Mode,
    pub parts: Vec<Part>,
    /// Several kept parts go into one file.
    #[serde(default)]
    pub join: bool,
    /// "same", or a format id from `formats`.
    #[serde(default = "same")]
    pub format: String,
    #[serde(default)]
    pub crop: Option<Crop>,
    /// One name for the joined result (or the single part); empty: "<name> (trimmed)", or "<name> (cropped)" when nothing is cut.
    #[serde(default)]
    pub name: String,
}

fn same() -> String {
    "same".into()
}

// ---------- what the file is ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Video,
    Audio,
}

/// What Trim needs to know about a file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub kind: Kind,
    pub ext: String,
    pub duration: f64,
    /// The picture as shown (a phone video recorded sideways is shown upright).
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub pix_fmt: Option<String>,
    pub audio_kbps: Option<u32>,
    /// Longest gap between keyframes seen at the start (seconds), when measured.
    pub key_gap: Option<f64>,
}

impl Media {
    fn has_audio(&self) -> bool {
        self.acodec.is_some()
    }
    /// The picture can be cut in place: H.264/H.265, 8-bit 4:2:0, in MP4/MOV/MKV.
    fn smart_ok(&self) -> bool {
        self.kind == Kind::Video
            && COPY_CONTAINERS.contains(&self.ext.as_str())
            && self.vcodec.as_deref().is_some_and(|c| SMART_CODECS.contains(&c))
            && self.pix_fmt.as_deref().is_none_or(|p| p == "yuv420p" || p == "yuvj420p")
    }
}

/// Reads a file's streams, the shown picture size and its pixel format.
pub fn media(path: &Path) -> Result<Media, String> {
    let ff = tools::require(Tool::Ffmpeg)?;
    let out = tools::command(&ff)
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Couldn't start FFmpeg: {e}"))?;
    let text = String::from_utf8_lossy(&out.stderr);
    media_from(&text, path)
}

fn media_from(text: &str, path: &Path) -> Result<Media, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut p = crate::video::probe_text(text);
    if p.video.is_none() && p.audio.is_none() {
        return Err("FFmpeg couldn't read this file.".into());
    }
    let audio_ext = crate::wheel::family_of(&ext).is_some_and(|(f, _)| f == "audio");
    let kind = if p.video.is_some() && !audio_ext { Kind::Video } else { Kind::Audio };
    // The first video stream's pixel format ("h264 (High), yuv420p(tv, bt709), …").
    let pix_fmt = text
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("Stream #") && l.contains(": Video: ") && !l.contains("(attached pic)"))
        .and_then(|l| l.split(": Video: ").nth(1))
        .and_then(|rest| rest.split(", ").nth(1))
        .map(|f| f.split('(').next().unwrap_or(f).trim().to_string());
    // Recorded sideways: FFmpeg turns it upright when it decodes, so crops are in the upright picture.
    let turned = text.lines().any(|l| {
        let l = l.trim();
        l.contains("rotation of") && (l.contains("90.00") || l.contains("270.00"))
    });
    if turned {
        std::mem::swap(&mut p.width, &mut p.height);
    }
    let duration = p.duration.unwrap_or(0.0);
    if duration <= 0.0 {
        return Err("This file doesn't say how long it is, so it can't be trimmed.".into());
    }
    Ok(Media {
        kind,
        ext,
        duration,
        width: p.width,
        height: p.height,
        fps: p.fps.unwrap_or(30.0),
        vcodec: if kind == Kind::Video { p.video } else { None },
        acodec: p.audio,
        pix_fmt: if kind == Kind::Video { pix_fmt } else { None },
        audio_kbps: p.audio_kbps,
        key_gap: None,
    })
}

// ---------- the plan ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    /// Nothing re-encoded (sound, or video cut on keyframes).
    Copy,
    /// Video: frames from each cut to the next keyframe re-encoded, the rest copied.
    Smart,
    /// Everything re-encoded.
    Encode,
}

/// One file the plan saves.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Output {
    pub stem: String,
    pub ext: String,
    /// (from, to) in seconds, in order; joined when more than one.
    pub segments: Vec<(f64, f64)>,
    pub seconds: f64,
}

/// What will be saved, as the window shows it and Save runs it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub outputs: Vec<Output>,
    pub kept: f64,
    pub removed: f64,
    pub method: Method,
    /// How it saves, in words (the window shows this line as it is).
    pub how: String,
    /// The crop, evened out to what the encoder takes.
    pub crop: Option<Crop>,
    /// Saving now would only write the same file again (the whole file, nothing changed).
    pub unchanged: bool,
    /// The whole length is kept and only the picture is cropped.
    pub crop_only: bool,
    /// The parts that are kept, merged and in order.
    pub kept_parts: Vec<(f64, f64)>,
}

/// The parts that end up in the result: sorted, inside the file, overlaps merged.
pub fn kept_parts(ask: &Ask, duration: f64) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = ask
        .parts
        .iter()
        .map(|p| (p.a.min(p.b).clamp(0.0, duration), p.a.max(p.b).clamp(0.0, duration)))
        .filter(|(a, b)| b - a >= MIN_PART)
        .collect();
    v.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (a, b) in v {
        match merged.last_mut() {
            Some(last) if a <= last.1 + 0.001 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    if ask.mode == Mode::Keep {
        return merged;
    }
    let mut kept = Vec::new();
    let mut t = 0.0;
    for (a, b) in merged {
        if a - t >= MIN_PART {
            kept.push((t, a));
        }
        t = b;
    }
    if duration - t >= MIN_PART {
        kept.push((t, duration));
    }
    kept
}

/// The choices for "Save as": (id, label) and the one picked at first.
pub fn formats(m: &Media) -> (Vec<(String, String)>, String) {
    let f = |id: &str, label: &str| (id.to_string(), label.to_string());
    let mut v = Vec::new();
    match m.kind {
        Kind::Video => {
            let keeps = VIDEO_SAME.contains(&m.ext.as_str());
            if keeps {
                v.push(f("same", &format!("Same as original ({})", m.ext.to_uppercase())));
            }
            v.extend([f("mp4", "MP4"), f("webm", "WEBM"), f("mov", "MOV"), f("gif", "GIF")]);
            if m.has_audio() {
                v.push(f("mp3", "MP3 (sound only)"));
            }
            (v, if keeps { "same".into() } else { "mp4".into() })
        }
        Kind::Audio => {
            v.push(f("same", &format!("Same as original ({})", m.ext.to_uppercase())));
            v.extend([f("mp3", "MP3"), f("wav", "WAV"), f("flac", "FLAC"), f("m4a", "M4A"), f("opus", "OPUS")]);
            (v, "same".into())
        }
    }
}

/// The extension a format id writes for this file.
fn out_ext(m: &Media, format: &str) -> Result<String, String> {
    let (list, _) = formats(m);
    if !list.iter().any(|(id, _)| id == format) {
        return Err(format!("This file can't be saved as \"{format}\" here."));
    }
    Ok(match format {
        "same" => if m.ext == "m4v" { "mp4".into() } else { m.ext.clone() },
        other => other.to_string(),
    })
}

/// A name that is safe as a file name; empty means `fallback`.
fn clean_name(name: &str, fallback: &str) -> String {
    let n: String = name
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches('.')
        .chars()
        .take(120)
        .collect();
    if n.trim().is_empty() { fallback.to_string() } else { n.trim().to_string() }
}

fn secs(t: f64) -> String {
    format!("{t:.1} s")
}

/// The crop on even numbers (4:2:0 video needs them), inside the picture.
fn even_crop(c: Crop, m: &Media) -> Result<Crop, String> {
    let (fw, fh) = (m.width.max(2), m.height.max(2));
    let x = (c.x.min(fw - 2)) & !1;
    let y = (c.y.min(fh - 2)) & !1;
    let w = (c.w.min(fw - x)).max(2) & !1;
    let h = (c.h.min(fh - y)).max(2) & !1;
    if w < 16 || h < 16 {
        return Err("The crop is too small (16 pixels at least on each side).".into());
    }
    Ok(Crop { x, y, w, h })
}

/// What saving `ask` makes of the file at `path`.
pub fn plan(path: &Path, m: &Media, ask: &Ask) -> Result<Plan, String> {
    let (_, stem, _) = convert::split(path);
    let kept = kept_parts(ask, m.duration);
    if kept.is_empty() {
        return Err(if ask.mode == Mode::Cut { "Nothing would be left: the parts cut out cover the whole file.".into() } else { "Mark a part to keep (at least 0.1 s).".into() });
    }
    let total: f64 = kept.iter().map(|(a, b)| b - a).sum();
    // "Same as original" for a file whose container can't be kept (AVI…): the first choice instead.
    let (offered, first) = formats(m);
    let format = if ask.format == "same" && !offered.iter().any(|(id, _)| id == "same") { first } else { ask.format.clone() };
    let renamed = format != ask.format;
    let ext = out_ext(m, &format)?;
    let crop = match (m.kind, ask.crop) {
        (Kind::Video, Some(c)) if !(c.x == 0 && c.y == 0 && c.w >= m.width && c.h >= m.height) => Some(even_crop(c, m)?),
        _ => None,
    };
    let same_format = format == "same";
    let whole = kept.len() == 1 && kept[0].0 < 0.05 && kept[0].1 > m.duration - 0.05;
    let unchanged = whole && same_format && crop.is_none();
    // MP3 is sound only: the crop changes nothing there.
    let crop_only = whole && crop.is_some() && ext != "mp3";

    // Separate files: only for kept parts (Cut always joins what's left).
    let separate = ask.mode == Mode::Keep && kept.len() > 1 && !ask.join;
    let outputs: Vec<Output> = if separate {
        // Names follow the parts as the window numbers them (by start time).
        let mut named: Vec<&Part> = ask.parts.iter().collect();
        named.sort_by(|x, y| x.a.min(x.b).total_cmp(&y.a.min(y.b)));
        kept.iter()
            .enumerate()
            .map(|(i, &(a, b))| {
                let given = named.iter().find(|p| (p.a.min(p.b) - a).abs() < 0.01).map(|p| p.name.as_str()).unwrap_or("");
                Output { stem: clean_name(given, &format!("{stem} - {}", i + 1)), ext: ext.clone(), segments: vec![(a, b)], seconds: b - a }
            })
            .collect()
    } else {
        vec![Output { stem: clean_name(&ask.name, &format!("{stem} ({})", if crop_only { "cropped" } else { "trimmed" })), ext: ext.clone(), segments: kept.clone(), seconds: total }]
    };

    let joins = outputs.iter().any(|o| o.segments.len() > 1);
    let (method, how) = match m.kind {
        Kind::Audio if same_format => (
            Method::Copy,
            if joins { "Quick, sound untouched: cut in place and joined, nothing re-encoded.".to_string() } else { "Quick, sound untouched: cut in place, nothing re-encoded.".to_string() },
        ),
        Kind::Audio => (Method::Encode, format!("Re-encoded to {}.", ext.to_uppercase())),
        Kind::Video if ext == "mp3" => (Method::Encode, "Sound only, as MP3.".to_string()),
        Kind::Video if ext == "gif" => {
            let w = crate::settings::get().quality.gif_width;
            (Method::Encode, format!("Made into a GIF: at most {w} px wide, 15 frames a second, no sound."))
        }
        Kind::Video => {
            let codec_word = if ext == "webm" { "VP9" } else { "H.264" };
            let why = if crop.is_some() {
                Some("Crop is on".to_string())
            } else if renamed {
                Some(format!("{} becomes {}", m.ext.to_uppercase(), ext.to_uppercase()))
            } else if !same_format {
                Some("another format".to_string())
            } else if !m.smart_ok() {
                let c = m.vcodec.as_deref().unwrap_or("this codec").to_uppercase();
                Some(if COPY_CONTAINERS.contains(&m.ext.as_str()) { format!("{c} can't be cut in place") } else { format!("{} files can't be cut in place", m.ext.to_uppercase()) })
            } else {
                None
            };
            match why {
                Some(why) => (Method::Encode, format!("Re-encoded ({why}) to {codec_word} at the Balanced video quality. Every frame is encoded, so it takes a while.")),
                None => {
                    // Each cut inside the video re-encodes a few frames, up to the nearest keyframe;
                    // a part from the very start or to the very end doesn't.
                    let heads = outputs
                        .iter()
                        .flat_map(|o| o.segments.iter())
                        .map(|(a, b)| usize::from(*a > 0.05) + usize::from(*b < m.duration - 0.05))
                        .sum::<usize>();
                    let gap = m.key_gap.map(|g| format!("up to {g:.1} s here")).unwrap_or_else(|| "a few seconds at most".into());
                    let sound = match (m.has_audio(), joins) {
                        (false, _) => "",
                        (true, false) => " Sound copied.",
                        (true, true) => " Sound re-encoded (AAC 256 kbps) so the pieces join cleanly.",
                    };
                    if heads == 0 {
                        (Method::Copy, format!("Quick, picture untouched: copied as it is, nothing re-encoded.{sound}"))
                    } else {
                        let cuts = if heads == 1 { "the cut".to_string() } else { format!("each of the {heads} cuts") };
                        (Method::Smart, format!("Quick, picture untouched. Only the frames between {cuts} and the nearest keyframe ({gap}) are re-encoded; the rest is copied.{sound}"))
                    }
                }
            }
        }
    };
    Ok(Plan { outputs, kept: total, removed: m.duration - total, method, how, crop, unchanged, crop_only, kept_parts: kept })
}

/// The steps that save a plan (one per output file).
pub fn steps(path: &Path, m: &Media, ask: &Ask) -> Result<Vec<Step>, String> {
    let p = plan(path, m, ask)?;
    if p.unchanged {
        return Err("That's the whole file: mark a part, cut one out, or crop first.".into());
    }
    let (dir, _, _) = convert::split(path);
    let q = crate::settings::get().quality;
    Ok(p.outputs
        .iter()
        .map(|o| Step {
            inputs: vec![path.to_path_buf()],
            dir: dir.clone(),
            stem: o.stem.clone(),
            ext: o.ext.clone(),
            folder: false,
            op: Op::Trim(Box::new(Job { media: m.clone(), segments: o.segments.clone(), method: p.method, crop: p.crop, gif_width: q.gif_width, mp3: q.mp3 })),
        })
        .collect())
}

/// Trim targets: the wheel opens the window for them; the command line and MCP pass parts.
pub fn is_trim(target_id: &str) -> bool {
    matches!(target_id, "video.trim" | "audio.trim")
}

/// The command line and MCP: the same plan for each file.
pub fn plan_files(files: &[PathBuf], ask: &Ask) -> Result<Vec<Step>, String> {
    let mut out = Vec::new();
    for f in files {
        let mut m = media(f)?;
        if m.kind == Kind::Video {
            m.key_gap = key_gap(f);
        }
        out.extend(steps(f, &m, ask).map_err(|e| format!("{}: {e}", crate::engine::file_name(f)))?);
    }
    Ok(out)
}

// ---------- running ----------

/// One output of a trim, run as a step.
#[derive(Debug, Clone)]
pub struct Job {
    pub media: Media,
    pub segments: Vec<(f64, f64)>,
    pub method: Method,
    pub crop: Option<Crop>,
    pub gif_width: u32,
    pub mp3: u32,
}

fn f6(v: f64) -> String {
    format!("{:.6}", v.max(0.0))
}

/// `-ss a -t len -i file` for each segment but the last, which `run_ffmpeg_pre` adds itself.
fn inputs_before(input: &Path, segments: &[(f64, f64)]) -> Vec<String> {
    let mut before = Vec::new();
    for (i, (a, b)) in segments.iter().enumerate() {
        before.extend(s(&["-ss", &f6(*a), "-t", &f6(b - a)]));
        if i + 1 < segments.len() {
            before.push("-i".into());
            before.push(input.to_string_lossy().into_owned());
        }
    }
    before
}

pub fn run(job: &Job, input: &Path, output: &Path, progress: &mut dyn FnMut(f64)) -> Result<PathBuf, String> {
    let ext = output.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    log::info!("trim {}: {:?} {:?} -> {}", input.display(), job.method, job.segments, output.display());
    match (job.media.kind, job.method) {
        (Kind::Audio, Method::Copy) => match audio_copy(job, input, output, progress) {
            Err(e) if e != crate::procs::CANCELLED => {
                log::warn!("trim: copying the sound didn't work ({e}); re-encoding it");
                let _ = std::fs::remove_file(output);
                encode(job, input, output, &ext, progress)
            }
            r => r,
        },
        (Kind::Video, Method::Copy | Method::Smart) => match smart(job, input, output, &ext, progress) {
            Err(e) if e != crate::procs::CANCELLED => {
                log::warn!("trim: the quick cut didn't check out ({e}); re-encoding instead");
                let _ = std::fs::remove_file(output);
                encode(job, input, output, &ext, progress)
            }
            r => r,
        },
        _ => encode(job, input, output, &ext, progress),
    }?;
    Ok(output.to_path_buf())
}

/// Sound cut without re-encoding: each part copied, then joined by FFmpeg's concat demuxer.
fn audio_copy(job: &Job, input: &Path, output: &Path, progress: &mut dyn FnMut(f64)) -> Result<(), String> {
    let base = s(&["-map", "0:a:0", "-c", "copy", "-map_metadata", "0"]);
    if let [(a, b)] = job.segments[..] {
        return convert::run_ffmpeg_pre(&s(&["-ss", &f6(a), "-t", &f6(b - a)]), input, &base, output, Some(b - a), progress);
    }
    let tmp = TempDir::new("trim")?;
    let ext = output.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let mut list = String::new();
    let n = job.segments.len() as f64;
    for (i, (a, b)) in job.segments.iter().enumerate() {
        let part = tmp.0.join(format!("part{i}.{ext}"));
        convert::run_ffmpeg_pre(&s(&["-ss", &f6(*a), "-t", &f6(b - a)]), input, &base, &part, Some(b - a), &mut |f| progress((i as f64 + f) / (n + 1.0)))?;
        list.push_str(&format!("file '{}'\n", part.to_string_lossy().replace('\\', "/").replace('\'', "'\\''")));
    }
    let list_path = tmp.0.join("list.txt");
    std::fs::write(&list_path, list).map_err(|e| e.to_string())?;
    let total = job.segments.iter().map(|(a, b)| b - a).sum::<f64>();
    convert::run_ffmpeg_pre(&s(&["-f", "concat", "-safe", "0"]), &list_path, &s(&["-c", "copy"]), output, Some(total), &mut |f| progress((n + f) / (n + 1.0)))?;
    check_length(output, total, job.segments.len())
}

/// Everything re-encoded in one FFmpeg run: each part read by its own seek, then joined, cropped, encoded.
fn encode(job: &Job, input: &Path, output: &Path, ext: &str, progress: &mut dyn FnMut(f64)) -> Result<(), String> {
    let m = &job.media;
    let n = job.segments.len();
    let total = job.segments.iter().map(|(a, b)| b - a).sum::<f64>();
    let before = inputs_before(input, &job.segments);
    let sound_only = m.kind == Kind::Audio || ext == "mp3";
    let video = !sound_only;
    let audio = m.has_audio() && ext != "gif";
    let mut graph = String::new();
    for i in 0..n {
        if video {
            graph.push_str(&format!("[{i}:v:0]setpts=PTS-STARTPTS[v{i}];"));
        }
        if audio {
            graph.push_str(&format!("[{i}:a:0]asetpts=PTS-STARTPTS[a{i}];"));
        }
    }
    for i in 0..n {
        if video {
            graph.push_str(&format!("[v{i}]"));
        }
        if audio {
            graph.push_str(&format!("[a{i}]"));
        }
    }
    graph.push_str(&format!("concat=n={n}:v={}:a={}", u8::from(video), u8::from(audio)));
    graph.push_str(match (video, audio) {
        (true, true) => "[vj][aj]",
        (true, false) => "[vj]",
        _ => "[aj]",
    });
    let mut args: Vec<String> = Vec::new();
    if video {
        let mut chain = Vec::new();
        if let Some(c) = job.crop {
            chain.push(format!("crop={}:{}:{}:{}", c.w, c.h, c.x, c.y));
        }
        let (w, h) = job.crop.map(|c| (c.w, c.h)).unwrap_or((m.width, m.height));
        if ext == "gif" {
            chain.push(format!("fps=15,scale='min({},iw)':-1:flags=lanczos,split[ga][gb];[ga]palettegen=stats_mode=diff[gp];[gb][gp]paletteuse=dither=bayer:bayer_scale=4", job.gif_width));
        } else if w % 2 == 1 || h % 2 == 1 {
            chain.push("scale=trunc(iw/2)*2:trunc(ih/2)*2".into());
        }
        if chain.is_empty() {
            graph = graph.replace("[vj]", "[vo]");
        } else {
            graph.push_str(&format!(";[vj]{}[vo]", chain.join(",")));
        }
        args.extend(s(&["-filter_complex", &graph, "-map", "[vo]"]));
        if audio {
            args.extend(s(&["-map", "[aj]"]));
        }
        match ext {
            "gif" => args.extend(s(&["-loop", "0"])),
            "webm" => {
                args.extend(crate::video::encode_args(crate::video::Codec::Vp9, false, w, h)?);
                if audio {
                    args.extend(s(&["-c:a", "libopus", "-b:a", "128k"]));
                }
            }
            _ => {
                args.extend(crate::video::encode_args(crate::video::Codec::H264, false, w, h)?);
                if audio {
                    args.extend(convert::audio_codec_for("aac", 320, m.audio_kbps));
                }
                if ext == "mp4" || ext == "mov" {
                    args.extend(s(&["-movflags", "+faststart"]));
                }
            }
        }
    } else {
        args.extend(s(&["-filter_complex", &graph, "-map", "[aj]", "-vn"]));
        // Never more bits than a lossy source had.
        let cap = m.audio_kbps.filter(|_| m.acodec.as_deref().is_some_and(|c| ["mp3", "aac", "opus", "vorbis", "wmav2"].contains(&c)));
        args.extend(convert::audio_codec_for(ext, job.mp3, cap));
    }
    args.extend(s(&["-map_metadata", &(n - 1).to_string()]));
    convert::run_ffmpeg_pre(&before, input, &args, output, Some(total), progress)?;
    check_length(output, total, n)
}

/// The result is about as long as the parts (a little leeway per join).
fn check_length(output: &Path, expected: f64, pieces: usize) -> Result<(), String> {
    let got = crate::video::probe(output).ok().and_then(|p| p.duration).unwrap_or(0.0);
    let tol = 0.3 + 0.1 * pieces as f64;
    if (got - expected).abs() > tol {
        return Err(format!("the result is {got:.2} s long, expected {expected:.2} s"));
    }
    Ok(())
}

/// Keyframe times (seconds) from `from` for about `span` seconds (None: to the end).
fn keyframes(input: &Path, from: f64, span: Option<f64>) -> Result<Vec<f64>, String> {
    let ff = tools::require(Tool::Ffmpeg)?;
    let mut cmd = tools::command(&ff);
    // Only keyframes are decoded; times count from `from` (the -ss position), like the cuts.
    cmd.args(["-hide_banner", "-nostdin", "-skip_frame", "nokey", "-ss", &f6(from)]);
    if let Some(t) = span {
        cmd.args(["-t", &f6(t)]);
    }
    cmd.arg("-i").arg(input).args(["-map", "0:v:0", "-an", "-sn", "-vf", "showinfo", "-f", "null", "-"]);
    let out = crate::procs::output(&mut cmd, "FFmpeg", Some(std::time::Duration::from_secs(300)))?;
    let text = String::from_utf8_lossy(&out.stderr);
    let mut v: Vec<f64> = text
        .lines()
        .filter(|l| l.contains("Parsed_showinfo") && l.contains("iskey:1"))
        .filter_map(|l| l.split("pts_time:").nth(1)?.split_whitespace().next()?.parse::<f64>().ok())
        .map(|t| from + t)
        .collect();
    v.sort_by(f64::total_cmp);
    Ok(v)
}

/// The first keyframe at or after `t` and before `end`.
fn keyframe_at_or_after(input: &Path, t: f64, end: f64) -> Result<Option<f64>, String> {
    let start = (t - 0.002).max(0.0);
    for span in [8.0, 40.0, f64::INFINITY] {
        let span = if span.is_finite() { Some(span) } else { None };
        let found = keyframes(input, start, span)?.into_iter().find(|k| *k >= t - 0.002);
        if let Some(k) = found {
            return Ok(if k < end { Some(k) } else { None });
        }
        if span.is_none_or(|sp| start + sp >= end) {
            break;
        }
    }
    Ok(None)
}

/// The longest gap between keyframes in the first 30 seconds (for the window's wording).
pub fn key_gap(input: &Path) -> Option<f64> {
    let k = keyframes(input, 0.0, Some(30.0)).ok()?;
    if k.len() < 2 {
        return None;
    }
    k.windows(2).map(|w| w[1] - w[0]).fold(None, |m: Option<f64>, g| Some(m.map_or(g, |x| x.max(g))))
}

/// One cut piece of picture (MPEG-TS, no sound). FFmpeg's concat demuxer lines the pieces up
/// (the copied ones keep their B-frame timing, which a plain stream join gets wrong).
fn piece(input: &Path, a: f64, b: f64, copy: bool, m: &Media, out: &Path) -> Result<(), String> {
    let mut args = s(&["-map", "0:v:0", "-an", "-sn", "-dn"]);
    if copy {
        args.extend(s(&["-c:v", "copy"]));
    } else {
        let codec = if m.vcodec.as_deref() == Some("hevc") { crate::video::Codec::Hevc } else { crate::video::Codec::H264 };
        // The few frames before the first keyframe: as close to the source as practical.
        let enc = crate::video::encode_args(codec, true, m.width, m.height)?;
        let same = (codec == crate::video::Codec::Hevc) == enc.iter().any(|x| x.contains("265") || x.contains("hevc"));
        if !same {
            return Err("no encoder for the video's own codec".into());
        }
        args.extend(enc);
    }
    args.extend(s(&["-muxpreload", "0", "-muxdelay", "0", "-f", "mpegts"]));
    // Copying starts at the keyframe itself; a hair past it so a rounding error doesn't pick the one before.
    let from = if copy { a + 0.001 } else { a };
    convert::run_ffmpeg_pre(&s(&["-ss", &f6(from), "-t", &f6(b - a)]), input, &args, out, Some(b - a), &mut |_| {})
}

/// The picture copied as it is from keyframe `from` up to keyframe `to` (None: to the end).
/// Stream copy stops by decoding order, so the frames are counted instead: everything
/// before the `to` keyframe in decoding order is exactly what shows before it.
fn copy_between(input: &Path, from: f64, to: Option<f64>, m: &Media, out: &Path) -> Result<(), String> {
    let mut args = s(&["-map", "0:v:0", "-an", "-sn", "-dn", "-c:v", "copy"]);
    let mut before = s(&["-ss", &f6(from + 0.001)]);
    if let Some(to) = to {
        let n = frames_before(input, from, to, m.fps)?;
        args.extend(s(&["-frames:v", &n.to_string()]));
        before.extend(s(&["-t", &f6(to - from + 1.0)]));
    }
    args.extend(s(&["-muxpreload", "0", "-muxdelay", "0", "-f", "mpegts"]));
    convert::run_ffmpeg_pre(&before, input, &args, out, to.map(|t| t - from), &mut |_| {})
}

/// How many packets come before the keyframe at `to`, in decoding order, starting at the keyframe `from`.
fn frames_before(input: &Path, from: f64, to: f64, fps: f64) -> Result<usize, String> {
    let ff = tools::require(Tool::Ffmpeg)?;
    let mut cmd = tools::command(&ff);
    cmd.args(["-hide_banner", "-nostdin", "-v", "error", "-ss", &f6(from + 0.001), "-t", &f6(to - from + 1.0), "-i"])
        .arg(input)
        .args(["-map", "0:v:0", "-c:v", "copy", "-f", "framecrc", "-"]);
    let out = crate::procs::output(&mut cmd, "FFmpeg", Some(std::time::Duration::from_secs(120)))?;
    let text = String::from_utf8_lossy(&out.stdout);
    count_before(&text, from, to, fps).ok_or_else(|| format!("couldn't find the keyframe at {to:.2} s"))
}

fn count_before(framecrc: &str, from: f64, to: f64, fps: f64) -> Option<usize> {
    let tb = framecrc
        .lines()
        .find_map(|l| l.strip_prefix("#tb 0: "))
        .and_then(|t| t.trim().split_once('/'))
        .and_then(|(n, d)| Some(n.trim().parse::<f64>().ok()? / d.trim().parse::<f64>().ok()?))?;
    let pts: Vec<f64> = framecrc
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split(',').nth(2)?.trim().parse::<f64>().ok())
        .collect();
    let first = *pts.first()?;
    // Times from the first packet (the `from` keyframe), whatever shift the muxer applied.
    let half = 0.5 / fps.max(1.0);
    pts.iter().position(|p| ((p - first) * tb + from - to).abs() < half)
}

/// The smart cut: picture copied from each part's first keyframe, the frames before it
/// re-encoded; the sound copied (one part) or joined (several). Checked before it's kept.
fn smart(job: &Job, input: &Path, output: &Path, ext: &str, progress: &mut dyn FnMut(f64)) -> Result<(), String> {
    let m = &job.media;
    let tmp = TempDir::new("trim")?;
    let mut pieces: Vec<PathBuf> = Vec::new();
    // Where each part really starts (a copy starts on its keyframe) and the seams on the joined timeline.
    let mut spans: Vec<(f64, f64)> = Vec::new();
    let mut seams: Vec<f64> = Vec::new();
    let mut offset = 0.0;
    let n = job.segments.len() as f64;
    let half = 0.5 / m.fps.max(1.0);
    for (i, &(a, b)) in job.segments.iter().enumerate() {
        if crate::procs::cancelled_here() {
            return Err(crate::procs::CANCELLED.into());
        }
        let name = |j: usize| tmp.0.join(format!("p{i}-{j}.ts"));
        let to_end = b >= m.duration - 0.05;
        // The first keyframe at or after the in-point, and the last one before the out-point.
        let k1 = if a < 0.05 { Some(0.0) } else { keyframe_at_or_after(input, a, b - 0.2)? };
        let k2 = match k1 {
            Some(k1) if !to_end => keyframes(input, k1, Some(b - k1 + 0.05))?.into_iter().filter(|k| *k > k1 + half && *k <= b + KEY_TOL).last(),
            _ => None,
        };
        if i > 0 {
            seams.push(offset);
        }
        match k1.filter(|_| k2.is_some() || to_end) {
            None => {
                // No whole stretch between keyframes inside the part: it's short, re-encode it all.
                piece(input, a, b, false, m, &name(0))?;
                pieces.push(name(0));
                spans.push((a, b));
                offset += b - a;
            }
            Some(k1) => {
                let start = if k1 - a <= KEY_TOL { k1 } else { a };
                // An out-point on a keyframe ends there; past the last keyframe the rest is re-encoded.
                let (copy_to, end) = match k2 {
                    None => (None, b),
                    Some(k2) if b - k2 <= KEY_TOL => (Some(k2), k2),
                    Some(k2) => (Some(k2), b),
                };
                let mut j = 0;
                if start < k1 {
                    piece(input, a, k1, false, m, &name(j))?;
                    pieces.push(name(j));
                    seams.push(offset + (k1 - a));
                    j += 1;
                }
                copy_between(input, k1, copy_to, m, &name(j))?;
                pieces.push(name(j));
                j += 1;
                if let Some(k2) = copy_to.filter(|k2| end - k2 > KEY_TOL) {
                    seams.push(offset + (k2 - start));
                    piece(input, k2, end, false, m, &name(j))?;
                    pieces.push(name(j));
                }
                spans.push((start, end));
                offset += end - start;
            }
        }
        progress((i as f64 + 1.0) / (n + 1.0) * 0.8);
    }
    let total = offset;
    let list: String = pieces.iter().map(|p| format!("file '{}'\n", p.to_string_lossy().replace('\\', "/").replace('\'', "'\\''"))).collect();
    let list_path = tmp.0.join("pieces.txt");
    std::fs::write(&list_path, list).map_err(|e| e.to_string())?;
    let mut before = s(&["-f", "concat", "-safe", "0", "-i", &list_path.to_string_lossy()]);
    let mut args = s(&["-map", "0:v:0", "-c:v", "copy"]);
    if m.vcodec.as_deref() == Some("hevc") && ext != "mkv" {
        args.extend(s(&["-tag:v", "hvc1"]));
    }
    let last_input;
    if m.has_audio() {
        // The sound read from the source for the same spans: copied for one part, joined for several.
        let k = spans.len();
        for (i, (a, b)) in spans.iter().enumerate() {
            before.extend(s(&["-ss", &f6(*a), "-t", &f6(b - a)]));
            if i + 1 < k {
                before.push("-i".into());
                before.push(input.to_string_lossy().into_owned());
            }
        }
        last_input = input.to_path_buf();
        if k == 1 {
            args.extend(s(&["-map", "1:a:0", "-c:a", "copy"]));
        } else {
            let mut g = String::new();
            for i in 1..=k {
                g.push_str(&format!("[{i}:a:0]asetpts=PTS-STARTPTS[a{i}];"));
            }
            for i in 1..=k {
                g.push_str(&format!("[a{i}]"));
            }
            g.push_str(&format!("concat=n={k}:v=0:a=1[aj]"));
            args.extend(s(&["-filter_complex", &g, "-map", "[aj]", "-c:a", "aac", "-b:a", "256k"]));
        }
        args.extend(s(&["-map_metadata", "1"]));
    } else {
        // No sound: the joined picture is the only input.
        before.truncate(4);
        last_input = list_path.clone();
    }
    if ext == "mp4" || ext == "mov" || ext == "m4v" {
        args.extend(s(&["-movflags", "+faststart"]));
    }
    let mux = convert::run_ffmpeg_pre(&before, &last_input, &args, output, Some(total), &mut |f| progress(0.8 + f * 0.15));
    if let Err(e) = mux {
        // A sound codec the container won't take as it is: AAC instead.
        if e == crate::procs::CANCELLED || !args.contains(&"copy".to_string()) || !m.has_audio() {
            return Err(e);
        }
        let _ = std::fs::remove_file(output);
        let fixed: Vec<String> = args.iter().map(|a| a.clone()).collect::<Vec<_>>();
        let mut fixed = fixed;
        if let Some(i) = fixed.windows(2).position(|w| w[0] == "-c:a" && w[1] == "copy") {
            fixed[i + 1] = "aac".into();
            fixed.insert(i + 2, "256k".into());
            fixed.insert(i + 2, "-b:a".into());
        }
        convert::run_ffmpeg_pre(&before, &last_input, &fixed, output, Some(total), &mut |f| progress(0.8 + f * 0.15))?;
    }
    check_length(output, total, pieces.len())?;
    // A glitched seam still gives a file of the right length: decode across each one.
    for t in seams.iter().chain(std::iter::once(&0.0)) {
        decodes_cleanly(output, (t - 1.0).max(0.0), 2.0)?;
    }
    progress(1.0);
    Ok(())
}

/// FFmpeg decodes `len` seconds from `at` without a single error.
fn decodes_cleanly(file: &Path, at: f64, len: f64) -> Result<(), String> {
    let ff = tools::require(Tool::Ffmpeg)?;
    let mut cmd = tools::command(&ff);
    cmd.args(["-hide_banner", "-nostdin", "-v", "error", "-ss", &f6(at), "-t", &f6(len), "-i"]).arg(file).args(["-f", "null", "-"]);
    let out = crate::procs::output(&mut cmd, "FFmpeg", Some(std::time::Duration::from_secs(120)))?;
    let err = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() || err.lines().any(|l| !l.trim().is_empty()) {
        return Err(format!("the join at {at:.1} s doesn't decode cleanly: {}", convert::last_lines(&err)));
    }
    Ok(())
}

// ---------- silence (audio opens with it left out) ----------

/// Where the sound starts and ends once quiet ends are left out (keeping 0.2 s, as the
/// old Trim did); None when there's no quiet end worth leaving out.
pub fn silence_bounds(input: &Path, duration: f64) -> Option<(f64, f64)> {
    let ff = tools::find(Tool::Ffmpeg)?;
    let mut cmd = tools::command(&ff);
    cmd.args(["-hide_banner", "-nostdin", "-i"]).arg(input).args(["-map", "0:a:0", "-af", "silencedetect=n=-50dB:d=0.2", "-f", "null", "-"]);
    let out = crate::procs::output(&mut cmd, "FFmpeg", Some(std::time::Duration::from_secs(300))).ok()?;
    bounds_from(&String::from_utf8_lossy(&out.stderr), duration)
}

fn bounds_from(text: &str, duration: f64) -> Option<(f64, f64)> {
    let num = |l: &str, key: &str| l.split(key).nth(1)?.split_whitespace().next()?.parse::<f64>().ok();
    let mut quiet: Vec<(f64, Option<f64>)> = Vec::new();
    for l in text.lines() {
        if let Some(t) = num(l, "silence_start: ") {
            quiet.push((t, None));
        } else if let Some(t) = num(l, "silence_end: ") {
            if let Some(last) = quiet.last_mut() {
                last.1 = Some(t);
            }
        }
    }
    let keep = 0.2;
    let start = quiet.first().filter(|(s, _)| *s <= 0.05).and_then(|(_, e)| *e).map(|e| (e - keep).max(0.0)).unwrap_or(0.0);
    let end = quiet.last().filter(|(_, e)| e.is_none_or(|e| e >= duration - 0.05)).map(|(s, _)| (s + keep).min(duration)).unwrap_or(duration);
    if end - start < MIN_PART || (start < 0.05 && end > duration - 0.05) {
        return None;
    }
    Some((start, end))
}

// ---------- the window ----------

struct Session {
    path: PathBuf,
    /// Why it can't be trimmed, shown in the window.
    media: Result<Media, String>,
    /// A copy the window can play, for files it can't (H.265, ProRes, AVI…).
    preview: Option<PathBuf>,
    tmp: Option<Arc<TempDir>>,
}

fn sessions() -> &'static Mutex<HashMap<String, Session>> {
    static S: OnceLock<Mutex<HashMap<String, Session>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Window labels start with "editor-" so the editors' permissions and close prompt cover them.
pub fn open(app: &tauri::AppHandle, path: PathBuf) {
    use std::sync::atomic::{AtomicU64, Ordering};
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    static N: AtomicU64 = AtomicU64::new(1);
    let label = format!("editor-trim-{}", N.fetch_add(1, Ordering::SeqCst));
    let name = crate::engine::file_name(&path);
    log::info!("trim: {}", path.display());
    let app = app.clone();
    std::thread::spawn(move || {
        let m = media(&path);
        if let Err(e) = &m {
            log::warn!("trim: can't read {}: {e}", path.display());
        }
        // The same words as the slot that opened it.
        let what = if matches!(&m, Ok(x) if x.kind == Kind::Video) { "Trim & crop" } else { "Trim" };
        if let Ok(mut s) = sessions().lock() {
            s.insert(label.clone(), Session { path, media: m, preview: None, tmp: None });
        }
        let built = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("trim-editor.html".into()))
            .title(format!("{name} – {what}"))
            .inner_size(1280.0, 820.0)
            .min_inner_size(860.0, 600.0)
            .center()
            .focused(true)
            .disable_drag_drop_handler()
            .build();
        if let Err(e) = built {
            log::error!("couldn't open the trim window: {e}");
        }
    });
}

fn session<T>(label: &str, f: impl FnOnce(&mut Session) -> T) -> Result<T, String> {
    let mut s = sessions().lock().map_err(|_| "busy")?;
    s.get_mut(label).map(f).ok_or_else(|| "This window has no file.".to_string())
}

/// The window's file and what it is (or why it can't be trimmed).
fn file_of(label: &str) -> Result<(PathBuf, Media), String> {
    session(label, |x| x.media.clone().map(|m| (x.path.clone(), m)))?
}

/// Standard base64, for the small pictures sent to the window.
fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// The file served to the window by the `cvmedia` scheme at `/trim/<n>`: the preview copy if there is one.
pub fn media_file(id: &str) -> Option<PathBuf> {
    let s = sessions().lock().ok()?;
    let x = s.get(&format!("editor-trim-{id}"))?;
    Some(x.preview.clone().unwrap_or_else(|| x.path.clone()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    name: String,
    accent: Option<String>,
    media: Media,
    /// The path to stream from the `cvmedia` scheme.
    src: String,
    formats: Vec<(String, String)>,
    format: String,
    /// Audio: where the sound is once quiet ends are left out.
    silence: Option<(f64, f64)>,
}

#[tauri::command]
pub async fn trim_file(window: tauri::WebviewWindow) -> Result<Opened, String> {
    let label = window.label().to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let (path, mut m) = file_of(&label)?;
        let silence = if m.kind == Kind::Audio { silence_bounds(&path, m.duration) } else { None };
        if m.kind == Kind::Video && m.key_gap.is_none() && m.smart_ok() {
            m.key_gap = key_gap(&path);
            let g = m.key_gap;
            let _ = session(&label, |x| {
                if let Ok(m) = x.media.as_mut() {
                    m.key_gap = g;
                }
            });
        }
        let (formats, format) = formats(&m);
        Ok(Opened {
            name: crate::engine::file_name(&path),
            accent: crate::accent::system_accent(),
            src: format!("trim/{}", label.trim_start_matches("editor-trim-")),
            media: m,
            formats,
            format,
            silence,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Makes a copy the window can play (small H.264 MP4, or AAC for sound). Progress: `trim-preview` events.
#[tauri::command]
pub async fn trim_preview(window: tauri::WebviewWindow) -> Result<(), String> {
    use tauri::Emitter;
    let label = window.label().to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let (path, m) = file_of(&label)?;
        let done = session(&label, |x| x.preview.is_some())?;
        if done {
            return Ok(());
        }
        let tmp = Arc::new(TempDir::new("trim-preview")?);
        let video = m.kind == Kind::Video;
        let out = tmp.0.join(if video { "preview.mp4" } else { "preview.m4a" });
        let mut args = Vec::new();
        if video {
            // Small and with a keyframe every half second, so scrubbing stays quick.
            let h = m.height.clamp(2, 480);
            args.extend(s(&["-map", "0:v:0", "-map", "0:a:0?", "-vf", &format!("scale=-2:{h}")]));
            args.extend(crate::video::encode_args(crate::video::Codec::H264, false, m.width * h / m.height.max(1), h)?);
            args.extend(s(&["-g", &((m.fps / 2.0).round().max(1.0) as u32).to_string(), "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart"]));
        } else {
            args.extend(s(&["-map", "0:a:0", "-vn", "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart"]));
        }
        let w = window.clone();
        convert::run_ffmpeg(&path, &args, &out, &mut |f| {
            let _ = w.emit("trim-preview", f);
        })?;
        session(&label, |x| {
            x.preview = Some(out);
            x.tmp = Some(tmp);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Small pictures along the video, as data URLs (`count` of them, evenly spaced).
#[tauri::command]
pub async fn trim_strip(window: tauri::WebviewWindow, count: u32) -> Result<Vec<String>, String> {
    let label = window.label().to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let (path, m) = file_of(&label)?;
        let count = count.clamp(1, 60) as usize;
        let ff = tools::require(Tool::Ffmpeg)?;
        let times: Vec<f64> = (0..count).map(|i| (i as f64 + 0.5) * m.duration / count as f64).collect();
        let out: Vec<Mutex<String>> = (0..count).map(|_| Mutex::new(String::new())).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|sc| {
            for _ in 0..4 {
                sc.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if i >= count {
                        break;
                    }
                    let mut cmd = tools::command(&ff);
                    cmd.args(["-hide_banner", "-nostdin", "-v", "error", "-ss", &f6(times[i]), "-i"])
                        .arg(&path)
                        .args(["-frames:v", "1", "-vf", "scale=-2:72", "-q:v", "6", "-f", "image2pipe", "-c:v", "mjpeg", "-"]);
                    if let Ok(o) = crate::procs::output(&mut cmd, "FFmpeg", Some(std::time::Duration::from_secs(60))) {
                        if !o.stdout.is_empty() {
                            let url = format!("data:image/jpeg;base64,{}", base64(&o.stdout));
                            if let Ok(mut g) = out[i].lock() {
                                *g = url;
                            }
                        }
                    }
                });
            }
        });
        Ok(out.into_iter().map(|m| m.into_inner().unwrap_or_default()).collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// How loud the sound is along the file: `count` peaks from 0 to 1 (empty without sound).
#[tauri::command]
pub async fn trim_peaks(window: tauri::WebviewWindow, count: u32) -> Result<Vec<f32>, String> {
    let label = window.label().to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let (path, m) = file_of(&label)?;
        if !m.has_audio() {
            return Ok(Vec::new());
        }
        peaks(&path, count.clamp(16, 4000) as usize)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn peaks(path: &Path, count: usize) -> Result<Vec<f32>, String> {
    let ff = tools::require(Tool::Ffmpeg)?;
    let mut cmd = tools::command(&ff);
    cmd.args(["-hide_banner", "-nostdin", "-v", "error", "-i"]).arg(path).args(["-map", "0:a:0", "-ac", "1", "-ar", "4000", "-f", "s16le", "-"]);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut tracked = crate::procs::spawn(&mut cmd, "FFmpeg")?;
    let child = tracked.child();
    let mut raw = Vec::new();
    if let Some(mut out) = child.stdout.take() {
        let _ = out.read_to_end(&mut raw);
    }
    let _ = child.wait();
    let samples: Vec<i16> = raw.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    let per = (samples.len() as f64 / count as f64).max(1.0);
    Ok((0..count)
        .map(|i| {
            let a = (i as f64 * per) as usize;
            let b = (((i + 1) as f64 * per) as usize).min(samples.len()).max(a + 1).min(samples.len());
            samples[a.min(samples.len() - 1)..b].iter().map(|v| (*v as i32).unsigned_abs()).max().unwrap_or(0) as f32 / 32768.0
        })
        .collect())
}

/// The window's request: a crop as fractions of the shown picture.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowAsk {
    #[serde(default)]
    mode: Mode,
    parts: Vec<Part>,
    #[serde(default)]
    join: bool,
    #[serde(default = "same")]
    format: String,
    #[serde(default)]
    crop: Option<[f64; 4]>,
    #[serde(default)]
    name: String,
}

fn to_ask(w: &WindowAsk, m: &Media) -> Ask {
    let crop = w.crop.map(|[x, y, cw, ch]| {
        let (fw, fh) = (m.width as f64, m.height as f64);
        Crop { x: (x * fw).round().max(0.0) as u32, y: (y * fh).round().max(0.0) as u32, w: (cw * fw).round() as u32, h: (ch * fh).round() as u32 }
    });
    Ask { mode: w.mode, parts: w.parts.clone(), join: w.join, format: w.format.clone(), crop, name: w.name.clone() }
}

#[tauri::command]
pub fn trim_plan(window: tauri::WebviewWindow, ask: WindowAsk) -> Result<Plan, String> {
    let (path, m) = file_of(window.label())?;
    plan(&path, &m, &to_ask(&ask, &m))
}

/// Saves as a job (the corner card shows it). Returns the job id.
#[tauri::command]
pub fn trim_save(app: tauri::AppHandle, window: tauri::WebviewWindow, ask: WindowAsk) -> Result<u64, String> {
    let (path, m) = file_of(window.label())?;
    if !path.exists() {
        return Err("The original isn't there any more.".into());
    }
    let ask = to_ask(&ask, &m);
    let p = plan(&path, &m, &ask)?;
    let steps = steps(&path, &m, &ask)?;
    let n = steps.len();
    log::info!("trim: saving {n} file(s) from {}", path.display());
    let name = crate::engine::file_name(&path);
    let what = if p.crop_only { "Crop" } else { "Trim" };
    let title = if n == 1 { format!("{name} → {what}") } else { format!("{name} → {n} parts") };
    let done = done_title(&p, ask.mode, p.crop.is_some());
    let family = if m.kind == Kind::Video { "video" } else { "audio" };
    Ok(crate::jobs::start_steps(app, title, family.into(), done, vec![path], steps, None, None))
}

fn done_title(p: &Plan, mode: Mode, cropped: bool) -> String {
    let n = p.outputs.len();
    if p.crop_only {
        return "Cropped".into();
    }
    match (mode, n, cropped) {
        (Mode::Cut, _, false) => format!("Cut out {}", secs(p.removed)),
        (Mode::Cut, _, true) => format!("Cut out {} and cropped", secs(p.removed)),
        (_, 1, false) => "Trimmed".into(),
        (_, 1, true) => "Trimmed and cropped".into(),
        (_, n, _) => format!("Trimmed into {n} files"),
    }
}

#[tauri::command]
pub fn trim_close(window: tauri::WebviewWindow) {
    if let Ok(mut s) = sessions().lock() {
        s.remove(window.label());
    }
    let _ = window.destroy();
}

// ---------- command line: "3.2-12.8,1:05-1:20" ----------

/// A time typed by a person: "75", "75.5", "1:15", "1:02:07.5".
pub fn parse_time(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let mut total = 0.0;
    for (i, part) in t.split(':').enumerate() {
        if i > 2 {
            return None;
        }
        let v: f64 = part.trim().parse().ok().filter(|v: &f64| *v >= 0.0 && v.is_finite())?;
        total = total * 60.0 + v;
    }
    Some(total)
}

/// "3.2-12.8,1:05-1:20" → parts. "end" works for the end of the file.
pub fn parse_parts(text: &str) -> Result<Vec<Part>, String> {
    let mut v = Vec::new();
    for piece in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = piece.split_once('-').ok_or_else(|| format!("\"{piece}\" isn't a part: write it as start-end, like 0:05-0:20."))?;
        let a = parse_time(a).ok_or_else(|| format!("\"{a}\" isn't a time."))?;
        let b = if b.trim().eq_ignore_ascii_case("end") { f64::INFINITY } else { parse_time(b).ok_or_else(|| format!("\"{b}\" isn't a time."))? };
        if b <= a {
            return Err(format!("\"{piece}\" ends before it starts."));
        }
        v.push(Part { a, b: b.min(1e9), name: String::new() });
    }
    if v.is_empty() {
        return Err("Give at least one part, like 0:05-0:20.".into());
    }
    Ok(v)
}

/// "608x1080+656+0" → a crop.
pub fn parse_crop(text: &str) -> Result<Crop, String> {
    let bad = || format!("--crop is WIDTHxHEIGHT+X+Y in pixels, like 608x1080+656+0, not \"{text}\".");
    let t = text.trim().to_lowercase();
    let (size, rest) = t.split_once('+').ok_or_else(bad)?;
    let (x, y) = rest.split_once('+').ok_or_else(bad)?;
    let (w, h) = size.split_once('x').ok_or_else(bad)?;
    let n = |v: &str| v.trim().parse::<u32>().map_err(|_| bad());
    Ok(Crop { x: n(x)?, y: n(y)?, w: n(w)?, h: n(h)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(ext: &str, codec: &str) -> Media {
        Media {
            kind: Kind::Video,
            ext: ext.into(),
            duration: 20.0,
            width: 1920,
            height: 1080,
            fps: 30.0,
            vcodec: Some(codec.into()),
            acodec: Some("aac".into()),
            pix_fmt: Some("yuv420p".into()),
            audio_kbps: Some(192),
            key_gap: Some(2.0),
        }
    }
    fn audio(ext: &str) -> Media {
        Media { kind: Kind::Audio, vcodec: None, pix_fmt: None, width: 0, height: 0, acodec: Some("mp3".into()), ..video(ext, "h264") }
    }
    fn ask(mode: Mode, parts: &[(f64, f64)]) -> Ask {
        Ask { mode, parts: parts.iter().map(|&(a, b)| Part { a, b, name: String::new() }).collect(), format: "same".into(), ..Ask::default() }
    }

    #[test]
    fn kept_parts_merge_sort_and_invert() {
        let a = ask(Mode::Keep, &[(15.0, 18.6), (3.2, 12.8), (12.0, 13.0), (19.0, 19.05)]);
        assert_eq!(kept_parts(&a, 20.0), vec![(3.2, 13.0), (15.0, 18.6)]);
        let c = ask(Mode::Cut, &[(8.0, 12.0), (0.0, 1.0)]);
        assert_eq!(kept_parts(&c, 20.0), vec![(1.0, 8.0), (12.0, 20.0)]);
        // Cut covering everything leaves nothing, and the plan says so.
        let all = ask(Mode::Cut, &[(0.0, 20.0)]);
        assert!(plan(Path::new("/v/a.mp4"), &video("mp4", "h264"), &all).unwrap_err().contains("Nothing would be left"));
        // Past the end is clamped to the end.
        assert_eq!(kept_parts(&ask(Mode::Keep, &[(10.0, 99.0)]), 20.0), vec![(10.0, 20.0)]);
    }

    #[test]
    fn names_and_counts_match_what_is_saved() {
        let m = video("mp4", "h264");
        let mut a = ask(Mode::Keep, &[(15.0, 18.6), (3.2, 12.8)]);
        a.parts[0].name = "Ace / clutch?".into();
        let p = plan(Path::new("/v/Valorant clip.mp4"), &m, &a).unwrap();
        assert_eq!(p.outputs.iter().map(|o| format!("{}.{}", o.stem, o.ext)).collect::<Vec<_>>(), ["Valorant clip - 1.mp4", "Ace clutch.mp4"]);
        assert!((p.kept - 13.2).abs() < 1e-9 && (p.removed - 6.8).abs() < 1e-9);
        assert_eq!(p.method, Method::Smart);
        assert!(p.how.contains("each of the 4 cuts") && p.how.contains("up to 2.0 s") && p.how.contains("Sound copied"), "{}", p.how);
        assert_eq!(steps(Path::new("/v/Valorant clip.mp4"), &m, &a).unwrap().len(), 2);
        // Joined: one file, sound joined.
        a.join = true;
        let p = plan(Path::new("/v/Valorant clip.mp4"), &m, &a).unwrap();
        assert_eq!(p.outputs.len(), 1);
        assert_eq!(p.outputs[0].stem, "Valorant clip (trimmed)");
        assert!(p.how.contains("re-encoded (AAC 256 kbps)"), "{}", p.how);
        // Cut out: always one file.
        let p = plan(Path::new("/v/a.mp4"), &m, &ask(Mode::Cut, &[(8.0, 12.0)])).unwrap();
        assert_eq!((p.outputs.len(), p.outputs[0].segments.len()), (1, 2));
        assert_eq!(done_title(&p, Mode::Cut, false), "Cut out 4.0 s");
    }

    #[test]
    fn method_follows_crop_format_and_codec() {
        let m = video("mp4", "h264");
        // From the start: only the end is a cut.
        let p = plan(Path::new("/v/a.mp4"), &m, &ask(Mode::Keep, &[(0.0, 10.0)])).unwrap();
        assert_eq!(p.method, Method::Smart);
        assert!(p.how.contains("between the cut and"), "{}", p.how);
        // The whole file, same format, no crop: Save has nothing to do.
        let whole = ask(Mode::Keep, &[(0.0, 20.0)]);
        assert!(plan(Path::new("/v/a.mp4"), &m, &whole).unwrap().unchanged);
        assert!(steps(Path::new("/v/a.mp4"), &m, &whole).is_err());
        // Crop: re-encoded, evened out.
        let mut c = ask(Mode::Keep, &[(0.0, 20.0)]);
        c.crop = Some(Crop { x: 657, y: 0, w: 607, h: 1080 });
        let p = plan(Path::new("/v/a.mp4"), &m, &c).unwrap();
        assert!(!p.unchanged);
        assert_eq!(p.method, Method::Encode);
        assert_eq!(p.crop, Some(Crop { x: 656, y: 0, w: 606, h: 1080 }));
        assert!(p.how.starts_with("Re-encoded (Crop is on) to H.264"), "{}", p.how);
        // Only cropped: the name and the card don't say it was trimmed.
        assert!(p.crop_only);
        assert_eq!(p.outputs[0].stem, "a (cropped)");
        assert_eq!(done_title(&p, Mode::Keep, true), "Cropped");
        let mut both = c.clone();
        both.parts[0].b = 10.0;
        let p = plan(Path::new("/v/a.mp4"), &m, &both).unwrap();
        assert!(!p.crop_only);
        assert_eq!((p.outputs[0].stem.as_str(), done_title(&p, Mode::Keep, true).as_str()), ("a (trimmed)", "Trimmed and cropped"));
        c.format = "mp3".into();
        assert!(!plan(Path::new("/v/a.mp4"), &m, &c).unwrap().crop_only);
        c.format = "same".into();
        // A crop over the whole picture is no crop.
        c.crop = Some(Crop { x: 0, y: 0, w: 1920, h: 1080 });
        assert!(plan(Path::new("/v/a.mp4"), &m, &c).unwrap().unchanged);
        // VP9 in WebM can't be cut in place.
        let p = plan(Path::new("/v/a.webm"), &video("webm", "vp9"), &ask(Mode::Keep, &[(2.0, 5.0)])).unwrap();
        assert!(p.how.contains("WEBM files can't be cut in place") && p.how.contains("to VP9"), "{}", p.how);
        // AVI has no "same": MP4 at first.
        let avi = video("avi", "mpeg4");
        assert_eq!(formats(&avi).1, "mp4");
        let p = plan(Path::new("/v/a.avi"), &avi, &ask(Mode::Keep, &[(1.0, 2.0)])).unwrap();
        assert_eq!(p.outputs[0].ext, "mp4");
        assert!(p.how.starts_with("Re-encoded (AVI becomes MP4) to H.264"), "{}", p.how);
        // 10-bit H.265: no smart cut.
        let mut ten = video("mkv", "hevc");
        ten.pix_fmt = Some("yuv420p10le".into());
        assert_eq!(plan(Path::new("/v/a.mkv"), &ten, &ask(Mode::Keep, &[(1.0, 5.0)])).unwrap().method, Method::Encode);
        // Sound only from a video.
        let mut s = ask(Mode::Keep, &[(1.0, 5.0)]);
        s.format = "mp3".into();
        let p = plan(Path::new("/v/a.mp4"), &m, &s).unwrap();
        assert_eq!((p.outputs[0].ext.as_str(), p.how.as_str()), ("mp3", "Sound only, as MP3."));
    }

    #[test]
    fn audio_plans() {
        let m = audio("mp3");
        let p = plan(Path::new("/a/voice note.mp3"), &m, &ask(Mode::Keep, &[(1.6, 18.3)])).unwrap();
        assert_eq!((p.method, p.outputs[0].stem.as_str()), (Method::Copy, "voice note (trimmed)"));
        let mut f = ask(Mode::Cut, &[(5.0, 6.0)]);
        f.format = "flac".into();
        let p = plan(Path::new("/a/v.mp3"), &m, &f).unwrap();
        assert_eq!((p.method, p.how.as_str()), (Method::Encode, "Re-encoded to FLAC."));
        // Crop means nothing for sound.
        let mut c = ask(Mode::Keep, &[(0.0, 20.0)]);
        c.crop = Some(Crop { x: 1, y: 1, w: 50, h: 50 });
        assert!(plan(Path::new("/a/v.mp3"), &m, &c).unwrap().unchanged);
    }

    #[test]
    fn silence_found_from_ffmpeg_lines() {
        let text = "[silencedetect @ 0x1] silence_start: 0\n[silencedetect @ 0x1] silence_end: 1.6 | silence_duration: 1.6\n\
                    [silencedetect @ 0x1] silence_start: 9.1\n[silencedetect @ 0x1] silence_end: 9.5 | silence_duration: 0.4\n\
                    [silencedetect @ 0x1] silence_start: 18.3\n";
        let (a, b) = bounds_from(text, 20.0).unwrap();
        assert!((a - 1.4).abs() < 1e-9 && (b - 18.5).abs() < 1e-9, "{a} {b}");
        assert_eq!(bounds_from("[silencedetect] silence_start: 9.1\n[silencedetect] silence_end: 9.5\n", 20.0), None);
    }

    #[test]
    fn typed_parts_times_and_crops() {
        assert_eq!(parse_time("1:02:07.5"), Some(3727.5));
        assert_eq!(parse_time("75"), Some(75.0));
        assert_eq!(parse_time("x"), None);
        let p = parse_parts("3.2-12.8, 1:05-end").unwrap();
        assert_eq!((p[0].a, p[0].b, p[1].a), (3.2, 12.8, 65.0));
        assert!(p[1].b > 1e8);
        assert!(parse_parts("5-2").unwrap_err().contains("ends before"));
        assert!(parse_parts("5").is_err());
        assert_eq!(parse_crop("608x1080+656+0").unwrap(), Crop { x: 656, y: 0, w: 608, h: 1080 });
        assert!(parse_crop("608x1080").is_err());
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }

    #[test]
    fn frames_counted_up_to_the_keyframe() {
        let text = "#tb 0: 1/15360\n#media_type 0: video\n0,      -1039,        -15,      512,     5338, 0x8d9b6f3c\n\
                    0,       -527,       2033,      512,      120, 0x1\n0,        -15,       1009,      512,      80, 0x2\n\
                    0,        497,        497,      512,      70, 0x3\n0,       1009,       3057,      512,      60, 0x4\n";
        // 3057 - (-15) = 3072 ticks = 0.2 s after the first keyframe at 4.0: the keyframe at 4.2 is the 5th packet.
        assert_eq!(count_before(text, 4.0, 4.2, 30.0), Some(4));
        assert_eq!(count_before(text, 4.0, 9.0, 30.0), None);
    }

    #[test]
    fn sideways_phone_video_is_shown_upright() {
        let text = "Input #0, mov,mp4, from 'a.mp4':\n  Duration: 00:00:10.00, start: 0.000000, bitrate: 1000 kb/s\n\
            Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709, progressive), 1920x1080, 900 kb/s, 30 fps, 30 tbr\n\
              Side data:\n      displaymatrix: rotation of -90.00 degrees\n\
            Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 128 kb/s\n";
        let m = media_from(text, Path::new("/v/a.mp4")).unwrap();
        assert_eq!((m.width, m.height, m.pix_fmt.as_deref(), m.kind), (1080, 1920, Some("yuv420p"), Kind::Video));
        assert!(m.smart_ok());
    }

    // ---------- real cuts with FFmpeg ----------

    fn have_ffmpeg() -> bool {
        tools::find(Tool::Ffmpeg).is_some() && crate::video::encoder(crate::video::Codec::H264).is_some()
    }

    /// A 12 s 320×240 30 fps clip, keyframe every 2 s, with a tone; frame number burnt into the picture's colour.
    fn clip(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        let ff = tools::find(Tool::Ffmpeg).unwrap();
        let st = tools::command(&ff)
            .args(["-hide_banner", "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=320x240:r=30:d=12", "-f", "lavfi", "-i", "sine=f=440:d=12"])
            .args(["-c:v", "libx264", "-g", "60", "-keyint_min", "60", "-sc_threshold", "0", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
            .arg(&p)
            .status()
            .unwrap();
        assert!(st.success());
        p
    }

    fn run_ask(src: &Path, a: &Ask) -> Vec<PathBuf> {
        let mut m = media(src).unwrap();
        m.key_gap = key_gap(src);
        steps(src, &m, a).unwrap().iter().map(|st| convert::run(st, &mut |_| {}).unwrap()).collect()
    }

    fn length(p: &Path) -> f64 {
        crate::video::probe(p).unwrap().duration.unwrap()
    }

    #[test]
    fn real_smart_cut_one_part() {
        if !have_ffmpeg() || crate::video::encoder(crate::video::Codec::H264) != Some("libx264") {
            return;
        }
        let d = TempDir::new("trim-test-1").unwrap();
        let src = clip(&d.0, "game.mp4");
        assert_eq!(key_gap(&src).map(|g| (g * 10.0).round()), Some(20.0));
        // 3.3–9.0: the 0.7 s before the keyframe at 4.0 is re-encoded, the rest copied.
        let m = media(&src).unwrap();
        let direct = d.0.join("direct.mp4");
        let job = Job { media: m, segments: vec![(3.3, 9.0)], method: Method::Smart, crop: None, gif_width: 480, mp3: 320 };
        smart(&job, &src, &direct, "mp4", &mut |_| {}).expect("the smart cut itself works (no fallback)");
        let out = run_ask(&src, &ask(Mode::Keep, &[(3.3, 9.0)]));
        assert_eq!(out[0].file_name().unwrap().to_string_lossy(), "game (trimmed).mp4");
        assert!((length(&out[0]) - 5.7).abs() < 0.07, "{}", length(&out[0]));
        let p = crate::video::probe(&out[0]).unwrap();
        assert_eq!((p.video.as_deref(), p.audio.as_deref()), (Some("h264"), Some("aac")));
        decodes_cleanly(&out[0], 0.0, 6.0).unwrap();
        // Keyframes in the result: one at 0, the copied ones at 0.7, 2.7, 4.7.
        let k = keyframes(&out[0], 0.0, None).unwrap();
        assert!(k.iter().any(|t| (t - 0.7).abs() < 0.05), "{k:?}");
    }

    #[test]
    fn real_cut_out_and_separate_parts() {
        if !have_ffmpeg() || crate::video::encoder(crate::video::Codec::H264) != Some("libx264") {
            return;
        }
        let d = TempDir::new("trim-test-2").unwrap();
        let src = clip(&d.0, "clip.mp4");
        // Cut out 4.5–7.25: 0–4.5 copied, 7.25–8 re-encoded, 8–12 copied; sound joined.
        let job = Job { media: media(&src).unwrap(), segments: vec![(0.0, 4.5), (7.25, 12.0)], method: Method::Smart, crop: None, gif_width: 480, mp3: 320 };
        smart(&job, &src, &d.0.join("direct.mp4"), "mp4", &mut |_| {}).expect("no fallback");
        let out = run_ask(&src, &ask(Mode::Cut, &[(4.5, 7.25)]));
        assert!((length(&out[0]) - 9.25).abs() < 0.07, "{}", length(&out[0]));
        decodes_cleanly(&out[0], 0.0, 9.2).unwrap();
        // Two separate parts, named in order.
        let mut a = ask(Mode::Keep, &[(6.0, 8.0), (1.0, 2.5)]);
        a.parts[0].name = "second".into();
        let out = run_ask(&src, &a);
        let names: Vec<String> = out.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["clip - 1.mp4", "second.mp4"]);
        assert!((length(&out[0]) - 1.5).abs() < 0.07 && (length(&out[1]) - 2.0).abs() < 0.07, "{} {}", length(&out[0]), length(&out[1]));
    }

    #[test]
    fn real_crop_join_gif_and_sound() {
        if !have_ffmpeg() {
            return;
        }
        let d = TempDir::new("trim-test-3").unwrap();
        let src = clip(&d.0, "reel.mp4");
        // Crop 9:16 and join two parts into one re-encoded file.
        let mut a = ask(Mode::Keep, &[(1.0, 3.0), (5.0, 6.5)]);
        a.join = true;
        a.crop = Some(Crop { x: 92, y: 0, w: 135, h: 240 });
        let out = run_ask(&src, &a);
        let p = crate::video::probe(&out[0]).unwrap();
        assert_eq!((p.width, p.height), (134, 240));
        assert!((p.duration.unwrap() - 3.5).abs() < 0.15, "{:?}", p.duration);
        assert!(p.audio.is_some());
        // A GIF of one part, and the sound alone as MP3.
        let mut g = ask(Mode::Keep, &[(2.0, 3.0)]);
        g.format = "gif".into();
        let gif = run_ask(&src, &g);
        assert_eq!(gif[0].extension().unwrap(), "gif");
        let mut m = ask(Mode::Keep, &[(2.0, 5.0)]);
        m.format = "mp3".into();
        let mp3 = run_ask(&src, &m);
        let p = crate::video::probe(&mp3[0]).unwrap();
        assert!(p.video.is_none() && (p.duration.unwrap() - 3.0).abs() < 0.15);
        // Sound file: cut in place and joined (copy), and the silence finder.
        let ff = tools::find(Tool::Ffmpeg).unwrap();
        let wav = d.0.join("talk.mp3");
        let st = tools::command(&ff)
            .args(["-hide_banner", "-v", "error", "-y", "-f", "lavfi", "-i", "aevalsrc='if(between(t,1.5,8),0.5*sin(2*PI*330*t),0)':s=44100:d=10", "-c:a", "libmp3lame", "-q:a", "4"])
            .arg(&wav)
            .status()
            .unwrap();
        assert!(st.success());
        let (s0, s1) = silence_bounds(&wav, length(&wav)).unwrap();
        assert!((s0 - 1.3).abs() < 0.1 && (s1 - 8.2).abs() < 0.1, "{s0} {s1}");
        let out = run_ask(&wav, &ask(Mode::Cut, &[(3.0, 4.0)]));
        assert_eq!(out[0].file_name().unwrap().to_string_lossy(), "talk (trimmed).mp3");
        assert!((length(&out[0]) - 9.0).abs() < 0.2, "{}", length(&out[0]));
        assert!(peaks(&wav, 100).unwrap().iter().any(|p| *p > 0.3));
    }
}

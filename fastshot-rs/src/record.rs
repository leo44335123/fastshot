//! Screen / region / window recording via rawvideo pipe into ffmpeg.
//!
//! Std-only. ffmpeg is located with a three-step lookup:
//!   1) explicit --ffmpeg PATH
//!   2) PATH environment variable
//!   3) known install roots, incl. imageio_ffmpeg binaries and ComfyUI embedded Python
//!
//! Frames are captured as BGRA, converted to RGB24, and streamed to ffmpeg's
//! stdin with `-f rawvideo -pix_fmt rgb24`. Encoding is libx264 (H.264/MP4).

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::capture::{capture_region, capture_screen, CaptureError, Frame};
use crate::win32::{self, GetAsyncKeyState, HWND, SW_RESTORE, SW_MINIMIZE, VK_ESCAPE, VK_Q};

const SEARCH_DIRS: &[&str] = &[
    "D:/ComfyUI/ComfyUI_windows_portable/python_embeded/Lib/site-packages/imageio_ffmpeg/binaries",
    "C:/ComfyUI/ComfyUI_windows_portable/python_embeded/Lib/site-packages/imageio_ffmpeg/binaries",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Screen { all_monitors: bool },
    Region { x: i32, y: i32, w: i32, h: i32 },
    Window { hwnd: HWND },
}

/// Three-step ffmpeg lookup. Returns None when nothing usable is found.
pub fn find_ffmpeg(explicit: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(p) = find_on_path() {
        return Some(p);
    }
    find_in_known_dirs()
}

fn find_on_path() -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for name in ["ffmpeg.exe", "ffmpeg"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn find_in_known_dirs() -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = SEARCH_DIRS.iter().map(PathBuf::from).collect();

    if let Ok(comfy) = env::var("COMFY_ROOT") {
        roots.push(PathBuf::from(comfy).join("python_embeded/Lib/site-packages/imageio_ffmpeg/binaries"));
    }
    if let Some(home) = env::var_os("USERPROFILE") {
        let home = PathBuf::from(home);
        // python.org installs: ~/AppData/Local/Programs/Python/Python3xx/Lib/site-packages/...
        let programs = home.join("AppData/Local/Programs/Python");
        if let Ok(entries) = fs::read_dir(&programs) {
            for e in entries.flatten() {
                let p = e.path().join("Lib/site-packages/imageio_ffmpeg/binaries");
                if p.is_dir() {
                    roots.push(p);
                }
            }
        }
        roots.push(home.join("AppData/Local/Microsoft/WinGet/Links"));
        roots.push(home.join("scoop/apps/ffmpeg/current/bin"));
    }

    for dir in roots {
        if let Some(exe) = scan_ffmpeg_dir(&dir) {
            return Some(exe);
        }
    }
    None
}

fn scan_ffmpeg_dir(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            p.is_file()
                && name.to_ascii_lowercase().starts_with("ffmpeg")
                && name.to_ascii_lowercase().ends_with(".exe")
        })
        .collect();
    candidates.sort();
    // Prefer plain ffmpeg.exe over versioned names.
    candidates.sort_by_key(|p| {
        let n = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
        if n == "ffmpeg.exe" { 0 } else { 1 }
    });
    candidates.into_iter().next()
}

pub struct RecordConfig {
    pub scope: Scope,
    pub fps: u32,
    pub seconds: Option<f64>,
    pub output: PathBuf,
    pub ffmpeg: Option<PathBuf>,
    pub preset: String,
    pub crf: u32,
}

struct ActiveScope {
    frame: Frame,
    rect: Option<(i32, i32)>,
    was_minimized: bool,
    hwnd: Option<HWND>,
}

fn prepare_scope(scope: Scope) -> Result<ActiveScope, String> {
    match scope {
        Scope::Screen { all_monitors } => {
            let frame = capture_screen(all_monitors).map_err(|e| e.0)?;
            Ok(ActiveScope { frame, rect: None, was_minimized: false, hwnd: None })
        }
        Scope::Region { x, y, w, h } => {
            if w <= 0 || h <= 0 {
                return Err("record region: width/height must be positive".into());
            }
            let frame = capture_region(x, y, w, h).map_err(|e| e.0)?;
            Ok(ActiveScope { frame, rect: Some((x, y)), was_minimized: false, hwnd: None })
        }
        Scope::Window { hwnd } => {
            if unsafe { win32::IsWindow(hwnd) } == 0 {
                return Err(format!("invalid HWND {}", hwnd));
            }
            let was_minimized = unsafe { win32::IsIconic(hwnd) } != 0;
            if was_minimized {
                unsafe { win32::ShowWindow(hwnd, SW_RESTORE) };
                thread::sleep(Duration::from_millis(250));
            }
            // Always activate: a merely-visible window kept behind the current
            // foreground window would make the region blit capture THAT window
            // instead of our target (Windows foreground-lock).
            unsafe {
                win32::SetForegroundWindow(hwnd);
                win32::BringWindowToTop(hwnd);
            }
            thread::sleep(Duration::from_millis(200));

            let mut r: win32::RECT = unsafe { std::mem::zeroed() };
            if unsafe { win32::GetWindowRect(hwnd, &mut r) } == 0 {
                return Err("GetWindowRect failed".into());
            }
            let (x, y, w, h) = (r.left, r.top, r.width(), r.height());
            if w <= 0 || h <= 0 {
                return Err("window has zero size".into());
            }
            let frame = capture_region(x, y, w, h).map_err(|e| e.0)?;
            Ok(ActiveScope { frame, rect: Some((x, y)), was_minimized, hwnd: Some(hwnd) })
        }
    }
}

fn capture_into(active: &ActiveScope, scope: Scope, buf: &mut Vec<u8>) -> Result<(), String> {
    let (w, h) = (active.frame.width as i32, active.frame.height as i32);
    let frame: Result<Frame, CaptureError> = match scope {
        Scope::Screen { all_monitors } => capture_screen(all_monitors),
        Scope::Region { x, y, .. } => capture_region(x, y, w, h),
        Scope::Window { .. } => {
            if let Some((x, y)) = active.rect {
                capture_region(x, y, w, h)
            } else {
                capture_screen(false)
            }
        }
    };
    let frame = frame.map_err(|e| e.0)?;
    *buf = frame.to_rgb();
    Ok(())
}

fn spawn_ffmpeg(cfg: &RecordConfig, ffmpeg: &Path, w: usize, h: usize) -> Result<(Child, ChildStdin), String> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args([
        "-hide_banner",
        "-loglevel", "error",
        "-y",
        "-f", "rawvideo",
        "-pix_fmt", "rgb24",
        "-s", &format!("{}x{}", w, h),
        "-r", &cfg.fps.to_string(),
        "-i", "-",
        "-an",
        "-c:v", "libx264",
        "-preset", &cfg.preset,
        "-crf", &cfg.crf.to_string(),
        "-pix_fmt", "yuv420p",
        "-movflags", "+faststart",
    ])
    .arg(&cfg.output)
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::inherit());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to spawn ffmpeg ({}): {}", ffmpeg.display(), e))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "ffmpeg stdin not available".to_string())?;
    Ok((child, stdin))
}

fn key_pressed(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

/// Run a recording to completion.
pub fn record(cfg: &RecordConfig) -> Result<(), String> {
    // Explicit path wins; if the user pointed at a non-existent file, say so.
    let ffmpeg = if let Some(ref explicit) = cfg.ffmpeg {
        if !explicit.is_file() {
            return Err(format!("--ffmpeg path not found: {}", explicit.display()));
        }
        explicit.clone()
    } else {
        match find_ffmpeg(None) {
            Some(p) => p,
            None => return Err(
                "ffmpeg not found: pass --ffmpeg PATH (searched PATH, imageio_ffmpeg binaries, ComfyUI)"
                    .to_string(),
            ),
        }
    };

    let active = prepare_scope(cfg.scope)?;
    // yuv420p needs even dimensions; crop one pixel if odd.
    let w = active.frame.width & !1;
    let h = active.frame.height & !1;
    if w == 0 || h == 0 {
        return Err("captured frame is too small to encode".into());
    }

    if let Some(parent) = cfg.output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("failed to create dir: {}", e))?;
        }
    }

    let (mut child, mut stdin) = spawn_ffmpeg(cfg, &ffmpeg, w, h)?;

    println!(
        "recording: {}x{} @ {}fps -> {}",
        w, h, cfg.fps, cfg.output.display()
    );
    if cfg.seconds.is_some() {
        println!("stop: --seconds {:?} or press Q / Esc", cfg.seconds);
    } else {
        println!("stop: press Q or Esc");
    }

    let frame_delay = Duration::from_nanos(1_000_000_000 / cfg.fps as u64);
    let start = Instant::now();
    let deadline = cfg.seconds.map(|s| start + Duration::from_secs_f64(s));
    let mut rgb: Vec<u8> = Vec::with_capacity(w * h * 3);
    let mut frames = 0u64;
    let mut next_frame = start;
    let mut last_report = start;

    let result = loop {
        let now = Instant::now();
        if let Some(d) = deadline {
            if now >= d {
                break Ok(());
            }
        }
        if key_pressed(VK_Q) || key_pressed(VK_ESCAPE) {
            println!("stop key pressed");
            break Ok(());
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break Err(format!("ffmpeg exited early with status {}", status));
        }

        if now < next_frame {
            thread::sleep(next_frame - now);
        }
        next_frame = Instant::now() + frame_delay;

        if let Err(e) = capture_into(&active, cfg.scope, &mut rgb) {
            break Err(e);
        }
        // Crop to even width if needed (raw RGB24 rows are w*3 bytes).
        let stride = active.frame.width * 3;
        let target_stride = w * 3;
        let payload = if stride == target_stride {
            rgb.as_slice()
        } else {
            // Build a cropped buffer row by row.
            let mut cropped = Vec::with_capacity(target_stride * h);
            for y in 0..h {
                let off = y * stride;
                cropped.extend_from_slice(&rgb[off..off + target_stride]);
            }
            // Reuse storage next frame.
            rgb = cropped;
            rgb.as_slice()
        };
        if let Err(e) = stdin.write_all(payload) {
            break Err(format!("ffmpeg pipe write failed: {}", e));
        }
        frames += 1;

        if now.duration_since(last_report) >= Duration::from_secs(1) {
            let elapsed = now.duration_since(start).as_secs_f64();
            println!("  frames={} elapsed={:.1}s fps={:.1}", frames, elapsed, frames as f64 / elapsed);
            last_report = now;
        }
    };

    // Closing stdin signals EOF so ffmpeg finalizes the MP4 (moov atom).
    drop(stdin);
    let status = child.wait().map_err(|e| e.to_string())?;
    if let Some(hwnd) = active.hwnd {
        if active.was_minimized {
            unsafe { win32::ShowWindow(hwnd, SW_MINIMIZE) };
        }
    }

    result?;
    if !status.success() {
        return Err(format!(
            "ffmpeg failed with status {} (check --ffmpeg and codec support)",
            status
        ));
    }

    let bytes = fs::metadata(&cfg.output).map(|m| m.len()).unwrap_or(0);
    let elapsed = start.elapsed().as_secs_f64();
    println!("done: frames={} elapsed={:.2}s avg_fps={:.1}", frames, elapsed, frames as f64 / elapsed.max(0.001));
    println!("file={} bytes={}", cfg.output.display(), bytes);
    Ok(())
}

//! fastshot-rs -- fast, dependency-free Windows screenshot CLI (Rust edition).
//!
//! New in this edition: persistent window locking (`lock`) with automatic
//! re-acquisition by title, and reliable capture of minimized windows.

mod capture;
mod lock;
mod png;
mod record;
mod win32;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use capture::{capture_region, capture_screen, capture_window, copy_to_clipboard, screen_info, CaptureError, Frame};
use win32::{enable_dpi_awareness, find_window, list_windows, window_title, HWND};

const VERSION: &str = "1.0.0";

#[derive(Debug)]
struct Options {
    output: Option<String>,
    clipboard: bool,
    alpha: bool,
    all_monitors: bool,
    allow_restore: bool,
    title: Option<String>,
    hwnd: Option<HWND>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            output: None,
            clipboard: false,
            alpha: false,
            all_monitors: false,
            allow_restore: true,
            title: None,
            hwnd: None,
        }
    }
}

fn default_path(ext: &str) -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("fastshot_{}.{}", secs, ext)
}

fn finish(frame: &Frame, opts: &Options) -> Result<(), String> {
    if opts.clipboard {
        copy_to_clipboard(frame).map_err(|e| e.to_string())?;
        println!("clipboard=ok (CF_DIB)");
    }
    let path = opts.output.clone().unwrap_or_else(|| default_path("png"));
    let target = PathBuf::from(&path);
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("failed to create dir: {}", e))?;
        }
    }
    let png = frame
        .to_png(opts.alpha)
        .map_err(|e| format!("PNG encode failed: {}", e))?;
    fs::write(&target, &png).map_err(|e| format!("failed to write file: {}", e))?;
    println!("file={}", target.display());
    println!("size={}x{} bytes={}", frame.width, frame.height, png.len());
    Ok(())
}

fn parse_i64(s: &str) -> Result<i64, String> {
    s.parse::<i64>().map_err(|_| format!("invalid integer: {}", s))
}

fn help() {
    println!("fastshot-rs v{} -- fast, dependency-free Windows screenshot CLI", VERSION);
    println!();
    println!("USAGE:");
    println!("  fastshot-rs <command> [options]");
    println!();
    println!("COMMANDS:");
    println!("  screen              Capture the primary screen (or --all-monitors)");
    println!("  region X Y W H      Capture a rectangle in virtual-desktop coordinates");
    println!("  window              Capture a window: locked window, active window, or");
    println!("                      one matched by --title / --hwnd");
    println!("  record              Record video to MP4 (screen / region / window)");
    println!("  lock                Lock a target window (--title SUBSTR or --hwnd N)");
    println!("  unlock              Clear the current window lock");
    println!("  status              Show the current lock state");
    println!("  windows             List visible titled windows");
    println!("  info                Print screen/monitor geometry");
    println!("  bench               Benchmark PNG encoding");
    println!("  version             Print version");
    println!();
    println!("CAPTURE OPTIONS (screen/region/window):");
    println!("  -o, --output PATH       Output PNG path");
    println!("      --clipboard         Also copy to clipboard (CF_DIB)");
    println!("      --alpha             Write RGBA PNG");
    println!("      --all-monitors      (screen) Capture full virtual desktop");
    println!("      --no-restore        (window) Do NOT temporarily restore a minimized");
    println!("                          window for capture (faster but may be blank)");
    println!();
    println!("RECORD OPTIONS:");
    println!("  record screen            Record the primary screen (or --all-monitors)");
    println!("  record region X Y W H    Record a rectangle");
    println!("  record window            Record a window (locked / active / --title / --hwnd)");
    println!("  -o, --output PATH        Output MP4 path (default: fastshot_<ts>.mp4)");
    println!("      --fps N              Frames per second (default 20)");
    println!("      --seconds N          Stop after N seconds (default: until Q/Esc)");
    println!("      --ffmpeg PATH        Explicit ffmpeg path (auto-located if omitted)");
    println!("      --preset NAME        libx264 preset (default ultrafast)");
    println!("      --crf N              H.264 quality, lower=better (default 23)");
    println!("      --title / --hwnd / --all-monitors / --no-restore  same as capture");
}

fn lock_or_active() -> Result<HWND, String> {
    if let Some(l) = lock::load() {
        let w = l.resolve()?;
        println!("using lock: {:?} (hwnd={})", w.title, w.hwnd);
        return Ok(w.hwnd);
    }
    let hwnd = unsafe { win32::GetForegroundWindow() };
    if hwnd == 0 {
        return Err("no active window".into());
    }
    Ok(hwnd)
}

fn make_window_info(hwnd: HWND) -> win32::WindowInfo {
    let rect = unsafe {
        let mut r = std::mem::zeroed();
        win32::GetWindowRect(hwnd, &mut r);
        r
    };
    win32::WindowInfo { hwnd, title: window_title(hwnd), rect }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        help();
        return Ok(());
    }
    if args[0] == "help" || args[0] == "-h" || args[0] == "--help" {
        help();
        return Ok(());
    }
    if args[0] == "version" {
        println!("{}", VERSION);
        return Ok(());
    }

    let command = args[0].clone();
    let rest = &args[1..];

    let _dpi = enable_dpi_awareness();

    match command.as_str() {
        "info" => {
            let i = screen_info();
            println!("primary         : {}x{}", i.primary_width, i.primary_height);
            println!("virtual desktop : x={} y={} {}x{}", i.virtual_x, i.virtual_y, i.virtual_width, i.virtual_height);
            println!("monitors        : {}", i.monitors);
            Ok(())
        }
        "windows" => {
            let wins = list_windows();
            if wins.is_empty() {
                println!("(no visible titled windows)");
            } else {
                println!("{:>12}  {:>11}  TITLE", "HWND", "WxH");
                for w in wins {
                    println!("{:>12}  {:>4}x{:<6}  {}", w.hwnd, w.rect.width(), w.rect.height(), w.title);
                }
            }
            Ok(())
        }
        "bench" => {
            let w = 1920usize;
            let h = 1080usize;
            let mut pixels = Vec::with_capacity(w * h * 3);
            for y in 0..h {
                for x in 0..w {
                    pixels.push(((x * 7) & 0xFF) as u8);
                    pixels.push(((y * 3) & 0xFF) as u8);
                    pixels.push(((x + y) & 0xFF) as u8);
                }
            }
            let mut best = f64::MAX;
            let mut best_len = 0usize;
            for _ in 0..3 {
                let t = Instant::now();
                let out = png::encode_png(w as u32, h as u32, &pixels, false)
                    .map_err(|e| e.to_string())?;
                best_len = out.len();
                best = best.min(t.elapsed().as_secs_f64());
            }
            println!("png_encode {}x{}: {:.4}s best of 3 (out={} bytes)", w, h, best, best_len);
            Ok(())
        }
        "lock" => {
            let mut opts = Options::default();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--title" => {
                        i += 1;
                        if i >= rest.len() { return Err("--title needs a value".into()); }
                        opts.title = Some(rest[i].clone());
                    }
                    "--hwnd" => {
                        i += 1;
                        if i >= rest.len() { return Err("--hwnd needs a value".into()); }
                        opts.hwnd = Some(parse_i64(&rest[i])? as HWND);
                    }
                    _ => return Err(format!("unknown lock option: {}", rest[i])),
                }
                i += 1;
            }
            let target = if let Some(hwnd) = opts.hwnd {
                if unsafe { win32::IsWindow(hwnd) } == 0 {
                    return Err(format!("invalid HWND {}", hwnd));
                }
                make_window_info(hwnd)
            } else if let Some(title) = opts.title.as_ref() {
                find_window(title).ok_or_else(|| format!("no visible window matching {:?}", title))?
            } else {
                let hwnd = unsafe { win32::GetForegroundWindow() };
                if hwnd == 0 { return Err("no active window".into()); }
                make_window_info(hwnd)
            };
            lock::save(&lock::Lock { hwnd: target.hwnd, title: target.title.clone() })?;
            println!("locked: {:?} (hwnd={})", target.title, target.hwnd);
            Ok(())
        }
        "unlock" => {
            lock::clear()?;
            println!("lock cleared");
            Ok(())
        }
        "status" => {
            match lock::load() {
                Some(l) => match l.resolve() {
                    Ok(w) => println!("locked: {:?} (hwnd={}, live={})", l.title, w.hwnd, w.hwnd == l.hwnd),
                    Err(e) => println!("locked (stale): {:?} (hwnd={}) -- {}", l.title, l.hwnd, e),
                },
                None => println!("no lock set"),
            }
            Ok(())
        }
        "record" => {
            let sub = rest.first().ok_or_else(|| {
                "record needs a scope: screen | region X Y W H | window".to_string()
            })?.clone();
            let tail = &rest[1..];

            let mut output: Option<String> = None;
            let mut fps: u32 = 20;
            let mut seconds: Option<f64> = None;
            let mut ffmpeg: Option<PathBuf> = None;
            let mut preset = "ultrafast".to_string();
            let mut crf: u32 = 23;
            let mut all_monitors = false;
            let mut title: Option<String> = None;
            let mut hwnd: Option<HWND> = None;
            let mut pos: Vec<i64> = Vec::new();
            let mut i = 0;
            while i < tail.len() {
                match tail[i].as_str() {
                    "-o" | "--output" => {
                        i += 1;
                        if i >= tail.len() { return Err("--output needs a value".into()); }
                        output = Some(tail[i].clone());
                    }
                    "--fps" => {
                        i += 1;
                        if i >= tail.len() { return Err("--fps needs a value".into()); }
                        fps = tail[i].parse::<u32>().map_err(|_| "invalid --fps".to_string())?;
                        if fps == 0 || fps > 120 { return Err("--fps must be 1..120".into()); }
                    }
                    "--seconds" => {
                        i += 1;
                        if i >= tail.len() { return Err("--seconds needs a value".into()); }
                        seconds = Some(tail[i].parse::<f64>().map_err(|_| "invalid --seconds".to_string())?);
                    }
                    "--ffmpeg" => {
                        i += 1;
                        if i >= tail.len() { return Err("--ffmpeg needs a value".into()); }
                        ffmpeg = Some(PathBuf::from(&tail[i]));
                    }
                    "--preset" => {
                        i += 1;
                        if i >= tail.len() { return Err("--preset needs a value".into()); }
                        preset = tail[i].clone();
                    }
                    "--crf" => {
                        i += 1;
                        if i >= tail.len() { return Err("--crf needs a value".into()); }
                        crf = tail[i].parse::<u32>().map_err(|_| "invalid --crf".to_string())?;
                    }
                    "--all-monitors" => all_monitors = true,
                    "--no-restore" => {}, // accepted for CLI symmetry; window scope restores on start
                    "--title" => {
                        i += 1;
                        if i >= tail.len() { return Err("--title needs a value".into()); }
                        title = Some(tail[i].clone());
                    }
                    "--hwnd" => {
                        i += 1;
                        if i >= tail.len() { return Err("--hwnd needs a value".into()); }
                        hwnd = Some(parse_i64(&tail[i])? as HWND);
                    }
                    s if s.starts_with('-') => return Err(format!("unknown record option: {}", s)),
                    s => pos.push(parse_i64(s)?),
                }
                i += 1;
            }

            let scope = match sub.as_str() {
                "screen" => record::Scope::Screen { all_monitors },
                "region" => {
                    if pos.len() != 4 { return Err("record region needs 4 integers: X Y W H".into()); }
                    let (x, y, w, h) = (pos[0] as i32, pos[1] as i32, pos[2] as i32, pos[3] as i32);
                    if w <= 0 || h <= 0 { return Err("width/height must be positive".into()); }
                    record::Scope::Region { x, y, w, h }
                }
                "window" => {
                    let target = if let Some(h) = hwnd {
                        if unsafe { win32::IsWindow(h) } == 0 { return Err(format!("invalid HWND {}", h)); }
                        h
                    } else if let Some(ref t) = title {
                        find_window(t).ok_or_else(|| format!("no visible window matching {:?}", t))?.hwnd
                    } else {
                        lock_or_active()?
                    };
                    record::Scope::Window { hwnd: target }
                }
                other => return Err(format!("unknown record scope: {} (use screen/region/window)", other)),
            };

            let cfg = record::RecordConfig {
                scope,
                fps,
                seconds,
                output: PathBuf::from(output.unwrap_or_else(|| default_path("mp4"))),
                ffmpeg,
                preset,
                crf,
            };
            record::record(&cfg)
        }
        "screen" | "region" | "window" => {
            let mut opts = Options::default();
            let mut pos: Vec<i64> = Vec::new();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "-o" | "--output" => {
                        i += 1;
                        if i >= rest.len() { return Err("--output needs a value".into()); }
                        opts.output = Some(rest[i].clone());
                    }
                    "--clipboard" => opts.clipboard = true,
                    "--alpha" => opts.alpha = true,
                    "--all-monitors" => opts.all_monitors = true,
                    "--no-restore" => {
                        opts.allow_restore = false;
                    }
                    "--title" => {
                        i += 1;
                        if i >= rest.len() { return Err("--title needs a value".into()); }
                        opts.title = Some(rest[i].clone());
                    }
                    "--hwnd" => {
                        i += 1;
                        if i >= rest.len() { return Err("--hwnd needs a value".into()); }
                        opts.hwnd = Some(parse_i64(&rest[i])? as HWND);
                    }
                    s if s.starts_with('-') => return Err(format!("unknown option: {}", s)),
                    s => pos.push(parse_i64(s)?),
                }
                i += 1;
            }

            let frame: Result<Frame, CaptureError> = match command.as_str() {
                "screen" => capture_screen(opts.all_monitors),
                "region" => {
                    if pos.len() != 4 {
                        return Err("region needs 4 integers: X Y W H".into());
                    }
                    let (x, y, w, h) = (pos[0] as i32, pos[1] as i32, pos[2] as i32, pos[3] as i32);
                    if w <= 0 || h <= 0 { return Err("width/height must be positive".into()); }
                    capture_region(x, y, w, h)
                }
                "window" => {
                    let target = if let Some(hwnd) = opts.hwnd {
                        if unsafe { win32::IsWindow(hwnd) } == 0 {
                            return Err(format!("invalid HWND {}", hwnd));
                        }
                        hwnd
                    } else if let Some(title) = opts.title.as_ref() {
                        find_window(title)
                            .ok_or_else(|| format!("no visible window matching {:?}", title))?
                            .hwnd
                    } else {
                        lock_or_active()?
                    };
                    capture_window(target, opts.allow_restore)
                }
                _ => unreachable!(),
            };

            let frame = frame.map_err(|e| e.0)?;
            finish(&frame, &opts)
        }
        _ => {
            help();
            Err(format!("unknown command: {}", command))
        }
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {}", e);
        std::process::exit(2);
    }
}

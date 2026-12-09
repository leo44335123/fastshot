//! Reproducible performance benchmarks for fastshot-rs.
//!
//! Measures the full screenshot pipeline in stages so regressions can be
//! attributed: raw grab (BitBlt + GetDIBits), BGRA->RGB conversion, PNG
//! encoding, and the end-to-end total. Every stage is sampled multiple times
//! and reported as min / p50 / p95 (seconds) to smooth out scheduler noise.
//!
//! This module is benchmark-only; it is not used by the capture commands.

use crate::capture::{capture_region, capture_screen};
use crate::png::encode_png;
use std::time::Instant;

/// Sorted-sample summary: (min, median/p50, p95) in seconds.
fn summarize(mut samples: Vec<f64>) -> (f64, f64, f64) {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = samples.len();
    let min = samples[0];
    let p50 = samples[n / 2];
    let p95 = samples[(n * 95) / 100];
    (min, p50, p95)
}

struct StageStats {
    grab: (f64, f64, f64),
    convert: (f64, f64, f64),
    png: (f64, f64, f64),
    total: (f64, f64, f64),
    png_bytes: usize,
}

/// Benchmark a region capture of `w x h` for `iters` samples (plus 2 warmups).
fn bench_region(w: i32, h: i32, iters: usize) -> Result<StageStats, String> {
    // Warm up: first BitBlt can be slow due to lazy DC/GDI init.
    for _ in 0..2 {
        let f = capture_region(0, 0, w, h).map_err(|e| e.0)?;
        let rgb = f.to_rgb();
        let _ = encode_png(w as u32, h as u32, &rgb, false).map_err(|e| e.to_string())?;
    }

    let mut gs = Vec::with_capacity(iters);
    let mut cs = Vec::with_capacity(iters);
    let mut ps = Vec::with_capacity(iters);
    let mut ts = Vec::with_capacity(iters);
    let mut last_png = 0usize;

    for _ in 0..iters {
        let t0 = Instant::now();
        let frame = capture_region(0, 0, w, h).map_err(|e| e.0)?;
        let t1 = Instant::now();
        let rgb = frame.to_rgb();
        let t2 = Instant::now();
        let out = encode_png(w as u32, h as u32, &rgb, false).map_err(|e| e.to_string())?;
        let t3 = Instant::now();

        gs.push((t1 - t0).as_secs_f64());
        cs.push((t2 - t1).as_secs_f64());
        ps.push((t3 - t2).as_secs_f64());
        ts.push((t3 - t0).as_secs_f64());
        last_png = out.len();
    }

    Ok(StageStats {
        grab: summarize(gs),
        convert: summarize(cs),
        png: summarize(ps),
        total: summarize(ts),
        png_bytes: last_png,
    })
}

fn fmt3(t: (f64, f64, f64)) -> String {
    format!("{:.4} / {:.4} / {:.4}", t.0, t.1, t.2)
}

/// Run the full benchmark suite. `iters` = samples per resolution (>= 3).
pub fn run(iters: usize) -> Result<(), String> {
    let iters = iters.max(3);
    let resolutions: [(i32, i32); 4] = [(640, 480), (1280, 720), (1920, 1080), (2560, 1440)];

    println!("fastshot-rs performance benchmark");
    println!("samples per resolution: {} (+2 warmups), values in seconds", iters);
    println!();
    println!("{:>12}  {:>26}  {:>26}  {:>26}  {:>26}  {:>9}",
        "resolution", "grab min/p50/p95", "rgb min/p50/p95", "png min/p50/p95", "total min/p50/p95", "png KiB");
    println!("{}", "-".repeat(130));

    for &(w, h) in &resolutions {
        let s = bench_region(w, h, iters)?;
        let raw = (w as usize) * (h as usize) * 3;
        let ratio = 100.0 * s.png_bytes as f64 / raw as f64;
        println!("{:>12}  {:>26}  {:>26}  {:>26}  {:>26}  {:>6} ({:.1}%)",
            format!("{}x{}", w, h),
            fmt3(s.grab), fmt3(s.convert), fmt3(s.png), fmt3(s.total),
            s.png_bytes / 1024, ratio);
    }

    // Full virtual-desktop grab (single monitor on this machine) as a reference.
    let info = capture_screen(false);
    if let Ok(frame) = info {
        let (w, h) = (frame.width, frame.height);
        let mut samples = Vec::with_capacity(iters);
        for _ in 0..iters {
            let t = Instant::now();
            let _ = capture_screen(false).map_err(|e| e.0)?;
            samples.push(t.elapsed().as_secs_f64());
        }
        let (mn, p50, p95) = summarize(samples);
        println!();
        println!("full-screen grab {}x{}: min/p50/p95 = {:.4} / {:.4} / {:.4} s",
            w, h, mn, p50, p95);
    }

    println!();
    println!("note: grab=GDI BitBlt+GetDIBits; rgb=BGRA->RGB; png=encode; total=grab+rgb+png.");
    println!("      pct = PNG size / raw RGB24 size (lower = better compression).");
    println!("      Screen content affects PNG size/encode time; grab cost scales with pixel count.");
    Ok(())
}

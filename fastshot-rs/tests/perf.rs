//! Performance regression tests with deliberately generous thresholds.
//!
//! These do NOT assert exact timings (machine load varies wildly); they assert
//! the pipeline stays within an order-of-magnitude budget so a catastrophic
//! regression (e.g. an accidental O(n^2) in encoding) fails the suite.
//! Real numbers for the README come from `fastshot-rs bench`, not from here.

use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_fastshot-rs"))
        .args(args)
        .output()
        .expect("binary should be runnable")
}

#[test]
fn bench_command_runs_and_reports_all_stages() {
    let out = run(&["bench", "3"]);
    assert!(out.status.success(), "bench failed: {:?}", out.stderr);
    let text = String::from_utf8_lossy(&out.stdout);
    for stage in ["grab", "rgb", "png", "total", "full-screen"] {
        assert!(text.contains(stage), "bench output missing '{}': {}", stage, text);
    }
    // Four resolution rows must be present.
    for res in ["640x480", "1280x720", "1920x1080", "2560x1440"] {
        assert!(text.contains(res), "bench output missing '{}': {}", res, text);
    }
}

#[test]
fn bench_clamps_tiny_sample_count() {
    // 1 sample must be clamped to >=3 internally and still succeed.
    let out = run(&["bench", "1"]);
    assert!(out.status.success(), "bench with 1 sample failed: {:?}", out.stderr);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("samples per resolution: 3"), "clamp not applied: {}", text);
}

#[test]
fn small_capture_within_generous_budget() {
    // Time a real 640x480 PNG capture end-to-end via the CLI.
    let start = std::time::Instant::now();
    let out = run(&["region", "0", "0", "640", "480", "-o", "target/perf_probe.png"]);
    let elapsed = start.elapsed();
    assert!(out.status.success(), "capture failed: {:?}", out.stderr);
    // 5 seconds is extremely generous; catches only gross regressions.
    assert!(
        elapsed.as_secs_f64() < 5.0,
        "640x480 capture+encode took {:.3}s (budget 5s)",
        elapsed.as_secs_f64()
    );
    let png = std::fs::read("target/perf_probe.png").expect("png should exist");
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "not a valid PNG");
    let _ = std::fs::remove_file("target/perf_probe.png");
}

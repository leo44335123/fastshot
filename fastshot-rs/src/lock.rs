//! Window lock state, persisted as JSON in the user's home directory.
//!
//! Zero dependencies: a tiny hand-rolled JSON reader/writer for a single
//! flat object. The lock stores both HWND and title so that a window whose
//! handle changed (app restarted) can be re-acquired by title.

use std::fs;
use std::path::PathBuf;

use crate::win32::{find_window, window_title, WindowInfo, HWND};

#[derive(Debug, Clone)]
pub struct Lock {
    pub hwnd: HWND,
    pub title: String,
}

fn lock_path() -> PathBuf {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".fastshot.lock.json")
}

/// Escape a string for JSON (quotes, backslashes, control chars).
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Extract the value of a string or numeric field from flat JSON.
fn extract_field(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let idx = text.find(&needle)? + needle.len();
    let rest = &text[idx..];
    let colon = rest.find(':')?;
    let mut value = rest[colon + 1..].trim_start();
    if value.starts_with('"') {
        value = &value[1..];
        let mut result = String::new();
        let mut chars = value.chars();
        while let Some(c) = chars.next() {
            if c == '"' {
                break;
            }
            if c == '\\' {
                if let Some(esc) = chars.next() {
                    result.push(match esc {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        '"' => '"',
                        '\\' => '\\',
                        other => other,
                    });
                }
            } else {
                result.push(c);
            }
        }
        Some(result)
    } else {
        let end = value.find(|c: char| c == ',' || c == '}').unwrap_or(value.len());
        Some(value[..end].trim().to_string())
    }
}

pub fn save(lock: &Lock) -> Result<(), String> {
    let json = format!(
        "{{\n  \"hwnd\": {},\n  \"title\": \"{}\"\n}}\n",
        lock.hwnd,
        json_escape(&lock.title)
    );
    fs::write(lock_path(), json).map_err(|e| format!("failed to save lock: {}", e))
}

pub fn load() -> Option<Lock> {
    let text = fs::read_to_string(lock_path()).ok()?;
    let hwnd: HWND = extract_field(&text, "hwnd")?.parse().ok()?;
    let title = extract_field(&text, "title").unwrap_or_default();
    Some(Lock { hwnd, title })
}

pub fn clear() -> Result<(), String> {
    let path = lock_path();
    if path.exists() {
        fs::remove_file(path).map_err(|e| format!("failed to clear lock: {}", e))?;
    }
    Ok(())
}

impl Lock {
    /// Resolve this lock to a live window: validate HWND first, then re-find
    /// by title if the handle is stale (window was closed and reopened).
    pub fn resolve(&self) -> Result<WindowInfo, String> {
        unsafe {
            if crate::win32::IsWindow(self.hwnd) != 0
                && !window_title(self.hwnd).is_empty()
            {
                let mut rect = std::mem::zeroed();
                if crate::win32::GetWindowRect(self.hwnd, &mut rect) != 0 {
                    return Ok(WindowInfo {
                        hwnd: self.hwnd,
                        title: window_title(self.hwnd),
                        rect,
                    });
                }
            }
        }
        if !self.title.is_empty() {
            if let Some(w) = find_window(&self.title) {
                return Ok(w);
            }
        }
        Err(format!(
            "locked window is gone (hwnd={}, title={:?}); use `lock --title ...` again",
            self.hwnd, self.title
        ))
    }
}

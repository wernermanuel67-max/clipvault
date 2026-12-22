use crate::store::ClipStore;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Attempts to read text from the system clipboard using `arboard`,
/// falling back to `wl-paste`, `xclip`, or `xsel` on Linux if needed.
pub fn read_clipboard_text(cb: &mut Option<arboard::Clipboard>) -> Option<String> {
    if cb.is_none() {
        *cb = arboard::Clipboard::new().ok();
    }
    if let Some(clipboard) = cb.as_mut()
        && let Ok(text) = clipboard.get_text()
    {
        return Some(text);
    }

    // Fallback to CLI clipboard utilities
    let fallbacks: &[(&str, &[&str])] = &[
        ("wl-paste", &["--no-newline"]),
        ("xclip", &["-o", "-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--output"]),
    ];

    for (cmd, args) in fallbacks {
        if let Ok(output) = Command::new(cmd)
            .args(*args)
            .stderr(Stdio::null())
            .output()
            && output.status.success()
            && let Ok(text) = String::from_utf8(output.stdout)
        {
            return Some(text);
        }
    }

    None
}

/// Writes text to the system clipboard using `arboard`,
/// falling back to `wl-copy`, `xclip`, or `xsel` if needed.
pub fn write_clipboard_text(text: &str) -> Result<(), String> {
    if let Ok(mut cb) = arboard::Clipboard::new()
        && cb.set_text(text.to_string()).is_ok()
    {
        return Ok(());
    }

    let fallbacks: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];

    for (cmd, args) in fallbacks {
        if let Ok(mut child) = Command::new(cmd)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if let Ok(status) = child.wait()
                && status.success()
            {
                return Ok(());
            }
        }
    }

    Err("Could not access system clipboard (tried arboard, wl-copy, xclip, xsel)".to_string())
}

/// Spawns a background thread that polls the system clipboard and persists new text entries.
pub fn start_watcher(
    store: Arc<Mutex<ClipStore>>,
    last_written: Arc<Mutex<Option<String>>>,
    stop: Arc<AtomicBool>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut cb = arboard::Clipboard::new().ok();
        let mut last_seen = read_clipboard_text(&mut cb).unwrap_or_default();

        while !stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(400));

            if let Some(current) = read_clipboard_text(&mut cb) {
                if current.trim().is_empty() || current == last_seen {
                    continue;
                }
                last_seen = current.clone();

                // Skip re-recording if ClipVault itself just wrote this text
                if let Ok(mut lw) = last_written.lock()
                    && lw.as_deref() == Some(current.as_str())
                {
                    *lw = None;
                    continue;
                }

                if let Ok(mut guard) = store.lock()
                    && guard.add_clipboard_text(current)
                {
                    let _ = guard.save();
                }
            }
        }
    })
}

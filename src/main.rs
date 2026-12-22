mod app;
mod clipboard;
mod store;

use app::ClipVaultApp;
use store::{ClipEntry, ClipStore, format_relative_time};
use std::process::ExitCode;

fn print_help() {
    println!(
        "\
ClipVault v{} — Fast, native Linux Clipboard Manager

USAGE:
    clipvault                  Launch the ClipVault GUI
    clipvault --list           List saved clipboard history
    clipvault --search <QUERY> Search clipboard history and snippets
    clipvault --add <TEXT>     Add a text entry to ClipVault history
    clipvault --clear          Clear all unpinned history entries
    clipvault --version        Print version information
    clipvault --help           Print this help message",
        env!("CARGO_PKG_VERSION")
    );
}

fn single_line_preview(text: &str, max_chars: usize) -> String {
    let collapsed = text.replace(['\r', '\n'], " ↵ ");
    if collapsed.chars().count() > max_chars {
        let s: String = collapsed.chars().take(max_chars).collect();
        format!("{s}...")
    } else {
        collapsed
    }
}

fn print_entries(entries: &[&ClipEntry]) {
    if entries.is_empty() {
        println!("(no clipboard entries)");
        return;
    }
    for (idx, entry) in entries.iter().enumerate() {
        let mut tags = Vec::new();
        if entry.pinned {
            tags.push("PIN");
        }
        if entry.is_snippet {
            tags.push("SNIPPET");
        }
        let tag_str = if tags.is_empty() {
            String::new()
        } else {
            format!("[{}] ", tags.join(","))
        };
        let title_str = entry
            .title
            .as_deref()
            .map(|t| format!("{t}: "))
            .unwrap_or_default();
        println!(
            "{:>3}. {}{}{} ({})",
            idx + 1,
            tag_str,
            title_str,
            single_line_preview(&entry.content, 80),
            format_relative_time(entry.timestamp_secs)
        );
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if !args.is_empty() {
        match args[0].as_str() {
            "--help" | "-h" => {
                print_help();
                return ExitCode::SUCCESS;
            }
            "--version" | "-V" => {
                println!("clipvault {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--list" => {
                let store = ClipStore::load_default();
                let refs: Vec<&ClipEntry> = store.entries.iter().collect();
                print_entries(&refs);
                return ExitCode::SUCCESS;
            }
            "--search" => {
                if args.len() < 2 {
                    eprintln!("Error: --search requires a query argument.");
                    return ExitCode::FAILURE;
                }
                let query = args[1..].join(" ");
                let store = ClipStore::load_default();
                let matches = store.search(&query);
                print_entries(&matches);
                return ExitCode::SUCCESS;
            }
            "--add" => {
                if args.len() < 2 {
                    eprintln!("Error: --add requires text to save.");
                    return ExitCode::FAILURE;
                }
                let text = args[1..].join(" ");
                let mut store = ClipStore::load_default();
                let changed = store.add_clipboard_text(text);
                if let Err(err) = store.save() {
                    eprintln!("Error saving history: {err}");
                    return ExitCode::FAILURE;
                }
                if changed {
                    println!("Added entry to ClipVault.");
                } else {
                    println!("Entry already at top of ClipVault (timestamp updated).");
                }
                return ExitCode::SUCCESS;
            }
            "--clear" => {
                let mut store = ClipStore::load_default();
                let removed = store.clear_unpinned();
                if let Err(err) = store.save() {
                    eprintln!("Error saving history: {err}");
                    return ExitCode::FAILURE;
                }
                println!("Cleared {removed} unpinned entry(ies).");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("Unknown option: {other}\n");
                print_help();
                return ExitCode::FAILURE;
            }
        }
    }

    let store = ClipStore::load_default();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([680.0, 560.0])
            .with_min_inner_size([460.0, 380.0])
            .with_title("ClipVault"),
        ..Default::default()
    };

    match eframe::run_native(
        "ClipVault",
        options,
        Box::new(|cc| Ok(Box::new(ClipVaultApp::new(cc, store)))),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Failed to launch ClipVault GUI: {err}");
            ExitCode::FAILURE
        }
    }
}

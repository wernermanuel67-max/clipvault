# ClipVault

A fast, native Linux Clipboard Manager (inspired by Windows **Win+V** and **Ditto**) written in **Rust** with `egui` / `eframe`.

## Features

- **Automatic Background Watcher**: Continuously monitors your system clipboard (`arboard` with graceful fallback to `wl-paste` / `xclip` / `xsel`), deduplicating entries and moving recent copies to the top.
- **Persistent JSON History**: Automatically saves history, pinned items, and reusable snippets to `~/.local/share/clipvault/history.json` (configurable limit, default 200 items).
- **Modern Native UI**:
  - Instant live search bar
  - Filter tabs: **All**, **Pinned**, and **Snippets**
  - 1-click Copy back to clipboard
  - Pin / Unpin entries so they survive history cleanup
  - Delete individual entries or clear all unpinned history
  - Create and manage custom reusable **Snippets** (with optional titles)
- **CLI Mode**: Query and manage your clipboard vault directly from scripts or the terminal.

## Installation

### Download Prebuilt Binary

Download the latest `clipvault-linux-x86_64` binary from [GitHub Releases](https://github.com/wernermanuel67-max/clipvault/releases), make it executable, and move it into your `$PATH`:

```bash
chmod +x clipvault-linux-x86_64
mv clipvault-linux-x86_64 ~/.local/bin/clipvault
```

### Build from Source

```bash
git clone https://github.com/wernermanuel67-max/clipvault.git
cd clipvault
cargo build --release
```

The compiled binary will be located at `target/release/clipvault`.

### Desktop Entry (Optional)

To add ClipVault to your Linux application launcher:

```bash
cp assets/clipvault.desktop ~/.local/share/applications/
```

## Usage

### Launch GUI

```bash
clipvault
```

Tip: Bind `clipvault` to a desktop shortcut (such as `Super+V`) in your desktop environment settings for a native Win+V experience.

### CLI Commands

```bash
clipvault --list               # List saved clipboard history
clipvault --search <QUERY>     # Search entries matching QUERY
clipvault --add <TEXT>         # Add a text entry to ClipVault
clipvault --clear              # Clear all unpinned history entries
clipvault --help               # Show help message
```

## Storage

History is stored in `~/.local/share/clipvault/history.json` (or `$XDG_DATA_HOME/clipvault/history.json` if set).

## Development

```bash
cargo test
cargo run
```

## License

MIT License — Copyright (c) 2026 Manu. See [LICENSE](LICENSE) for details.

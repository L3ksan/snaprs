# snaprs

A lightweight Windows CLI screenshot utility written in Rust using Win32 GDI and `png`.

## Features

- Captures the full virtual desktop (multi-monitor aware) or the active foreground window
- Optional countdown delay before capture
- Outputs standard 8-bit RGBA PNG files
- Minimal dependencies and fast compilation

## Installation

Make sure you have [Rust](https://www.rust-lang.org/tools/install) installed on Windows:

```bash
cargo build --release
```

The binary will be available at `target/release/snaprs.exe`.

## Usage

```bash
# Capture full virtual screen to screenshot_<timestamp>.png
snaprs

# Capture to a custom path
snaprs --out capture.png

# Capture the active foreground window after a 3-second delay
snaprs --window --delay 3 --out window.png
```

## Options

| Flag | Description |
| --- | --- |
| `-o, --out <PATH>` | Output PNG file path |
| `-d, --delay <SECS>` | Delay in seconds before capturing |
| `-w, --window` | Capture only the active foreground window |
| `-h, --help` | Print help information |

## License

MIT

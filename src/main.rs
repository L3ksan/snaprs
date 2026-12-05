use std::env;
use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, PartialEq, Eq)]
struct CliOptions {
    out: Option<PathBuf>,
    delay_secs: u64,
    active_window: bool,
    show_help: bool,
}

fn parse_args<I, S>(args: I) -> Result<CliOptions, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut opts = CliOptions {
        out: None,
        delay_secs: 0,
        active_window: false,
        show_help: false,
    };

    let mut iter = args.into_iter();
    let _bin = iter.next();

    while let Some(arg) = iter.next() {
        match arg.as_ref() {
            "-h" | "--help" => opts.show_help = true,
            "-w" | "--window" => opts.active_window = true,
            "-o" | "--out" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "Missing path after --out".to_string())?;
                opts.out = Some(PathBuf::from(val.as_ref()));
            }
            "-d" | "--delay" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "Missing seconds after --delay".to_string())?;
                let secs: u64 = val
                    .as_ref()
                    .parse()
                    .map_err(|_| format!("Invalid delay value: {}", val.as_ref()))?;
                opts.delay_secs = secs;
            }
            other => return Err(format!("Unknown argument: {other}")),
        }
    }

    Ok(opts)
}

fn print_help() {
    println!(
        "\
snaprs - lightweight Windows CLI screenshot tool

USAGE:
    snaprs [OPTIONS]

OPTIONS:
    -o, --out <PATH>      Output PNG file path (default: screenshot_<timestamp>.png)
    -d, --delay <SECS>    Delay in seconds before capturing (default: 0)
    -w, --window          Capture the active foreground window instead of full screen
    -h, --help            Print help information"
    );
}

fn default_output_path() -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    PathBuf::from(format!("screenshot_{ts}.png"))
}

fn bgra_to_rgba(bgra: &[u8]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(bgra.len());
    for chunk in bgra.chunks_exact(4) {
        rgba.push(chunk[2]);
        rgba.push(chunk[1]);
        rgba.push(chunk[0]);
        rgba.push(255);
    }
    rgba
}

fn save_png(path: &PathBuf, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file = File::create(path).map_err(|e| format!("Failed to create {}: {e}", path.display()))?;
    let writer = BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut png_writer = encoder
        .write_header()
        .map_err(|e| format!("Failed to write PNG header: {e}"))?;
    png_writer
        .write_image_data(rgba)
        .map_err(|e| format!("Failed to write PNG data: {e}"))?;
    Ok(())
}

#[cfg(windows)]
fn capture_screen(active_window: bool) -> Result<(u32, u32, Vec<u8>), String> {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        RGBQUAD, SRCCOPY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetSystemMetrics, GetWindowRect, SM_CXVIRTUALSCREEN,
        SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    };

    unsafe {
        let (x, y, width, height) = if active_window {
            let hwnd: HWND = GetForegroundWindow();
            if hwnd.is_null() {
                return Err("No active foreground window found".to_string());
            }
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return Err("Failed to get foreground window bounds".to_string());
            }
            (
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
            )
        } else {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };

        if width <= 0 || height <= 0 {
            return Err("Captured region has non-positive dimensions".to_string());
        }

        let hdc_screen = GetDC(std::ptr::null_mut());
        if hdc_screen.is_null() {
            return Err("Failed to acquire screen device context".to_string());
        }

        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_null() {
            ReleaseDC(std::ptr::null_mut(), hdc_screen);
            return Err("Failed to create compatible DC".to_string());
        }

        let hbitmap = CreateCompatibleBitmap(hdc_screen, width, height);
        if hbitmap.is_null() {
            DeleteDC(hdc_mem);
            ReleaseDC(std::ptr::null_mut(), hdc_screen);
            return Err("Failed to create compatible bitmap".to_string());
        }

        let old_obj = SelectObject(hdc_mem, hbitmap);
        let blt_ok = BitBlt(hdc_mem, 0, 0, width, height, hdc_screen, x, y, SRCCOPY) != 0;

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [RGBQUAD {
                rgbBlue: 0,
                rgbGreen: 0,
                rgbRed: 0,
                rgbReserved: 0,
            }],
        };

        let byte_len = (width as usize) * (height as usize) * 4;
        let mut buffer = vec![0u8; byte_len];
        let lines = if blt_ok {
            GetDIBits(
                hdc_mem,
                hbitmap,
                0,
                height as u32,
                buffer.as_mut_ptr().cast(),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(hdc_mem, old_obj);
        DeleteObject(hbitmap);
        DeleteDC(hdc_mem);
        ReleaseDC(std::ptr::null_mut(), hdc_screen);

        if !blt_ok || lines == 0 {
            return Err("Failed to capture screen pixels".to_string());
        }

        let rgba = bgra_to_rgba(&buffer);
        Ok((width as u32, height as u32, rgba))
    }
}

#[cfg(not(windows))]
fn capture_screen(_active_window: bool) -> Result<(u32, u32, Vec<u8>), String> {
    Err("snaprs currently supports Windows only".to_string())
}

fn main() {
    let opts = match parse_args(env::args()) {
        Ok(o) => o,
        Err(err) => {
            eprintln!("Error: {err}");
            std::process::exit(1);
        }
    };

    if opts.show_help {
        print_help();
        return;
    }

    if opts.delay_secs > 0 {
        thread::sleep(Duration::from_secs(opts.delay_secs));
    }

    let out_path = opts.out.unwrap_or_else(default_output_path);

    match capture_screen(opts.active_window).and_then(|(w, h, rgba)| save_png(&out_path, w, h, &rgba)) {
        Ok(()) => println!("Saved screenshot to {}", out_path.display()),
        Err(err) => {
            eprintln!("Error: {err}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_flags() {
        let opts = parse_args(["snaprs"]).unwrap();
        assert_eq!(
            opts,
            CliOptions {
                out: None,
                delay_secs: 0,
                active_window: false,
                show_help: false,
            }
        );
    }

    #[test]
    fn parses_all_flags() {
        let opts = parse_args(["snaprs", "-o", "shot.png", "--delay", "3", "-w"]).unwrap();
        assert_eq!(
            opts,
            CliOptions {
                out: Some(PathBuf::from("shot.png")),
                delay_secs: 3,
                active_window: true,
                show_help: false,
            }
        );
    }

    #[test]
    fn rejects_invalid_delay() {
        let err = parse_args(["snaprs", "-d", "abc"]).unwrap_err();
        assert!(err.contains("Invalid delay value"));
    }

    #[test]
    fn converts_bgra_to_opaque_rgba() {
        let bgra = [10u8, 20, 30, 0, 40, 50, 60, 128];
        let rgba = bgra_to_rgba(&bgra);
        assert_eq!(rgba, vec![30, 20, 10, 255, 60, 50, 40, 255]);
    }
}

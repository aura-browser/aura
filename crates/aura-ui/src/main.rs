//! Aura — a calm, Arc-inspired browser for the typed AuraUI web.
//! Runs TypeLua (type-erased to Lua 5.4 in-process) inside a sandboxed VM.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ambient;
mod app;

use app::AuraApp;
use aura_browser::{default_data_dir, Browser, Policy};
use eframe::egui;
use std::path::PathBuf;

const VERSION: &str = env!("CARGO_PKG_VERSION");

struct Cli {
    private: bool,
    data_dir: Option<PathBuf>,
    start: Option<String>,
}

fn usage() -> String {
    format!(
        "Aura {VERSION} — a calm browser for the typed AuraUI web

USAGE:
    aura [OPTIONS] [TARGET]

ARGS:
    TARGET              Address or search query to open in a new tab

OPTIONS:
    -p, --private       Ephemeral session: nothing is written to disk
        --data-dir DIR  Profile directory (default: $AURA_DATA_DIR or the OS data dir)
        --url TARGET    Same as TARGET
    -h, --help          Show this help
    -V, --version       Show version

KEYBOARD:
    Ctrl+L / Ctrl+K     Focus the address bar      Ctrl+T        New tab
    Ctrl+Shift+T        Reopen closed tab          Ctrl+W        Close tab
    Ctrl+R / F5         Reload                     Ctrl+D        Bookmark page
    Ctrl+F              Find in page               Ctrl+P        Quick switcher
    Ctrl+/ or F1        Keyboard shortcuts         Ctrl+B        Toggle sidebar
    Alt+Left / Right    Back / forward             Ctrl+Tab      Cycle tabs
    Ctrl+1..9           Jump to tab                F11           Toggle full screen
    Esc                 Cancel editing / close overlays
"
    )
}

fn parse_args<I: Iterator<Item = String>>(mut args: I) -> Result<Option<Cli>, String> {
    let mut cli = Cli {
        private: false,
        data_dir: None,
        start: None,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{}", usage());
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("aura {VERSION}");
                return Ok(None);
            }
            "-p" | "--private" => cli.private = true,
            "--data-dir" => {
                let v = args.next().ok_or("--data-dir needs a directory")?;
                cli.data_dir = Some(PathBuf::from(v));
            }
            "--url" => {
                let v = args
                    .next()
                    .ok_or("--url needs an address or search query")?;
                cli.start = Some(v);
            }
            other if other.starts_with("--data-dir=") => {
                cli.data_dir = Some(PathBuf::from(&other["--data-dir=".len()..]));
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option '{other}' (try --help)"));
            }
            other => {
                if cli.start.is_some() {
                    return Err("only one TARGET can be opened at startup".into());
                }
                cli.start = Some(other.to_string());
            }
        }
    }
    Ok(Some(cli))
}

fn app_icon() -> egui::IconData {
    let n = 64usize;
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            // Rounded square mask.
            let radius = 16.0f32;
            let dx = ((fx - 32.0).abs() - (32.0 - radius)).max(0.0);
            let dy = ((fy - 32.0).abs() - (32.0 - radius)).max(0.0);
            let inside = (dx * dx + dy * dy).sqrt() <= radius;
            if !inside {
                continue;
            }
            let t = fy / n as f32;
            let u = fx / n as f32;
            let mut r = 47.0 * (1.0 - t) + 30.0 * t;
            let mut g = 111.0 * (1.0 - t) + 72.0 * t;
            let mut b = 91.0 * (1.0 - t) + 62.0 * t;
            // Warm glow bottom-right.
            let glow =
                (1.0 - (((u - 0.74).powi(2) + (t - 0.72).powi(2)).sqrt() / 0.42)).clamp(0.0, 1.0);
            r = r * (1.0 - 0.55 * glow) + 231.0 * 0.55 * glow;
            g = g * (1.0 - 0.55 * glow) + 166.0 * 0.55 * glow;
            b = b * (1.0 - 0.55 * glow) + 130.0 * 0.55 * glow;
            // Mint highlight top-left.
            let light =
                (1.0 - (((u - 0.30).powi(2) + (t - 0.28).powi(2)).sqrt() / 0.38)).clamp(0.0, 1.0);
            r = r * (1.0 - 0.4 * light) + 150.0 * 0.4 * light;
            g = g * (1.0 - 0.4 * light) + 220.0 * 0.4 * light;
            b = b * (1.0 - 0.4 * light) + 190.0 * 0.4 * light;
            // Simple diagonal white leaf stroke.
            let leaf = ((fx - 20.0) - (fy - 20.0)).abs() < 4.0
                && fx > 18.0
                && fx < 48.0
                && fy > 18.0
                && fy < 48.0;
            if leaf {
                r = 244.0;
                g = 250.0;
                b = 246.0;
            }
            let i = (y * n + x) * 4;
            rgba[i] = r as u8;
            rgba[i + 1] = g as u8;
            rgba[i + 2] = b as u8;
            rgba[i + 3] = 255;
        }
    }
    egui::IconData {
        rgba,
        width: n as u32,
        height: n as u32,
    }
}

/// Release builds on Windows use the GUI subsystem so no console window
/// flashes behind the browser. Attach to the parent terminal when present so
/// `--help`, `--version` and argument errors still print when run from a shell.
#[cfg(all(windows, not(debug_assertions)))]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    // Failure (no parent console, e.g. launched from Explorer) is fine.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn attach_parent_console() {}

fn main() {
    attach_parent_console();
    let cli = match parse_args(std::env::args().skip(1)) {
        Ok(Some(c)) => c,
        Ok(None) => return,
        Err(e) => {
            eprintln!("aura: {e}");
            std::process::exit(2);
        }
    };
    let profile_dir = cli.data_dir.or_else(default_data_dir);
    let policy = match Policy::load_strict(profile_dir.as_deref()) {
        Ok(policy) => policy,
        Err(e) => {
            eprintln!("aura: invalid enterprise policy: {e}");
            std::process::exit(1);
        }
    };
    if cli.private && policy.disable_private_mode {
        eprintln!("aura: private browsing is disabled by organization policy");
        std::process::exit(1);
    }
    let data_dir = if cli.private { None } else { profile_dir };
    let browser = Browser::with_start_and_policy(data_dir, cli.start, policy);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Aura")
            .with_app_id("aura")
            .with_inner_size([1440.0, 920.0])
            .with_min_inner_size([1000.0, 660.0])
            .with_icon(app_icon()),
        vsync: true,
        ..Default::default()
    };
    let result = eframe::run_native(
        "Aura",
        options,
        Box::new(move |cc| Ok(Box::new(AuraApp::new(cc, browser, cli.private)))),
    );
    if let Err(e) = result {
        eprintln!("aura: failed to start: {e}");
        std::process::exit(1);
    }
}

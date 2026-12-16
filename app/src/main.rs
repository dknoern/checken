//! Checken: a small personal-finance desktop app. Keep accounts, enter
//! transactions in a register, plan a monthly budget and read reports.

// On Windows, start as a windowed app (no black console window behind it).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod flows;
mod icon;
mod import;
mod model;
mod plaid;
mod qfx;
mod update;
mod vault;

/// Names the running app "Checken" for macOS (the Dock and menu bar), in case
/// the system remembered the program file under another spelling.
#[cfg(target_os = "macos")]
fn set_app_name() {
    use objc2_foundation::{NSProcessInfo, NSString};
    NSProcessInfo::processInfo().setProcessName(&NSString::from_str("Checken"));
}

#[cfg(not(target_os = "macos"))]
fn set_app_name() {}

fn main() -> eframe::Result {
    set_app_name();
    // `--write-icon <file.png>` saves the app icon as a 1024-pixel picture and exits.
    let args: Vec<String> = std::env::args().collect();
    if let Some(path) = args.iter().position(|a| a == "--write-icon").and_then(|i| args.get(i + 1)) {
        let size = 1024;
        let ok = image::RgbaImage::from_raw(size, size, icon::pixels(size)).is_some_and(|img| img.save(path).is_ok());
        std::process::exit(if ok { 0 } else { 1 });
    }
    // `--backup <file.json> [--password]` saves a backup of all the data and
    // exits; with --password it asks for a password to protect it with.
    if let Some(path) = args.iter().position(|a| a == "--backup").and_then(|i| args.get(i + 1)) {
        let password = if args.iter().any(|a| a == "--password") {
            let p = ask_password("Password for the backup: ");
            if p.chars().count() < 8 || ask_password("Type it again: ") != p {
                fail("the passwords don't match, or it's shorter than 8 characters");
            }
            Some(p)
        } else {
            None
        };
        match model::Ledger::load().save_backup_to(std::path::Path::new(path), password.as_deref()) {
            Ok(()) => std::process::exit(0),
            Err(e) => fail(&format!("couldn't save the backup: {e}")),
        }
    }
    // `--decrypt <out.json> [<in.json>]` (for developers) writes a readable
    // copy of the data file, or of another Checken file (a safety copy, a
    // password-protected backup), and exits.
    if let Some(i) = args.iter().position(|a| a == "--decrypt") {
        let Some(out) = args.get(i + 1) else { fail("usage: Checken --decrypt <out.json> [<in.json>]") };
        let input = args.get(i + 2).map(std::path::PathBuf::from).unwrap_or_else(model::data_path);
        decrypt(std::path::Path::new(out), &input);
    }
    // `--encrypt <in.json>` (for developers) makes a readable ledger file
    // (one --decrypt wrote and you edited) the data file again, encrypted.
    // Quit Checken first. The current data is kept as a safety copy.
    if let Some(i) = args.iter().position(|a| a == "--encrypt") {
        let Some(input) = args.get(i + 1) else { fail("usage: Checken --encrypt <in.json>") };
        encrypt(std::path::Path::new(input));
    }
    app::run()
}

fn fail(msg: &str) -> ! {
    eprintln!("Checken: {msg}");
    std::process::exit(1);
}

/// Asks for a password on the terminal without showing it (or takes
/// CHECKEN_PASSWORD, for scripts).
fn ask_password(prompt: &str) -> String {
    if let Ok(p) = std::env::var("CHECKEN_PASSWORD") {
        return p;
    }
    rpassword::prompt_password(prompt).unwrap_or_else(|e| fail(&format!("couldn't read the password: {e}")))
}

fn read_any(path: &std::path::Path) -> model::Ledger {
    match model::read_ledger_file(path, None) {
        Ok(l) => l,
        Err(model::ReadError::NeedsPassword) => {
            let p = ask_password("This file is protected with a password. Password: ");
            model::read_ledger_file(path, Some(&p)).unwrap_or_else(|e| fail(&format!("couldn't open {}: {e}", path.display())))
        }
        Err(e) => fail(&format!("couldn't open {}: {e}", path.display())),
    }
}

fn decrypt(out: &std::path::Path, input: &std::path::Path) -> ! {
    if out.exists() {
        fail(&format!("{} already exists; pick a new file name", out.display()));
    }
    let l = read_any(input);
    let text = serde_json::to_string_pretty(&l).unwrap_or_else(|e| fail(&e.to_string()));
    // Readable only by you (0600), like the data file.
    if let Err(e) = model::write_private(out, text.as_bytes()) {
        fail(&format!("couldn't write {}: {e}", out.display()));
    }
    eprintln!(
        "Wrote a readable copy to {}.\nIt isn't encrypted: anyone who gets it can read it. Delete it when you're done.",
        out.display()
    );
    std::process::exit(0);
}

fn encrypt(input: &std::path::Path) -> ! {
    let l = read_any(input);
    let data = model::data_path();
    if data.exists() {
        let current = model::Ledger::load();
        if model::data_locked() {
            fail("the current data file couldn't be unlocked, so it was left alone");
        }
        let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S");
        let safety = data.with_file_name(format!("ledger before --encrypt {stamp}.json"));
        if let Err(e) = current.save_safety_to(&safety) {
            fail(&format!("didn't change anything: couldn't keep a safety copy first ({e})"));
        }
        eprintln!("Your previous data is kept in {}.", safety.display());
    }
    if let Err(e) = l.save() {
        fail(&format!("couldn't save: {e}"));
    }
    if let Some(note) = model::take_note() {
        fail(&note);
    }
    eprintln!("Saved {} as Checken's data file, encrypted.", input.display());
    std::process::exit(0);
}

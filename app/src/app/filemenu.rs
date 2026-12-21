//! The menu bar (on the Mac: Checken, File, View, Window) and the
//! File menu's backup actions: Save a Backup and Restore from Backup.
//! (Import lives in importer.rs.)

use super::*;
use std::sync::mpsc::Receiver;

/// Keeps the native menu alive and brings its clicks into the app.
pub struct MenuBar {
    #[cfg(target_os = "macos")]
    _menu: muda::Menu,
    /// File › Undelete Transaction (⌘Z): on only when there's something to put
    /// back and no text box is being typed in, so a text box's ⌘Z still undoes
    /// its typing (a disabled item lets the key through to the window).
    #[cfg(target_os = "macos")]
    undelete: muda::MenuItem,
    #[cfg(target_os = "macos")]
    undelete_on: bool,
    rx: Receiver<String>,
}

/// The "Purge All Data" confirmation: nothing happens until the person ticks
/// that they understand it can't be undone.
#[derive(Default)]
pub struct PurgeDialog {
    understood: bool,
    /// Start again with sample data instead of empty.
    sample: bool,
}

/// The password window for File > Save a Backup (an optional password) and
/// for opening a password-protected backup in Restore from Backup.
pub struct PasswordDialog {
    mode: PasswordFor,
    /// Save a Backup: protect it with a password.
    protect: bool,
    password: String,
    confirm: String,
    error: Option<String>,
}

pub enum PasswordFor {
    Backup,
    Restore { path: PathBuf, file: String },
}

impl PasswordDialog {
    pub fn backup(protect: bool) -> Self {
        PasswordDialog { mode: PasswordFor::Backup, protect, password: String::new(), confirm: String::new(), error: None }
    }
}

/// The shortest backup password Checken accepts.
const MIN_PASSWORD: usize = 8;

/// A backup that was opened and is waiting for the person to confirm.
pub struct PendingRestore {
    ledger: Ledger,
    file: String,
}

/// Builds the Mac menu bar. Other systems use the sidebar's More menu.
#[cfg(target_os = "macos")]
pub fn install(ctx: &egui::Context) -> Option<MenuBar> {
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

    let cmd = Modifiers::META;
    let key = |m: Modifiers, c: Code| Some(Accelerator::new(m, c));
    let item = |id: &str, text: &str, acc: Option<Accelerator>| MenuItem::with_id(id, text, true, acc);

    let about = AboutMetadata {
        name: Some("Checken".into()),
        version: Some(env!("CARGO_PKG_VERSION").into()),
        icon: muda::Icon::from_rgba(crate::icon::pixels(256), 256, 256).ok(),
        ..Default::default()
    };
    let app_menu = Submenu::with_items(
        "Checken",
        true,
        &[
            &PredefinedMenuItem::about(Some("About Checken"), Some(about)),
            &PredefinedMenuItem::separator(),
            &item("settings", "Settings…", key(cmd, Code::Comma)),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::services(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(Some("Hide Checken")),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::quit(Some("Quit Checken")),
        ],
    )
    .ok()?;
    let import = Submenu::with_items(
        "Import",
        true,
        &[
            &item("import_bank_file", "Bank or Brokerage File (QFX, OFX)…", None),
            &item("import_quicken_csv", "Quicken CSV File…", key(cmd | Modifiers::SHIFT, Code::KeyI)),
            &item("import_mint_csv", "Mint.com File (CSV)…", None),
            &item("import_fidelity_csv", "Fidelity Full View File (CSV)…", None),
            &PredefinedMenuItem::separator(),
            &item("dedupe_imports", "Remove Duplicate Imports…", None),
        ],
    )
    .ok()?;
    // Starts off; handle_menu turns it on when there's something to undelete.
    let undelete = MenuItem::with_id("undelete", "Undelete Transaction", false, key(cmd, Code::KeyZ));
    let file = Submenu::with_items(
        "File",
        true,
        &[
            &item("new_txn", "New Transaction", key(cmd, Code::KeyN)),
            &undelete,
            &item("new_account", "New Account…", key(cmd | Modifiers::SHIFT, Code::KeyA)),
            &item("new_report", "New Report…", key(cmd | Modifiers::ALT, Code::KeyR)),
            &PredefinedMenuItem::separator(),
            &item("backup", "Save a Backup…", key(cmd | Modifiers::SHIFT, Code::KeyB)),
            &item("restore", "Restore from Backup…", None),
            &PredefinedMenuItem::separator(),
            &import,
            &PredefinedMenuItem::separator(),
            &item("plaid_connect", "Connect a Bank Account (Plaid)…", None),
            &item("plaid_refresh", "Update All Bank Accounts", key(cmd, Code::KeyR)),
            &item("plaid_settings", "Bank Connections (Plaid)…", None),
            &PredefinedMenuItem::separator(),
            &item("print", "Print Report…", key(cmd, Code::KeyP)),
            &PredefinedMenuItem::separator(),
            // For developers clearing out test data; likely removed in later releases.
            &item("purge_all", "Purge All Data…", None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::close_window(None),
        ],
    )
    .ok()?;
    let view = Submenu::with_items(
        "View",
        true,
        &[
            &item("sidebar", "Show or Hide Sidebar", key(cmd | Modifiers::CONTROL, Code::KeyS)),
            &PredefinedMenuItem::separator(),
            &item("go_home", "Home", key(cmd, Code::Digit1)),
            &item("go_register", "All Transactions", key(cmd, Code::Digit2)),
            &item("go_reports", "Reports", key(cmd, Code::Digit3)),
            &item("go_budgets", "Budget", key(cmd, Code::Digit4)),
            &item("go_categories", "Categories", key(cmd, Code::Digit5)),
        ],
    )
    .ok()?;
    let window = Submenu::with_items(
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::maximize(Some("Zoom")),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::fullscreen(None),
        ],
    )
    .ok()?;
    let help = Submenu::with_items(
        "Help",
        true,
        &[
            &item("check_updates", "Check for Updates…", None),
            &PredefinedMenuItem::separator(),
            &item("open_website", "Checken Website", None),
        ],
    )
    .ok()?;
    let menu = Menu::with_items(&[&app_menu, &file, &view, &window, &help]).ok()?;
    menu.init_for_nsapp();
    window.set_as_windows_menu_for_nsapp();
    help.set_as_help_menu_for_nsapp();

    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let wake = ctx.clone();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        let _ = tx.send(e.id.0.clone());
        wake.request_repaint();
    }));
    Some(MenuBar { _menu: menu, undelete, undelete_on: false, rx })
}

#[cfg(not(target_os = "macos"))]
pub fn install(_ctx: &egui::Context) -> Option<MenuBar> {
    None
}

/// Settings › Data File's button that shows the data file.
pub(super) const REVEAL_LABEL: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else if cfg!(windows) {
    "Show in Explorer"
} else {
    "Open Folder"
};

pub(super) fn documents_dir() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).map(|h| h.join("Documents")).unwrap_or_else(|| PathBuf::from("."))
}

/// Where Save a Backup and Restore from Backup open: the folder chosen in
/// Settings when it's there, Documents otherwise.
pub(super) fn backup_dir() -> PathBuf {
    crate::model::settings().backup_folder.filter(|d| d.is_dir()).unwrap_or_else(documents_dir)
}

impl App {
    /// Acts on menu bar clicks since the last frame.
    pub(super) fn handle_menu(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "macos")]
        {
            let on = self.can_undelete() && !ctx.egui_wants_keyboard_input();
            if let Some(bar) = self.menu_bar.as_mut()
                && bar.undelete_on != on
            {
                bar.undelete.set_enabled(on);
                bar.undelete_on = on;
            }
        }
        let Some(bar) = &self.menu_bar else { return };
        let ids: Vec<String> = bar.rx.try_iter().collect();
        for id in ids {
            match id.as_str() {
                "undelete" => {
                    self.view = View::Register;
                    self.undelete();
                }
                "new_txn" => {
                    self.view = View::Register;
                    self.new_transaction();
                }
                "new_account" => self.open_account_form(None),
                "new_report" => {
                    self.view = View::Reports;
                    self.new_report();
                }
                "backup" => self.save_backup(),
                "restore" => self.choose_restore(),
                "settings" => self.open_settings(),
                "import_quicken_csv" => self.choose_import(super::importer::Source::Quicken),
                "import_mint_csv" => self.choose_import(super::importer::Source::Mint),
                "import_fidelity_csv" => self.choose_import(super::importer::Source::Fidelity),
                "import_bank_file" => self.choose_import(super::importer::Source::BankFile),
                "dedupe_imports" => self.find_import_duplicates(),
                "purge_all" => self.pending_purge = Some(PurgeDialog::default()),
                "plaid_connect" => self.plaid_connect(ctx, None),
                "plaid_refresh" => self.plaid_refresh(ctx, None),
                "plaid_settings" => self.plaid_open_settings(),
                "print" => self.print_current(),
                "sidebar" => self.sidebar_collapsed = !self.sidebar_collapsed,
                "go_home" => self.go(View::Home),
                "go_register" => self.open_register(None),
                "go_reports" => self.go(View::Reports),
                "go_budgets" => self.go(View::Budget),
                "go_categories" => self.go(View::Categories),
                "check_updates" => self.check_for_updates(ctx, true),
                "open_website" => {
                    if let Err(e) = crate::plaid::open_in_browser(crate::update::SITE) {
                        self.status = e;
                    }
                }
                _ => {}
            }
        }
    }

    /// File > Save a Backup: first asks whether to protect the backup with
    /// a password, then where to save it.
    pub(super) fn save_backup(&mut self) {
        self.pending_password = Some(PasswordDialog::backup(false));
    }

    /// Writes all the data to a file the person picks, protected with
    /// `password` when one is given.
    fn save_backup_file(&mut self, password: Option<&str>) {
        let name = format!("Checken Backup {}.json", today().format("%Y-%m-%d"));
        let picked = rfd::FileDialog::new()
            .set_title("Save a Backup")
            .set_directory(backup_dir())
            .set_file_name(&name)
            .add_filter("Checken backup", &["json"])
            .save_file();
        let Some(path) = picked else { return };
        self.status = match self.ledger.save_backup_to(&path, password) {
            Ok(()) if password.is_some() => format!("Backup saved to {}, protected with your password.", path.display()),
            Ok(()) => format!("Backup saved to {}.", path.display()),
            Err(e) => format!("Couldn't save the backup: {e}"),
        };
    }

    /// File > Show Data File in Finder: saves the data file if it isn't
    /// there yet, then shows it selected in Finder (Explorer on Windows, the
    /// folder elsewhere), and puts its full path in the status line.
    pub(super) fn show_data_file(&mut self) {
        let path = crate::model::data_path();
        if self.shot.is_none() && !path.exists() {
            if let Err(e) = self.ledger.save() {
                self.status = format!("Couldn't save the data file: {e}");
                return;
            }
        }
        let shown = if cfg!(target_os = "macos") {
            std::process::Command::new("open").arg("-R").arg(&path).spawn()
        } else if cfg!(windows) {
            std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn()
        } else {
            std::process::Command::new("xdg-open").arg(path.parent().unwrap_or(&path)).spawn()
        };
        self.status = match shown {
            Ok(_) => format!("Your data is in {}", path.display()),
            Err(e) => format!("Your data is in {} (couldn't open it: {e})", path.display()),
        };
    }

    /// File > Restore from Backup: opens a backup and asks before replacing anything.
    pub(super) fn choose_restore(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Restore from Backup")
            .set_directory(backup_dir())
            .add_filter("Checken backup", &["json"])
            .pick_file();
        let Some(path) = picked else { return };
        let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        match crate::model::read_ledger_file(&path, None) {
            Ok(ledger) => self.pending_restore = Some(PendingRestore { ledger, file }),
            // A password-protected backup: ask for its password first.
            Err(crate::model::ReadError::NeedsPassword) => {
                self.pending_password = Some(PasswordDialog {
                    mode: PasswordFor::Restore { path, file },
                    protect: true,
                    password: String::new(),
                    confirm: String::new(),
                    error: None,
                })
            }
            Err(e) => self.status = format!("Couldn't restore {}: {e}.", path.display()),
        }
    }

    /// The password window (see PasswordDialog).
    pub(super) fn password_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.pending_password.take() else { return };
        let restoring = matches!(d.mode, PasswordFor::Restore { .. });
        let mut close = false;
        let mut go = false;
        let width = 460.0;
        let frame = egui::Frame::new()
            .fill(Color32::WHITE)
            .corner_radius(10.0)
            .stroke(Stroke::new(1.0, Color32::from_gray(190)))
            .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(70) });
        egui::Modal::new(egui::Id::unique("password_dialog")).frame(frame).show(ctx, |ui| {
            ui.set_width(width);
            egui::Frame::new().inner_margin(Margin { left: 26, right: 26, top: 22, bottom: 18 }).show(ui, |ui| {
                ui.set_width(width - 52.0);
                let field = |ui: &mut egui::Ui, label: &str, text: &mut String, focus: bool| -> egui::Response {
                    ui.label(RichText::new(label).color(Color32::from_gray(60)));
                    let r = ui.add(egui::TextEdit::singleline(text).password(true).desired_width(f32::INFINITY));
                    if focus && !r.has_focus() && text.is_empty() && !ui.ctx().memory(|m| m.focused().is_some()) {
                        r.request_focus();
                    }
                    r
                };
                if let PasswordFor::Restore { file, .. } = &d.mode {
                    ui.label(RichText::new("Open Protected Backup").size(22.0).color(NAVY));
                    ui.add_space(8.0);
                    ui.label(format!("“{file}” is protected with a password. Type it to open the backup."));
                    ui.add_space(10.0);
                    let r = field(ui, "Password", &mut d.password, true);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        go = true;
                    }
                } else {
                    ui.label(RichText::new("Save a Backup").size(22.0).color(NAVY));
                    ui.add_space(8.0);
                    ui.label("A backup holds all your accounts, transactions, budgets and reports. Keep it somewhere safe.");
                    ui.add_space(10.0);
                    ui.checkbox(&mut d.protect, "Protect this backup with a password");
                    if d.protect {
                        ui.add_space(8.0);
                        field(ui, &format!("Password (at least {MIN_PASSWORD} characters)"), &mut d.password, true);
                        ui.add_space(4.0);
                        let r = field(ui, "Type it again", &mut d.confirm, false);
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            go = true;
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new("Write it down: without the password nobody, including Checken, can open this backup.").color(ORANGE));
                    } else {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Without a password, anyone who gets the file can read it.").color(MUTED));
                    }
                }
                if let Some(e) = &d.error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(e).color(RED));
                }
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let label = if restoring { "Open" } else { "Save…" };
                    let b = egui::Button::new(RichText::new(label).size(15.0).color(Color32::WHITE))
                        .fill(ACCENT)
                        .stroke(Stroke::NONE)
                        .min_size(egui::vec2(110.0, 30.0))
                        .corner_radius(6.0);
                    if ui.add(b).clicked() {
                        go = true;
                    }
                    if ui.add(egui::Button::new(RichText::new("Cancel").size(15.0)).min_size(egui::vec2(90.0, 30.0)).corner_radius(6.0)).clicked() {
                        close = true;
                    }
                });
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if close {
            return;
        }
        if go {
            match &d.mode {
                PasswordFor::Backup => {
                    if d.protect && d.password.chars().count() < MIN_PASSWORD {
                        d.error = Some(format!("Use at least {MIN_PASSWORD} characters."));
                    } else if d.protect && d.password != d.confirm {
                        d.error = Some("The two passwords don't match.".into());
                    } else {
                        let pw = if d.protect { Some(d.password.clone()) } else { None };
                        self.save_backup_file(pw.as_deref());
                        return;
                    }
                }
                PasswordFor::Restore { path, file } => match crate::model::read_ledger_file(path, Some(&d.password)) {
                    Ok(ledger) => {
                        self.pending_restore = Some(PendingRestore { ledger, file: file.clone() });
                        return;
                    }
                    Err(crate::model::ReadError::WrongPassword) => {
                        d.error = Some("That password doesn't open this backup.".into());
                        d.password.clear();
                    }
                    Err(e) => {
                        self.status = format!("Couldn't restore {}: {e}.", path.display());
                        return;
                    }
                },
            }
        }
        self.pending_password = Some(d);
    }

    /// The "Restore from Backup?" confirmation.
    pub(super) fn restore_dialog(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_restore.take() else { return };
        let mut close = false;
        let mut restore = false;
        let width = 500.0;
        let frame = egui::Frame::new()
            .fill(Color32::WHITE)
            .corner_radius(10.0)
            .stroke(Stroke::new(1.0, Color32::from_gray(190)))
            .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(70) });
        let l = &pending.ledger;
        let summary = format!(
            "It has {} accounts, {} transactions, {} categories and {} saved reports.",
            l.accounts.len(),
            l.transactions.len(),
            l.categories.len(),
            l.reports.len()
        );
        egui::Modal::new(egui::Id::unique("restore_dialog")).frame(frame).show(ctx, |ui| {
            ui.set_width(width);
            egui::Frame::new().inner_margin(Margin { left: 26, right: 26, top: 22, bottom: 18 }).show(ui, |ui| {
                ui.set_width(width - 52.0);
                ui.label(RichText::new("Restore from Backup?").size(22.0).color(NAVY));
                ui.add_space(10.0);
                ui.label(format!("Everything in Checken will be replaced with the backup “{}”.", pending.file));
                ui.add_space(4.0);
                ui.label(RichText::new(summary).color(MUTED));
                ui.add_space(4.0);
                ui.label(RichText::new("Your current data is kept as a safety copy next to your data file first.").color(MUTED));
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let b = egui::Button::new(RichText::new("Restore").size(15.0).color(Color32::WHITE))
                        .fill(ACCENT)
                        .stroke(Stroke::NONE)
                        .min_size(egui::vec2(110.0, 30.0))
                        .corner_radius(6.0);
                    if ui.add(b).clicked() {
                        restore = true;
                    }
                    if ui.add(egui::Button::new(RichText::new("Cancel").size(15.0)).min_size(egui::vec2(90.0, 30.0)).corner_radius(6.0)).clicked() {
                        close = true;
                    }
                });
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if restore && !close {
            let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S");
            let safety = data_path().with_file_name(format!("ledger before restore {stamp}.json"));
            if let Err(e) = self.ledger.save_safety_to(&safety) {
                self.status = format!("Didn't restore: couldn't keep a safety copy first ({e}).");
                return;
            }
            // A data file that couldn't be unlocked is kept, set aside.
            crate::model::set_aside_locked_file();
            // This computer's Bank Sync key and bank server always stay: a
            // backup (even an older one that still holds a key, or one someone
            // else sent) can't tie this Checken's banks to another account.
            let key = std::mem::take(&mut self.ledger.plaid.subscriber_key);
            let server = std::mem::take(&mut self.ledger.plaid.server_url);
            let parked = self.ledger.plaid.parked_keys();
            self.ledger = pending.ledger;
            self.ledger.plaid.subscriber_key = key;
            self.ledger.plaid.server_url = server;
            self.ledger.plaid.parked = parked;
            self.acct_filter = None;
            self.selected = None;
            self.form = None;
            self.budget_buf_month = None;
            self.report_open = None;
            self.report_sel = None;
            self.recent_reports.clear();
            self.view = View::Register;
            self.dirty = true;
            self.status = format!("Restored from {}. Your previous data is in {}.", pending.file, safety.display());
            return;
        }
        if !close {
            self.pending_restore = Some(pending);
        }
    }
}

impl App {
    /// File > Purge All Data: asks for confirmation, then clears everything in
    /// Checken's data folder (the ledger, every safety copy, any saved bank
    /// key) and starts again, empty or with sample data. Meant for developers
    /// clearing out test data.
    pub(super) fn purge_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.pending_purge.take() else { return };
        let mut close = false;
        let mut go = false;
        let width = 520.0;
        let folder = data_path().parent().map(|p| p.display().to_string()).unwrap_or_default();
        let frame = egui::Frame::new()
            .fill(Color32::WHITE)
            .corner_radius(10.0)
            .stroke(Stroke::new(1.0, Color32::from_gray(190)))
            .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(70) });
        egui::Modal::new(egui::Id::unique("purge_dialog")).frame(frame).show(ctx, |ui| {
            ui.set_width(width);
            egui::Frame::new().inner_margin(Margin { left: 26, right: 26, top: 22, bottom: 18 }).show(ui, |ui| {
                ui.set_width(width - 52.0);
                ui.label(RichText::new("Purge All Data?").size(22.0).color(RED));
                ui.add_space(10.0);
                ui.label("This permanently erases every account, transaction, budget, category and report in Checken, and every safety copy and backup Checken kept in its data folder:");
                ui.add_space(4.0);
                ui.label(RichText::new(&folder).monospace().size(12.0).color(MUTED));
                ui.add_space(6.0);
                ui.label(RichText::new("Backups you saved elsewhere with Save a Backup aren't touched. Banks connected on your Plaid server stay connected there, and your Bank Sync subscription stays.").color(MUTED));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.label("Start again:");
                    ui.radio_value(&mut d.sample, false, "Empty");
                    ui.radio_value(&mut d.sample, true, "With sample data");
                });
                ui.add_space(8.0);
                ui.checkbox(&mut d.understood, RichText::new("I understand this can't be undone.").strong());
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let b = egui::Button::new(RichText::new("Purge All Data").size(15.0).color(Color32::WHITE))
                        .fill(if d.understood { RED } else { Color32::from_gray(190) })
                        .stroke(Stroke::NONE)
                        .min_size(egui::vec2(140.0, 30.0))
                        .corner_radius(6.0);
                    if ui.add_enabled(d.understood, b).clicked() {
                        go = true;
                    }
                    if ui.add(egui::Button::new(RichText::new("Cancel").size(15.0)).min_size(egui::vec2(90.0, 30.0)).corner_radius(6.0)).clicked() {
                        close = true;
                    }
                });
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if go && d.understood && !close {
            self.purge_all(d.sample);
            return;
        }
        if !close {
            self.pending_purge = Some(d);
        }
    }

    fn purge_all(&mut self, sample: bool) {
        // A screenshot run never touches the person's files.
        if self.shot.is_none() {
            // Purging erases everything, a data file that couldn't be
            // unlocked included; after it Checken saves again.
            crate::model::set_aside_locked_file();
            // The folder itself stays (only what's in it goes), so a Finder
            // window open on it keeps showing it, with the new ledger.json.
            if let Some(dir) = data_path().parent() {
                if let Ok(entries) = std::fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        let gone = if entry.file_type().is_ok_and(|t| t.is_dir()) { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
                        if let Err(e) = gone {
                            self.status = format!("Couldn't purge the data folder: {e}");
                            return;
                        }
                    }
                }
            }
        }
        // The Bank Sync subscription and its server stay: they belong to the
        // person, not to this data (the server still has the subscription).
        let server_url = std::mem::take(&mut self.ledger.plaid.server_url);
        let key = std::mem::take(&mut self.ledger.plaid.subscriber_key);
        let parked = self.ledger.plaid.parked_keys();
        self.ledger = if sample { Ledger::sample() } else { Ledger::starter() };
        self.ledger.plaid.server_url = server_url;
        self.ledger.plaid.subscriber_key = key;
        self.ledger.plaid.parked = parked;
        self.ledger.normalize_categories();
        self.acct_filter = None;
        self.scope = None;
        self.selected = None;
        self.form = None;
        self.cat_filter = None;
        self.budget_buf_month = None;
        self.report_open = None;
        self.report_sel = None;
        self.recent_reports.clear();
        self.pending_import = None;
        self.view = View::Register;
        // Save the fresh start now, so the next launch opens it too.
        self.dirty = true;
        self.status = if sample { "All data purged. Started again with sample data.".into() } else { "All data purged. Checken is empty.".into() };
    }
}

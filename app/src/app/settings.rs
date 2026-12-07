//! Checken › Settings… (⌘,): where the data file is, whether it's
//! encrypted, and where backups go. The data file can be moved to another
//! folder (another drive, a cloud folder) and back, as Music's Media
//! location and Quicken's backup folder can.

use super::*;
use crate::model::{MoveError, Settings};
use crate::vault::KeySource;

/// The Settings window's state while it's open.
pub struct SettingsWindow {
    info: FileInfo,
    /// The last thing Change… / Reset did (true = it worked).
    message: Option<(bool, String)>,
    /// A folder that already has a data file: offer to use that one instead.
    conflict: Option<Option<PathBuf>>,
}

/// What Settings shows about the data file, read when it opens and after a move.
struct FileInfo {
    path: PathBuf,
    exists: bool,
    size: u64,
    modified: Option<chrono::DateTime<chrono::Local>>,
    /// None: plain JSON (not encrypted); Some(Keychain): this computer's key.
    sealed: Option<KeySource>,
}

impl FileInfo {
    fn read() -> FileInfo {
        let path = crate::model::data_path();
        let meta = std::fs::metadata(&path).ok();
        let sealed = std::fs::read_to_string(&path).ok().and_then(|t| crate::vault::key_source(&t));
        FileInfo {
            exists: meta.is_some(),
            size: meta.as_ref().map_or(0, |m| m.len()),
            modified: meta.and_then(|m| m.modified().ok()).map(chrono::DateTime::<chrono::Local>::from),
            sealed,
            path,
        }
    }
}

impl SettingsWindow {
    pub fn new() -> Self {
        SettingsWindow { info: FileInfo::read(), message: None, conflict: None }
    }
}

/// What a button in the window asked for.
enum Act {
    ChangeData,
    ResetData,
    UseThere(Option<PathBuf>),
    Reveal,
    ChangeBackup,
    ResetBackup,
    Close,
}

const FOLDER_BLUE: Color32 = Color32::from_rgb(0x5a, 0xa9, 0xe6);
const PANEL: Color32 = Color32::from_rgb(0xf4, 0xf5, 0xf7);

impl App {
    pub(super) fn open_settings(&mut self) {
        self.settings_window = Some(settings::SettingsWindow::new());
    }

    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.settings_window.take() else { return };
        let mut act: Option<Act> = None;
        let width = 640.0;
        let frame = egui::Frame::new()
            .fill(Color32::WHITE)
            .corner_radius(10.0)
            .stroke(Stroke::new(1.0, Color32::from_gray(190)))
            .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(70) });
        let locked = crate::model::data_locked();
        let moved = crate::model::data_moved();
        let backup = crate::model::settings().backup_folder;
        egui::Modal::new(egui::Id::unique("settings_window")).frame(frame).show(ctx, |ui| {
            ui.set_width(width);
            egui::Frame::new().inner_margin(Margin { left: 26, right: 26, top: 20, bottom: 18 }).show(ui, |ui| {
                ui.set_width(width - 52.0);
                ui.vertical_centered(|ui| ui.label(RichText::new("Checken Settings").size(17.0).strong().color(NAVY)));
                ui.add_space(12.0);

                // Data File.
                panel(ui, "Data File", |ui| {
                    row(ui, "Location:", |ui| crumbs(ui, &w.info.path));
                    ui.add_space(6.0);
                    row(ui, "", |ui| {
                        ui.horizontal(|ui| {
                            let change = if locked { "Choose Folder With Your Data…" } else { "Change…" };
                            if ui.add(plain_button(change)).on_hover_text("Move your data file to another folder").clicked() {
                                act = Some(Act::ChangeData);
                            }
                            if ui.add_enabled(moved, plain_button("Reset")).on_hover_text("Move it back to Checken's own folder").clicked() {
                                act = Some(Act::ResetData);
                            }
                            if ui.add_enabled(w.info.exists, plain_button(filemenu::REVEAL_LABEL)).clicked() {
                                act = Some(Act::Reveal);
                            }
                        });
                    });
                    ui.add_space(8.0);
                    row(ui, "", |ui| {
                        ui.vertical(|ui| {
                            lock_line(ui, &w.info, locked);
                            if w.info.exists {
                                let when = w.info.modified.map(|m| format!("  ·  last saved {}", m.format("%b %-d, %Y at %-I:%M %p"))).unwrap_or_default();
                                ui.label(RichText::new(format!("{}{when}", size_text(w.info.size))).size(13.0).color(MUTED));
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(if moved {
                                    "Checken saves every change here as you go, with the safety copies it makes before imports, restores and deletions. Reset moves them all back to Checken's own folder."
                                } else {
                                    "Checken saves every change here as you go, with the safety copies it makes before imports, restores and deletions. Change… moves them all to a Checken folder inside the folder you choose (another drive or a cloud folder, say)."
                                })
                                .size(13.0)
                                .color(MUTED),
                            );
                            if let Some((ok, text)) = &w.message {
                                ui.add_space(6.0);
                                ui.label(RichText::new(text).size(13.5).color(if *ok { GREEN } else { RED }));
                            }
                            if let Some(target) = w.conflict.clone() {
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    if ui.add(plain_button("Use That File")).on_hover_text("Open the data file already there; yours stays where it is").clicked() {
                                        act = Some(Act::UseThere(target));
                                    }
                                    if ui.add(plain_button("Cancel")).clicked() {
                                        w.conflict = None;
                                        w.message = None;
                                    }
                                });
                            }
                        });
                    });
                });
                ui.add_space(12.0);

                // Backups.
                panel(ui, "Backups", |ui| {
                    let folder = filemenu::backup_dir();
                    row(ui, "Save to:", |ui| crumbs(ui, &folder));
                    ui.add_space(6.0);
                    row(ui, "", |ui| {
                        ui.horizontal(|ui| {
                            if ui.add(plain_button("Backup Folder…")).on_hover_text("Where Save a Backup and Restore from Backup open").clicked() {
                                act = Some(Act::ChangeBackup);
                            }
                            if ui.add_enabled(backup.is_some(), plain_button("Reset")).on_hover_text("Back to Documents").clicked() {
                                act = Some(Act::ResetBackup);
                            }
                        });
                    });
                    ui.add_space(8.0);
                    row(ui, "", |ui| {
                        ui.label(
                            RichText::new("File › Save a Backup opens here. A backup holds everything, so keep it somewhere safe, like another drive or a cloud folder. Give it a password to encrypt it; without one it's a plain file anyone can read.")
                                .size(13.0)
                                .color(MUTED),
                        );
                    });
                });

                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = egui::Button::new(RichText::new("Done").size(15.0).color(Color32::WHITE))
                        .fill(ACCENT)
                        .stroke(Stroke::NONE)
                        .min_size(egui::vec2(100.0, 30.0))
                        .corner_radius(6.0);
                    if ui.add(b).clicked() {
                        act = Some(Act::Close);
                    }
                });
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            act = Some(Act::Close);
        }
        match act {
            Some(Act::Close) => return,
            Some(Act::ChangeData) => {
                let picked = rfd::FileDialog::new()
                    .set_title(if locked { "Choose the folder that has your Checken data" } else { "Choose a folder for your Checken data" })
                    .set_directory(crate::model::data_dir().parent().map(PathBuf::from).unwrap_or_else(filemenu::documents_dir))
                    .pick_folder();
                if let Some(p) = picked {
                    let target = crate::model::data_folder_for(&p);
                    if locked {
                        self.use_data_there(&mut w, target);
                    } else {
                        self.move_data(&mut w, target);
                    }
                }
            }
            Some(Act::ResetData) => {
                if locked {
                    self.use_data_there(&mut w, None);
                } else {
                    self.move_data(&mut w, None);
                }
            }
            Some(Act::UseThere(target)) => self.use_data_there(&mut w, target),
            Some(Act::Reveal) => self.show_data_file(),
            Some(Act::ChangeBackup) => {
                if let Some(p) = rfd::FileDialog::new().set_title("Choose where backups go").set_directory(filemenu::backup_dir()).pick_folder() {
                    let s = Settings { backup_folder: Some(p), ..crate::model::settings() };
                    w.message = crate::model::save_settings(&s).err().map(|e| (false, format!("Couldn't save the setting: {e}")));
                }
            }
            Some(Act::ResetBackup) => {
                let s = Settings { backup_folder: None, ..crate::model::settings() };
                w.message = crate::model::save_settings(&s).err().map(|e| (false, format!("Couldn't save the setting: {e}")));
            }
            None => {}
        }
        self.settings_window = Some(w);
    }

    /// Moves the data file (and its safety copies) to `target`.
    fn move_data(&mut self, w: &mut SettingsWindow, target: Option<PathBuf>) {
        w.conflict = None;
        w.message = Some(match crate::model::move_data_folder(&self.ledger, target.clone()) {
            Ok(note) => {
                self.status = note.clone();
                (true, note)
            }
            Err(MoveError::HasData(dir)) => {
                w.conflict = Some(target);
                (
                    false,
                    format!("{} already has a Checken data file, so nothing was moved. Use that file instead (yours stays where it is), or choose another folder.", dir.display()),
                )
            }
            Err(MoveError::Failed(e)) => (false, format!("Couldn't move your data: {e}.")),
        });
        w.info = FileInfo::read();
    }

    /// Points Checken at the data file in `target` (Checken's folder when
    /// None) and opens it, moving nothing.
    fn use_data_there(&mut self, w: &mut SettingsWindow, target: Option<PathBuf>) {
        w.conflict = None;
        let before = crate::model::data_dir();
        if let Err(e) = crate::model::use_data_folder(target) {
            w.message = Some((false, format!("Couldn't switch folders: {e}.")));
            return;
        }
        self.ledger = Ledger::load();
        self.acct_filter = None;
        self.scope = None;
        self.selected = None;
        self.form = None;
        self.budget_buf_month = None;
        self.report_open = None;
        self.report_sel = None;
        self.recent_reports.clear();
        self.back_home = None;
        w.info = FileInfo::read();
        let note = crate::model::take_note();
        w.message = Some(match note {
            Some(n) => (false, n),
            None if w.info.exists => (true, format!("Opened the data file in {}. Your previous data file, if any, is still in {}.", crate::model::data_dir().display(), before.display())),
            None => (true, format!("There's no data file in {} yet; Checken starts one there.", crate::model::data_dir().display())),
        });
        if let Some((_, m)) = &w.message {
            self.status = m.clone();
        }
    }
}

fn plain_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).size(14.0)).min_size(egui::vec2(0.0, 28.0)).corner_radius(6.0)
}

/// A light grey panel with a heading, as Quicken's Settings sections.
fn panel(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(8.0)
        .stroke(Stroke::new(1.0, Color32::from_gray(225)))
        .inner_margin(Margin { left: 18, right: 18, top: 14, bottom: 16 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(15.0).strong().color(NAVY));
            ui.add_space(10.0);
            add(ui);
        });
}

/// A right-aligned label column, then the row's content.
fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(78.0, 24.0), Sense::hover());
        if !label.is_empty() {
            ui.painter().text(egui::pos2(r.right() - 6.0, r.center().y), Align2::RIGHT_CENTER, label, FontId::proportional(14.0), Color32::from_gray(40));
        }
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    });
}

/// The path as folder chips: home › Library › … › Checken › ledger.json,
/// as Music shows its Media location.
fn crumbs(ui: &mut egui::Ui, path: &std::path::Path) {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut parts: Vec<(bool, String)> = Vec::new();
    let rest = match home.as_ref().and_then(|h| path.strip_prefix(h).ok().map(|r| (h, r))) {
        Some((h, r)) => {
            parts.push((true, h.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Home".into())));
            r
        }
        None => path,
    };
    for c in rest.components() {
        if let std::path::Component::Normal(s) = c {
            parts.push((true, s.to_string_lossy().into_owned()));
        }
    }
    // The last part is a file when the path is the data file.
    if path.extension().is_some_and(|e| e == "json")
        && let Some(last) = parts.last_mut()
    {
        last.0 = false;
    }
    let resp = ui
        .horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let n = parts.len();
            for (i, (folder, name)) in parts.iter().enumerate() {
                let font = FontId::proportional(14.0);
                let g = ui.painter().layout_no_wrap(name.clone(), font, Color32::from_gray(30));
                let (r, _) = ui.allocate_exact_size(egui::vec2(g.size().x + 22.0, 24.0), Sense::hover());
                let p = ui.painter();
                let icon = egui::Rect::from_center_size(egui::pos2(r.left() + 8.0, r.center().y), egui::vec2(15.0, 12.0));
                if *folder {
                    // A small folder: a tab, then the body.
                    p.rect_filled(egui::Rect::from_min_size(icon.min, egui::vec2(6.5, 3.0)), 1.0, FOLDER_BLUE);
                    p.rect_filled(egui::Rect::from_min_max(icon.min + egui::vec2(0.0, 2.0), icon.max), 2.0, FOLDER_BLUE);
                } else {
                    let doc = egui::Rect::from_center_size(icon.center(), egui::vec2(10.0, 13.0));
                    p.rect_filled(doc, 1.5, Color32::WHITE);
                    p.rect_stroke(doc, 1.5, Stroke::new(1.0, Color32::from_gray(140)), egui::StrokeKind::Inside);
                }
                p.galley(egui::pos2(r.left() + 20.0, r.center().y - g.size().y / 2.0), g, Color32::from_gray(30));
                if i + 1 < n {
                    ui.label(RichText::new("›").size(15.0).color(Color32::from_gray(150)));
                }
            }
        })
        .response;
    resp.on_hover_text(path.display().to_string());
}

/// Whether the file is encrypted, with a lock drawn green (or orange when not).
fn lock_line(ui: &mut egui::Ui, info: &FileInfo, locked: bool) {
    let (color, text) = if locked {
        (RED, "Couldn't be opened, so Checken isn't saving anything over it.".to_string())
    } else if !info.exists {
        (MUTED, "Not saved yet; it's made with your first change, encrypted.".to_string())
    } else {
        match info.sealed {
            Some(KeySource::Keychain) => (
                GREEN,
                format!(
                    "Encrypted (AES-256). Its key is kept in this {}'s {}, so only Checken here, signed in as you, can open it.",
                    if cfg!(target_os = "macos") { "Mac" } else { "computer" },
                    crate::vault::store_name()
                ),
            ),
            Some(KeySource::Password) => (ORANGE, "Protected with a backup password; use File › Restore from Backup to open it.".to_string()),
            None => (ORANGE, format!("Not encrypted: the {} couldn't be used. Checken tries again each time it saves.", crate::vault::store_name())),
        }
    };
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 18.0), Sense::hover());
        let p = ui.painter();
        let body = egui::Rect::from_min_size(egui::pos2(r.left() + 2.0, r.top() + 8.0), egui::vec2(12.0, 9.0));
        p.circle_stroke(egui::pos2(body.center().x, body.top()), 3.8, Stroke::new(1.8, color));
        p.rect_filled(body, 2.0, color);
        ui.add(egui::Label::new(RichText::new(text).size(13.5).color(if color == MUTED { MUTED } else { Color32::from_gray(30) })).wrap());
    });
}

fn size_text(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else {
        format!("{} KB", bytes.div_ceil(1000).max(1))
    }
}

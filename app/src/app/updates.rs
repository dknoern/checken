//! Help › Check for Updates (and ⋯ › Check for Updates…): the window that
//! says whether a newer Checken is out, with a button that downloads it. A
//! quiet check also runs at launch; it only mentions a newer version in the
//! status line.

use super::*;
use crate::update::{self, Latest};
use std::sync::mpsc::{Receiver, channel};

/// What the Check for Updates window shows.
#[derive(Clone, Debug)]
pub enum UpdateView {
    Checking,
    UpToDate(String),
    Available(Latest),
    Failed(String),
}

#[derive(Default)]
pub struct Updates {
    rx: Option<Receiver<Result<Latest, String>>>,
    /// The window, while open (a quiet launch check has none).
    pub view: Option<UpdateView>,
    /// The quiet check at launch has been started.
    pub launch_checked: bool,
}

impl App {
    /// Starts a check: `show` opens the window (Help › Check for Updates);
    /// without it, only a newer version is mentioned, in the status line.
    pub(super) fn check_for_updates(&mut self, ctx: &egui::Context, show: bool) {
        if show {
            self.updates.view = Some(UpdateView::Checking);
        }
        if self.updates.rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.updates.rx = Some(rx);
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::latest());
            wake.request_repaint();
        });
    }

    /// Picks up a finished check; call every frame.
    pub(super) fn updates_poll(&mut self) {
        let Some(rx) = &self.updates.rx else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.updates.rx = None;
        let current = update::current();
        let window = self.updates.view.is_some();
        match result {
            Ok(l) if update::is_newer(&l.version, current) => {
                if window {
                    self.updates.view = Some(UpdateView::Available(l));
                } else {
                    self.status = format!("Checken {} is available (you have {current}). Help › Check for Updates… downloads it.", l.version);
                }
            }
            Ok(l) => {
                if window {
                    self.updates.view = Some(UpdateView::UpToDate(l.version));
                }
            }
            Err(e) => {
                if window {
                    self.updates.view = Some(UpdateView::Failed(e));
                }
            }
        }
    }

    /// The Check for Updates window.
    pub(super) fn updates_dialog(&mut self, ctx: &egui::Context) {
        let Some(view) = self.updates.view.clone() else { return };
        let current = update::current();
        let mut close = false;
        let mut download: Option<String> = None;
        let mut again = false;
        let width = 460.0;
        egui::Modal::new(egui::Id::unique("updates_dialog")).frame(super::plaid_ui::dialog_frame()).show(ctx, |ui| {
            ui.set_width(width);
            egui::Frame::new().inner_margin(Margin { left: 26, right: 26, top: 22, bottom: 18 }).show(ui, |ui| {
                ui.set_width(width - 52.0);
                ui.horizontal(|ui| {
                    if let Some(tex) = super::icon_texture(ui.ctx()) {
                        ui.add(egui::Image::new(&tex).fit_to_exact_size(egui::vec2(48.0, 48.0)));
                        ui.add_space(8.0);
                    }
                    let title = match &view {
                        UpdateView::Checking => "Checking for updates…",
                        UpdateView::UpToDate(_) => "You're up to date",
                        UpdateView::Available(_) => "A new version of Checken is available",
                        UpdateView::Failed(_) => "Couldn't check for updates",
                    };
                    ui.label(RichText::new(title).size(20.0).color(NAVY));
                });
                ui.add_space(10.0);
                match &view {
                    UpdateView::Checking => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("Asking checken.org for the newest version…").color(MUTED));
                        });
                    }
                    UpdateView::UpToDate(latest) => {
                        ui.label(format!("Checken {current} is the newest version."));
                        if latest != current {
                            ui.label(RichText::new(format!("(The newest published build is {latest}.)")).color(MUTED));
                        }
                    }
                    UpdateView::Available(l) => {
                        ui.label(format!("Checken {} is out. You have {current}.", l.version));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(if cfg!(target_os = "macos") {
                                "Download it, open the .dmg and drag Checken to Applications, replacing this one. Your data stays where it is."
                            } else if cfg!(windows) {
                                "Download the installer and run it; it replaces this version. Your data stays where it is."
                            } else {
                                "Download the new package from checken.org and install it over this one. Your data stays where it is."
                            })
                            .color(MUTED),
                        );
                    }
                    UpdateView::Failed(e) => {
                        ui.label(e);
                        ui.label(RichText::new("Check your internet connection and try again, or visit checken.org.").color(MUTED));
                    }
                }
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let primary = |t: &str| {
                        egui::Button::new(RichText::new(t).size(15.0).color(Color32::WHITE)).fill(ACCENT).stroke(Stroke::NONE).min_size(egui::vec2(120.0, 30.0)).corner_radius(6.0)
                    };
                    let plain = |t: &str| egui::Button::new(RichText::new(t).size(15.0)).min_size(egui::vec2(90.0, 30.0)).corner_radius(6.0);
                    match &view {
                        UpdateView::Available(l) => {
                            if ui.add(primary("Download")).clicked() {
                                download = Some(l.download.clone());
                            }
                            if ui.add(plain("Later")).clicked() {
                                close = true;
                            }
                        }
                        UpdateView::Failed(_) => {
                            if ui.add(primary("Try Again")).clicked() {
                                again = true;
                            }
                            if ui.add(plain("Close")).clicked() {
                                close = true;
                            }
                        }
                        UpdateView::Checking => {
                            if ui.add(plain("Cancel")).clicked() {
                                close = true;
                            }
                        }
                        UpdateView::UpToDate(_) => {
                            if ui.add(primary("OK")).clicked() {
                                close = true;
                            }
                        }
                    }
                });
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if let Some(url) = download {
            match crate::plaid::open_in_browser(&url) {
                Ok(()) => self.status = "Downloading the new Checken in your browser.".into(),
                Err(e) => self.status = e,
            }
            close = true;
        }
        if again {
            self.check_for_updates(ctx, true);
        } else if close {
            self.updates.view = None;
        }
    }
}

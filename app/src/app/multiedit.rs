//! Changing several transactions at once, as Quicken's Transaction Info
//! window does: select lines with ⌘-click, Shift-click or ⌘A, then Edit. Each
//! field has a tick box; only the ticked ones change, on every selected
//! transaction. Split lines keep their own categories.

use super::entry::{CatField, Target, category_field};
use super::*;
use std::collections::BTreeSet;

pub struct MultiEdit {
    ids: Vec<u64>,
    /// How many of them are split (their category and transfer stay).
    splits: usize,
    payee_on: bool,
    payee: String,
    /// Every payee used before, for the suggestions.
    payees: Vec<String>,
    /// The payee suggestions are showing.
    payee_list: bool,
    cat_on: bool,
    cat: CatField,
    target: Target,
    xfer_on: bool,
    xfer: Option<u32>,
    memo_on: bool,
    memo: String,
    new_category: Option<(String, CatKind)>,
    error: Option<String>,
}

impl App {
    /// The selected transactions: the ⌘/Shift-clicked ones, or the one selected.
    pub(super) fn selection(&self) -> Vec<u64> {
        if self.multi.len() > 1 {
            self.multi.iter().copied().filter(|id| self.ledger.transactions.iter().any(|t| t.id == *id)).collect()
        } else {
            self.selected.filter(|id| self.ledger.transactions.iter().any(|t| t.id == *id)).into_iter().collect()
        }
    }

    /// Says how many lines are selected and what they add up to.
    pub(super) fn note_selection(&mut self) {
        if self.multi.len() > 1 {
            let total: f64 = self.ledger.transactions.iter().filter(|t| self.multi.contains(&t.id)).map(|t| t.amount).sum();
            self.status = format!("{} transactions selected ({}). Edit changes them all; Delete removes them.", self.multi.len(), money(total));
        } else {
            self.status = "Changes are saved automatically.".into();
        }
    }

    /// Opens the Transaction Info window for the selected transactions.
    pub(super) fn open_multi_edit(&mut self) {
        let ids = self.selection();
        if ids.len() < 2 {
            return;
        }
        let set: BTreeSet<u64> = ids.iter().copied().collect();
        let txns: Vec<&Transaction> = self.ledger.transactions.iter().filter(|t| set.contains(&t.id)).collect();
        // A value they all share starts in its field (its box unticked).
        let same = |f: &dyn Fn(&Transaction) -> String| -> String {
            let first = f(txns[0]);
            if txns.iter().all(|t| f(t) == first) { first } else { String::new() }
        };
        let payee = same(&|t| t.payee.clone());
        let memo = same(&|t| t.memo.clone());
        let cat = same(&|t| if t.transfer.is_none() && t.splits.is_empty() { t.category.clone() } else { "\u{1}".into() });
        let target = if cat.is_empty() || cat == "\u{1}" { Target::None } else { Target::Cat(cat) };
        let splits = txns.iter().filter(|t| !t.splits.is_empty()).count();
        self.form = None;
        self.multi_edit = Some(MultiEdit {
            ids,
            splits,
            payee_on: false,
            payee,
            payees: self.ledger.known_payees(),
            payee_list: false,
            cat_on: false,
            cat: CatField::default(),
            target,
            xfer_on: false,
            xfer: None,
            memo_on: false,
            memo,
            new_category: None,
            error: None,
        });
    }

    pub(super) fn multi_edit_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.multi_edit.take() else { return };
        let mut ok = false;
        let mut close = false;
        let width = 560.0;
        let field_w = width - 52.0 - 34.0;
        egui::Modal::new(egui::Id::unique("multi_edit_dialog")).frame(super::plaid_ui::dialog_frame()).show(ctx, |ui| {
            ui.set_width(width);
            egui::Frame::new().inner_margin(Margin { left: 26, right: 26, top: 22, bottom: 18 }).show(ui, |ui| {
                ui.set_width(width - 52.0);
                ui.label(RichText::new("Transaction Info").size(22.0).color(NAVY));
                ui.add_space(6.0);
                ui.label(RichText::new(format!("Changes the ticked fields on all {} selected transactions.", d.ids.len())).color(Color32::from_gray(60)));
                let note = match d.splits {
                    0 => "Split transaction detail lines will not be affected by these changes.".to_string(),
                    n => format!("Split transaction detail lines will not be affected by these changes ({n} of these are split)."),
                };
                ui.label(RichText::new(note).color(MUTED));
                ui.add_space(12.0);
                let row = |ui: &mut egui::Ui, on: &mut bool, label: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
                    ui.horizontal(|ui| {
                        ui.add_space(34.0);
                        ui.label(label);
                    });
                    ui.horizontal_top(|ui| {
                        ui.add_space(4.0);
                        ui.checkbox(on, "").on_hover_text(format!("Change the {} of every selected transaction", label.trim_end_matches(':').to_lowercase()));
                        ui.add_space(2.0);
                        ui.vertical(|ui| add(ui));
                    });
                    ui.add_space(8.0);
                };

                // Payee, with the payees used before that match what's typed.
                let mut payee_on = d.payee_on;
                let mut typed = false;
                row(ui, &mut payee_on, "Payee:", &mut |ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut d.payee).hint_text("Payee").desired_width(field_w));
                    if r.changed() {
                        typed = true;
                        d.payee_list = !d.payee.trim().is_empty();
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)) {
                        d.payee_list = false;
                    }
                    if d.payee_list {
                        let needle = d.payee.trim().to_lowercase();
                        let hits: Vec<&String> = d.payees.iter().filter(|p| p.to_lowercase().contains(&needle) && !p.eq_ignore_ascii_case(d.payee.trim())).take(8).collect();
                        if !hits.is_empty() {
                            let mut pick = None;
                            egui::Frame::popup(ui.style()).show(ui, |ui| {
                                ui.set_width(field_w - 14.0);
                                ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                                    ui.label(RichText::new(format!("Payees containing \u{201c}{}\u{201d}", d.payee.trim())).color(MUTED));
                                    for p in hits {
                                        if ui.selectable_label(false, p.as_str()).clicked() {
                                            pick = Some(p.clone());
                                        }
                                    }
                                });
                            });
                            if let Some(p) = pick {
                                typed = true;
                                d.payee = p;
                                d.payee_list = false;
                            }
                        }
                    }
                });
                d.payee_on = payee_on || typed;

                // Category, the same type-ahead field as the register's.
                let mut cat_on = d.cat_on;
                let before = d.target.clone();
                row(ui, &mut cat_on, "Category:", &mut |ui| {
                    let (pick, _) = ui.allocate_exact_size(egui::vec2(field_w, 28.0), Sense::hover());
                    category_field(ui, &self.ledger, &mut d.cat, &mut d.target, None, false, pick, "multi_cat_field", &mut d.new_category);
                });
                if d.target != before {
                    cat_on = true;
                }
                if cat_on && !d.cat_on {
                    d.xfer_on = false;
                }
                d.cat_on = cat_on;

                // Transfer to another account.
                let mut xfer_on = d.xfer_on;
                let before = d.xfer;
                let accounts: Vec<(u32, String)> = self.ledger.accounts.iter().filter(|a| !a.closed).map(|a| (a.id, a.name.clone())).collect();
                row(ui, &mut xfer_on, "Transfer to:", &mut |ui| {
                    let shown = d.xfer.and_then(|id| accounts.iter().find(|a| a.0 == id)).map_or("Choose an account".to_string(), |a| a.1.clone());
                    egui::ComboBox::from_id_salt("multi_xfer").width(field_w - 8.0).height(400.0).selected_text(shown).show_ui(ui, |ui| {
                        for (id, name) in &accounts {
                            ui.selectable_value(&mut d.xfer, Some(*id), name);
                        }
                    });
                });
                if d.xfer != before {
                    xfer_on = true;
                }
                if xfer_on && !d.xfer_on {
                    d.cat_on = false;
                }
                d.xfer_on = xfer_on;

                // Memo.
                let mut memo_on = d.memo_on;
                let mut wrote = false;
                row(ui, &mut memo_on, "Memo/Notes:", &mut |ui| {
                    wrote |= ui.add(egui::TextEdit::multiline(&mut d.memo).desired_rows(4).desired_width(field_w)).changed();
                });
                d.memo_on = memo_on || wrote;

                if let Some(e) = &d.error {
                    ui.label(RichText::new(e).color(RED));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let okb = egui::Button::new(RichText::new("OK").color(Color32::WHITE)).fill(ACCENT).min_size(egui::vec2(100.0, 28.0));
                        if ui.add(okb).clicked() {
                            ok = true;
                        }
                        if ui.add(egui::Button::new("Cancel").min_size(egui::vec2(100.0, 28.0))).clicked() {
                            close = true;
                        }
                    });
                });
            });
        });
        if ok {
            match self.apply_multi_edit(&mut d) {
                Ok(()) => return,
                Err(e) => d.error = Some(e),
            }
        }
        if close {
            return;
        }
        self.multi_edit = Some(d);
    }

    /// Makes the ticked changes on every selected transaction.
    fn apply_multi_edit(&mut self, d: &mut MultiEdit) -> Result<(), String> {
        if !(d.payee_on || d.cat_on || d.xfer_on || d.memo_on) {
            return Err("Tick the fields to change.".into());
        }
        if d.xfer_on && d.xfer.is_none() {
            return Err("Choose the account to transfer to.".into());
        }
        if let Some((name, kind)) = d.new_category.take()
            && d.cat_on
            && d.target == Target::Cat(name.clone())
            && !self.ledger.categories.iter().any(|c| c.name.eq_ignore_ascii_case(&name))
        {
            self.ledger.categories.push(Category { name, kind });
            self.ledger.normalize_categories();
        }
        let set: BTreeSet<u64> = d.ids.iter().copied().collect();
        let payee = d.payee.trim().to_string();
        let memo = d.memo.trim().to_string();
        let (mut n, mut kept, mut same_acct) = (0, 0, 0);
        for t in self.ledger.transactions.iter_mut().filter(|t| set.contains(&t.id)) {
            n += 1;
            if d.payee_on {
                t.payee = payee.clone();
            }
            if d.memo_on {
                t.memo = memo.clone();
            }
            if !t.splits.is_empty() {
                if d.cat_on || d.xfer_on {
                    kept += 1;
                }
                continue;
            }
            if d.cat_on {
                t.transfer = None;
                t.category = match &d.target {
                    Target::Cat(c) => c.clone(),
                    _ => String::new(),
                };
            } else if let (true, Some(to)) = (d.xfer_on, d.xfer) {
                if to == t.account {
                    same_acct += 1;
                } else {
                    t.transfer = Some(to);
                    t.category.clear();
                }
            }
        }
        let mut msg = format!("Changed {n} transactions.");
        if kept > 0 {
            msg.push_str(&format!(" {kept} split transaction{} kept {} categories.", if kept == 1 { "" } else { "s" }, if kept == 1 { "its" } else { "their" }));
        }
        if same_acct > 0 {
            msg.push_str(&format!(" {same_acct} already in that account stayed as {}.", if same_acct == 1 { "it was" } else { "they were" }));
        }
        self.status = msg;
        self.dirty = true;
        Ok(())
    }

    /// Deletes transactions, keeping them so Undelete can put them back.
    pub(super) fn delete_txns(&mut self, ids: &[u64]) {
        let gone: BTreeSet<u64> = ids.iter().copied().collect();
        let mut kept = Vec::new();
        let mut removed = Vec::new();
        for (i, t) in std::mem::take(&mut self.ledger.transactions).into_iter().enumerate() {
            if gone.contains(&t.id) {
                removed.push((i, t));
            } else {
                kept.push(t);
            }
        }
        self.ledger.transactions = kept;
        let n = removed.len();
        if n == 0 {
            return;
        }
        self.last_deleted = removed;
        self.selected = None;
        self.multi.clear();
        self.form = None;
        self.confirm_delete = false;
        self.dirty = true;
        let what = if n == 1 { "Transaction deleted".to_string() } else { format!("{n} transactions deleted") };
        self.status = format!("{what}. Undelete (⌘Z) puts {} back.", if n == 1 { "it" } else { "them" });
    }

    /// Whether there's a deletion to put back.
    pub(super) fn can_undelete(&self) -> bool {
        !self.last_deleted.is_empty()
    }

    /// Puts the most recent deletion back exactly as it was: the same
    /// transactions (same ids, so bank-sync links and matches still hold) in
    /// their old places, and selects them.
    pub(super) fn undelete(&mut self) {
        if self.last_deleted.is_empty() {
            self.status = "Nothing to undelete.".into();
            return;
        }
        let back = std::mem::take(&mut self.last_deleted);
        let n = back.len();
        let ids: Vec<u64> = back.iter().map(|(_, t)| t.id).collect();
        // Insert in the original order, so each lands at its old index.
        for (i, t) in back {
            // Skip one that's somehow back already (say, restored from a backup),
            // or whose account has since been deleted.
            if self.ledger.transactions.iter().any(|x| x.id == t.id) || self.ledger.account(t.account).is_none() {
                continue;
            }
            let mut t = t;
            if t.transfer.is_some_and(|x| self.ledger.account(x).is_none()) {
                t.transfer = None;
                if t.category.is_empty() {
                    t.category = "Transfer".into();
                }
            }
            let at = i.min(self.ledger.transactions.len());
            self.ledger.transactions.insert(at, t);
        }
        self.form = None;
        self.confirm_delete = false;
        self.multi.clear();
        if n == 1 {
            self.selected = ids.first().copied();
            // Bring the restored line into view.
            self.reg_reveal = true;
        } else {
            self.selected = None;
            self.multi.extend(ids.iter().copied());
        }
        self.dirty = true;
        self.status = if n == 1 { "Transaction undeleted.".into() } else { format!("{n} transactions undeleted.") };
    }

    /// "Delete n transactions?", from a line's right-click menu.
    pub(super) fn delete_txns_dialog(&mut self, ctx: &egui::Context) {
        let Some(ids) = self.pending_delete_txns.take() else { return };
        let ids: Vec<u64> = ids.into_iter().filter(|id| self.ledger.transactions.iter().any(|t| t.id == *id)).collect();
        if ids.is_empty() {
            return;
        }
        let n = ids.len();
        let total: f64 = self.ledger.transactions.iter().filter(|t| ids.contains(&t.id)).map(|t| t.amount).sum();
        let (mut close, mut confirm) = (false, false);
        let width = 460.0;
        egui::Modal::new(egui::Id::unique("delete_txns_dialog")).frame(super::plaid_ui::dialog_frame()).show(ctx, |ui| {
            ui.set_width(width);
            egui::Frame::new().inner_margin(Margin { left: 26, right: 26, top: 22, bottom: 18 }).show(ui, |ui| {
                ui.set_width(width - 52.0);
                let title = if n == 1 { "Delete this transaction?".to_string() } else { format!("Delete {n} transactions?") };
                ui.label(RichText::new(title).size(22.0).color(NAVY));
                ui.add_space(10.0);
                let what = if n == 1 {
                    format!("The selected transaction ({}) will be removed from its account.", money(total))
                } else {
                    format!("The {n} selected transactions ({} in all) will be removed from their accounts.", money(total))
                };
                ui.label(what);
                ui.add_space(4.0);
                ui.label(RichText::new("Account balances change to match.").color(MUTED));
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let b = egui::Button::new(RichText::new("Delete").size(15.0).color(Color32::WHITE))
                        .fill(RED)
                        .stroke(Stroke::NONE)
                        .min_size(egui::vec2(110.0, 30.0))
                        .corner_radius(6.0);
                    if ui.add(b).clicked() {
                        confirm = true;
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
        if confirm && !close {
            self.delete_txns(&ids);
            return;
        }
        if !close {
            self.pending_delete_txns = Some(ids);
        }
    }
}

//! The Categories screen, as Quicken's: one list of categories with their
//! subcategories indented under them (fold arrows on parents), with type, uses
//! and this month's amount. Click a row to select it; right-click (or
//! Control-click) for Edit Category…, Delete Category, New Category… and New
//! Subcategory…; double-click to edit. Adding and editing happen in a small
//! window with the name, the parent category and the type.

use super::*;

/// The New / Edit Category window.
pub struct CatDialog {
    /// The category being edited (its full name), or None for a new one.
    editing: Option<String>,
    name: String,
    parent: Option<String>,
    kind: CatKind,
    error: Option<String>,
    focus: bool,
    /// Opened from the + in the transaction being edited: the new category
    /// becomes that transaction's.
    for_entry: bool,
}

impl CatDialog {
    fn new_under(parent: Option<String>, kind: CatKind) -> CatDialog {
        CatDialog { editing: None, name: String::new(), parent, kind, error: None, focus: true, for_entry: false }
    }
}

/// What a click in the list asked for.
enum CatAct {
    Select(String),
    Fold(String),
    Edit(String),
    Remove(String),
    New(Option<String>),
    Show(String),
}

const ROW_H: f32 = 30.0;

impl App {
    /// Categories › Show Transactions: All Transactions over All Dates with
    /// only the transactions filed directly under the category (a parent's
    /// subcategories left out, to see what could move into them), and
    /// "‹ Back to Categories".
    pub(super) fn category_txns(&mut self, name: String) {
        self.drill_down(register::DateFilter::All, None, None);
        self.reg_tab = register::RegTab::Transactions;
        self.cat_filter = Some(name.clone());
        self.cat_only = Some(name);
        self.back_categories = true;
    }

    pub(super) fn categories(&mut self, ui: &mut egui::Ui) {
        page_title(ui, "Categories", "Categories and their subcategories group your income and spending for budgets and reports.", None);
        ui.add_space(10.0);
        let shown = self.ledger.categories.len();
        let tops = self.ledger.categories.iter().filter(|c| cat_depth(&c.name) == 0).count();
        let mut act: Option<CatAct> = None;
        band(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{shown} categories ({tops} top-level, {} subcategories)", shown - tops)).color(MUTED));
                right_or_after(ui, 150.0, |ui| {
                    if primary_button(ui, "New Category…").clicked() {
                        act = Some(CatAct::New(None));
                    }
                });
            });
        });
        ui.add_space(6.0);

        let t = today();
        let actual = roll_up(&self.ledger.actuals(first_of_month(t), last_of_month(t)));
        let mut uses: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for tx in &self.ledger.transactions {
            for (c, _) in tx.parts() {
                *uses.entry(c.to_string()).or_default() += 1;
            }
        }

        // Column positions, as shares of the width.
        let width = ui.available_width();
        let x_type = width * 0.42;
        let x_uses = width * 0.66;
        let x_month = width * 0.94;
        let header_font = FontId::proportional(12.5);
        let (head, _) = ui.allocate_exact_size(egui::vec2(width, 28.0), Sense::hover());
        {
            let p = ui.painter();
            let y = head.center().y;
            let c = Color32::from_gray(100);
            p.text(egui::pos2(head.left() + 14.0, y), Align2::LEFT_CENTER, "NAME", header_font.clone(), ACCENT);
            p.text(egui::pos2(head.left() + x_type, y), Align2::LEFT_CENTER, "TYPE", header_font.clone(), c);
            p.text(egui::pos2(head.left() + x_uses, y), Align2::RIGHT_CENTER, "USES", header_font.clone(), c);
            p.text(egui::pos2(head.left() + x_month, y), Align2::RIGHT_CENTER, "THIS MONTH", header_font, c);
            p.hline(head.x_range(), head.bottom(), Stroke::new(1.0, Color32::from_gray(220)));
        }

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut stripe = false;
            for c in &self.ledger.categories {
                if self.cat_folded_away(&c.name) {
                    continue;
                }
                stripe = !stripe;
                let kids = self.ledger.has_subcategories(&c.name);
                let open = !self.cat_collapsed.contains(&c.name);
                let n = uses.get(&c.name).copied().unwrap_or(0);
                let selected = self.cat_selected.as_deref() == Some(c.name.as_str());
                let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_H), Sense::click());
                let indent = 14.0 + cat_depth(&c.name) as f32 * 22.0;
                let chev = egui::Rect::from_min_size(egui::pos2(r.left() + indent - 4.0, r.top()), egui::vec2(18.0, ROW_H));
                let p = ui.painter();
                let bg = if selected {
                    ACCENT
                } else if resp.hovered() {
                    Color32::from_rgb(0xe8, 0xef, 0xfa)
                } else if stripe {
                    Color32::from_gray(246)
                } else {
                    Color32::WHITE
                };
                p.rect_filled(r, 0.0, bg);
                let fg = if selected { Color32::WHITE } else { Color32::from_gray(25) };
                let soft = if selected { Color32::from_rgb(0xdd, 0xe7, 0xf8) } else { MUTED };
                let y = r.center().y;
                if kids {
                    chevron_colored(p, chev.center(), open, fg);
                }
                let name_font = if kids { semibold_font(14.5) } else { FontId::proportional(14.5) };
                let name_x = r.left() + indent + 16.0;
                let name_w = (r.left() + x_type - 16.0 - name_x).max(40.0);
                let galley = p.layout(cat_leaf(&c.name).to_string(), name_font, fg, f32::INFINITY);
                let name_rect = egui::Rect::from_min_size(egui::pos2(name_x, r.top()), egui::vec2(name_w, ROW_H));
                p.with_clip_rect(name_rect).galley(egui::pos2(name_x, y - galley.size().y / 2.0), galley, fg);
                p.text(egui::pos2(r.left() + x_type, y), Align2::LEFT_CENTER, if c.kind == CatKind::Income { "Income" } else { "Expense" }, FontId::proportional(14.5), fg);
                let (uses_txt, uses_col) = if n == 0 { ("Unused".to_string(), soft) } else { (n.to_string(), if selected { Color32::WHITE } else { ACCENT }) };
                p.text(egui::pos2(r.left() + x_uses, y), Align2::RIGHT_CENTER, uses_txt, FontId::proportional(14.5), uses_col);
                p.text(egui::pos2(r.left() + x_month, y), Align2::RIGHT_CENTER, money(actual.get(&c.name).copied().unwrap_or(0.0)), FontId::proportional(14.5), fg);

                let on_chev = kids && resp.interact_pointer_pos().is_some_and(|pos| chev.contains(pos));
                if resp.double_clicked() {
                    act = Some(CatAct::Edit(c.name.clone()));
                } else if resp.clicked() {
                    act = Some(if on_chev { CatAct::Fold(c.name.clone()) } else { CatAct::Select(c.name.clone()) });
                }
                if resp.secondary_clicked() {
                    act = Some(CatAct::Select(c.name.clone()));
                }
                let full = c.name.clone();
                let can_remove = n == 0 && !kids;
                let why = if kids { "Remove its subcategories first" } else { "Only unused categories can be deleted" };
                let resp = resp.on_hover_text_at_pointer(if cat_depth(&c.name) > 0 { c.name.as_str() } else { "" });
                resp.context_menu(|ui| {
                    ui.set_min_width(200.0);
                    if ui.button("Edit Category…").clicked() {
                        act = Some(CatAct::Edit(full.clone()));
                        ui.close();
                    }
                    if ui.add_enabled(can_remove, egui::Button::new("Delete Category")).on_disabled_hover_text(why).clicked() {
                        act = Some(CatAct::Remove(full.clone()));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("New Category…").clicked() {
                        act = Some(CatAct::New(None));
                        ui.close();
                    }
                    if ui.button("New Subcategory…").on_hover_text(format!("A new category under {}", cat_leaf(&full))).clicked() {
                        act = Some(CatAct::New(Some(full.clone())));
                        ui.close();
                    }
                    ui.separator();
                    let tip = if kids {
                        format!("The transactions filed under {} itself, not its subcategories", cat_leaf(&full))
                    } else {
                        format!("Every transaction filed under {}", cat_leaf(&full))
                    };
                    if ui.button("Show Transactions").on_hover_text(tip).clicked() {
                        act = Some(CatAct::Show(full.clone()));
                        ui.close();
                    }
                });
            }
        });

        match act {
            Some(CatAct::Select(n)) => self.cat_selected = Some(n),
            Some(CatAct::Show(n)) => {
                self.cat_selected = Some(n.clone());
                self.category_txns(n);
            }
            Some(CatAct::Fold(n)) => {
                if !self.cat_collapsed.remove(&n) {
                    self.cat_collapsed.insert(n);
                }
            }
            Some(CatAct::Edit(n)) => {
                if let Some(c) = self.ledger.categories.iter().find(|c| c.name == n) {
                    self.cat_selected = Some(n.clone());
                    self.cat_dialog = Some(CatDialog {
                        editing: Some(n.clone()),
                        name: cat_leaf(&n).to_string(),
                        parent: cat_parent(&n).map(str::to_string),
                        kind: c.kind,
                        error: None,
                        focus: true,
                        for_entry: false,
                    });
                }
            }
            Some(CatAct::Remove(n)) => {
                self.ledger.categories.retain(|c| c.name != n);
                for m in self.ledger.budgets.values_mut() {
                    m.remove(&n);
                }
                if self.cat_selected.as_deref() == Some(n.as_str()) {
                    self.cat_selected = None;
                }
                self.status = format!("Deleted the category {}.", cat_leaf(&n));
                self.dirty = true;
                self.budget_buf_month = None;
            }
            Some(CatAct::New(parent)) => {
                let kind = parent.as_deref().and_then(|p| self.ledger.category_kind(p)).unwrap_or(CatKind::Expense);
                self.cat_dialog = Some(CatDialog::new_under(parent, kind));
            }
            None => {}
        }
    }

    /// Opens the window for the selected category: "edit" it, a "new" top-level
    /// one, or a "sub"category under it (for checks and screenshots).
    pub(super) fn open_category_dialog(&mut self, which: &str) {
        let sel = self.cat_selected.clone();
        match (which, sel) {
            ("edit", Some(n)) => {
                let kind = self.ledger.category_kind(&n).unwrap_or(CatKind::Expense);
                self.cat_dialog =
                    Some(CatDialog { editing: Some(n.clone()), name: cat_leaf(&n).to_string(), parent: cat_parent(&n).map(str::to_string), kind, error: None, focus: true, for_entry: false });
            }
            ("sub", Some(n)) => {
                let kind = self.ledger.category_kind(&n).unwrap_or(CatKind::Expense);
                self.cat_dialog = Some(CatDialog::new_under(Some(n), kind));
            }
            _ => self.cat_dialog = Some(CatDialog::new_under(None, CatKind::Expense)),
        }
    }

    /// The + beside the editing row's split button: a new category (or, with
    /// "Subcategory of", a subcategory) that the transaction then gets.
    pub(super) fn new_category_for_entry(&mut self, kind: CatKind) {
        let mut d = CatDialog::new_under(None, kind);
        d.for_entry = true;
        self.cat_dialog = Some(d);
    }

    /// For checks: types `name` ("Parent:Leaf" for a subcategory) in the
    /// window opened by the +, and adds it as Add does.
    pub(super) fn add_category_for_entry_check(&mut self, name: &str) {
        let Some(mut d) = self.cat_dialog.take() else { return };
        let (parent, leaf) = match name.rsplit_once(':') {
            Some((p, l)) => (Some(p.to_string()), l.to_string()),
            None => (None, name.to_string()),
        };
        if let Some(k) = parent.as_deref().and_then(|p| self.ledger.category_kind(p)) {
            d.kind = k;
        }
        d.parent = parent;
        d.name = leaf;
        if self.save_category(&mut d) {
            self.give_entry_new_category();
        } else {
            self.cat_dialog = Some(d);
        }
    }

    /// The transaction being edited gets the category just added.
    fn give_entry_new_category(&mut self) {
        let (Some(name), Some(f)) = (self.cat_selected.clone(), self.form.as_mut()) else { return };
        if f.take_category(&name) {
            self.status = format!("Added the category {name}. Press Return or Save to keep it on this transaction.");
        } else {
            self.status = format!("Added the category {name}. Pick it on a split line.");
        }
    }

    /// Whether the New / Edit Category window is open.
    pub(super) fn category_dialog_open(&self) -> bool {
        self.cat_dialog.is_some()
    }

    /// The New / Edit Category window.
    pub(super) fn category_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.cat_dialog.take() else { return };
        let mut save = false;
        let mut close = false;
        // Where it can go: the top level, or under any category but itself
        // and its own subcategories.
        let own = d.editing.clone();
        let parents: Vec<String> = self
            .ledger
            .categories
            .iter()
            .map(|c| c.name.clone())
            .filter(|n| own.as_deref().is_none_or(|o| n != o && !n.starts_with(&format!("{o}:"))))
            .collect();
        let title = match (&d.editing, &d.parent) {
            (Some(_), _) => "Edit Category",
            (None, Some(_)) => "New Subcategory",
            (None, None) => "New Category",
        };
        let width = 480.0;
        egui::Modal::new(egui::Id::unique("category_dialog")).frame(super::plaid_ui::dialog_frame()).show(ctx, |ui| {
            ui.set_width(width);
            egui::Frame::new().inner_margin(Margin { left: 26, right: 26, top: 22, bottom: 18 }).show(ui, |ui| {
                ui.set_width(width - 52.0);
                ui.label(RichText::new(title).size(22.0).color(NAVY));
                ui.add_space(14.0);
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                egui::Grid::new("cat_dialog_grid").num_columns(2).spacing([12.0, 12.0]).show(ui, |ui| {
                    ui.label("Name:");
                    let r = ui.add(egui::TextEdit::singleline(&mut d.name).hint_text("Category name").desired_width(300.0));
                    if d.focus {
                        r.request_focus();
                        d.focus = false;
                    }
                    save |= r.lost_focus() && enter;
                    ui.end_row();

                    ui.label("Subcategory of:");
                    let shown = d.parent.clone().unwrap_or_else(|| "(none: a top-level category)".into());
                    egui::ComboBox::from_id_salt("cat_parent").width(300.0).height(420.0).selected_text(shown).show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.parent, None, "(none: a top-level category)");
                        ui.separator();
                        for p in &parents {
                            let label = format!("{}{}", "    ".repeat(cat_depth(p)), cat_leaf(p));
                            ui.selectable_value(&mut d.parent, Some(p.clone()), label);
                        }
                    });
                    ui.end_row();

                    // A subcategory has its parent's type, as in Quicken.
                    let parent_kind = d.parent.as_deref().and_then(|p| self.ledger.category_kind(p));
                    if let Some(k) = parent_kind {
                        d.kind = k;
                    }
                    ui.label("Type:");
                    ui.add_enabled_ui(parent_kind.is_none(), |ui| {
                        egui::ComboBox::from_id_salt("cat_kind")
                            .width(140.0)
                            .selected_text(if d.kind == CatKind::Income { "Income" } else { "Expense" })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut d.kind, CatKind::Expense, "Expense");
                                ui.selectable_value(&mut d.kind, CatKind::Income, "Income");
                            });
                    })
                    .response
                    .on_disabled_hover_text("A subcategory has its parent's type");
                    ui.end_row();
                });
                if let Some(e) = &d.error {
                    ui.add_space(8.0);
                    ui.label(RichText::new(e).color(RED));
                }
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let b = egui::Button::new(RichText::new(if d.editing.is_some() { "Save" } else { "Add" }).size(15.0).color(Color32::WHITE))
                        .fill(ACCENT)
                        .stroke(Stroke::NONE)
                        .min_size(egui::vec2(100.0, 30.0))
                        .corner_radius(6.0);
                    if ui.add(b).clicked() {
                        save = true;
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
        if save && self.save_category(&mut d) {
            if d.for_entry {
                self.give_entry_new_category();
            }
            return;
        }
        self.cat_dialog = Some(d);
    }

    /// Adds or changes a category from the window; false (with a reason
    /// shown) when it can't.
    fn save_category(&mut self, d: &mut CatDialog) -> bool {
        let leaf = d.name.trim().replace(':', " ");
        if leaf.is_empty() {
            d.error = Some("Type a name for the category.".into());
            return false;
        }
        let name = match &d.parent {
            Some(p) => format!("{p}:{leaf}"),
            None => leaf.clone(),
        };
        let taken = self.ledger.category_kind(&name).is_some();
        match d.editing.clone() {
            None => {
                if taken {
                    d.error = Some(format!("There's already a category called {name}."));
                    return false;
                }
                self.ledger.categories.push(Category { name: name.clone(), kind: d.kind });
                if let Some(p) = &d.parent {
                    self.cat_collapsed.remove(p);
                }
                self.status = match &d.parent {
                    Some(p) => format!("Added the subcategory {leaf} under {}.", cat_leaf(p)),
                    None => format!("Added the category {leaf}."),
                };
            }
            Some(old) => {
                if name != old && taken {
                    d.error = Some(format!("There's already a category called {name}."));
                    return false;
                }
                if name != old {
                    // Its transactions, budgets and subcategories move with it.
                    self.ledger.rename_category(&old, &name);
                    if self.cat_collapsed.remove(&old) {
                        self.cat_collapsed.insert(name.clone());
                    }
                }
                // A top-level category's type applies to its subcategories too.
                let prefix = format!("{name}:");
                for c in self.ledger.categories.iter_mut() {
                    if c.name == name || c.name.starts_with(&prefix) {
                        c.kind = d.kind;
                    }
                }
                self.status = format!("Saved the category {leaf}.");
            }
        }
        self.ledger.normalize_categories();
        self.cat_selected = Some(name);
        self.dirty = true;
        self.budget_buf_month = None;
        true
    }
}

/// A fold arrow (› closed, ⌄ open) in a given colour.
fn chevron_colored(p: &egui::Painter, c: egui::Pos2, open: bool, col: Color32) {
    let st = Stroke::new(1.6, col);
    if open {
        p.line_segment([c + egui::vec2(-4.5, -2.0), c + egui::vec2(0.0, 2.5)], st);
        p.line_segment([c + egui::vec2(0.0, 2.5), c + egui::vec2(4.5, -2.0)], st);
    } else {
        p.line_segment([c + egui::vec2(-2.0, -4.5), c + egui::vec2(2.5, 0.0)], st);
        p.line_segment([c + egui::vec2(2.5, 0.0), c + egui::vec2(-2.0, 4.5)], st);
    }
}

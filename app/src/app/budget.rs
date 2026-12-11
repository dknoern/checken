//! The monthly budget and the category list.

use super::*;
use chrono::Months;

impl App {
    pub(super) fn budget(&mut self, ui: &mut egui::Ui) {
        let m0 = self.budget_month;
        let m1 = last_of_month(m0);
        if self.budget_buf_month != Some(m0) {
            self.refill_budget_buf();
        }
        // Opened from Home's Budget card: a way back, above the title.
        if self.back_home.is_some() {
            let back = ui.add(egui::Button::new(RichText::new("‹  Back to Home").size(14.0).color(ACCENT)).frame(false));
            if back.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Return to the Home screen").clicked() {
                self.back_to_home();
            }
            ui.add_space(-2.0);
        }
        page_title(ui, "Budgets", "Plan each category for the month, then watch how you're doing.", None);
        ui.add_space(10.0);
        band(ui, |ui| ui.horizontal(|ui| {
            if ui.button("◀").on_hover_text("Previous month").clicked() {
                self.budget_month = m0 - Months::new(1);
            }
            ui.label(semibold(m0.format("%B %Y").to_string()).size(17.0));
            if ui.button("▶").on_hover_text("Next month").clicked() {
                self.budget_month = m0 + Months::new(1);
            }
            if first_of_month(today()) != m0 && ui.button("This month").clicked() {
                self.budget_month = first_of_month(today());
            }
            right_or_after(ui, 400.0, |ui| {
                if ui.button("Copy last month's budget").clicked() {
                    let prev = month_key(m0 - Months::new(1));
                    let plan = self.ledger.budgets.get(&prev).cloned().unwrap_or_default();
                    self.ledger.budgets.insert(month_key(m0), plan);
                    self.dirty = true;
                    self.budget_buf_month = None;
                    self.status = "Copied last month's budget.".into();
                }
                if ui.button("Use last month's actuals").clicked() {
                    let p0 = m0 - Months::new(1);
                    for (c, v) in self.ledger.actuals(p0, last_of_month(p0)) {
                        if v > 0.0 && !c.is_empty() {
                            self.ledger.set_budget(m0, &c, v.round());
                        }
                    }
                    self.dirty = true;
                    self.budget_buf_month = None;
                    self.status = "Filled the budget from last month's actual amounts.".into();
                }
            });
        }));
        ui.add_space(10.0);

        let actual = self.ledger.actuals(m0, m1);
        let sum = |kind: CatKind, planned: bool| -> f64 {
            self.ledger
                .categories
                .iter()
                .filter(|c| c.kind == kind)
                .map(|c| if planned { self.ledger.budgeted(&c.name, m0, m1) } else { actual.get(&c.name).copied().unwrap_or(0.0) })
                .sum()
        };
        let (pi, ai) = (sum(CatKind::Income, true), sum(CatKind::Income, false));
        let (pe, ae) = (sum(CatKind::Expense, true), sum(CatKind::Expense, false));
        let left = pe - ae;
        let net = ai - ae;
        card_row(
            ui,
            &[
                ("Income", money(ai), GREEN, format!("of {} planned", money(pi))),
                ("Spending", money(ae), RED, format!("of {} budgeted", money(pe))),
                (
                    "Left to spend",
                    money(left),
                    if left < 0.0 { RED } else { ACCENT },
                    if left < 0.0 { "over budget".into() } else { "this month".into() },
                ),
                ("Income minus spending", money(net), amount_color(net), format!("planned {}", money(pi - pe))),
            ],
        );
        let uncategorized = actual.get("").copied().unwrap_or(0.0);
        if uncategorized.abs() > 0.004 {
            let msg = format!("{} of this month's transactions have no category.", money(uncategorized));
            ui.label(RichText::new(msg).color(ORANGE));
        }
        ui.add_space(10.0);

        // Parents show their subcategories added in (Quicken's roll-up).
        let rolled_actual = roll_up(&actual);
        let mut changes: Vec<(String, f64)> = Vec::new();
        let mut fold: Option<String> = None;
        let mut show: Option<String> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (kind, title) in [(CatKind::Expense, "Expenses"), (CatKind::Income, "Income")] {
                panel(ui, title, |ui| {
                    let grid = egui::Grid::new(("budget_grid", title)).num_columns(5).spacing([28.0, 6.0]).striped(true);
                    grid.min_col_width(100.0).show(ui, |ui| {
                        let rem_title = if kind == CatKind::Income { "Still to come" } else { "Remaining" };
                        for h in ["Category", "Budget", "Actual", rem_title, "Progress"] {
                            ui.label(RichText::new(h).strong().color(Color32::from_gray(70)));
                        }
                        ui.end_row();
                        let (mut tb, mut ta) = (0.0, 0.0);
                        for c in self.ledger.categories.iter().filter(|c| c.kind == kind) {
                            let b = self.ledger.budgeted_rolled(&c.name, m0, m1);
                            let a = rolled_actual.get(&c.name).copied().unwrap_or(0.0);
                            // Totals count each top category once (it already holds its subcategories).
                            if cat_depth(&c.name) == 0 {
                                tb += b;
                                ta += a;
                            }
                            if self.cat_folded_away(&c.name) {
                                continue;
                            }
                            let kids = self.ledger.has_subcategories(&c.name);
                            let tip = format!("Show this category's transactions for {}", m0.format("%B %Y"));
                            match tree_name(ui, &c.name, kids, !self.cat_collapsed.contains(&c.name), &tip) {
                                TreeClick::Fold => fold = Some(c.name.clone()),
                                TreeClick::Open => show = Some(c.name.clone()),
                                TreeClick::None => {}
                            }
                            let buf = self.budget_buf.entry(c.name.clone()).or_default();
                            let edit = egui::TextEdit::singleline(buf).hint_text("0.00").align(Align2::RIGHT_CENTER).min_size(egui::vec2(90.0, 0.0));
                            let tip = if kids { "This category's budget, including its subcategories" } else { "This category's budget for the month" };
                            if ui.add(edit).on_hover_text(tip).lost_focus() {
                                if let Some(v) = parse_money(buf) {
                                    if (v - b).abs() > 0.004 {
                                        changes.push((c.name.clone(), v));
                                    }
                                }
                            }
                            let strong = |t: String| if kids { RichText::new(t).strong() } else { RichText::new(t) };
                            ui.label(strong(money(a)));
                            let rem = b - a;
                            let rem_col = if kind == CatKind::Expense && rem < 0.0 { RED } else { Color32::from_gray(50) };
                            ui.label(strong(money(rem)).color(rem_col));
                            progress(ui, a, b, kind);
                            ui.end_row();
                        }
                        ui.label(RichText::new("Total").strong());
                        ui.label(RichText::new(money(tb)).strong());
                        ui.label(RichText::new(money(ta)).strong());
                        ui.label(RichText::new(money(tb - ta)).strong());
                        progress(ui, ta, tb, kind);
                        ui.end_row();
                    });
                });
                ui.add_space(10.0);
            }
        });
        if let Some(name) = show {
            self.budget_category_txns(name, m0);
            return;
        }
        if let Some(name) = fold {
            if !self.cat_collapsed.remove(&name) {
                self.cat_collapsed.insert(name);
            }
        }
        if !changes.is_empty() {
            for (c, v) in changes {
                // A parent's figure includes its subcategories, so what's
                // typed there sets the parent's own share to make up the rest.
                let subs = self.ledger.budgeted_rolled(&c, m0, m1) - self.ledger.budgeted(&c, m0, m1);
                let own = v - subs;
                if own < -0.004 {
                    self.status = format!("{}'s subcategories are already budgeted {}; enter at least that.", cat_leaf(&c), money(subs));
                    continue;
                }
                self.ledger.set_budget(m0, &c, own.max(0.0));
                self.status = "Budget updated.".into();
            }
            self.dirty = true;
            self.budget_buf_month = None;
        }
    }

    /// A category's name on the Budgets page: All Transactions for that month,
    /// only that category (with its subcategories), and "‹ Back to Budgets".
    pub(super) fn budget_category_txns(&mut self, name: String, month: NaiveDate) {
        let had_home = self.view == View::Budget && self.back_home.is_some();
        self.drill_down(register::DateFilter::Custom(month, last_of_month(month)), None, None);
        self.reg_tab = register::RegTab::Transactions;
        self.cat_filter = Some(name);
        self.back_budget = Some((month, had_home));
    }

    /// Whether a category is hidden because one of its parents is folded.
    pub(super) fn cat_folded_away(&self, name: &str) -> bool {
        let mut p = cat_parent(name);
        while let Some(parent) = p {
            if self.cat_collapsed.contains(parent) {
                return true;
            }
            p = cat_parent(parent);
        }
        false
    }

    fn refill_budget_buf(&mut self) {
        let m0 = self.budget_month;
        self.budget_buf = self
            .ledger
            .categories
            .iter()
            .map(|c| {
                let v = self.ledger.budgeted_rolled(&c.name, m0, m0);
                (c.name.clone(), if v == 0.0 { String::new() } else { format!("{v:.2}") })
            })
            .collect();
        self.budget_buf_month = Some(m0);
    }

}

/// A category's name cell: indented by how deep it sits, with a fold arrow on
/// a category that has subcategories (bold, as a parent). The arrow folds or
/// unfolds it; the name is a link to the category's transactions.
pub(super) fn tree_name(ui: &mut egui::Ui, name: &str, has_kids: bool, open: bool, tip: &str) -> TreeClick {
    let mut clicked = TreeClick::None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add_space(cat_depth(name) as f32 * 22.0);
        let (r, resp) = ui.allocate_exact_size(egui::vec2(14.0, 18.0), if has_kids { Sense::click() } else { Sense::hover() });
        if has_kids {
            chevron(ui, r.center(), open);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if open { "Fold away its subcategories" } else { "Show its subcategories" }).clicked() {
                clicked = TreeClick::Fold;
            }
        }
        let text = if has_kids { RichText::new(cat_leaf(name)).strong() } else { RichText::new(cat_leaf(name)) };
        let id = ui.next_auto_id();
        let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
        let text = if hovered { text.underline().color(ACCENT) } else { text };
        let l = ui.add(egui::Label::new(text).sense(Sense::click()));
        let l = l.on_hover_cursor(egui::CursorIcon::PointingHand);
        let l = if cat_depth(name) > 0 { l.on_hover_text(format!("{name}: {tip}")) } else { l.on_hover_text(tip) };
        if l.clicked() {
            clicked = TreeClick::Open;
        }
    });
    clicked
}

/// What was clicked in a category's name cell.
#[derive(PartialEq)]
pub(super) enum TreeClick {
    None,
    Fold,
    Open,
}

//! Reports: budget vs. actual, spending by category, income vs. expense by
//! month, and net worth over time. Each has a chart and a table that can be
//! copied as CSV.

use super::*;
use chrono::Months;

impl ReportKind {
    pub(super) const ALL: [ReportKind; 4] = [ReportKind::BudgetVsActual, ReportKind::Spending, ReportKind::IncomeExpense, ReportKind::NetWorth];
    pub(super) fn title(self) -> &'static str {
        match self {
            ReportKind::BudgetVsActual => "Budget vs. Actual",
            ReportKind::Spending => "Spending by Category",
            ReportKind::IncomeExpense => "Income vs. Expense",
            ReportKind::NetWorth => "Net Worth",
        }
    }
    pub(super) fn blurb(self) -> &'static str {
        match self {
            ReportKind::BudgetVsActual => "How each category did against its budget.",
            ReportKind::Spending => "Where your money went, largest first.",
            ReportKind::IncomeExpense => "Money in and out, month by month.",
            ReportKind::NetWorth => "Everything you own minus everything you owe, at each month's end.",
        }
    }
}

impl Period {
    /// The fixed choices, then All Dates; Custom Dates… is added by the pull-downs.
    pub(super) const ALL: [Period; 6] = [Period::ThisMonth, Period::LastMonth, Period::Last3, Period::YearToDate, Period::Last12, Period::All];
    pub(super) fn label(self) -> String {
        match self {
            Period::ThisMonth => "This Month".into(),
            Period::LastMonth => "Last Month".into(),
            Period::Last3 => "Last 3 Months".into(),
            Period::YearToDate => "Year to Date".into(),
            Period::Last12 => "Last 12 Months".into(),
            Period::All => "All Dates".into(),
            Period::Custom { from, to } => format!("{} – {}", from.format("%-m/%-d/%y"), to.format("%-m/%-d/%y")),
        }
    }
    /// First and last day; All Dates runs from the first transaction to the latest.
    pub(super) fn range(self, ledger: &Ledger) -> (NaiveDate, NaiveDate) {
        let t = today();
        let m = first_of_month(t);
        match self {
            Period::ThisMonth => (m, last_of_month(t)),
            Period::LastMonth => (m - Months::new(1), m - chrono::Days::new(1)),
            Period::Last3 => (m - Months::new(2), last_of_month(t)),
            Period::YearToDate => (NaiveDate::from_ymd_opt(chrono::Datelike::year(&t), 1, 1).unwrap(), last_of_month(t)),
            Period::Last12 => (m - Months::new(11), last_of_month(t)),
            Period::All => ledger.date_span(),
            Period::Custom { from, to } => (from, to),
        }
    }
}

impl Period {
    /// month|last-month|3|ytd|12|all|custom:<YYYY-MM-DD>:<YYYY-MM-DD>, for check hooks.
    pub(super) fn parse(v: &str) -> Option<Period> {
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
        Some(match v.split(':').collect::<Vec<_>>().as_slice() {
            ["month"] => Period::ThisMonth,
            ["last-month"] => Period::LastMonth,
            ["3"] => Period::Last3,
            ["ytd"] => Period::YearToDate,
            ["12"] => Period::Last12,
            ["all"] => Period::All,
            ["custom", a, b] => Period::Custom { from: d(a)?, to: d(b)? },
            _ => return None,
        })
    }
}

/// A report date-range pull-down: the fixed choices, All Dates, and Custom
/// Dates… (which starts from the range shown and adds From/To calendars
/// beside it). True when the period changed.
pub(super) fn period_picker(ui: &mut egui::Ui, id: &str, period: &mut Period, ledger: &Ledger, width: f32) -> bool {
    let before = *period;
    let custom = matches!(period, Period::Custom { .. });
    let shown = if custom { CUSTOM_DATES.trim_end_matches('…').to_string() } else { period.label() };
    egui::ComboBox::from_id_salt(id).width(width).selected_text(shown).show_ui(ui, |ui| {
        for p in Period::ALL {
            let r = ui.selectable_label(*period == p, p.label());
            let r = if p == Period::All {
                let (a, b) = ledger.date_span();
                r.on_hover_text(format!("From the first transaction ({}) to the latest ({})", fmt_date(a), fmt_date(b)))
            } else {
                r
            };
            if r.clicked() {
                *period = p;
            }
        }
        ui.separator();
        if ui.selectable_label(custom, CUSTOM_DATES).clicked() && !custom {
            let (from, to) = period.range(ledger);
            *period = Period::Custom { from, to };
        }
    });
    if let Period::Custom { mut from, mut to } = *period
        && custom_range(ui, id, &mut from, &mut to)
    {
        *period = Period::Custom { from, to };
    }
    *period != before
}

/// A chart element picked with a click: a category's bar (Spending, Budget)
/// or one month's bar of a series (Income & Expense: 0 income, 1 expenses;
/// Net Worth: 0). Its transactions are listed under the chart.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum ChartPick {
    Category(String),
    Month { month: NaiveDate, series: usize },
}

/// A report's table: header row plus body rows, all as text.
pub(super) struct Table {
    pub(super) header: Vec<String>,
    pub(super) rows: Vec<Vec<String>>,
    /// Rows drawn in bold (parent categories and totals).
    pub(super) bold: Vec<usize>,
    /// Total rows: they stay where they are when the table is sorted.
    pub(super) fixed: Vec<usize>,
    /// What each row's transactions are, when clicking it opens them (None for totals).
    pub(super) links: Vec<Option<RowLink>>,
}

/// The transactions a Details row stands for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum RowLink {
    /// A category (its subcategories included) over the report's dates.
    Category(String),
    /// Every transaction in the month starting on this day.
    Month(NaiveDate),
}

/// What a cell holds, for sorting: amounts and percents as numbers, dates
/// and months in date order, names A–Z; blanks ("—") always last.
#[derive(PartialEq, PartialOrd)]
enum SortKey {
    Num(f64),
    Date(NaiveDate),
    Text(String),
    Blank,
}

impl SortKey {
    fn of(cell: &str) -> SortKey {
        let s = cell.trim();
        if s.is_empty() || s == "—" {
            return SortKey::Blank;
        }
        if let Ok(d) = NaiveDate::parse_from_str(s, "%m/%d/%Y") {
            return SortKey::Date(d);
        }
        if let Ok(d) = NaiveDate::parse_from_str(&format!("1 {s}"), "%d %B %Y") {
            return SortKey::Date(d);
        }
        let n: String = s.chars().filter(|c| !matches!(c, '$' | ',' | '%' | '+')).collect();
        match n.parse::<f64>() {
            Ok(v) => SortKey::Num(v),
            Err(_) => SortKey::Text(s.to_lowercase()),
        }
    }

    fn cmp(&self, other: &SortKey) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self, other) {
            (SortKey::Num(a), SortKey::Num(b)) => a.total_cmp(b),
            (SortKey::Text(a), SortKey::Text(b)) => a.cmp(b),
            _ => self.partial_cmp(other).unwrap_or(Ordering::Equal),
        }
    }
}

impl Table {
    fn new(header: &[&str]) -> Table {
        Table { header: header.iter().map(|s| s.to_string()).collect(), rows: Vec::new(), bold: Vec::new(), fixed: Vec::new(), links: Vec::new() }
    }
    fn push(&mut self, row: Vec<String>) {
        self.rows.push(row);
        self.links.push(None);
    }
    fn push_bold(&mut self, row: Vec<String>) {
        self.bold.push(self.rows.len());
        self.push(row);
    }
    /// Lets the last row added open its transactions.
    fn link_last(&mut self, link: RowLink) {
        if let Some(l) = self.links.last_mut() {
            *l = Some(link);
        }
    }
    /// A total: bold, and it keeps its place when the table is sorted.
    fn push_total(&mut self, row: Vec<String>) {
        self.fixed.push(self.rows.len());
        self.push_bold(row);
    }
    fn csv(&self) -> String {
        let esc = |s: &String| {
            if s.contains([',', '"']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.clone() }
        };
        std::iter::once(&self.header)
            .chain(self.rows.iter())
            .map(|r| r.iter().map(esc).collect::<Vec<_>>().join(","))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Which way a column sorts first: names A–Z and dates oldest first,
    /// amounts and percents largest first.
    pub(super) fn starts_descending(&self, col: usize) -> bool {
        self.rows
            .iter()
            .map(|r| r.get(col).map_or(SortKey::Blank, |c| SortKey::of(c)))
            .find(|k| *k != SortKey::Blank)
            .is_some_and(|k| matches!(k, SortKey::Num(_)))
    }

    /// The table sorted by one column. Subcategories stay under their
    /// category (sorted among themselves), and totals stay where they are:
    /// each stretch between totals is sorted on its own.
    pub(super) fn sorted(self, col: usize, desc: bool) -> Table {
        let level = |r: &Vec<String>| r.first().map_or(0, |c| (c.len() - c.trim_start().len()) / 6);
        let key = |r: &Vec<String>| r.get(col).map_or(SortKey::Blank, |c| SortKey::of(c));
        let n = self.rows.len();
        let mut order: Vec<usize> = Vec::with_capacity(n);
        // Sorts the rows `idx` (a run of siblings at `base` with their children under them).
        fn sort_run(idx: &[usize], rows: &[Vec<String>], base: usize, level: &dyn Fn(&Vec<String>) -> usize, key: &dyn Fn(&Vec<String>) -> SortKey, desc: bool, out: &mut Vec<usize>) {
            let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
            for &i in idx {
                if level(&rows[i]) <= base || groups.is_empty() {
                    groups.push((i, Vec::new()));
                } else {
                    groups.last_mut().unwrap().1.push(i);
                }
            }
            groups.sort_by(|a, b| {
                let (ka, kb) = (key(&rows[a.0]), key(&rows[b.0]));
                // Blanks last whichever way it's sorted.
                match (ka == SortKey::Blank, kb == SortKey::Blank) {
                    (true, false) => std::cmp::Ordering::Greater,
                    (false, true) => std::cmp::Ordering::Less,
                    _ => {
                        let o = ka.cmp(&kb);
                        if desc { o.reverse() } else { o }
                    }
                }
            });
            for (head, kids) in groups {
                out.push(head);
                if !kids.is_empty() {
                    sort_run(&kids, rows, base + 1, level, key, desc, out);
                }
            }
        }
        let mut run: Vec<usize> = Vec::new();
        for i in 0..=n {
            if i == n || self.fixed.contains(&i) {
                let base = run.iter().map(|&j| level(&self.rows[j])).min().unwrap_or(0);
                sort_run(&run, &self.rows, base, &level, &key, desc, &mut order);
                run.clear();
                if i < n {
                    order.push(i);
                }
            } else {
                run.push(i);
            }
        }
        let pos = |old: usize| order.iter().position(|&o| o == old).unwrap_or(old);
        Table {
            bold: self.bold.iter().map(|&b| pos(b)).collect(),
            fixed: self.fixed.iter().map(|&f| pos(f)).collect(),
            rows: order.iter().map(|&o| self.rows[o].clone()).collect(),
            links: order.iter().map(|&o| self.links.get(o).cloned().flatten()).collect(),
            header: self.header,
        }
    }

    /// Draws the table; its headings sort it and a linked row opens its
    /// transactions. Returns the heading clicked and the row clicked.
    fn show(&self, ui: &mut egui::Ui, id: &str, sort: Option<(usize, bool)>, picked: Option<&str>) -> (Option<usize>, Option<RowLink>) {
        let mut clicked = None;
        let mut opened = None;
        // The row under the pointer last frame, drawn highlighted.
        let hover_id = ui.make_persistent_id((id, "hover_row"));
        let hover_row: Option<usize> = ui.data(|d| d.get_temp(hover_id));
        let mut hovered_now = None;
        let grid = egui::Grid::new(id).num_columns(self.header.len()).spacing([32.0, 6.0]).striped(true);
        grid.min_col_width(90.0).show(ui, |ui| {
            for (j, h) in self.header.iter().enumerate() {
                let sorted = sort.filter(|s| s.0 == j);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let color = if sorted.is_some() { ACCENT } else { Color32::from_gray(70) };
                    let r = ui.add(egui::Label::new(RichText::new(h).strong().color(color)).sense(Sense::click()));
                    if let Some((_, desc)) = sorted {
                        let (cr, _) = ui.allocate_exact_size(egui::vec2(10.0, 14.0), Sense::hover());
                        super::home::chevron(ui.painter(), cr.center(), desc, ACCENT);
                    }
                    let tip = if sorted.is_some() {
                        format!("Sorted by {h}. Click to reverse; again for the report's own order")
                    } else {
                        format!("Sort by {h}")
                    };
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                        clicked = Some(j);
                    }
                });
            }
            ui.end_row();
            for (i, row) in self.rows.iter().enumerate() {
                let bold = self.bold.contains(&i);
                // The row behind the chart's picked bar reads in blue.
                let hit = picked.is_some_and(|p| row.first().is_some_and(|c| c.trim() == p));
                let link = self.links.get(i).cloned().flatten();
                let lit = link.is_some() && hover_row == Some(i);
                for (j, cell) in row.iter().enumerate() {
                    let mut text = RichText::new(cell);
                    if bold || hit {
                        text = text.strong();
                    }
                    if j > 0 && cell.starts_with('-') {
                        text = text.color(RED);
                    } else if hit || (lit && j == 0) {
                        text = text.color(ACCENT);
                    }
                    if lit && j == 0 {
                        text = text.underline();
                    }
                    let label = egui::Label::new(text).selectable(false);
                    if link.is_some() {
                        let r = ui.add(label.sense(Sense::click()));
                        if r.hovered() {
                            hovered_now = Some(i);
                        }
                        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Show these transactions");
                        if r.clicked() {
                            opened = link.clone();
                        }
                    } else {
                        ui.add(label);
                    }
                }
                ui.end_row();
            }
        });
        if hovered_now != hover_row {
            ui.data_mut(|d| match hovered_now {
                Some(i) => {
                    d.insert_temp(hover_id, i);
                }
                None => d.remove::<usize>(hover_id),
            });
            ui.ctx().request_repaint();
        }
        (clicked, opened)
    }
}

/// The Transactions list's usual height, and how small and tall it may be dragged.
pub(super) const LIST_H: f32 = 280.0;
pub(super) const LIST_MIN_H: f32 = 120.0;
pub(super) const LIST_MAX_H: f32 = 2000.0;

/// A strip along one edge of a list that resizes it: under the pointer a
/// floating grip shows and the cursor turns to an up-down arrow; dragging
/// changes `h` (`sign` 1 for the bottom edge, -1 for the top, which grows
/// the list as it's dragged up). A double-click puts the usual height back.
fn list_grip(ui: &mut egui::Ui, h: &mut f32, sign: f32) {
    let (strip, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 10.0), Sense::click_and_drag());
    let active = resp.hovered() || resp.dragged();
    let p = ui.painter();
    let y = strip.center().y;
    p.hline(strip.x_range(), y, Stroke::new(if active { 2.0 } else { 1.0 }, if active { ACCENT } else { Color32::from_gray(225) }));
    if active {
        // The grip floats where the pointer is along the edge.
        let x = resp.interact_pointer_pos().or(resp.hover_pos()).map_or(strip.center().x, |pt| pt.x).clamp(strip.left() + 24.0, strip.right() - 24.0);
        let pill = egui::Rect::from_center_size(egui::pos2(x, y), egui::vec2(40.0, 14.0));
        p.rect(pill, 7.0, Color32::WHITE, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
        for dy in [-3.0, 0.0, 3.0] {
            p.hline(pill.center().x - 9.0..=pill.center().x + 9.0, pill.center().y + dy, Stroke::new(1.2, ACCENT));
        }
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::ResizeVertical).on_hover_text("Drag to make the list taller or shorter; double-click for the usual height");
    if resp.dragged() {
        *h = (*h + sign * resp.drag_delta().y).clamp(LIST_MIN_H, LIST_MAX_H);
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if resp.double_clicked() {
        *h = LIST_H;
    }
}

pub(super) fn months_in(from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
    let mut v = Vec::new();
    let mut m = first_of_month(from);
    while m <= to {
        v.push(m);
        m = m + Months::new(1);
    }
    v
}

impl App {
    pub(super) fn reports(&mut self, ui: &mut egui::Ui) {
        match self.report_open {
            Some(key) => self.report_view(ui, key),
            None => self.report_library(ui),
        }
    }

    /// The table of a report as CSV text, for Export.
    pub(super) fn report_csv(&self, kind: ReportKind, period: Period) -> String {
        let (from, to) = period.range(&self.ledger);
        self.report_table(kind, from, to).csv()
    }

    /// A report's table, sorted as its Details headings were clicked (for the
    /// report that's open: on screen, Export and Print).
    pub(super) fn report_table(&self, kind: ReportKind, from: NaiveDate, to: NaiveDate) -> Table {
        let t = self.report_table_unsorted(kind, from, to);
        match self.report_sort {
            Some((key, col, desc)) if Some(key) == self.report_open && kind == self.report && col < t.header.len() => t.sorted(col, desc),
            _ => t,
        }
    }

    fn report_table_unsorted(&self, kind: ReportKind, from: NaiveDate, to: NaiveDate) -> Table {
        match kind {
            ReportKind::BudgetVsActual => self.budget_vs_actual(from, to),
            ReportKind::Spending => self.spending(from, to),
            ReportKind::IncomeExpense => self.income_expense(from, to),
            ReportKind::NetWorth => self.net_worth(from, to),
        }
    }

    fn report_view(&mut self, ui: &mut egui::Ui, key: library::ReportKey) {
        let Some(entry) = self.report_entry(key) else {
            self.report_open = None;
            return;
        };
        self.report = entry.kind;
        let mut back = false;
        ui.horizontal(|ui| {
            let link = egui::Label::new(semibold(format!("‹ {}", self.report_folder.title())).size(15.0).color(ACCENT)).sense(Sense::click());
            if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                back = true;
            }
        });
        let subtitle = if entry.description.is_empty() { entry.kind.blurb().to_string() } else { entry.description.clone() };
        page_title(ui, &entry.name, &subtitle, None);
        ui.add_space(10.0);
        let (from, to) = self.period.range(&self.ledger);
        let table = self.report_table(self.report, from, to);
        let mut copy = false;
        let mut edit = false;
        let mut print = false;
        let before = self.period;
        band(ui, |ui| ui.horizontal(|ui| {
            ui.label(RichText::new("Date range:").color(Color32::from_gray(60)));
            period_picker(ui, "period", &mut self.period, &self.ledger, 180.0);
            if !matches!(self.period, Period::Custom { .. }) {
                ui.label(RichText::new(format!("{} – {}", fmt_date(from), fmt_date(to))).color(MUTED));
            }
            right_or_after(ui, 260.0, |ui| {
                if tool_text_button(ui, Icon::Copy, "Export", true, false).on_hover_text("Copy the table to paste into a spreadsheet").clicked() {
                    copy = true;
                }
                if tool_text_button(ui, Icon::Print, "Print", true, false).on_hover_text("Print this report (⌘P)").clicked() {
                    print = true;
                }
                if matches!(key, library::ReportKey::Saved(_)) && tool_text_button(ui, Icon::Edit, "Edit", true, false).clicked() {
                    edit = true;
                }
            });
        }));
        if self.period != before {
            if let library::ReportKey::Saved(id) = key {
                if let Some(r) = self.ledger.reports.iter_mut().find(|r| r.id == id) {
                    r.period = self.period;
                    self.dirty = true;
                }
            }
        }
        if copy {
            ui.ctx().copy_text(table.csv());
            self.status = format!("Copied {}. Paste it into a spreadsheet.", entry.name);
        }
        if edit {
            self.edit_report(key);
        }
        if print {
            let (kind, period) = (self.report, self.period);
            self.print_report(&entry.name, &subtitle, kind, period);
        }
        if back {
            self.report_open = None;
        }
        ui.add_space(8.0);
        // The picked bar belongs to this report and these dates only.
        let pick = self.report_pick.clone().filter(|(k, p, _)| *k == key && *p == self.period).map(|(_, _, c)| c);
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        // CHECKEN_REPORT_SCROLL=<points> scrolls the report down (for checks of its lower panels).
        if let Some(y) = std::env::var("CHECKEN_REPORT_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
            area = area.vertical_scroll_offset(y);
        }
        area.show(ui, |ui| {
            let mut clicked_bar: Option<ChartPick> = None;
            panel(ui, entry.kind.title(), |ui| clicked_bar = self.report_chart(ui, from, to, pick.as_ref()));
            let just_picked = clicked_bar.is_some();
            if let Some(c) = clicked_bar {
                // Clicking the picked bar again lets it go.
                self.report_pick = if pick.as_ref() == Some(&c) { None } else { Some((key, self.period, c)) };
            }
            let pick = self.report_pick.clone().filter(|(k, p, _)| *k == key && *p == self.period).map(|(_, _, c)| c);
            if let Some(c) = &pick {
                ui.add_space(12.0);
                let r = ui.scope(|ui| self.picked_transactions(ui, c, from, to, &entry.name)).response.rect;
                // A long chart (Budget vs. Actual) would leave the list out of sight.
                if just_picked {
                    ui.scroll_to_rect(r, None);
                }
            }
            ui.add_space(12.0);
            let sort = self.report_sort.filter(|s| s.0 == key).map(|s| (s.1, s.2));
            let mut clicked = None;
            let mut opened = None;
            let row_name = pick.as_ref().map(|c| self.pick_row_name(c));
            panel(ui, "Details", |ui| {
                ui.label(RichText::new("Click a line to see its transactions.").size(12.5).color(MUTED));
                ui.add_space(2.0);
                (clicked, opened) = table.show(ui, "report_table", sort, row_name.as_deref());
            });
            if let Some(link) = opened {
                self.open_row_link(link, from, to, &entry.name);
            }
            // A heading sorts (names A–Z, amounts largest first), again reverses,
            // a third time goes back to the report's own order.
            if let Some(col) = clicked {
                let first = table.starts_descending(col);
                self.report_sort = match sort {
                    Some((c, d)) if c == col && d == first => Some((key, col, !first)),
                    Some((c, _)) if c == col => None,
                    _ => Some((key, col, first)),
                };
            }
        });
    }

    fn report_chart(&self, ui: &mut egui::Ui, from: NaiveDate, to: NaiveDate, pick: Option<&ChartPick>) -> Option<ChartPick> {
        let picked_cat = match pick {
            Some(ChartPick::Category(c)) => Some(c.as_str()),
            _ => None,
        };
        let picked_month = |months: &[NaiveDate]| match pick {
            Some(ChartPick::Month { month, series }) => months.iter().position(|m| m == month).map(|i| (i, *series)),
            _ => None,
        };
        match self.report {
            ReportKind::BudgetVsActual => {
                // One bar pair per top category, subcategories included.
                let actual = roll_up(&self.ledger.actuals(from, to));
                let rows: Vec<(String, f64, f64)> = self
                    .ledger
                    .categories
                    .iter()
                    .filter(|c| c.kind == CatKind::Expense && cat_depth(&c.name) == 0)
                    .map(|c| (c.name.clone(), self.ledger.budgeted_rolled(&c.name, from, to), actual.get(&c.name).copied().unwrap_or(0.0)))
                    .filter(|r| r.1 > 0.0 || r.2 > 0.0)
                    .collect();
                legend(ui, &[(Color32::from_gray(190), "Budget"), (GREEN, "Actual (within budget)"), (RED, "Actual (over budget)")]);
                paired_bars(ui, &rows, picked_cat).map(ChartPick::Category)
            }
            ReportKind::Spending => {
                let mut rows: Vec<(String, f64)> = top_totals(&self.ledger.actuals(from, to))
                    .into_iter()
                    .filter(|(c, v)| self.ledger.category_kind(c) != Some(CatKind::Income) && *v > 0.0)
                    .map(|(c, v)| (if c.is_empty() { "Uncategorized".into() } else { c }, v))
                    .collect();
                rows.sort_by(|a, b| b.1.total_cmp(&a.1));
                if rows.is_empty() {
                    ui.label(RichText::new("No spending in this period.").color(MUTED));
                }
                pick_hbars(ui, &rows, ACCENT, picked_cat).map(ChartPick::Category)
            }
            ReportKind::IncomeExpense => {
                let months = months_in(from, to);
                let (inc, exp): (Vec<f64>, Vec<f64>) = months.iter().map(|m| self.month_totals(*m)).unzip();
                let labels: Vec<String> = months.iter().map(|m| m.format("%b %y").to_string()).collect();
                legend(ui, &[(GREEN, "Income"), (RED, "Expenses")]);
                let names = ["Income", "Expenses"];
                column_chart(ui, &labels, &[(GREEN, inc), (RED, exp)], &names, picked_month(&months))
                    .map(|(i, series)| ChartPick::Month { month: months[i], series })
            }
            ReportKind::NetWorth => {
                let months = months_in(from, to);
                let vals: Vec<f64> = months.iter().map(|m| self.ledger.net_worth_at(Some(last_of_month(*m).min(today())))).collect();
                let labels: Vec<String> = months.iter().map(|m| m.format("%b %y").to_string()).collect();
                column_chart(ui, &labels, &[(ACCENT, vals)], &["Net worth"], picked_month(&months))
                    .map(|(i, series)| ChartPick::Month { month: months[i], series })
            }
        }
    }

    /// The Details row a picked bar stands for (its first cell).
    fn pick_row_name(&self, pick: &ChartPick) -> String {
        match pick {
            ChartPick::Category(c) => tree_label(c),
            ChartPick::Month { month, .. } if self.report == ReportKind::NetWorth => fmt_date(last_of_month(*month).min(today())),
            ChartPick::Month { month, .. } => month.format("%B %Y").to_string(),
        }
    }

    /// The transactions behind a picked bar, with the amount each adds to it
    /// (a split counts only its matching parts), newest first, plus a title and
    /// the dates they come from.
    pub(super) fn picked_lines(&self, pick: &ChartPick, from: NaiveDate, to: NaiveDate) -> (String, NaiveDate, NaiveDate, Vec<(&Transaction, f64)>) {
        let income = |c: &str| self.ledger.category_kind(c) == Some(CatKind::Income);
        let counted = |c: &str| !c.is_empty() && !is_transfer_category(c);
        let (title, a, b, keep): (String, NaiveDate, NaiveDate, Box<dyn Fn(&str) -> bool>) = match pick {
            ChartPick::Category(cat) => {
                let cat = cat.clone();
                (cat.clone(), from, to, Box::new(move |c: &str| counted(c) && !income(c) && cat_within(c, &cat)))
            }
            ChartPick::Month { month, series } => {
                let (a, b) = (*month, last_of_month(*month));
                let m = month.format("%B %Y");
                match (self.report, series) {
                    (ReportKind::NetWorth, _) => (format!("Changes in {m}"), a, b.min(today()), Box::new(|_: &str| true)),
                    (_, 0) => (format!("Income, {m}"), a, b, Box::new(move |c: &str| counted(c) && income(c))),
                    _ => (format!("Expenses, {m}"), a, b, Box::new(move |c: &str| counted(c) && !income(c))),
                }
            }
        };
        let mut lines: Vec<(&Transaction, f64)> = self
            .ledger
            .transactions
            .iter()
            .filter(|t| t.transfer.is_none() && t.date >= a && t.date <= b)
            .filter_map(|t| {
                let parts: Vec<f64> = t.parts().into_iter().filter(|(c, _)| keep(c)).map(|(_, v)| v).collect();
                (!parts.is_empty()).then(|| (t, parts.iter().sum()))
            })
            .collect();
        lines.sort_by(|x, y| y.0.date.cmp(&x.0.date).then(y.0.id.cmp(&x.0.id)));
        (title, a, b, lines)
    }

    /// The panel listing a picked bar's transactions, with Show in Register
    /// and a way to let the bar go.
    fn picked_transactions(&mut self, ui: &mut egui::Ui, pick: &ChartPick, from: NaiveDate, to: NaiveDate, report_name: &str) {
        let (title, a, b, lines) = self.picked_lines(pick, from, to);
        let total: f64 = lines.iter().map(|l| l.1).sum();
        let rows: Vec<(NaiveDate, String, String, String, f64)> = lines
            .iter()
            .map(|(t, v)| {
                let cat = if t.splits.is_empty() { t.category.clone() } else { "Split".into() };
                (t.date, t.payee.clone(), if cat.is_empty() { "Uncategorized".into() } else { cat }, self.ledger.account_name(t.account), *v)
            })
            .collect();
        let mut open = false;
        let mut clear = false;
        panel(ui, &format!("Transactions: {title}"), |ui| {
            ui.horizontal(|ui| {
                let n = rows.len();
                ui.label(RichText::new(format!("{} – {} · {n} {} · {}", fmt_date(a), fmt_date(b), if n == 1 { "transaction" } else { "transactions" }, signed_money(total))).color(MUTED));
                right_or_after(ui, 240.0, |ui| {
                    if ui.button("Clear").on_hover_text("Stop highlighting this bar").clicked() {
                        clear = true;
                    }
                    if ui.button("Show in Register").on_hover_text("Open these transactions in All Transactions").clicked() {
                        open = true;
                    }
                });
            });
            ui.add_space(4.0);
            if rows.is_empty() {
                ui.label(RichText::new("No transactions.").color(MUTED));
                return;
            }
            // Its height follows the grips on its top and bottom edges.
            let mut h = self.report_list_h;
            list_grip(ui, &mut h, -1.0);
            egui::ScrollArea::vertical().id_salt("picked_lines").max_height(h).min_scrolled_height(h).auto_shrink([false, true]).show(ui, |ui| {
                egui::Grid::new("picked_grid").num_columns(5).spacing([28.0, 6.0]).striped(true).min_col_width(80.0).show(ui, |ui| {
                    for h in ["Date", "Payee", "Category", "Account", "Amount"] {
                        ui.label(RichText::new(h).strong().color(Color32::from_gray(70)));
                    }
                    ui.end_row();
                    for (d, payee, cat, acct, v) in &rows {
                        ui.label(fmt_date(*d));
                        ui.label(payee);
                        ui.label(cat);
                        ui.label(acct);
                        let text = RichText::new(signed_money(*v));
                        ui.label(if *v < 0.0 { text.color(RED) } else { text.color(GREEN) });
                        ui.end_row();
                    }
                });
            });
            list_grip(ui, &mut h, 1.0);
            self.report_list_h = h;
        });
        if clear {
            self.report_pick = None;
        }
        if open {
            let (cat, tab) = match pick {
                ChartPick::Category(c) => (Some(c.clone()), register::RegTab::Transactions),
                ChartPick::Month { .. } if self.report == ReportKind::NetWorth => (None, register::RegTab::Transactions),
                ChartPick::Month { series: 0, .. } => (None, register::RegTab::Income),
                ChartPick::Month { .. } => (None, register::RegTab::Spending),
            };
            self.drill_down(register::DateFilter::Custom(a, b), cat, None);
            self.reg_tab = tab;
            // "‹ Back to <report>" over the register returns here.
            self.back_report = Some(report_name.to_string());
        }
    }

    /// For the CHECKEN_REPORT_DRILL check hook: a Details line of the open
    /// report (a category, or a month as YYYY-MM) as if clicked.
    pub(super) fn drill_report_line(&mut self, key: library::ReportKey, v: &str) {
        let Some(entry) = self.report_entry(key) else { return };
        self.report = entry.kind;
        let (from, to) = self.period.range(&self.ledger);
        let link = match NaiveDate::parse_from_str(&format!("{v}-01"), "%Y-%m-%d") {
            Ok(m) => RowLink::Month(m),
            Err(_) => RowLink::Category(v.to_string()),
        };
        self.open_row_link(link, from, to, &entry.name);
    }

    /// A Details line clicked: its transactions in All Transactions, with a
    /// link back to the report.
    fn open_row_link(&mut self, link: RowLink, from: NaiveDate, to: NaiveDate, report_name: &str) {
        match link {
            RowLink::Category(c) => self.drill_down(register::DateFilter::Custom(from, to), Some(c), None),
            RowLink::Month(m) => {
                let (a, b) = (m.max(from), last_of_month(m).min(to));
                self.drill_down(register::DateFilter::Custom(a, b), None, None);
            }
        }
        self.reg_tab = register::RegTab::Transactions;
        self.back_report = Some(report_name.to_string());
    }

    fn month_totals(&self, m: NaiveDate) -> (f64, f64) {
        let a = self.ledger.actuals(m, last_of_month(m));
        let inc = a.iter().filter(|(c, _)| self.ledger.category_kind(c) == Some(CatKind::Income)).map(|(_, v)| v).sum();
        let exp = a.iter().filter(|(c, _)| self.ledger.category_kind(c) != Some(CatKind::Income)).map(|(_, v)| v).sum();
        (inc, exp)
    }

    /// Budget vs actual in category tree order: each category's figures
    /// include its subcategories, which are listed indented under it.
    fn budget_vs_actual(&self, from: NaiveDate, to: NaiveDate) -> Table {
        let actual = roll_up(&self.ledger.actuals(from, to));
        let mut t = Table::new(&["Category", "Budget", "Actual", "Difference", "% used"]);
        for (kind, title) in [(CatKind::Income, "Total income"), (CatKind::Expense, "Total expenses")] {
            let (mut tb, mut ta) = (0.0, 0.0);
            for c in self.ledger.categories.iter().filter(|c| c.kind == kind) {
                let b = self.ledger.budgeted_rolled(&c.name, from, to);
                let a = actual.get(&c.name).copied().unwrap_or(0.0);
                if b == 0.0 && a == 0.0 {
                    continue;
                }
                if cat_depth(&c.name) == 0 {
                    tb += b;
                    ta += a;
                }
                let row = vec![tree_label(&c.name), money(b), money(a), money(b - a), pct(a, b)];
                if self.ledger.has_subcategories(&c.name) {
                    t.push_bold(row);
                } else {
                    t.push(row);
                }
                t.link_last(RowLink::Category(c.name.clone()));
            }
            t.push_total(vec![title.into(), money(tb), money(ta), money(tb - ta), pct(ta, tb)]);
        }
        t
    }

    /// Spending by category: top categories largest first, each followed by
    /// its subcategories (largest first), indented.
    fn spending(&self, from: NaiveDate, to: NaiveDate) -> Table {
        let own = self.ledger.actuals(from, to);
        let rolled = roll_up(&own);
        let is_spend = |c: &str| self.ledger.category_kind(c) != Some(CatKind::Income);
        let total: f64 = own.iter().filter(|(c, _)| is_spend(c)).map(|(_, v)| v).sum();
        let months = months_in(from, to).len().max(1) as f64;
        let mut t = Table::new(&["Category", "Spent", "Share", "Per month"]);
        // Children of a category (or the top level for ""), largest first.
        let children = |parent: Option<&str>| -> Vec<(String, f64)> {
            let mut v: Vec<(String, f64)> = rolled
                .iter()
                .filter(|(c, _)| is_spend(c) && (if c.is_empty() { parent.is_none() } else { cat_parent(c) == parent }))
                .map(|(c, v)| (c.clone(), *v))
                .collect();
            v.sort_by(|a, b| b.1.total_cmp(&a.1));
            v
        };
        fn walk(t: &mut Table, children: &dyn Fn(Option<&str>) -> Vec<(String, f64)>, parent: Option<&str>, total: f64, months: f64) {
            for (c, v) in children(parent) {
                let name = if c.is_empty() { "Uncategorized".to_string() } else { tree_label(&c) };
                let row = vec![name, money(v), pct(v, total), money(v / months)];
                let kids = if c.is_empty() { Vec::new() } else { children(Some(&c)) };
                let link = RowLink::Category(if c.is_empty() { "Uncategorized".into() } else { c.clone() });
                if kids.is_empty() {
                    t.push(row);
                    t.link_last(link);
                } else {
                    t.push_bold(row);
                    t.link_last(link);
                    walk(t, children, Some(&c), total, months);
                }
            }
        }
        walk(&mut t, &children, None, total, months);
        t.push_total(vec!["Total".into(), money(total), "100%".into(), money(total / months)]);
        t
    }

    fn income_expense(&self, from: NaiveDate, to: NaiveDate) -> Table {
        let mut t = Table::new(&["Month", "Income", "Expenses", "Net", "Saved"]);
        let (mut ti, mut te) = (0.0, 0.0);
        for m in months_in(from, to) {
            let (i, e) = self.month_totals(m);
            ti += i;
            te += e;
            t.push(vec![m.format("%B %Y").to_string(), money(i), money(e), money(i - e), pct(i - e, i)]);
            t.link_last(RowLink::Month(m));
        }
        t.push_total(vec!["Total".into(), money(ti), money(te), money(ti - te), pct(ti - te, ti)]);
        t
    }

    fn net_worth(&self, from: NaiveDate, to: NaiveDate) -> Table {
        let mut t = Table::new(&["Month end", "Assets", "Debts", "Net worth", "Change"]);
        let mut prev: Option<f64> = None;
        for m in months_in(from, to) {
            let d = last_of_month(m).min(today());
            let (mut assets, mut debts) = (0.0, 0.0);
            for a in &self.ledger.accounts {
                let b = self.ledger.balance_at(a.id, Some(d));
                if b >= 0.0 { assets += b } else { debts += b }
            }
            let nw = assets + debts;
            let change = prev.map(|p| signed_money(nw - p)).unwrap_or_default();
            t.push(vec![fmt_date(d), money(assets), money(debts), money(nw), change]);
            t.link_last(RowLink::Month(m));
            prev = Some(nw);
        }
        t
    }
}

/// Amounts added up by top category ("Food & Dining" includes Groceries...).
pub(super) fn top_totals(own: &std::collections::BTreeMap<String, f64>) -> std::collections::BTreeMap<String, f64> {
    let mut out = std::collections::BTreeMap::new();
    for (c, v) in own {
        *out.entry(cat_top(c).to_string()).or_insert(0.0) += v;
    }
    out
}

fn pct(a: f64, b: f64) -> String {
    if b.abs() < 0.005 { "—".into() } else { format!("{:.0}%", a / b * 100.0) }
}

fn legend(ui: &mut egui::Ui, items: &[(Color32, &str)]) {
    ui.horizontal(|ui| {
        for (c, label) in items {
            let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), Sense::hover());
            ui.painter().rect_filled(r, 2.0, *c);
            ui.label(RichText::new(*label).small().color(MUTED));
            ui.add_space(8.0);
        }
    });
    ui.add_space(4.0);
}

/// How a bar is drawn when one may be picked: the picked one (and the one
/// under the pointer) in full colour, the rest faded while one is picked.
fn bar_tint(c: Color32, picked: bool, any_picked: bool, hovered: bool) -> Color32 {
    if hovered && !picked {
        c.gamma_multiply(if any_picked { 0.7 } else { 0.8 })
    } else if any_picked && !picked {
        c.gamma_multiply(0.3)
    } else {
        c
    }
}

/// Horizontal bars per category, largest first; a click picks one.
fn pick_hbars(ui: &mut egui::Ui, rows: &[(String, f64)], color: Color32, chosen: Option<&str>) -> Option<String> {
    let max = rows.iter().map(|r| r.1.abs()).fold(0.0, f64::max).max(1.0);
    let label_w = 150.0;
    let value_w = 96.0;
    let mut clicked = None;
    for (label, v) in rows {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), Sense::click());
        let picked = chosen == Some(label.as_str());
        let p = ui.painter();
        if picked {
            p.rect_filled(rect.expand2(egui::vec2(6.0, 0.0)), 4.0, Color32::from_rgb(0xe8, 0xf0, 0xfc));
        }
        let ink = if chosen.is_some() && !picked { Color32::from_gray(130) } else { Color32::from_gray(30) };
        let font = if picked { semibold_font(14.0) } else { FontId::proportional(14.0) };
        p.text(egui::pos2(rect.left(), rect.center().y), Align2::LEFT_CENTER, label, font.clone(), ink);
        let bar_room = (rect.width() - label_w - value_w - 8.0).max(20.0);
        let w = (v.abs() / max) as f32 * bar_room;
        let bar = egui::Rect::from_min_size(egui::pos2(rect.left() + label_w, rect.center().y - 7.0), egui::vec2(w.max(2.0), 14.0));
        p.rect_filled(bar, 3.0, bar_tint(color, picked, chosen.is_some(), resp.hovered()));
        p.text(egui::pos2(rect.right(), rect.center().y), Align2::RIGHT_CENTER, money(*v), font, ink);
        let tip = if picked { "Click again to stop highlighting" } else { "Click to see these transactions" };
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{label}: {}\n{tip}", money(*v))).clicked() {
            clicked = Some(label.clone());
        }
    }
    clicked
}

/// Budget (grey) and actual (green / red) bars side by side per category; a
/// click picks a category.
fn paired_bars(ui: &mut egui::Ui, rows: &[(String, f64, f64)], chosen: Option<&str>) -> Option<String> {
    let max = rows.iter().map(|r| r.1.max(r.2)).fold(1.0, f64::max);
    let label_w = 150.0;
    let value_w = 190.0;
    let mut clicked = None;
    for (name, b, a) in rows {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), Sense::click());
        let picked = chosen == Some(name.as_str());
        let hovered = resp.hovered();
        let p = ui.painter();
        if picked {
            p.rect_filled(rect.expand2(egui::vec2(6.0, 0.0)), 4.0, Color32::from_rgb(0xe8, 0xf0, 0xfc));
        }
        let ink = if chosen.is_some() && !picked { Color32::from_gray(130) } else { Color32::from_gray(40) };
        let font = if picked { semibold_font(13.5) } else { FontId::proportional(13.5) };
        p.text(egui::pos2(rect.left(), rect.center().y), Align2::LEFT_CENTER, name, font, ink);
        let room = (rect.width() - label_w - value_w).max(40.0);
        let x0 = rect.left() + label_w;
        let wb = (*b / max) as f32 * room;
        let wa = (*a / max) as f32 * room;
        let any = chosen.is_some();
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(x0, rect.top() + 3.0), egui::vec2(wb.max(1.0), 11.0)), 2.0, bar_tint(Color32::from_gray(190), picked, any, hovered));
        let col = if *a > *b + 0.004 { RED } else { GREEN };
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(x0, rect.top() + 16.0), egui::vec2(wa.max(1.0), 11.0)), 2.0, bar_tint(col, picked, any, hovered));
        p.text(
            egui::pos2(rect.right(), rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{} of {}", money(*a), money(*b)),
            FontId::proportional(13.0),
            if any && !picked { Color32::from_gray(130) } else { Color32::from_gray(50) },
        );
        let tip = if picked { "Click again to stop highlighting" } else { "Click to see these transactions" };
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{name}\nBudget {}\nActual {}\n{tip}", money(*b), money(*a)))
            .clicked()
        {
            clicked = Some(name.clone());
        }
    }
    clicked
}

/// Vertical columns per label, one bar per series, with a zero line. A click
/// on (or above or below) a bar picks it: (label index, series index).
fn column_chart(ui: &mut egui::Ui, labels: &[String], series: &[(Color32, Vec<f64>)], names: &[&str], chosen: Option<(usize, usize)>) -> Option<(usize, usize)> {
    let height = 230.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::click());
    let p = ui.painter();
    let vals = series.iter().flat_map(|s| s.1.iter().copied());
    let (lo, hi) = vals.fold((0.0f64, 0.0f64), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let span = (hi - lo).max(1.0);
    let plot = egui::Rect::from_min_max(egui::pos2(rect.left() + 80.0, rect.top() + 8.0), egui::pos2(rect.right() - 8.0, rect.bottom() - 24.0));
    let y_of = |v: f64| plot.bottom() - ((v - lo) / span) as f32 * plot.height();
    for k in 0..=4 {
        let v = lo + span * k as f64 / 4.0;
        let y = y_of(v);
        p.line_segment([egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)], Stroke::new(1.0, Color32::from_gray(235)));
        p.text(egui::pos2(plot.left() - 6.0, y), Align2::RIGHT_CENTER, money(v.round()), FontId::proportional(11.0), MUTED);
    }
    let zero = y_of(0.0);
    p.line_segment([egui::pos2(plot.left(), zero), egui::pos2(plot.right(), zero)], Stroke::new(1.0, Color32::from_gray(150)));
    let n = labels.len().max(1) as f32;
    let slot = plot.width() / n;
    let group_w = (slot * 0.7).min(90.0);
    let bar_w = group_w / series.len().max(1) as f32;
    let pointer = resp.hover_pos();
    let mut hovered: Option<(usize, usize, f64)> = None;
    for (i, label) in labels.iter().enumerate() {
        let cx = plot.left() + slot * (i as f32 + 0.5);
        let x0 = cx - group_w / 2.0;
        let in_month = chosen.is_some_and(|c| c.0 == i);
        if in_month {
            p.rect_filled(egui::Rect::from_min_max(egui::pos2(cx - slot / 2.0 + 2.0, plot.top()), egui::pos2(cx + slot / 2.0 - 2.0, plot.bottom())), 4.0, Color32::from_rgb(0xe8, 0xf0, 0xfc));
        }
        for (s, (col, vals)) in series.iter().enumerate() {
            let v = vals.get(i).copied().unwrap_or(0.0);
            let (y1, y2) = (y_of(v), zero);
            let r = egui::Rect::from_min_max(
                egui::pos2(x0 + bar_w * s as f32 + 1.0, y1.min(y2)),
                egui::pos2(x0 + bar_w * (s as f32 + 1.0) - 1.0, y1.max(y2)),
            );
            // The whole column above and below the bar counts, so small bars are easy to hit.
            let hit = egui::Rect::from_x_y_ranges(r.x_range(), plot.y_range());
            let over = pointer.is_some_and(|pos| hit.contains(pos));
            if over {
                hovered = Some((i, s, v));
            }
            let picked = chosen == Some((i, s));
            p.rect_filled(r, 2.0, bar_tint(*col, picked, chosen.is_some(), over));
            if picked {
                p.rect_stroke(r.expand(1.5), 3.0, Stroke::new(2.0, NAVY), egui::StrokeKind::Outside);
            }
        }
        let ink = if in_month { NAVY } else { Color32::from_gray(60) };
        p.text(egui::pos2(cx, plot.bottom() + 6.0), Align2::CENTER_TOP, label, FontId::proportional(11.5), ink);
    }
    let mut clicked = None;
    if let Some((i, s, v)) = hovered {
        let name = names.get(s).copied().unwrap_or("");
        let tip = if chosen == Some((i, s)) { "Click again to stop highlighting" } else { "Click to see these transactions" };
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{} {name}: {}\n{tip}", labels[i], money(v)));
        if resp.clicked() {
            clicked = Some((i, s));
        }
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    /// Sorting keeps subcategories under their category and totals in place.
    #[test]
    fn sorting_keeps_the_tree_and_the_totals() {
        let mut t = Table::new(&["Category", "Budget", "% used"]);
        t.push(s(&["Salary", "$3,000.00", "100%"]));
        t.push_total(s(&["Total income", "$3,000.00", "100%"]));
        t.push_bold(s(&["Auto", "$300.00", "50%"]));
        t.push(s(&["      Fuel", "$100.00", "90%"]));
        t.push(s(&["      Insurance", "$200.00", "—"]));
        t.push(s(&["Rent", "$1,450.00", "100%"]));
        t.push(s(&["Dining", "$80.00", "120%"]));
        t.push_total(s(&["Total expenses", "$2,030.00", "75%"]));

        let by_budget = Table { header: t.header.clone(), rows: t.rows.clone(), bold: t.bold.clone(), fixed: t.fixed.clone(), links: t.links.clone() }.sorted(1, true);
        let names: Vec<&str> = by_budget.rows.iter().map(|r| r[0].trim()).collect();
        assert_eq!(names, ["Salary", "Total income", "Rent", "Auto", "Insurance", "Fuel", "Dining", "Total expenses"]);
        assert_eq!(by_budget.bold, [1, 3, 7], "Auto and the totals stay bold where they went");

        // Blanks ("—") go last either way.
        let by_used = Table { header: t.header.clone(), rows: t.rows.clone(), bold: t.bold.clone(), fixed: t.fixed.clone(), links: t.links.clone() }.sorted(2, false);
        let names: Vec<&str> = by_used.rows.iter().map(|r| r[0].trim()).collect();
        assert_eq!(names, ["Salary", "Total income", "Auto", "Fuel", "Insurance", "Rent", "Dining", "Total expenses"]);

        assert!(t.starts_descending(1));
        assert!(!t.starts_descending(0));
        let months = SortKey::of("December 2026").cmp(&SortKey::of("January 2027"));
        assert_eq!(months, std::cmp::Ordering::Less);
    }
}

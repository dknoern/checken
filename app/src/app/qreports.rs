//! Quicken's three kinds of report: Transaction (every transaction, grouped by
//! category, payee, account or time), Summary (totals per category or payee,
//! in columns over time or by account or payee) and Comparison (totals for two
//! periods side by side). Each is made from a Create a Report window, can be
//! narrowed in Customize (date range, accounts, categories, payees), and
//! shows as a Quicken-style grid whose lines open their transactions.

use super::library::{Entry, ReportKey};
use super::reports::{RowLink, Table};
use super::*;
use chrono::{Datelike, Days, Months};
use egui::StrokeKind;

/// The Categories tab's line for money moved between accounts (linked
/// transfers and transfer categories that aren't in the category list).
pub(super) const TRANSFERS_KEY: &str = "\u{1}transfers";

/// What a section line (Inflows, Outflows) is called for folding, after this mark.
pub(super) const SECTION: &str = "\u{2}";

impl ReportKind {
    /// The three report types Quicken creates, in its Create a Report order.
    pub(super) const QUICKEN: [ReportKind; 3] = [ReportKind::Transaction, ReportKind::Summary, ReportKind::Comparison];

    /// The type's name as the Type pull-down shows it.
    pub(super) fn type_name(self) -> &'static str {
        match self {
            ReportKind::Transaction => "Transaction",
            ReportKind::Summary => "Summary",
            ReportKind::Comparison => "Comparison",
        }
    }

    /// What Create a Report says each type is for (Quicken's words, without tags).
    pub(super) fn chooser_text(self) -> &'static str {
        match self {
            ReportKind::Transaction => "View transaction details by category, payee, account, or date.",
            ReportKind::Summary => "Summarize categories or payees over a specified interval of time, or by payees or accounts.",
            ReportKind::Comparison => "Compare categories or payees for two different periods.",
        }
    }

    /// The badge letter and colour: T blue, S green, C purple.
    fn badge(self) -> (&'static str, Color32) {
        match self {
            ReportKind::Transaction => ("T", Color32::from_rgb(0x4a, 0x6c, 0xf0)),
            ReportKind::Summary => ("S", Color32::from_rgb(0x5a, 0xa8, 0x46)),
            ReportKind::Comparison => ("C", Color32::from_rgb(0x8a, 0x52, 0xe6)),
        }
    }

    /// The rows each type offers.
    pub(super) fn rows(self) -> &'static [ReportRow] {
        match self {
            ReportKind::Transaction => &[ReportRow::Category, ReportRow::Payee, ReportRow::Account, ReportRow::Time],
            _ => &[ReportRow::Category, ReportRow::Payee],
        }
    }
}

/// Draws a report type's rounded badge with its letter.
pub(super) fn type_badge(p: &egui::Painter, center: egui::Pos2, size: f32, kind: ReportKind) {
    let (letter, color) = kind.badge();
    let r = egui::Rect::from_center_size(center, egui::vec2(size, size));
    p.rect_filled(r, size * 0.22, color);
    // The lighter grid Quicken's badges have.
    let faint = Color32::from_white_alpha(40);
    p.hline(r.x_range(), r.center().y, Stroke::new(1.0, faint));
    p.vline(r.center().x, r.y_range(), Stroke::new(1.0, faint));
    p.text(r.center(), Align2::CENTER_CENTER, letter, semibold_font(size * 0.68), Color32::WHITE);
}

impl ReportRow {
    pub(super) fn label(self) -> &'static str {
        match self {
            ReportRow::Category => "Category",
            ReportRow::Payee => "Payee",
            ReportRow::Account => "Account",
            ReportRow::Time => "Time",
        }
    }
}

impl ReportColumn {
    pub(super) const ALL: [ReportColumn; 3] = [ReportColumn::Time, ReportColumn::Account, ReportColumn::Payee];
    pub(super) fn label(self) -> &'static str {
        match self {
            ReportColumn::Time => "Time",
            ReportColumn::Account => "Account",
            ReportColumn::Payee => "Payee",
        }
    }
}

impl Interval {
    pub(super) const ALL: [Interval; 8] =
        [Interval::None, Interval::Week, Interval::TwoWeeks, Interval::HalfMonth, Interval::Month, Interval::Quarter, Interval::HalfYear, Interval::Year];
    pub(super) fn label(self) -> &'static str {
        match self {
            Interval::None => "None",
            Interval::Week => "Week",
            Interval::TwoWeeks => "Two Weeks",
            Interval::HalfMonth => "Half Month",
            Interval::Month => "Month",
            Interval::Quarter => "Quarter",
            Interval::HalfYear => "Half Year",
            Interval::Year => "Year",
        }
    }
}

impl CompareTo {
    pub(super) const ALL: [CompareTo; 2] = [CompareTo::PriorYearPeriod, CompareTo::PriorPeriod];
    pub(super) fn label(self) -> &'static str {
        match self {
            CompareTo::PriorYearPeriod => "Prior Year Period",
            CompareTo::PriorPeriod => "Prior Period",
        }
    }
    /// The earlier dates set beside `from`–`to`.
    pub(super) fn range(self, from: NaiveDate, to: NaiveDate) -> (NaiveDate, NaiveDate) {
        match self {
            CompareTo::PriorYearPeriod => (from - Months::new(12), to - Months::new(12)),
            CompareTo::PriorPeriod => {
                let days = (to - from).num_days().max(0) as u64 + 1;
                (from - Days::new(days), from - Days::new(1))
            }
        }
    }
}

/// A Transaction, Summary or Comparison report's dates: as other reports, but
/// "to date" ranges stop today, as Quicken's do.
pub(super) fn report_range(period: Period, ledger: &Ledger) -> (NaiveDate, NaiveDate) {
    let (from, to) = period.range(ledger);
    match period {
        Period::YearToDate | Period::ThisMonth | Period::ThisYear | Period::Last3 | Period::Last12 => (from, to.min(today()).max(from)),
        _ => (from, to),
    }
}

fn d4(d: NaiveDate) -> String {
    d.format("%-m/%-d/%Y").to_string()
}

fn md(d: NaiveDate) -> String {
    d.format("%-m/%-d").to_string()
}

/// "1/1–12/11" within one year, "11/15/25–1/14/26" across two.
fn span_label(a: NaiveDate, b: NaiveDate) -> String {
    if a.year() == b.year() { format!("{}–{}", md(a), md(b)) } else { format!("{}–{}", a.format("%-m/%-d/%y"), b.format("%-m/%-d/%y")) }
}

fn year_label(a: NaiveDate, b: NaiveDate) -> String {
    if a.year() == b.year() { a.year().to_string() } else { format!("{}–{}", a.year(), b.year()) }
}

/// The report's date range cut into intervals: each with its first and last
/// day and a two-line heading ("2026\nJanuary").
pub(super) fn interval_spans(from: NaiveDate, to: NaiveDate, iv: Interval) -> Vec<(NaiveDate, NaiveDate, String)> {
    let mut v = Vec::new();
    let mut a = from;
    while a <= to && v.len() < 3000 {
        let ymd = |y: i32, m: u32, d: u32| NaiveDate::from_ymd_opt(y, m, d).unwrap_or(a);
        let end = match iv {
            Interval::None => to,
            Interval::Week => a + Days::new(6),
            Interval::TwoWeeks => a + Days::new(13),
            Interval::HalfMonth => {
                if a.day() <= 15 {
                    ymd(a.year(), a.month(), 15)
                } else {
                    last_of_month(a)
                }
            }
            Interval::Month => last_of_month(a),
            Interval::Quarter => ymd(a.year(), a.month0() / 3 * 3 + 1, 1) + Months::new(3) - Days::new(1),
            Interval::HalfYear => ymd(a.year(), if a.month() <= 6 { 1 } else { 7 }, 1) + Months::new(6) - Days::new(1),
            Interval::Year => ymd(a.year(), 12, 31),
        }
        .min(to);
        let label = match iv {
            Interval::None | Interval::Week | Interval::TwoWeeks | Interval::HalfMonth => format!("{}\n{}", year_label(a, end), span_label(a, end)),
            Interval::Month => format!("{}\n{}", a.year(), a.format("%B")),
            Interval::Quarter => format!("{}\nQ{}", a.year(), a.month0() / 3 + 1),
            Interval::HalfYear => format!("{}\n{}", a.year(), if a.month() <= 6 { "H1" } else { "H2" }),
            Interval::Year => a.year().to_string(),
        };
        v.push((a, end, label));
        a = end + Days::new(1);
    }
    v
}

/// One line a report counts: a transaction, a split's part, or one side of a
/// transfer.
#[derive(Clone)]
pub(super) struct Line {
    pub id: u64,
    pub date: NaiveDate,
    pub account: u32,
    pub payee: String,
    /// Full category name; "" is Uncategorized; "[Account]" a linked transfer.
    pub cat: String,
    pub memo: String,
    pub amount: f64,
}

fn payee_label(p: &str) -> String {
    if p.trim().is_empty() { "(No Payee)".into() } else { p.trim().to_string() }
}

fn cat_label(c: &str) -> String {
    if c.is_empty() { "Uncategorized".into() } else { c.replace(':', ": ") }
}

/// A Comparison's change as a percent of the earlier amount, one decimal.
fn change_pct(diff: f64, before: f64) -> String {
    if before.abs() < 0.005 {
        return "—".into();
    }
    let s = num((diff / before.abs() * 1000.0).round() / 10.0);
    format!("{}%", &s[..s.len() - 1])
}

/// What a Summary or Comparison counts in one row: a number per value column.
type Vals = Vec<f64>;

fn add_into(acc: &mut Vals, v: &[f64]) {
    for (a, b) in acc.iter_mut().zip(v) {
        *a += b;
    }
}

/// What the category tree needs to lay out its rows.
struct TreeCtx<'a> {
    ledger: &'a Ledger,
    kids: &'a BTreeMap<Option<String>, Vec<String>>,
    rolled: &'a BTreeMap<String, Vals>,
    own: &'a BTreeMap<String, Vals>,
    n: usize,
    render: &'a dyn Fn(&[f64]) -> Vec<String>,
    cell_link: &'a dyn Fn(usize, &RowLink) -> Option<RowLink>,
    /// The open report's folds; None shows every line open (Export, a report not open).
    folds: Option<&'a BTreeSet<String>>,
}

impl TreeCtx<'_> {
    /// Whether a line with a caret is open: sections start open, categories
    /// with subcategories folded, each click turns it the other way.
    fn is_open(&self, key: &str, starts_open: bool) -> bool {
        self.folds.is_none_or(|f| starts_open != f.contains(key))
    }
}

/// Adds a row of figures, with its link and its cells' links.
fn push_vals(t: &mut Table, ctx: &TreeCtx, label: String, vals: &[f64], link: Option<RowLink>, bold: bool) {
    let mut row = vec![label];
    row.extend((ctx.render)(vals));
    if bold {
        t.push_bold_row(row);
    } else {
        t.push_row(row);
    }
    if let Some(l) = link {
        for j in 0..ctx.n {
            if let Some(cl) = (ctx.cell_link)(j, &l) {
                t.link_cell(j + 1, cl);
            }
        }
        t.link(l);
    }
}

impl App {
    /// The lines a report counts between two dates, after what Customize left
    /// out. `cash_flow` (Summary, Comparison) drops transfers between two
    /// accounts the report includes, which only move money around; a
    /// Transaction report lists both sides.
    pub(super) fn report_lines(&self, o: &ReportOpts, from: NaiveDate, to: NaiveDate, cash_flow: bool) -> Vec<Line> {
        let mut out = Vec::new();
        let known: std::collections::HashSet<&str> = self.ledger.categories.iter().map(|c| c.name.as_str()).collect();
        let skip_cat = |c: &str| {
            let key = if c.is_empty() || known.contains(c) || !is_transfer_category(c) { c } else { TRANSFERS_KEY };
            o.skip_categories.contains(key)
        };
        for t in self.ledger.transactions.iter().filter(|t| t.date >= from && t.date <= to) {
            if o.skip_payees.contains(t.payee.trim()) {
                continue;
            }
            if let Some(other) = t.transfer {
                if o.skip_categories.contains(TRANSFERS_KEY) {
                    continue;
                }
                for (acct, amount, peer) in [(t.account, t.amount, other), (other, -t.amount, t.account)] {
                    if o.skip_accounts.contains(&acct) || (cash_flow && !o.skip_accounts.contains(&peer)) {
                        continue;
                    }
                    let cat = format!("[{}]", self.ledger.account_name(peer));
                    out.push(Line { id: t.id, date: t.date, account: acct, payee: t.payee.clone(), cat, memo: t.memo.clone(), amount });
                }
                continue;
            }
            if o.skip_accounts.contains(&t.account) {
                continue;
            }
            if t.splits.is_empty() {
                if !skip_cat(&t.category) {
                    out.push(Line { id: t.id, date: t.date, account: t.account, payee: t.payee.clone(), cat: t.category.clone(), memo: t.memo.clone(), amount: t.amount });
                }
            } else {
                for s in t.splits.iter().filter(|s| !skip_cat(&s.category)) {
                    let memo = if s.memo.is_empty() { t.memo.clone() } else { s.memo.clone() };
                    out.push(Line { id: t.id, date: t.date, account: t.account, payee: t.payee.clone(), cat: s.category.clone(), memo, amount: s.amount });
                }
            }
        }
        out
    }

    /// Where a category line opens: the category's transactions (none for a
    /// transfer that isn't a category of its own).
    fn cat_link(&self, c: &str) -> Option<RowLink> {
        category_link(&self.ledger, c)
    }
}

/// Where a category line opens (see App::cat_link).
fn category_link(ledger: &Ledger, c: &str) -> Option<RowLink> {
    if c.is_empty() {
        Some(RowLink::Category("Uncategorized".into()))
    } else if is_transfer_category(c) && ledger.category_kind(c).is_none() {
        None
    } else {
        Some(RowLink::Category(c.to_string()))
    }
}

impl App {
    /// Transaction report: a heading per group (account, category, payee or
    /// period), its transactions oldest first, and its total.
    pub(super) fn transaction_report(&self, o: &ReportOpts, from: NaiveDate, to: NaiveDate) -> Table {
        let lines = self.report_lines(o, from, to, false);
        let (title, cols): (&str, [&str; 4]) = match o.row {
            ReportRow::Category => ("Category", ["Date", "Payee", "Account", "Memo"]),
            ReportRow::Payee => ("Payee", ["Date", "Account", "Category", "Memo"]),
            ReportRow::Account => ("Account", ["Date", "Payee", "Category", "Memo"]),
            ReportRow::Time => ("Period", ["Date", "Payee", "Category", "Account"]),
        };
        let mut t = Table::with_header([title, cols[0], cols[1], cols[2], cols[3], "Amount"].iter().map(|s| s.to_string()).collect());
        let order: BTreeMap<u32, usize> = self.ledger.accounts.iter().enumerate().map(|(i, a)| (a.id, i)).collect();
        let iv = if o.interval == Interval::None { Interval::Month } else { o.interval };
        let spans = if o.row == ReportRow::Time { interval_spans(from, to, iv) } else { Vec::new() };
        // Group sort key -> (heading, its link, its lines).
        type Group<'a> = (String, Option<RowLink>, Vec<&'a Line>);
        let mut groups: BTreeMap<(usize, String), Group> = BTreeMap::new();
        for l in &lines {
            let (key, label, link) = match o.row {
                ReportRow::Category => ((0, l.cat.to_lowercase()), cat_label(&l.cat), self.cat_link(&l.cat)),
                ReportRow::Payee => {
                    let p = payee_label(&l.payee);
                    ((0, p.to_lowercase()), p, (!l.payee.trim().is_empty()).then(|| RowLink::Payee(l.payee.trim().to_string())))
                }
                ReportRow::Account => ((order.get(&l.account).copied().unwrap_or(usize::MAX), String::new()), self.ledger.account_name(l.account), Some(RowLink::Account(l.account))),
                ReportRow::Time => {
                    let i = spans.partition_point(|s| s.1 < l.date).min(spans.len().saturating_sub(1));
                    let (a, b, _) = spans.get(i).cloned().unwrap_or((from, to, String::new()));
                    ((i, String::new()), format!("{} – {}", fmt_date(a), fmt_date(b)), Some(RowLink::Within(a, b, Box::new(RowLink::All))))
                }
            };
            groups.entry(key).or_insert_with(|| (label, link, Vec::new())).2.push(l);
        }
        let blank = || vec![String::new(); 4];
        let mut grand = 0.0;
        for (_, (label, link, mut ls)) in groups {
            ls.sort_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)));
            let mut head = vec![label.clone()];
            head.extend(blank());
            head.push(String::new());
            t.push_bold_row(head);
            t.mark_head();
            if let Some(link) = link {
                t.link(link);
            }
            let mut sum = 0.0;
            for l in ls {
                sum += l.amount;
                let cell = |c: &str| match c {
                    "Date" => fmt_date(l.date),
                    "Payee" => payee_label(&l.payee),
                    "Account" => self.ledger.account_name(l.account),
                    "Category" => cat_label(&l.cat),
                    _ => l.memo.clone(),
                };
                t.push_row(vec![String::new(), cell(cols[0]), cell(cols[1]), cell(cols[2]), cell(cols[3]), money(l.amount)]);
                t.link(RowLink::Txn(l.account, l.id));
            }
            grand += sum;
            let mut total = vec![format!("Total {label}")];
            total.extend(blank());
            total.push(money(sum));
            t.push_total_row(total);
            t.mark_rule();
        }
        let mut total = vec!["Total".to_string()];
        total.extend(blank());
        total.push(money(grand));
        t.push_total_row(total);
        t.mark_rule();
        t
    }

    /// Lays out one category of the tree: a leaf as one row; a parent as a
    /// heading, its subcategories, its own amount as "(Other)" and its total.
    fn tree_rows(t: &mut Table, c: &str, depth: usize, ctx: &TreeCtx) {
        let indent = "      ".repeat(depth);
        let leaf = if c.is_empty() {
            "Uncategorized".to_string()
        } else if c.starts_with('[') {
            c.to_string()
        } else {
            cat_leaf(c).to_string()
        };
        let link = category_link(ctx.ledger, c);
        let children = ctx.kids.get(&Some(c.to_string())).cloned().unwrap_or_default();
        let total = ctx.rolled.get(c).cloned().unwrap_or_else(|| vec![0.0; ctx.n]);
        if children.is_empty() {
            push_vals(t, ctx, format!("{indent}{leaf}"), &total, link, false);
            return;
        }
        // Folded, as Quicken shows it: one line with the category's total.
        if !ctx.is_open(c, false) {
            push_vals(t, ctx, format!("{indent}{leaf}"), &total, link, false);
            t.mark_toggle(c.to_string(), false);
            return;
        }
        let mut head = vec![format!("{indent}{leaf}")];
        head.extend(vec![String::new(); t.header.len().saturating_sub(1)]);
        t.push_row(head);
        t.mark_toggle(c.to_string(), true);
        if let Some(l) = link.clone() {
            t.link(l);
        }
        for k in &children {
            App::tree_rows(t, k, depth + 1, ctx);
        }
        if let Some(mine) = ctx.own.get(c).filter(|v| v.iter().any(|x| x.abs() > 0.004)) {
            push_vals(t, ctx, format!("{indent}      {leaf} (Other)"), mine, link.clone(), false);
        }
        push_vals(t, ctx, format!("{indent}      Total {leaf}"), &total, link, false);
        t.mark_rule();
    }

    /// Rows by category, as Quicken lays out Summary and Comparison reports:
    /// Inflows then Outflows, each category's subcategories under it, then
    /// each section's total and the report's.
    fn category_rows(
        ledger: &Ledger,
        t: &mut Table,
        own: &BTreeMap<String, Vals>,
        n: usize,
        render: &dyn Fn(&[f64]) -> Vec<String>,
        cell_link: &dyn Fn(usize, &RowLink) -> Option<RowLink>,
        folds: Option<&BTreeSet<String>>,
    ) {
        // Every category with an amount, and the parents above them.
        fn parent_of(c: &str) -> Option<&str> {
            if c.starts_with('[') || c.is_empty() { None } else { cat_parent(c) }
        }
        let mut rolled: BTreeMap<String, Vals> = BTreeMap::new();
        for (c, v) in own {
            let mut name = c.as_str();
            loop {
                add_into(rolled.entry(name.to_string()).or_insert_with(|| vec![0.0; n]), v);
                match parent_of(name) {
                    Some(p) => name = p,
                    None => break,
                }
            }
        }
        let mut kids: BTreeMap<Option<String>, Vec<String>> = BTreeMap::new();
        for c in rolled.keys() {
            kids.entry(parent_of(c).map(str::to_string)).or_default().push(c.clone());
        }
        for v in kids.values_mut() {
            v.sort_by_key(|c| if c.is_empty() { "uncategorized".to_string() } else { cat_leaf(c).to_lowercase() });
        }
        // Income categories are inflows, spending ones outflows; transfers and
        // the rest go by which way their money went.
        let inflow = |top: &str| match ledger.category_kind(top) {
            Some(CatKind::Income) => true,
            Some(CatKind::Expense) if !is_transfer_category(top) => false,
            _ => rolled.get(top).map_or(0.0, |v| v.iter().sum::<f64>()) >= 0.0,
        };
        let tops = kids.get(&None).cloned().unwrap_or_default();
        let ctx = TreeCtx { ledger, kids: &kids, rolled: &rolled, own, n, render, cell_link, folds };
        let width = t.header.len();
        let mut grand = vec![0.0; n];
        for (title, ins) in [("Inflows", true), ("Outflows", false)] {
            let mine: Vec<&String> = tops.iter().filter(|c| inflow(c) == ins).collect();
            if mine.is_empty() {
                continue;
            }
            let mut sum = vec![0.0; n];
            for c in &mine {
                add_into(&mut sum, &rolled[c.as_str()]);
            }
            add_into(&mut grand, &sum);
            let key = format!("{SECTION}{title}");
            // Folded: the section's name with its total.
            if !ctx.is_open(&key, true) {
                let mut row = vec![title.to_string()];
                row.extend(render(&sum));
                t.push_bold_row(row);
                t.mark_head();
                t.mark_toggle(key, false);
                t.mark_rule();
                continue;
            }
            let mut head = vec![title.to_string()];
            head.extend(vec![String::new(); width.saturating_sub(1)]);
            t.push_bold_row(head);
            t.mark_head();
            t.mark_toggle(key, true);
            for c in mine {
                App::tree_rows(t, c, 1, &ctx);
            }
            let mut row = vec![format!("      Total {title}")];
            row.extend(render(&sum));
            t.push_bold_row(row);
            t.mark_rule();
        }
        let mut row = vec!["Total".to_string()];
        row.extend(render(&grand));
        t.push_total_row(row);
        t.mark_rule();
        t.sortable = false;
    }

    /// Rows by payee, A–Z, then the total.
    fn payee_rows(&self, t: &mut Table, own: &BTreeMap<String, Vals>, n: usize, render: &dyn Fn(&[f64]) -> Vec<String>, cell_link: &dyn Fn(usize, &RowLink) -> Option<RowLink>) {
        let mut names: Vec<&String> = own.keys().collect();
        names.sort_by_key(|p| payee_label(p).to_lowercase());
        let kids = BTreeMap::new();
        let rolled = BTreeMap::new();
        let ctx = TreeCtx { ledger: &self.ledger, kids: &kids, rolled: &rolled, own, n, render, cell_link, folds: None };
        let mut grand = vec![0.0; n];
        for p in names {
            let v = &own[p.as_str()];
            add_into(&mut grand, v);
            let link = (!p.trim().is_empty()).then(|| RowLink::Payee(p.trim().to_string()));
            push_vals(t, &ctx, payee_label(p), v, link, false);
        }
        let mut row = vec!["Total".to_string()];
        row.extend(render(&grand));
        t.push_total_row(row);
        t.mark_rule();
    }

    /// Summary report: a row per category or payee, a column per interval (or
    /// per account or payee), and a Total column when there's more than one.
    pub(super) fn summary_report(&self, o: &ReportOpts, from: NaiveDate, to: NaiveDate, folds: Option<&BTreeSet<String>>) -> Table {
        let lines = self.report_lines(o, from, to, true);
        let column = if o.row == ReportRow::Payee && o.column == ReportColumn::Payee { ReportColumn::Time } else { o.column };
        let spans = interval_spans(from, to, o.interval);
        let (labels, col_of): (Vec<String>, Box<dyn Fn(&Line) -> usize>) = match column {
            ReportColumn::Time => {
                let ends: Vec<NaiveDate> = spans.iter().map(|s| s.1).collect();
                (spans.iter().map(|s| s.2.clone()).collect(), Box::new(move |l: &Line| ends.partition_point(|e| *e < l.date).min(ends.len().saturating_sub(1))))
            }
            ReportColumn::Account => {
                let used: BTreeSet<u32> = lines.iter().map(|l| l.account).collect();
                let ids: Vec<u32> = self.ledger.accounts.iter().map(|a| a.id).filter(|id| used.contains(id)).collect();
                let at: BTreeMap<u32, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
                (ids.iter().map(|id| self.ledger.account_name(*id)).collect(), Box::new(move |l: &Line| at.get(&l.account).copied().unwrap_or(0)))
            }
            ReportColumn::Payee => {
                let mut ps: Vec<String> = lines.iter().map(|l| l.payee.trim().to_string()).collect::<BTreeSet<_>>().into_iter().collect();
                ps.sort_by_key(|p| p.to_lowercase());
                let at: BTreeMap<String, usize> = ps.iter().enumerate().map(|(i, p)| (p.clone(), i)).collect();
                (ps.iter().map(|p| payee_label(p)).collect(), Box::new(move |l: &Line| at.get(l.payee.trim()).copied().unwrap_or(0)))
            }
        };
        let n = labels.len().max(1);
        let with_total = n > 1;
        let mut header = vec![o.row.label().to_string()];
        header.extend(labels.iter().cloned());
        if labels.is_empty() {
            header.push("Total".into());
        }
        if with_total {
            header.push("Total".into());
        }
        let mut t = Table::with_header(header);
        let mut own: BTreeMap<String, Vals> = BTreeMap::new();
        for l in &lines {
            let key = if o.row == ReportRow::Payee { l.payee.trim().to_string() } else { l.cat.clone() };
            own.entry(key).or_insert_with(|| vec![0.0; n])[col_of(l).min(n - 1)] += l.amount;
        }
        let render = |v: &[f64]| {
            let mut r: Vec<String> = v.iter().map(|x| money(*x)).collect();
            if with_total {
                r.push(money(v.iter().sum()));
            }
            r
        };
        // A month (week...) of one row opens just those transactions.
        let cell_link = |j: usize, l: &RowLink| match column {
            ReportColumn::Time => spans.get(j).map(|s| RowLink::Within(s.0, s.1, Box::new(l.clone()))),
            _ => None,
        };
        if o.row == ReportRow::Payee {
            self.payee_rows(&mut t, &own, n, &render, &cell_link);
        } else {
            App::category_rows(&self.ledger, &mut t, &own, n, &render, &cell_link, folds);
        }
        t
    }

    /// Comparison report: each row's total in the earlier period and in the
    /// report's, the difference and the change as a percent.
    pub(super) fn comparison_report(&self, o: &ReportOpts, from: NaiveDate, to: NaiveDate, folds: Option<&BTreeSet<String>>) -> Table {
        let (pf, pt) = o.compare.range(from, to);
        let mut t = Table::with_header(vec![
            o.row.label().to_string(),
            format!("{}\n{}", year_label(pf, pt), span_label(pf, pt)),
            format!("{}\n{}", year_label(from, to), span_label(from, to)),
            "Difference".into(),
            "%".into(),
        ]);
        t.green = vec![3, 4];
        let mut own: BTreeMap<String, Vals> = BTreeMap::new();
        for (col, (a, b)) in [(pf, pt), (from, to)].into_iter().enumerate() {
            for l in self.report_lines(o, a, b, true) {
                let key = if o.row == ReportRow::Payee { l.payee.trim().to_string() } else { l.cat.clone() };
                own.entry(key).or_insert_with(|| vec![0.0; 2])[col] += l.amount;
            }
        }
        let render = |v: &[f64]| {
            let d = v[1] - v[0];
            vec![money(v[0]), money(v[1]), money(d), change_pct(d, v[0])]
        };
        // The earlier column opens the earlier period's transactions.
        let cell_link = |j: usize, l: &RowLink| match j {
            0 => Some(RowLink::Within(pf, pt, Box::new(l.clone()))),
            _ => Some(l.clone()),
        };
        if o.row == ReportRow::Payee {
            self.payee_rows(&mut t, &own, 2, &render, &cell_link);
        } else {
            App::category_rows(&self.ledger, &mut t, &own, 2, &render, &cell_link, folds);
        }
        t
    }

    /// "Year to Date: 1/1/2026 - 12/11/2026", or for a Comparison "Prior Year
    /// Period vs Year to Date".
    pub(super) fn range_caption(&self, kind: ReportKind, period: Period, o: &ReportOpts) -> String {
        let (from, to) = report_range(period, &self.ledger);
        if kind == ReportKind::Comparison {
            let name = if matches!(period, Period::Custom { .. }) { format!("{} - {}", d4(from), d4(to)) } else { period.label() };
            return format!("{} vs {}", o.compare.label(), name);
        }
        let name = if matches!(period, Period::Custom { .. }) { "Custom Dates".to_string() } else { period.label() };
        format!("{name}: {} - {}", d4(from), d4(to))
    }

    /// "All Accounts, 184 Categories, All Payees": what Customize kept.
    pub(super) fn filter_caption(&self, o: &ReportOpts) -> String {
        let part = |skipped: usize, all: usize, one: &str, many: &str| {
            if skipped == 0 {
                format!("All {many}")
            } else {
                let kept = all.saturating_sub(skipped);
                format!("{kept} {}", if kept == 1 { one } else { many })
            }
        };
        let accounts = self.ledger.accounts.len();
        let cats = self.ledger.categories.len() + 2;
        let payees = self.payee_list().len();
        let skipped_accounts = o.skip_accounts.iter().filter(|id| self.ledger.account(**id).is_some()).count();
        format!(
            "{}, {}, {}",
            part(skipped_accounts, accounts, "Account", "Accounts"),
            part(o.skip_categories.len(), cats, "Category", "Categories"),
            part(o.skip_payees.len(), payees.max(o.skip_payees.len()), "Payee", "Payees")
        )
    }

    /// Every payee with how many transactions it has, A–Z.
    fn payee_list(&self) -> Vec<(String, usize)> {
        let mut m: BTreeMap<String, usize> = BTreeMap::new();
        for t in &self.ledger.transactions {
            *m.entry(t.payee.trim().to_string()).or_insert(0) += 1;
        }
        let mut v: Vec<(String, usize)> = m.into_iter().collect();
        v.sort_by_key(|(p, _)| p.to_lowercase());
        v
    }

    /// A Transaction, Summary or Comparison report open: its title with the
    /// dates and filters on the right, a toolbar (Save, Edit, Duplicate,
    /// Print, Export), the Type / Row / Column / Interval pull-downs, and the
    /// grid.
    pub(super) fn quicken_report_view(&mut self, ui: &mut egui::Ui, key: ReportKey, entry: &Entry) {
        // A report of the person's own keeps every change at once.
        if let ReportKey::Saved(id) = key
            && let Some(r) = self.ledger.reports.iter_mut().find(|r| r.id == id)
            && (r.kind != self.report || r.period != self.period || r.opts != self.report_opts)
        {
            r.kind = self.report;
            r.period = self.period;
            r.opts = self.report_opts.clone();
            self.dirty = true;
        }
        let mut back = false;
        ui.horizontal(|ui| {
            let link = egui::Label::new(semibold(format!("‹ {}", self.report_folder.title())).size(15.0).color(ACCENT)).sense(Sense::click());
            if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                back = true;
            }
        });
        let (from, to) = report_range(self.period, &self.ledger);
        let caption1 = self.range_caption(self.report, self.period, &self.report_opts);
        let caption2 = self.filter_caption(&self.report_opts);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 40.0), Sense::hover());
            type_badge(ui.painter(), r.center(), 22.0, self.report);
            ui.add_space(4.0);
            let right_w = {
                let p = ui.painter();
                let w1 = p.layout_no_wrap(caption1.clone(), FontId::proportional(14.0), NAVY).size().x;
                let w2 = p.layout_no_wrap(caption2.clone(), FontId::proportional(14.0), NAVY).size().x;
                w1.max(w2) + 8.0
            };
            let left_w = (ui.available_width() - right_w - 16.0).max(160.0);
            ui.allocate_ui_with_layout(egui::vec2(left_w, 40.0), Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(&entry.name).size(26.0).color(NAVY)).truncate());
            });
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(&caption1).size(14.0).color(Color32::from_gray(40)));
                ui.label(RichText::new(&caption2).size(14.0).color(Color32::from_gray(40)));
            });
        });
        ui.add_space(6.0);
        let changed = matches!(key, ReportKey::Builtin(_)) && (self.report != entry.kind || self.period != entry.period || self.report_opts != entry.opts);
        let (mut save, mut edit, mut dup, mut print, mut copy) = (false, false, false, false, false);
        let before_period = self.period;
        band(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let tip = if matches!(key, ReportKey::Saved(_)) {
                    "Changes to your own reports are saved as you make them"
                } else {
                    "Save this report, as changed, under My Reports"
                };
                save = tool_text_button(ui, Icon::Copy, "Save", changed, false).on_hover_text(tip).on_disabled_hover_text(tip).clicked();
                edit = tool_text_button(ui, Icon::Edit, "Edit", true, false).on_hover_text("Customize the date range, accounts, categories and payees").clicked();
                dup = tool_text_button(ui, Icon::Duplicate, "Duplicate", true, false).on_hover_text("Save a copy under My Reports").clicked();
                print = tool_text_button(ui, Icon::Print, "Print", true, false).on_hover_text("Print this report (⌘P)").clicked();
                copy = tool_text_button(ui, Icon::Copy, "Export", true, false).on_hover_text("Copy the report to paste into a spreadsheet").clicked();
                right_or_after(ui, 270.0, |ui| {
                    super::reports::period_picker(ui, "qr_period", &mut self.period, &self.ledger, 160.0);
                    ui.label("Date range:");
                });
            });
        });
        // Row, Column, Interval: as Quicken's bar under the toolbar.
        let before = (self.report, self.report_opts.clone(), before_period);
        band(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                // The type is fixed once a report is made; its rows and columns can change.
                ui.label("Row:");
                egui::ComboBox::from_id_salt("qr_row").width(120.0).selected_text(self.report_opts.row.label()).show_ui(ui, |ui| {
                    for r in self.report.rows() {
                        ui.selectable_value(&mut self.report_opts.row, *r, r.label());
                    }
                });
                if self.report == ReportKind::Summary {
                    if self.report_opts.row == ReportRow::Payee && self.report_opts.column == ReportColumn::Payee {
                        self.report_opts.column = ReportColumn::Time;
                    }
                    ui.add_space(10.0);
                    ui.label("Column:");
                    egui::ComboBox::from_id_salt("qr_col").width(110.0).selected_text(self.report_opts.column.label()).show_ui(ui, |ui| {
                        for c in ReportColumn::ALL {
                            if c == ReportColumn::Payee && self.report_opts.row == ReportRow::Payee {
                                continue;
                            }
                            ui.selectable_value(&mut self.report_opts.column, c, c.label());
                        }
                    });
                }
                let interval = (self.report == ReportKind::Summary && self.report_opts.column == ReportColumn::Time)
                    || (self.report == ReportKind::Transaction && self.report_opts.row == ReportRow::Time);
                if interval {
                    ui.add_space(10.0);
                    ui.label("Interval:");
                    egui::ComboBox::from_id_salt("qr_iv").width(110.0).selected_text(self.report_opts.interval.label()).show_ui(ui, |ui| {
                        for iv in Interval::ALL {
                            ui.selectable_value(&mut self.report_opts.interval, iv, iv.label());
                        }
                    });
                }
                if self.report == ReportKind::Comparison {
                    ui.add_space(10.0);
                    ui.label("Compare with:");
                    egui::ComboBox::from_id_salt("qr_cmp").width(150.0).selected_text(self.report_opts.compare.label()).show_ui(ui, |ui| {
                        for c in CompareTo::ALL {
                            ui.selectable_value(&mut self.report_opts.compare, c, c.label());
                        }
                    });
                }
            });
        });
        if before != (self.report, self.report_opts.clone(), self.period) {
            // Columns may have moved: start from the report's own order.
            self.report_sort = None;
        }
        let opts = self.report_opts.clone();
        let (from, to) = if before.2 != self.period { report_range(self.period, &self.ledger) } else { (from, to) };
        let table = self.report_table(self.report, &opts, from, to, true);
        if save {
            self.save_report_copy(&entry.name, entry);
            return;
        }
        if dup {
            self.save_report_copy(&format!("{} (Copy)", entry.name), entry);
            return;
        }
        if edit {
            self.customize_open();
        }
        if print {
            let (kind, period) = (self.report, self.period);
            self.print_report(&entry.name, &caption2, kind, &opts, period, true);
        }
        if copy {
            ui.ctx().copy_text(table.csv_text());
            self.status = format!("Copied {}. Paste it into a spreadsheet.", entry.name);
        }
        if back {
            self.report_open = None;
            return;
        }
        ui.add_space(4.0);
        let sort = self.report_sort.filter(|s| s.0 == key).map(|s| (s.1, s.2));
        let (clicked, opened, toggled) = report_grid(ui, &table, "qreport_grid", sort);
        if let Some(key) = toggled
            && !self.report_folds.remove(&key)
        {
            self.report_folds.insert(key);
        }
        if let Some(link) = opened {
            self.open_report_link(link, from, to, &entry.name);
        }
        if let Some(col) = clicked {
            let first = table.starts_descending(col);
            self.report_sort = match sort {
                Some((c, d)) if c == col && d == first => Some((key, col, !first)),
                Some((c, _)) if c == col => None,
                _ => Some((key, col, first)),
            };
        }
    }

    /// Saves the open report as it now is under My Reports and opens it there.
    fn save_report_copy(&mut self, name: &str, entry: &Entry) {
        let id = self.ledger.new_id();
        let r = SavedReport { id, name: name.to_string(), kind: self.report, period: self.period, description: entry.description.clone(), opts: self.report_opts.clone() };
        self.ledger.reports.push(r);
        self.dirty = true;
        self.report_folder = library::Folder::Mine;
        self.open_report(ReportKey::Saved(id));
        self.status = format!("Saved \"{name}\" in My Reports.");
    }

    /// Customize for the open report.
    pub(super) fn customize_open(&mut self) {
        let title = self.report_open.and_then(|k| self.report_entry(k)).map(|e| e.name).unwrap_or_default();
        self.report_customize = Some(Customize::new(title, self.report, self.period, self.report_opts.clone(), None));
    }
}

/// The Customize window's state: the report it changes (or makes), and the
/// choices so far.
pub struct Customize {
    title: String,
    kind: ReportKind,
    period: Period,
    opts: ReportOpts,
    /// A report being created: it's added on OK.
    new_report: Option<SavedReport>,
    tab: usize,
    search: String,
    /// "Selected accounts / categories / payees" rather than all.
    chosen: [bool; 3],
}

impl Customize {
    pub(super) fn new(title: String, kind: ReportKind, period: Period, opts: ReportOpts, new_report: Option<SavedReport>) -> Customize {
        let chosen = [!opts.skip_accounts.is_empty(), !opts.skip_categories.is_empty(), !opts.skip_payees.is_empty()];
        Customize { title, kind, period, opts, new_report, tab: 0, search: String::new(), chosen }
    }
    pub(super) fn set_tab(&mut self, tab: usize) {
        self.tab = tab.min(3);
    }
}

/// One line of a Customize list: how deep, its name, its type column, and the
/// keys it stands for (a heading stands for everything under it).
struct PickRow {
    depth: usize,
    label: String,
    note: String,
    keys: Vec<String>,
}

impl App {
    fn pick_rows(&self, tab: usize) -> Vec<PickRow> {
        let mut rows = Vec::new();
        match tab {
            0 => {
                for g in LIST_GROUPS {
                    let in_group: Vec<&Account> = self.ledger.accounts.iter().filter(|a| a.kind.list_group() == g).collect();
                    if in_group.is_empty() {
                        continue;
                    }
                    rows.push(PickRow { depth: 0, label: g.to_string(), note: String::new(), keys: in_group.iter().map(|a| a.id.to_string()).collect() });
                    for k in AccountKind::LIST_ORDER.iter().filter(|k| k.list_group() == g) {
                        let of_kind: Vec<&&Account> = in_group.iter().filter(|a| a.kind == *k).collect();
                        if of_kind.is_empty() {
                            continue;
                        }
                        rows.push(PickRow { depth: 1, label: k.label().to_string(), note: String::new(), keys: of_kind.iter().map(|a| a.id.to_string()).collect() });
                        for a in of_kind {
                            let name = if a.closed { format!("{} (hidden)", a.name) } else { a.name.clone() };
                            rows.push(PickRow { depth: 2, label: name, note: k.label().to_string(), keys: vec![a.id.to_string()] });
                        }
                    }
                }
            }
            1 => {
                for c in &self.ledger.categories {
                    let keys: Vec<String> = self.ledger.categories.iter().filter(|k| cat_within(&k.name, &c.name)).map(|k| k.name.clone()).collect();
                    let note = if c.kind == CatKind::Income { "Income" } else { "Expense" };
                    rows.push(PickRow { depth: cat_depth(&c.name), label: cat_leaf(&c.name).to_string(), note: note.into(), keys });
                }
                rows.push(PickRow { depth: 0, label: "Uncategorized".into(), note: String::new(), keys: vec![String::new()] });
                rows.push(PickRow { depth: 0, label: "Transfers between accounts".into(), note: "Transfer".into(), keys: vec![TRANSFERS_KEY.into()] });
            }
            _ => {
                for (p, n) in self.payee_list() {
                    let note = format!("{n} {}", if n == 1 { "transaction" } else { "transactions" });
                    rows.push(PickRow { depth: 0, label: payee_label(&p), note, keys: vec![p] });
                }
            }
        }
        rows
    }

    /// The Customize window: date range, then Accounts, Categories and Payees
    /// tabs (and Advanced for a Comparison) to leave some out.
    pub(super) fn report_customize_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut c) = self.report_customize.take() else { return };
        let mut close = false;
        let mut ok = false;
        let width = 640.0;
        let tabs: Vec<&str> = if c.kind == ReportKind::Comparison { vec!["Accounts", "Categories", "Payees", "Advanced"] } else { vec!["Accounts", "Categories", "Payees"] };
        if c.tab >= tabs.len() {
            c.tab = 0;
        }
        let rows = if c.tab < 3 { self.pick_rows(c.tab) } else { Vec::new() };
        egui::Modal::new(egui::Id::unique("report_customize")).frame(super::plaid_ui::dialog_frame()).show(ctx, |ui| {
            ui.set_width(width);
            egui::Frame::new().inner_margin(Margin { left: 26, right: 26, top: 20, bottom: 18 }).show(ui, |ui| {
                ui.set_width(width - 52.0);
                ui.label(RichText::new(&c.title).size(24.0).color(NAVY));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Date range:").size(15.0));
                    super::reports::period_picker(ui, "cust_period", &mut c.period, &self.ledger, 170.0);
                    if !matches!(c.period, Period::Custom { .. }) {
                        let (a, b) = report_range(c.period, &self.ledger);
                        ui.label(RichText::new(format!("{}  to  {}", d4(a), d4(b))).color(MUTED));
                    }
                });
                ui.add_space(12.0);
                // Segmented tabs, centred.
                let seg_w = 118.0;
                let total = seg_w * tabs.len() as f32;
                let (line, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), Sense::hover());
                let bar = egui::Rect::from_center_size(line.center(), egui::vec2(total, 30.0));
                ui.painter().rect_filled(bar, 7.0, Color32::from_gray(232));
                for (i, name) in tabs.iter().enumerate() {
                    let r = egui::Rect::from_min_size(bar.min + egui::vec2(seg_w * i as f32, 0.0), egui::vec2(seg_w, 30.0));
                    let resp = ui.interact(r, ui.scope_id().with(("cust_tab", i)), Sense::click());
                    if c.tab == i {
                        ui.painter().rect(r.shrink(2.0), 6.0, Color32::WHITE, Stroke::new(0.5, Color32::from_gray(200)), StrokeKind::Inside);
                    }
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, *name, FontId::proportional(15.0), NAVY);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        c.tab = i;
                        c.search.clear();
                    }
                }
                ui.add_space(12.0);
                if c.tab == 3 {
                    ui.label(RichText::new("Compare the report's dates with:").size(15.0));
                    ui.add_space(6.0);
                    for k in CompareTo::ALL {
                        ui.radio_value(&mut c.opts.compare, k, k.label());
                    }
                    let (a, b) = report_range(c.period, &self.ledger);
                    let (pa, pb) = c.opts.compare.range(a, b);
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("{} – {} beside {} – {}", d4(pa), d4(pb), d4(a), d4(b))).color(MUTED));
                    ui.add_space(250.0);
                } else {
                    let (all_label, sel_label, col) = match c.tab {
                        0 => ("All accounts", "Selected accounts", "ACCOUNT"),
                        1 => ("All categories", "Selected categories", "CATEGORY"),
                        _ => ("All payees", "Selected payees", "PAYEE"),
                    };
                    let tab = c.tab;
                    let mut chosen = c.chosen[tab];
                    if ui.radio(!chosen, all_label).clicked() {
                        chosen = false;
                        skip_clear(&mut c.opts, tab);
                    }
                    if ui.radio(chosen, sel_label).clicked() {
                        chosen = true;
                    }
                    c.chosen[tab] = chosen;
                    ui.add_space(6.0);
                    ui.add(egui::TextEdit::singleline(&mut c.search).hint_text("🔍 Search").desired_width(f32::INFINITY));
                    ui.add_space(6.0);
                    let needle = c.search.to_lowercase();
                    let shown: Vec<&PickRow> = rows.iter().filter(|r| needle.is_empty() || r.label.to_lowercase().contains(&needle)).collect();
                    egui::Frame::new().stroke(Stroke::new(1.0, Color32::from_gray(205))).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), Sense::hover());
                        let p = ui.painter();
                        p.text(head.left_center() + egui::vec2(8.0, 0.0), Align2::LEFT_CENTER, col, FontId::proportional(11.5), Color32::from_gray(90));
                        p.text(head.left_center() + egui::vec2(380.0, 0.0), Align2::LEFT_CENTER, if tab == 2 { "USED" } else { "TYPE" }, FontId::proportional(11.5), Color32::from_gray(90));
                        p.hline(head.x_range(), head.bottom(), Stroke::new(1.0, Color32::from_gray(215)));
                        let row_h = 26.0;
                        egui::ScrollArea::vertical().id_salt(("cust_list", tab)).max_height(300.0).min_scrolled_height(300.0).auto_shrink([false, false]).show_rows(
                            ui,
                            row_h,
                            shown.len(),
                            |ui, range| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for i in range {
                                    let r = shown[i];
                                    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), Sense::hover());
                                    if i % 2 == 1 {
                                        ui.painter().rect_filled(rect, 0.0, Color32::from_gray(246));
                                    }
                                    let kept = r.keys.iter().filter(|k| !skip_has(&c.opts, tab, k)).count();
                                    let mut on = kept == r.keys.len();
                                    let mixed = kept > 0 && kept < r.keys.len();
                                    let indent = if needle.is_empty() { r.depth as f32 * 22.0 } else { 0.0 };
                                    let boxr = egui::Rect::from_min_max(egui::pos2(rect.left() + 8.0 + indent, rect.top()), egui::pos2(rect.left() + 370.0, rect.bottom()));
                                    let resp = ui
                                        .scope_builder(egui::UiBuilder::new().max_rect(boxr).layout(Layout::left_to_right(Align::Center)), |ui| {
                                            ui.add_enabled(chosen, egui::Checkbox::new(&mut on, RichText::new(&r.label).size(14.5)).indeterminate(mixed))
                                        })
                                        .inner;
                                    ui.painter().text(egui::pos2(rect.left() + 380.0, rect.center().y), Align2::LEFT_CENTER, &r.note, FontId::proportional(13.5), Color32::from_gray(70));
                                    if resp.changed() {
                                        for k in &r.keys {
                                            skip_put(&mut c.opts, tab, k, !on);
                                        }
                                    }
                                }
                            },
                        );
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(chosen, egui::Button::new("Select All")).clicked() {
                            skip_clear(&mut c.opts, tab);
                        }
                        if ui.add_enabled(chosen, egui::Button::new("Clear All")).clicked() {
                            for r in &rows {
                                for k in &r.keys {
                                    skip_put(&mut c.opts, tab, k, true);
                                }
                            }
                        }
                    });
                }
                ui.add_space(14.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let b = egui::Button::new(RichText::new("OK").size(15.0).color(Color32::WHITE)).fill(ACCENT).stroke(Stroke::NONE).min_size(egui::vec2(110.0, 30.0)).corner_radius(6.0);
                    if ui.add(b).clicked() {
                        ok = true;
                    }
                    if ui.add(egui::Button::new(RichText::new("Cancel").size(15.0)).min_size(egui::vec2(96.0, 30.0)).corner_radius(6.0)).clicked() {
                        close = true;
                    }
                });
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if ok && !close {
            match c.new_report.take() {
                Some(mut r) => {
                    r.period = c.period;
                    r.opts = c.opts;
                    let (id, name) = (r.id, r.name.clone());
                    self.ledger.reports.push(r);
                    self.dirty = true;
                    self.report_folder = library::Folder::Mine;
                    self.open_report(ReportKey::Saved(id));
                    self.status = format!("Created the report \"{name}\" in My Reports.");
                }
                None => {
                    self.period = c.period;
                    self.report_opts = c.opts;
                    self.report_sort = None;
                }
            }
            return;
        }
        if !close {
            self.report_customize = Some(c);
        }
    }
}

fn skip_has(o: &ReportOpts, tab: usize, key: &str) -> bool {
    match tab {
        0 => key.parse::<u32>().is_ok_and(|id| o.skip_accounts.contains(&id)),
        1 => o.skip_categories.contains(key),
        _ => o.skip_payees.contains(key),
    }
}

fn skip_put(o: &mut ReportOpts, tab: usize, key: &str, skip: bool) {
    match tab {
        0 => {
            if let Ok(id) = key.parse::<u32>() {
                if skip {
                    o.skip_accounts.insert(id);
                } else {
                    o.skip_accounts.remove(&id);
                }
            }
        }
        1 => {
            if skip {
                o.skip_categories.insert(key.to_string());
            } else {
                o.skip_categories.remove(key);
            }
        }
        _ => {
            if skip {
                o.skip_payees.insert(key.to_string());
            } else {
                o.skip_payees.remove(key);
            }
        }
    }
}

fn skip_clear(o: &mut ReportOpts, tab: usize) {
    match tab {
        0 => o.skip_accounts.clear(),
        1 => o.skip_categories.clear(),
        _ => o.skip_payees.clear(),
    }
}

/// Column widths and which columns hold numbers, measured once per table.
#[derive(Clone)]
struct GridLayout {
    widths: Vec<f32>,
    numeric: Vec<bool>,
}

/// A report as Quicken shows one: a heading row that stays at the top and a
/// first column that stays at the left while the rest scrolls, numbers
/// right-aligned, group headings in blue, rules over totals. Only the rows in
/// view are drawn, so long reports stay quick. Returns the heading clicked
/// (to sort) and the link of the line or cell clicked.
pub(super) fn report_grid(ui: &mut egui::Ui, t: &Table, id: &str, sort: Option<(usize, bool)>) -> (Option<usize>, Option<RowLink>, Option<String>) {
    let ncol = t.header.len().max(1);
    // Room for the carets of lines that fold, when there are any.
    let caret_room = if t.toggles.is_empty() { 0.0 } else { 16.0 };
    let row_h = 30.0;
    let head_h = if t.header.iter().any(|h| h.contains('\n')) { 46.0 } else { 34.0 };
    let font = FontId::proportional(14.0);
    let bold_font = semibold_font(14.0);
    let head_font = FontId::proportional(11.5);
    let bold: std::collections::HashSet<usize> = t.bold.iter().copied().collect();
    // Widths measured from the heading and up to 3,000 rows, kept while the table's shape stays the same.
    let sig = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        t.header.hash(&mut h);
        t.rows.len().hash(&mut h);
        t.rows.first().hash(&mut h);
        t.rows.last().hash(&mut h);
        h.finish()
    };
    let cache_id = egui::Id::unique((id, "grid_layout", sig));
    let lay: GridLayout = match ui.data(|d| d.get_temp::<GridLayout>(cache_id)) {
        Some(l) => l,
        None => {
            let p = ui.painter();
            let mut widths = vec![0f32; ncol];
            for (j, h) in t.header.iter().enumerate() {
                for part in h.split('\n') {
                    widths[j] = widths[j].max(p.layout_no_wrap(part.to_uppercase(), head_font.clone(), NAVY).size().x + part.len() as f32);
                }
            }
            let n = t.rows.len();
            let sample: Vec<usize> = (0..n.min(3000)).chain(n.saturating_sub(50).max(n.min(3000))..n).collect();
            for i in sample {
                let f = if bold.contains(&i) { &bold_font } else { &font };
                for (j, cell) in t.rows[i].iter().enumerate().take(ncol) {
                    if !cell.is_empty() {
                        let indent = if j == 0 { (cell.len() - cell.trim_start().len()) as f32 / 6.0 * 22.0 + caret_room } else { 0.0 };
                        widths[j] = widths[j].max(p.layout_no_wrap(cell.trim_start().to_string(), f.clone(), NAVY).size().x + indent);
                    }
                }
            }
            let numeric: Vec<bool> = (0..ncol).map(|j| j > 0 && (t.starts_descending(j) || t.green.contains(&j))).collect();
            let widths = widths
                .iter()
                .enumerate()
                .map(|(j, w)| {
                    if j == 0 {
                        (w + 40.0).clamp(180.0, 460.0)
                    } else if numeric[j] {
                        (w + 30.0).clamp(96.0, 220.0)
                    } else {
                        (w + 30.0).clamp(90.0, 300.0)
                    }
                })
                .collect();
            let l = GridLayout { widths, numeric };
            ui.data_mut(|d| d.insert_temp(cache_id, l.clone()));
            l
        }
    };
    // Spread what's left of the width over the columns, as Quicken fills the window.
    let mut widths = lay.widths.clone();
    let natural: f32 = widths.iter().sum();
    let room = ui.available_width() - 14.0;
    if natural < room {
        let extra = (room - natural) / ncol as f32;
        for w in widths.iter_mut() {
            *w += extra;
        }
    }
    let w = &widths;
    let mut xs = Vec::with_capacity(ncol);
    let mut acc = 0.0;
    for x in w {
        xs.push(acc);
        acc += x;
    }
    let total_w: f32 = acc;
    let n = t.rows.len();
    let total_h = head_h + n as f32 * row_h + 12.0;
    let heads: std::collections::HashSet<usize> = t.heads.iter().copied().collect();
    let rules: std::collections::HashSet<usize> = t.rules.iter().copied().collect();
    let mut clicked = None;
    let mut opened = None;
    let mut toggled = None;
    egui::ScrollArea::both().id_salt(id).auto_shrink([false, false]).show_viewport(ui, |ui, vp| {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(total_w.max(ui.available_width()), total_h), Sense::click());
        let origin = rect.min;
        let vis = egui::Rect::from_min_size(origin + vp.min.to_vec2(), vp.size());
        let p = ui.painter_at(vis);
        let full_w = rect.width();
        let row_top = |i: usize| origin.y + head_h + i as f32 * row_h;
        let first = ((vp.min.y - head_h) / row_h).floor().max(0.0) as usize;
        let last = ((((vp.max.y - head_h) / row_h).ceil()).max(0.0) as usize + 1).min(n);
        // What's under the pointer.
        let pointer = resp.hover_pos().filter(|pt| vis.contains(*pt));
        let col_at = |x: f32| -> usize {
            if x < vis.left() + w[0] {
                0
            } else {
                (1..ncol).rev().find(|&j| x >= origin.x + xs[j]).unwrap_or(0)
            }
        };
        let (hover_row, hover_col, in_head) = match pointer {
            Some(pt) if pt.y < vis.top() + head_h => (None, Some(col_at(pt.x)), true),
            Some(pt) => {
                let i = ((pt.y - origin.y - head_h) / row_h).floor();
                ((i >= 0.0 && (i as usize) < n).then_some(i as usize), Some(col_at(pt.x)), false)
            }
            None => (None, None, false),
        };
        let depth_of = |i: usize| t.rows[i].first().map_or(0.0, |l| (l.len() - l.trim_start().len()) as f32 / 6.0);
        // A caret under the pointer (or the name of a line that only folds, such as a section).
        let caret_hit = hover_row.filter(|&i| {
            t.toggles.contains_key(&i)
                && hover_col == Some(0)
                && pointer.is_some_and(|pt| pt.x < vis.left() + depth_of(i) * 22.0 + 12.0 + caret_room || t.links.get(i).cloned().flatten().is_none())
        });
        let cell_hit = hover_row.zip(hover_col).filter(|k| t.cells.contains_key(k) && t.rows[k.0].get(k.1).is_some_and(|c| !c.is_empty()));
        let hover_link = match (caret_hit, cell_hit) {
            (Some(_), _) => None,
            (None, Some(k)) => t.cells.get(&k).cloned(),
            (None, None) => hover_row.and_then(|i| t.links.get(i).cloned().flatten()),
        };
        let text_at = |p: &egui::Painter, text: &str, x0: f32, width: f32, y: f32, right: bool, f: &FontId, color: Color32, underline: bool| {
            if text.is_empty() {
                return;
            }
            let mut job = egui::text::LayoutJob::single_section(text.to_string(), egui::TextFormat::simple(f.clone(), color));
            job.wrap = egui::text::TextWrapping::truncate_at_width((width - 24.0).max(10.0));
            let g = p.layout_job(job);
            let size = g.size();
            let x = if right { x0 + width - 12.0 - size.x } else { x0 + 12.0 };
            let pos = egui::pos2(x, y - size.y / 2.0);
            p.galley(pos, g, color);
            if underline {
                p.hline(x..=x + size.x, pos.y + size.y - 1.0, Stroke::new(1.0, color));
            }
        };
        let ink = Color32::from_gray(25);
        for i in first..last {
            let top = row_top(i);
            let band_r = egui::Rect::from_min_size(egui::pos2(origin.x, top), egui::vec2(full_w, row_h));
            let row_link = t.links.get(i).cloned().flatten();
            let lit = hover_row == Some(i) && (row_link.is_some() || cell_hit.is_some() || caret_hit.is_some());
            let bg = if lit {
                Color32::from_rgb(0xe8, 0xef, 0xfa)
            } else if i % 2 == 1 {
                Color32::from_gray(248)
            } else {
                Color32::WHITE
            };
            p.rect_filled(band_r, 0.0, bg);
            let f = if bold.contains(&i) { &bold_font } else { &font };
            let y = top + row_h / 2.0;
            for j in 1..ncol {
                let cell = t.rows[i].get(j).map(String::as_str).unwrap_or("");
                let x0 = origin.x + xs[j];
                let mut color = ink;
                if t.green.contains(&j) && !cell.is_empty() && cell != "—" {
                    color = if cell.starts_with('-') { RED } else { GREEN };
                }
                let under = cell_hit == Some((i, j));
                if under {
                    color = ACCENT;
                }
                text_at(&p, cell, x0, w[j], y, lay.numeric[j], f, color, under);
                if rules.contains(&i) && lay.numeric[j] && !cell.is_empty() && !t.green.contains(&j) {
                    p.hline(x0 + 8.0..=x0 + w[j] - 6.0, top + 1.0, Stroke::new(1.0, Color32::from_gray(150)));
                }
            }
            // The first column stays put on the left.
            let c0 = egui::Rect::from_min_size(egui::pos2(vis.left(), top), egui::vec2(w[0], row_h));
            p.rect_filled(c0, 0.0, bg);
            let label = t.rows[i].first().map(String::as_str).unwrap_or("");
            let under = lit && row_link.is_some() && cell_hit.is_none() && caret_hit.is_none();
            let color = if heads.contains(&i) || under { ACCENT } else { NAVY };
            // Indentation from the label's leading spaces, after the caret's room.
            let x = vis.left() + depth_of(i) * 22.0;
            if let Some((_, open)) = t.toggles.get(&i) {
                let c = egui::pos2(x + 14.0, y);
                let col = if caret_hit == Some(i) { ACCENT } else { Color32::from_gray(110) };
                caret(&p, c, *open, col);
            }
            text_at(&p, label.trim_start(), x + caret_room, w[0] - depth_of(i) * 22.0 - caret_room, y, false, f, color, under);
        }
        // The divider after the first column.
        p.vline(vis.left() + w[0], vis.top()..=vis.bottom(), Stroke::new(1.0, Color32::from_gray(215)));
        // The heading row stays at the top.
        let head = egui::Rect::from_min_size(vis.min, egui::vec2(vis.width(), head_h));
        p.rect_filled(head, 0.0, Color32::WHITE);
        p.hline(head.x_range(), head.bottom(), Stroke::new(1.0, Color32::from_gray(205)));
        for j in (1..ncol).chain(std::iter::once(0)) {
            let x0 = if j == 0 { vis.left() } else { origin.x + xs[j] };
            if j == 0 {
                p.rect_filled(egui::Rect::from_min_size(egui::pos2(x0, vis.top()), egui::vec2(w[0], head_h)), 0.0, Color32::WHITE);
            }
            let sorted = sort.filter(|s| s.0 == j);
            let lit = in_head && hover_col == Some(j) && t.sortable;
            let color = if sorted.is_some() || lit { ACCENT } else { Color32::from_gray(80) };
            let parts: Vec<&str> = t.header.get(j).map(|h| h.split('\n').collect()).unwrap_or_default();
            let right = lay.numeric[j];
            for (k, part) in parts.iter().enumerate() {
                let y = vis.top() + head_h / 2.0 + (k as f32 - (parts.len() as f32 - 1.0) / 2.0) * 15.0;
                let c = if parts.len() > 1 && k == 0 { Color32::from_gray(130) } else { color };
                let galley = p.layout_no_wrap(part.to_uppercase(), head_font.clone(), c);
                let gw = galley.size().x;
                let gh = galley.size().y;
                let x = if right { x0 + w[j] - 12.0 - gw } else { x0 + 12.0 };
                p.galley(egui::pos2(x, y - gh / 2.0), galley, c);
                if let Some((_, desc)) = sorted
                    && k + 1 == parts.len()
                {
                    let cx = if right { x - 9.0 } else { x + gw + 9.0 };
                    super::home::chevron(&p, egui::pos2(cx, y), desc, ACCENT);
                }
            }
            if j > 0 {
                p.vline(x0, vis.top() + 8.0..=vis.top() + head_h - 8.0, Stroke::new(1.0, Color32::from_gray(225)));
            }
        }
        p.vline(vis.left() + w[0], vis.top()..=vis.top() + head_h, Stroke::new(1.0, Color32::from_gray(215)));
        if n == 0 {
            p.text(egui::pos2(vis.left() + 16.0, vis.top() + head_h + 24.0), Align2::LEFT_CENTER, "No transactions match this report.", FontId::proportional(14.0), MUTED);
        }
        let resp = if (in_head && t.sortable) || hover_link.is_some() || caret_hit.is_some() { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
        if resp.clicked() {
            if in_head {
                if t.sortable {
                    clicked = hover_col;
                }
            } else if let Some(i) = caret_hit {
                toggled = t.toggles.get(&i).map(|(k, _)| k.clone());
            } else {
                opened = hover_link.clone();
            }
        }
    });
    (clicked, opened, toggled)
}

/// A line's caret: pointing down when it's open, right when it's folded.
fn caret(p: &egui::Painter, c: egui::Pos2, open: bool, color: Color32) {
    let s = Stroke::new(1.5, color);
    let pts = if open {
        [c + egui::vec2(-4.0, -2.0), c + egui::vec2(0.0, 2.5), c + egui::vec2(4.0, -2.0)]
    } else {
        [c + egui::vec2(-1.5, -4.5), c + egui::vec2(2.5, 0.0), c + egui::vec2(-1.5, 4.5)]
    };
    p.line_segment([pts[0], pts[1]], s);
    p.line_segment([pts[1], pts[2]], s);
}

impl App {
    /// The Create a Report window's first step: pick Transaction, Summary or
    /// Comparison. Returns true when the window should close.
    pub(super) fn report_chooser(&mut self, ui: &mut egui::Ui, ed: &mut library::ReportEditor) -> bool {
        let mut close = false;
        egui::Frame::new().inner_margin(Margin { left: 26, right: 26, top: 22, bottom: 18 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Create a Report").size(26.0).color(NAVY));
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(14.0);
            for k in ReportKind::QUICKEN {
                ui.horizontal(|ui| {
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(236.0, 46.0), Sense::click());
                    let p = ui.painter();
                    let fill = if resp.hovered() { Color32::from_gray(246) } else { Color32::WHITE };
                    p.rect(r, 7.0, fill, Stroke::new(1.0, Color32::from_gray(205)), StrokeKind::Inside);
                    type_badge(p, egui::pos2(r.left() + 24.0, r.center().y), 20.0, k);
                    p.text(egui::pos2(r.left() + 44.0, r.center().y), Align2::LEFT_CENTER, format!("{} Report", k.type_name()), FontId::proportional(16.5), NAVY);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        ed.pick_type(k, &self.ledger);
                    }
                    ui.add_space(18.0);
                    ui.add(egui::Label::new(RichText::new(k.chooser_text()).size(15.5).color(Color32::from_gray(35))).wrap());
                });
                ui.add_space(12.0);
            }
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new("Cancel").size(15.0)).min_size(egui::vec2(96.0, 30.0)).corner_radius(6.0)).clicked() {
                    close = true;
                }
            });
        });
        close
    }

    /// The second step: name, where, Row (and Column and Time Interval for a
    /// Summary). Returns (close, create now, continue to Customize).
    pub(super) fn report_setup(&mut self, ui: &mut egui::Ui, ed: &mut library::ReportEditor) -> (bool, bool, bool) {
        let (mut close, mut create, mut customize) = (false, false, false);
        let kind = ed.kind;
        egui::Frame::new().inner_margin(Margin { left: 26, right: 26, top: 22, bottom: 18 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(format!("Create a {} Report", kind.type_name())).size(26.0).color(NAVY));
            ui.add_space(16.0);
            egui::Grid::new("setup_grid").num_columns(2).spacing([10.0, 12.0]).show(ui, |ui| {
                ui.label(RichText::new("Name:").size(15.5));
                let r = ui.add(egui::TextEdit::singleline(&mut ed.name).desired_width(320.0));
                if ed.focus {
                    r.request_focus();
                    ed.focus = false;
                }
                if r.changed() {
                    ed.auto_name = ed.name.trim().is_empty();
                }
                ui.end_row();
                ui.label(RichText::new("Where:").size(15.5));
                ui.add_enabled_ui(false, |ui| {
                    egui::ComboBox::from_id_salt("setup_where").width(200.0).selected_text("My Reports").show_ui(ui, |_| {});
                });
                ui.end_row();
            });
            ui.add_space(14.0);
            let before = ed.opts.clone();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let row = ed.opts.row;
                setup_group(ui, "Row:", 190.0, |ui| {
                    for r in kind.rows() {
                        ui.radio_value(&mut ed.opts.row, *r, RichText::new(r.label()).size(15.5));
                    }
                });
                if kind == ReportKind::Summary {
                    setup_group(ui, "Column:", 190.0, |ui| {
                        for c in ReportColumn::ALL {
                            ui.add_enabled_ui(!(c == ReportColumn::Payee && row == ReportRow::Payee), |ui| {
                                ui.radio_value(&mut ed.opts.column, c, RichText::new(c.label()).size(15.5));
                            });
                        }
                    });
                    let time = ed.opts.column == ReportColumn::Time;
                    setup_group(ui, "Time Interval:", 330.0, |ui| {
                        ui.add_enabled_ui(time, |ui| {
                            egui::Grid::new("iv_grid").num_columns(2).spacing([30.0, 8.0]).show(ui, |ui| {
                                for pair in [[0, 4], [1, 5], [2, 6], [3, 7]] {
                                    for i in pair {
                                        let iv = Interval::ALL[i];
                                        ui.radio_value(&mut ed.opts.interval, iv, RichText::new(iv.label()).size(15.5));
                                    }
                                    ui.end_row();
                                }
                            });
                        });
                    });
                }
            });
            if ed.opts.row == ReportRow::Payee && ed.opts.column == ReportColumn::Payee {
                ed.opts.column = ReportColumn::Time;
            }
            if ed.opts != before && ed.auto_name {
                ed.name = library::default_report_name(&self.ledger, kind, ed.opts.row);
            }
            ui.add_space(16.0);
            ui.separator();
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let b = egui::Button::new(RichText::new("Continue to Customize").size(15.0).color(Color32::WHITE))
                    .fill(ACCENT)
                    .stroke(Stroke::NONE)
                    .min_size(egui::vec2(190.0, 30.0))
                    .corner_radius(6.0);
                if ui.add(b).clicked() {
                    customize = true;
                }
                if ui.add(egui::Button::new(RichText::new("Create New Report").size(15.0)).min_size(egui::vec2(170.0, 30.0)).corner_radius(6.0)).clicked() {
                    create = true;
                }
                if ui.add(egui::Button::new(RichText::new("Cancel").size(15.0)).min_size(egui::vec2(96.0, 30.0)).corner_radius(6.0)).clicked() {
                    close = true;
                }
            });
        });
        (close, create, customize)
    }
}

/// A titled grey box of choices in the Create window (Row, Column, Time Interval).
fn setup_group(ui: &mut egui::Ui, title: &str, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.label(RichText::new(title).size(15.5));
        ui.add_space(4.0);
        egui::Frame::new().fill(Color32::from_gray(245)).stroke(Stroke::new(1.0, Color32::from_gray(222))).corner_radius(6.0).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(width - 26.0);
            ui.set_min_height(150.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            add(ui);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals_cut_the_range() {
        let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
        let months = interval_spans(d(2026, 1, 1), d(2026, 12, 11), Interval::Month);
        assert_eq!(months.len(), 12);
        assert_eq!(months[11].1, d(2026, 12, 11));
        assert_eq!(months[0].2, "2026\nJanuary");
        let halves = interval_spans(d(2026, 1, 10), d(2026, 2, 20), Interval::HalfMonth);
        let got: Vec<(NaiveDate, NaiveDate)> = halves.iter().map(|s| (s.0, s.1)).collect();
        assert_eq!(got, [(d(2026, 1, 10), d(2026, 1, 15)), (d(2026, 1, 16), d(2026, 1, 31)), (d(2026, 2, 1), d(2026, 2, 15)), (d(2026, 2, 16), d(2026, 2, 20))]);
        assert_eq!(interval_spans(d(2026, 2, 1), d(2026, 8, 1), Interval::Quarter).len(), 3);
        assert_eq!(interval_spans(d(2026, 1, 1), d(2026, 1, 31), Interval::None).len(), 1);
        assert_eq!(CompareTo::PriorYearPeriod.range(d(2026, 1, 1), d(2026, 12, 11)), (d(2025, 1, 1), d(2025, 12, 11)));
        assert_eq!(CompareTo::PriorPeriod.range(d(2026, 2, 1), d(2026, 2, 28)), (d(2026, 1, 4), d(2026, 1, 31)));
        assert_eq!(change_pct(-26552.97, 132879.55), "-20.0%");
        assert_eq!(change_pct(41976.43, 134.86), "31,125.9%");
        assert_eq!(change_pct(5.0, 0.0), "—");
    }

    /// A category with subcategories starts folded (one line with its total)
    /// and opens to its subcategories and a Total line; sections start open.
    #[test]
    fn category_lines_fold_and_open() {
        let mut ledger = Ledger::default();
        for (name, kind) in [("Salary", CatKind::Income), ("Bills", CatKind::Expense), ("Bills:Phone", CatKind::Expense), ("Bills:Power", CatKind::Expense)] {
            ledger.categories.push(Category { name: name.into(), kind });
        }
        let own: BTreeMap<String, Vals> =
            [("Salary".to_string(), vec![100.0]), ("Bills:Phone".to_string(), vec![-30.0]), ("Bills:Power".to_string(), vec![-20.0])].into_iter().collect();
        let render = |v: &[f64]| v.iter().map(|x| money(*x)).collect::<Vec<_>>();
        let cell_link = |_: usize, _: &RowLink| None;
        let build = |folds: &BTreeSet<String>| {
            let mut t = Table::with_header(vec!["Category".into(), "Total".into()]);
            App::category_rows(&ledger, &mut t, &own, 1, &render, &cell_link, Some(folds));
            t
        };
        let names = |t: &Table| t.rows.iter().map(|r| r[0].trim().to_string()).collect::<Vec<_>>();
        let folded = build(&BTreeSet::new());
        assert_eq!(names(&folded), ["Inflows", "Salary", "Total Inflows", "Outflows", "Bills", "Total Outflows", "Total"]);
        let bills = folded.rows.iter().position(|r| r[0].trim() == "Bills").unwrap();
        assert_eq!(folded.rows[bills][1], money(-50.0), "a folded category shows its total");
        assert_eq!(folded.toggles.get(&bills), Some(&("Bills".to_string(), false)));
        let open = build(&["Bills".to_string()].into_iter().collect());
        assert_eq!(names(&open), ["Inflows", "Salary", "Total Inflows", "Outflows", "Bills", "Phone", "Power", "Total Bills", "Total Outflows", "Total"]);
        let shut = build(&[format!("{SECTION}Outflows")].into_iter().collect());
        assert_eq!(names(&shut), ["Inflows", "Salary", "Total Inflows", "Outflows", "Total"]);
        assert_eq!(shut.rows[3][1], money(-50.0), "a folded section shows its total");
    }

    /// Reports saved as the earlier kinds still open, as Summary reports.
    #[test]
    fn older_report_kinds_load_as_summary() {
        for old in ["BudgetVsActual", "Spending", "IncomeExpense", "NetWorth"] {
            let k: ReportKind = serde_json::from_str(&format!("\"{old}\"")).unwrap();
            assert_eq!(k, ReportKind::Summary);
        }
        let t: ReportKind = serde_json::from_str("\"Transaction\"").unwrap();
        assert_eq!(t, ReportKind::Transaction);
    }
}

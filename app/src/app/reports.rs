//! Reports: Quicken's Transaction, Summary and Comparison reports share
//! these pieces: the date ranges, the table (sorting, links, CSV) and what a
//! clicked line opens.

use super::*;
use chrono::{Datelike, Months};

impl ReportKind {
    pub(super) fn blurb(self) -> &'static str {
        match self {
            ReportKind::Transaction => "Every transaction, grouped and totalled.",
            ReportKind::Summary => "Totals by category or payee, over time or by account.",
            ReportKind::Comparison => "Totals for two periods side by side.",
        }
    }
}

impl Period {
    /// The fixed choices, then All Dates; Custom Dates… is added by the pull-downs.
    pub(super) const ALL: [Period; 8] =
        [Period::ThisMonth, Period::LastMonth, Period::Last3, Period::YearToDate, Period::ThisYear, Period::LastYear, Period::Last12, Period::All];
    pub(super) fn label(self) -> String {
        match self {
            Period::ThisMonth => "This Month".into(),
            Period::LastMonth => "Last Month".into(),
            Period::Last3 => "Last 3 Months".into(),
            Period::YearToDate => "Year to Date".into(),
            Period::Last12 => "Last 12 Months".into(),
            Period::All => "All Dates".into(),
            Period::ThisYear => "This Year".into(),
            Period::LastYear => "Last Year".into(),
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
            Period::ThisYear => (NaiveDate::from_ymd_opt(t.year(), 1, 1).unwrap(), NaiveDate::from_ymd_opt(t.year(), 12, 31).unwrap()),
            Period::LastYear => (NaiveDate::from_ymd_opt(t.year() - 1, 1, 1).unwrap(), NaiveDate::from_ymd_opt(t.year() - 1, 12, 31).unwrap()),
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
            ["year"] => Period::ThisYear,
            ["last-year"] => Period::LastYear,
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

/// A report's table: header row plus body rows, all as text.
#[derive(Clone)]
pub(super) struct Table {
    pub(super) header: Vec<String>,
    pub(super) rows: Vec<Vec<String>>,
    /// Rows drawn in bold (parent categories and totals).
    pub(super) bold: Vec<usize>,
    /// Total rows: they stay where they are when the table is sorted.
    pub(super) fixed: Vec<usize>,
    /// What each row's transactions are, when clicking it opens them (None for totals).
    pub(super) links: Vec<Option<RowLink>>,
    /// Group headings (a Transaction report's accounts, a section's name), in blue.
    pub(super) heads: Vec<usize>,
    /// Totals drawn with a rule over their amounts.
    pub(super) rules: Vec<usize>,
    /// Columns whose gains read green and losses red (a Comparison's Difference and %).
    pub(super) green: Vec<usize>,
    /// Whether the headings sort the table (not a category tree with subtotals).
    pub(super) sortable: bool,
    /// Single cells that open their own transactions (a Summary's month of one payee).
    pub(super) cells: BTreeMap<(usize, usize), RowLink>,
    /// Lines with a caret that folds them (a section, a category with
    /// subcategories): what they're called for folding, and whether they're open.
    pub(super) toggles: BTreeMap<usize, (String, bool)>,
}

/// The transactions a Details row stands for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum RowLink {
    /// A category (its subcategories included) over the report's dates.
    Category(String),
    /// A payee's transactions over the report's dates.
    Payee(String),
    /// An account's transactions over the report's dates.
    Account(u32),
    /// Every transaction over the report's dates.
    All,
    /// One transaction (its account, its id).
    Txn(u32, u64),
    /// Another link over other dates than the report's (one column of a Summary,
    /// the earlier period of a Comparison).
    Within(NaiveDate, NaiveDate, Box<RowLink>),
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
        Table {
            header: header.iter().map(|s| s.to_string()).collect(),
            rows: Vec::new(),
            bold: Vec::new(),
            fixed: Vec::new(),
            links: Vec::new(),
            heads: Vec::new(),
            rules: Vec::new(),
            green: Vec::new(),
            sortable: true,
            cells: BTreeMap::new(),
            toggles: BTreeMap::new(),
        }
    }
    pub(super) fn with_header(header: Vec<String>) -> Table {
        let mut t = Table::new(&[]);
        t.header = header;
        t
    }
    pub(super) fn push_row(&mut self, row: Vec<String>) {
        self.push(row);
    }
    pub(super) fn push_bold_row(&mut self, row: Vec<String>) {
        self.push_bold(row);
    }
    pub(super) fn push_total_row(&mut self, row: Vec<String>) {
        self.push_total(row);
    }
    pub(super) fn link(&mut self, link: RowLink) {
        self.link_last(link);
    }
    /// The last row added: a group heading, kept in place when sorting.
    pub(super) fn mark_head(&mut self) {
        let i = self.rows.len().saturating_sub(1);
        self.heads.push(i);
        if !self.fixed.contains(&i) {
            self.fixed.push(i);
        }
        if !self.bold.contains(&i) {
            self.bold.push(i);
        }
    }
    /// The last row added gets a rule over its amounts.
    pub(super) fn mark_rule(&mut self) {
        self.rules.push(self.rows.len().saturating_sub(1));
    }
    /// The last row added gets a caret that opens or folds it.
    pub(super) fn mark_toggle(&mut self, key: String, open: bool) {
        self.toggles.insert(self.rows.len().saturating_sub(1), (key, open));
    }
    /// One cell of the last row added opens its own transactions.
    pub(super) fn link_cell(&mut self, col: usize, link: RowLink) {
        self.cells.insert((self.rows.len().saturating_sub(1), col), link);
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
    pub(super) fn csv_text(&self) -> String {
        self.csv()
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
        let fixed: std::collections::HashSet<usize> = self.fixed.iter().copied().collect();
        for i in 0..=n {
            if i == n || fixed.contains(&i) {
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
        // Where each old row went (a lookup, so long transaction reports sort quickly).
        let mut place = vec![0usize; n];
        for (new_i, &old_i) in order.iter().enumerate() {
            place[old_i] = new_i;
        }
        let pos = |old: usize| place.get(old).copied().unwrap_or(old);
        Table {
            bold: self.bold.iter().map(|&b| pos(b)).collect(),
            fixed: self.fixed.iter().map(|&f| pos(f)).collect(),
            rows: order.iter().map(|&o| self.rows[o].clone()).collect(),
            links: order.iter().map(|&o| self.links.get(o).cloned().flatten()).collect(),
            heads: self.heads.iter().map(|&h| pos(h)).collect(),
            rules: self.rules.iter().map(|&r| pos(r)).collect(),
            cells: self.cells.iter().map(|(&(r, c), l)| ((pos(r), c), l.clone())).collect(),
            toggles: self.toggles.iter().map(|(&r, v)| (pos(r), v.clone())).collect(),
            green: self.green,
            sortable: self.sortable,
            header: self.header,
        }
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
            Some(key) => match self.report_entry(key) {
                Some(entry) => self.quicken_report_view(ui, key, &entry),
                None => self.report_open = None,
            },
            None => self.report_library(ui),
        }
    }

    /// The table of a report as CSV text, for Export.
    pub(super) fn report_csv(&self, kind: ReportKind, opts: &ReportOpts, period: Period) -> String {
        let (from, to) = super::qreports::report_range(period, &self.ledger);
        self.report_table(kind, opts, from, to, false).csv()
    }

    /// A report's table, sorted as its headings were clicked (for the report
    /// that's open: on screen, Export and Print). `folded`: categories folded
    /// as they are on screen (the open report); otherwise every one is open.
    pub(super) fn report_table(&self, kind: ReportKind, opts: &ReportOpts, from: NaiveDate, to: NaiveDate, folded: bool) -> Table {
        let folds = folded.then_some(&self.report_folds);
        let t = match kind {
            ReportKind::Transaction => self.transaction_report(opts, from, to),
            ReportKind::Summary => self.summary_report(opts, from, to, folds),
            ReportKind::Comparison => self.comparison_report(opts, from, to, folds),
        };
        match self.report_sort {
            Some((key, col, desc)) if Some(key) == self.report_open && kind == self.report && col < t.header.len() && t.sortable => t.sorted(col, desc),
            _ => t,
        }
    }

    /// A report line clicked: its transactions in the register, with a link
    /// back to the report.
    pub(super) fn open_report_link(&mut self, link: RowLink, from: NaiveDate, to: NaiveDate, report_name: &str) {
        let dates = register::DateFilter::Custom(from, to);
        match link {
            RowLink::Within(a, b, inner) => return self.open_report_link(*inner, a, b, report_name),
            RowLink::Category(c) => self.drill_down(dates, Some(c), None),
            RowLink::Payee(p) => self.drill_down(dates, None, Some(p)),
            RowLink::All => self.drill_down(dates, None, None),
            RowLink::Account(id) => {
                self.drill_down(dates, None, None);
                self.open_register(Some(id));
                self.date_filter = dates;
                self.back_home = Some(Some(id));
            }
            RowLink::Txn(account, id) => self.open_from_home(account, id),
        }
        self.reg_tab = register::RegTab::Transactions;
        self.back_report = Some(report_name.to_string());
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

        let by_budget = t.clone().sorted(1, true);
        let names: Vec<&str> = by_budget.rows.iter().map(|r| r[0].trim()).collect();
        assert_eq!(names, ["Salary", "Total income", "Rent", "Auto", "Insurance", "Fuel", "Dining", "Total expenses"]);
        assert_eq!(by_budget.bold, [1, 3, 7], "Auto and the totals stay bold where they went");

        // Blanks ("—") go last either way.
        let by_used = t.clone().sorted(2, false);
        let names: Vec<&str> = by_used.rows.iter().map(|r| r[0].trim()).collect();
        assert_eq!(names, ["Salary", "Total income", "Auto", "Fuel", "Insurance", "Rent", "Dining", "Total expenses"]);

        assert!(t.starts_descending(1));
        assert!(!t.starts_descending(0));
        let months = SortKey::of("December 2026").cmp(&SortKey::of("January 2027"));
        assert_eq!(months, std::cmp::Ordering::Less);
    }
}

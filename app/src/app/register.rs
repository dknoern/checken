//! The transactions screen: one account or all of them, with Transactions /
//! Spending / Income tabs, filters, a category ring chart and the register.

use super::*;
use chrono::Datelike;
use egui_extras::{Column, TableBuilder};

#[derive(Clone, Copy, PartialEq)]
pub enum RegTab {
    Transactions,
    Spending,
    Income,
    /// Recurring subscriptions by service for a year (see subs.rs).
    Subscriptions,
    /// The money-flow chart only, no list (see transfer_flow.rs).
    Flow,
}

#[derive(Clone, Copy, PartialEq)]
pub enum DateFilter {
    All,
    ThisMonth,
    LastMonth,
    ThisQuarter,
    Last30,
    Last90,
    ThisYear,
    /// All of last calendar year (January 1 to December 31).
    LastYear,
    /// Dates the person picked (both included).
    Custom(NaiveDate, NaiveDate),
}

impl DateFilter {
    pub(super) const ALL: [DateFilter; 8] = [
        DateFilter::ThisYear,
        DateFilter::LastYear,
        DateFilter::ThisMonth,
        DateFilter::LastMonth,
        DateFilter::ThisQuarter,
        DateFilter::Last30,
        DateFilter::Last90,
        DateFilter::All,
    ];
    pub(super) fn label(self) -> &'static str {
        match self {
            DateFilter::All => "All Dates",
            DateFilter::ThisMonth => "This Month",
            DateFilter::LastMonth => "Last Month",
            DateFilter::ThisQuarter => "Quarter to Date",
            DateFilter::Last30 => "Last 30 Days",
            DateFilter::Last90 => "Last 90 Days",
            DateFilter::ThisYear => "This Year",
            DateFilter::LastYear => "Last Year",
            DateFilter::Custom(..) => "Custom Dates",
        }
    }
    /// First and last day it keeps; All Dates is `span` (the first
    /// transaction to the latest).
    pub fn range(self, span: (NaiveDate, NaiveDate)) -> (NaiveDate, NaiveDate) {
        let t = today();
        let m = first_of_month(t);
        match self {
            DateFilter::All => span,
            DateFilter::ThisMonth => (m, last_of_month(t)),
            DateFilter::LastMonth => (m - chrono::Months::new(1), m - chrono::Days::new(1)),
            DateFilter::ThisQuarter => (m - chrono::Months::new(m.month0() % 3), last_of_month(t)),
            DateFilter::Last30 => (t - chrono::Days::new(30), t),
            DateFilter::Last90 => (t - chrono::Days::new(90), t),
            DateFilter::ThisYear => (NaiveDate::from_ymd_opt(t.year(), 1, 1).unwrap_or(m), NaiveDate::from_ymd_opt(t.year(), 12, 31).unwrap_or(t)),
            DateFilter::LastYear => (NaiveDate::from_ymd_opt(t.year() - 1, 1, 1).unwrap_or(m), NaiveDate::from_ymd_opt(t.year() - 1, 12, 31).unwrap_or(t)),
            DateFilter::Custom(a, b) => (a, b),
        }
    }
    pub fn keeps(self, d: NaiveDate) -> bool {
        let t = today();
        let m = first_of_month(t);
        match self {
            DateFilter::All => true,
            DateFilter::ThisMonth => d >= m,
            DateFilter::LastMonth => d >= m - chrono::Months::new(1) && d < m,
            // From the first of this calendar quarter, as Top Spending Payees counts.
            DateFilter::ThisQuarter => d >= m - chrono::Months::new(m.month0() % 3),
            DateFilter::Last30 => d >= t - chrono::Days::new(30),
            DateFilter::Last90 => d >= t - chrono::Days::new(90),
            DateFilter::ThisYear => d.year() == t.year(),
            DateFilter::LastYear => d.year() == t.year() - 1,
            DateFilter::Custom(a, b) => d >= a && d <= b,
        }
    }

    /// CHECKEN_DATES=all|month|year|custom:<YYYY-MM-DD>:<YYYY-MM-DD> for checks.
    pub fn from_env() -> Option<DateFilter> {
        DateFilter::parse(&std::env::var("CHECKEN_DATES").ok()?)
    }

    /// all|month|last-month|quarter|30|90|year|last-year|custom:<YYYY-MM-DD>:<YYYY-MM-DD>.
    pub fn parse(v: &str) -> Option<DateFilter> {
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
        Some(match v.split(':').collect::<Vec<_>>().as_slice() {
            ["all"] => DateFilter::All,
            ["month"] => DateFilter::ThisMonth,
            ["last-month"] => DateFilter::LastMonth,
            ["quarter"] => DateFilter::ThisQuarter,
            ["30"] => DateFilter::Last30,
            ["90"] => DateFilter::Last90,
            ["year"] => DateFilter::ThisYear,
            ["last-year"] => DateFilter::LastYear,
            ["custom", a, b] => DateFilter::Custom(d(a)?, d(b)?),
            _ => return None,
        })
    }
}

/// A register column the lines can be sorted by (click its heading; click
/// again to reverse), as in Quicken.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SortCol {
    Status,
    Date,
    Number,
    Payee,
    Category,
    Amount,
    Balance,
    Account,
}

impl SortCol {
    /// The columns in heading order (the status dot first).
    pub const ORDER: [SortCol; 8] =
        [SortCol::Status, SortCol::Date, SortCol::Number, SortCol::Payee, SortCol::Category, SortCol::Amount, SortCol::Balance, SortCol::Account];

    /// Which way a column sorts first: dates newest first, everything else
    /// from the top (A to Z, smallest amount first).
    pub fn starts_descending(self) -> bool {
        self == SortCol::Date
    }

    /// The heading's name, for the "Sorted by" line.
    pub fn name(self) -> &'static str {
        match self {
            SortCol::Status => "Status",
            SortCol::Date => "Date",
            SortCol::Number => "Check #",
            SortCol::Payee => "Payee",
            SortCol::Category => "Category",
            SortCol::Amount => "Amount",
            SortCol::Balance => "Balance",
            SortCol::Account => "Account",
        }
    }

    /// The starting sort: newest first, or CHECKEN_SORT for checks: one or
    /// more levels separated by commas, e.g. "payee" or
    /// "account,payee,amount-down".
    pub fn from_env() -> Vec<(SortCol, bool)> {
        let Ok(v) = std::env::var("CHECKEN_SORT") else { return vec![(SortCol::Date, true)] };
        let mut out: Vec<(SortCol, bool)> = Vec::new();
        for part in v.to_lowercase().split(',') {
            let (name, dir) = part.trim().split_once('-').map_or((part.trim(), None), |(a, b)| (a, Some(b)));
            let col = match name {
                "status" => SortCol::Status,
                "number" | "check" => SortCol::Number,
                "payee" => SortCol::Payee,
                "category" => SortCol::Category,
                "amount" => SortCol::Amount,
                "balance" => SortCol::Balance,
                "account" => SortCol::Account,
                _ => SortCol::Date,
            };
            if !out.iter().any(|(c, _)| *c == col) {
                out.push((col, dir.map_or(col.starts_descending(), |d| d == "down")));
            }
        }
        if out.is_empty() {
            out.push((SortCol::Date, true));
        }
        out
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum StatusFilter {
    Any,
    Uncleared,
    Cleared,
    Reconciled,
}

impl StatusFilter {
    const ALL: [StatusFilter; 4] = [StatusFilter::Any, StatusFilter::Uncleared, StatusFilter::Cleared, StatusFilter::Reconciled];
    fn label(self) -> &'static str {
        match self {
            StatusFilter::Any => "Any Status",
            StatusFilter::Uncleared => "Uncleared",
            StatusFilter::Cleared => "Cleared",
            StatusFilter::Reconciled => "Reconciled",
        }
    }
    pub fn keeps(self, c: Cleared) -> bool {
        match self {
            StatusFilter::Any => true,
            StatusFilter::Uncleared => c == Cleared::No,
            StatusFilter::Cleared => c == Cleared::Cleared,
            StatusFilter::Reconciled => c == Cleared::Reconciled,
        }
    }
}

/// The status pull-down's dot, the same as the register's status column:
/// Uncleared a filled blue dot, Cleared a grey ring, Reconciled a filled
/// green dot. Any Status is a dot in all three colors. `on_blue` draws it for
/// a highlighted (selected) row.
fn status_dot(p: &egui::Painter, c: egui::Pos2, f: StatusFilter, on_blue: bool) {
    let r = 4.5;
    match f {
        StatusFilter::Uncleared => {
            p.circle_filled(c, r, DOT_BLUE);
        }
        StatusFilter::Cleared => {
            p.circle_stroke(c, 4.0, Stroke::new(1.5, if on_blue { Color32::from_gray(90) } else { Color32::from_gray(150) }));
        }
        StatusFilter::Reconciled => {
            p.circle_filled(c, r, GREEN);
        }
        StatusFilter::Any => {
            // Three wedges: blue, grey, green.
            let cols = [DOT_BLUE, Color32::from_gray(160), GREEN];
            for (i, col) in cols.iter().enumerate() {
                let a0 = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 3.0;
                let mut pts = vec![c];
                for k in 0..=8 {
                    let a = a0 + k as f32 / 8.0 * std::f32::consts::TAU / 3.0;
                    pts.push(c + egui::vec2(a.cos(), a.sin()) * r);
                }
                p.add(egui::Shape::convex_polygon(pts, *col, Stroke::NONE));
            }
        }
    }
}

/// One line of the register: a transaction as seen from one account.
#[derive(Clone, Copy)]
pub struct Row {
    pub txn: usize,
    pub account: u32,
    pub amount: f64,
    pub balance: f64,
}

/// What the register's lines were worked out from (see App::visible_rows).
#[derive(Clone, PartialEq)]
pub struct RowsKey {
    stamp: (u64, u64),
    acct: Option<u32>,
    scope: Option<Scope>,
    tab: RegTab,
    cat: Option<String>,
    date: DateFilter,
    status: StatusFilter,
    search: String,
    sort: Vec<(SortCol, bool)>,
    flow: Option<Vec<u64>>,
    flow_accts: Option<Vec<u32>>,
    svc: Option<(String, usize, Option<u64>)>,
    use_cat: bool,
    cat_only: bool,
    day: NaiveDate,
}

/// One category's share in the Spending / Income chart.
struct Slice {
    /// What picking it filters by (a category's full name, or a label).
    name: String,
    /// What the chart and table show.
    label: String,
    count: usize,
    value: f64,
}

/// A column of the Spending / Income category table; click its heading to
/// sort by it, again to reverse.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CatCol {
    Category,
    Count,
    Value,
    Percent,
}

impl CatCol {
    const ORDER: [CatCol; 4] = [CatCol::Category, CatCol::Count, CatCol::Value, CatCol::Percent];

    fn label(self) -> &'static str {
        match self {
            CatCol::Category => "CATEGORY",
            CatCol::Count => "TRANSACTIONS",
            CatCol::Value => "VALUE",
            CatCol::Percent => "PERCENT",
        }
    }

    /// Names start A–Z; the figures start largest first.
    fn starts_descending(self) -> bool {
        self != CatCol::Category
    }

    /// Largest value first, as the table opens; CHECKEN_CAT_SORT for checks.
    pub fn from_env() -> (CatCol, bool) {
        let Ok(v) = std::env::var("CHECKEN_CAT_SORT") else { return (CatCol::Value, true) };
        let v = v.to_lowercase();
        let (name, dir) = v.split_once('-').map_or((v.as_str(), None), |(a, b)| (a, Some(b)));
        let col = match name {
            "category" => CatCol::Category,
            "count" | "transactions" => CatCol::Count,
            "percent" => CatCol::Percent,
            _ => CatCol::Value,
        };
        (col, dir.map_or(col.starts_descending(), |d| d == "down"))
    }
}

impl App {
    /// Every register line in date order with running balances. With all
    /// accounts shown, both sides of a transfer appear.
    pub(super) fn all_rows(&self) -> Vec<Row> {
        if let Some(a) = self.acct_filter {
            return self
                .ledger
                .register(a)
                .into_iter()
                .map(|r| Row { txn: r.txn, account: a, amount: r.amount, balance: r.balance })
                .collect();
        }
        // All accounts, or the ones under the selected heading ("Savings", "Banking").
        let mut rows: Vec<Row> = Vec::new();
        for a in self.ledger.accounts.iter().filter(|a| self.in_scope(a)) {
            rows.extend(self.ledger.register(a.id).into_iter().map(|r| Row { txn: r.txn, account: a.id, amount: r.amount, balance: 0.0 }));
        }
        let txns = &self.ledger.transactions;
        rows.sort_by_key(|r| (txns[r.txn].date, txns[r.txn].id, r.account));
        let mut bal: f64 = self.ledger.accounts.iter().filter(|a| self.in_scope(a)).map(|a| a.opening_balance).sum();
        for r in &mut rows {
            bal += r.amount;
            r.balance = bal;
        }
        rows
    }

    fn is_income(&self, t: &Transaction) -> bool {
        t.transfer.is_none() && t.parts().iter().any(|(c, _)| !is_transfer_category(c) && self.ledger.category_kind(c) == Some(CatKind::Income))
    }

    fn is_spending(&self, t: &Transaction) -> bool {
        t.transfer.is_none() && t.parts().iter().any(|(c, _)| !is_transfer_category(c) && self.ledger.category_kind(c) != Some(CatKind::Income))
    }

    /// Whether any filter is narrowing the register: a date range, a status,
    /// a category, search text, or a group of accounts in place of All
    /// Accounts. A single account's own register doesn't count.
    pub(super) fn filters_on(&self) -> bool {
        self.date_filter != DateFilter::All
            || self.status_filter != StatusFilter::Any
            || self.cat_filter.is_some()
            || !self.search.trim().is_empty()
            || (self.acct_filter.is_none() && self.scope.is_some())
            || self.svc_filter.is_some()
            || self.flow_ids.is_some()
            || self.flow_accts.is_some()
    }

    /// Whether the open tab's Category pull-down lists this category: every
    /// one on Transactions, spending ones on Spending, income ones on Income.
    /// A name only the chart uses (a transfer, say) counts as offered.
    fn tab_offers(&self, name: &str) -> bool {
        match (self.reg_tab, self.ledger.category_kind(name)) {
            (RegTab::Transactions | RegTab::Subscriptions, _) | (_, None) => true,
            (RegTab::Flow, Some(_)) => is_transfer_category(name),
            (RegTab::Income, Some(k)) => k == CatKind::Income,
            (RegTab::Spending, Some(k)) => k != CatKind::Income,
        }
    }

    /// The category name a split line shows (empty means Uncategorized).
    /// Whether the Category filter is showing only its own transactions (not
    /// its subcategories'), as Categories › Show Transactions asks.
    pub(super) fn cat_only_on(&self) -> bool {
        self.cat_only.is_some() && self.cat_only == self.cat_filter
    }

    fn part_name(c: &str) -> String {
        if c.is_empty() { "Uncategorized".into() } else { c.to_string() }
    }

    /// The Spending / Income chart groups by top category, as Quicken's does
    /// ("Food & Dining" holds Groceries, Restaurants...). Transfers and
    /// splits keep their own labels.
    fn chart_name(&self, t: &Transaction, account: u32) -> String {
        if t.transfer.is_some() || !t.splits.is_empty() || t.category.is_empty() {
            self.category_text(t, account)
        } else {
            cat_top(&t.category).to_string()
        }
    }

    /// The register lines that pass the filters, newest first. Kept from the
    /// last time until the data, the accounts shown, a filter or the sort
    /// changes: working them out again on every frame (each click or pointer
    /// move) made clicking from line to line slow with many transactions.
    pub(super) fn visible_rows(&self, use_cat_filter: bool) -> Vec<Row> {
        // While a change waits to be saved, work them out fresh.
        if self.dirty {
            return self.find_visible_rows(use_cat_filter);
        }
        let key = RowsKey {
            stamp: self.frame_stamp.get(),
            acct: self.acct_filter,
            scope: self.scope,
            tab: self.reg_tab,
            cat: self.cat_filter.clone(),
            date: self.date_filter,
            status: self.status_filter,
            search: self.search.clone(),
            sort: self.reg_sort.clone(),
            flow: self.flow_ids.as_ref().map(|(_, ids)| ids.iter().copied().collect()),
            flow_accts: self.flow_accts.as_ref().map(|(_, ids)| ids.clone()),
            svc: self.svc_filter.as_ref().map(|(n, ids)| (n.clone(), ids.len(), ids.iter().next().copied())),
            use_cat: use_cat_filter,
            cat_only: self.cat_only_on(),
            day: today(),
        };
        if let Some((k, rows)) = self.rows_cache.borrow().iter().find(|(k, _)| *k == key) {
            let _ = k;
            return rows.clone();
        }
        let rows = self.find_visible_rows(use_cat_filter);
        let mut cache = self.rows_cache.borrow_mut();
        // One set with the category filter and one without (the chart's).
        cache.retain(|(k, _)| k.use_cat != use_cat_filter);
        cache.push((key, rows.clone()));
        rows
    }

    /// A quick check of what the transactions and accounts are: how many,
    /// and their ids, amounts, dates, accounts, transfers and status, plus
    /// the count of saved changes. Catches a change even if it wasn't saved yet.
    pub(super) fn ledger_stamp(&self) -> (u64, u64) {
        let mut h: u64 = self.ledger.transactions.len() as u64 ^ ((self.ledger.categories.len() as u64) << 40);
        let mut mix = |v: u64| {
            h = (h.rotate_left(7) ^ v).wrapping_mul(0x0000_0100_0000_01b3);
        };
        for t in &self.ledger.transactions {
            use chrono::Datelike;
            mix(t.id);
            mix(t.amount.to_bits());
            mix(((t.account as u64) << 32) | t.transfer.map_or(0, |x| x as u64 + 1));
            mix(((t.date.num_days_from_ce() as u64) << 8) | t.cleared as u64);
        }
        for a in &self.ledger.accounts {
            mix(a.id as u64);
            mix(a.opening_balance.to_bits());
            mix(a.closed as u64);
        }
        (self.ledger_gen, h)
    }

    /// Every account's balance and cleared balance, worked out in one pass
    /// and kept until the transactions or accounts change.
    fn balances(&self) -> std::rc::Rc<std::collections::HashMap<u32, (f64, f64)>> {
        let stamp = self.frame_stamp.get();
        if !self.dirty
            && let Some((k, m)) = self.bal_cache.borrow().as_ref()
            && *k == stamp
        {
            return m.clone();
        }
        let mut m: std::collections::HashMap<u32, (f64, f64)> = self.ledger.accounts.iter().map(|a| (a.id, (a.opening_balance, a.opening_balance))).collect();
        for t in &self.ledger.transactions {
            let cleared = t.cleared != Cleared::No;
            if let Some(b) = m.get_mut(&t.account) {
                b.0 += t.amount;
                if cleared {
                    b.1 += t.amount;
                }
            }
            if let Some(x) = t.transfer
                && x != t.account
                && let Some(b) = m.get_mut(&x)
            {
                b.0 -= t.amount;
                if cleared {
                    b.1 -= t.amount;
                }
            }
        }
        let m = std::rc::Rc::new(m);
        *self.bal_cache.borrow_mut() = Some((stamp, m.clone()));
        m
    }

    /// An account's balance (the same as Ledger::balance, kept between frames).
    pub(super) fn bal(&self, id: u32) -> f64 {
        self.balances().get(&id).map_or(0.0, |b| b.0)
    }

    /// An account's cleared balance (the same as Ledger::cleared_balance, kept between frames).
    pub(super) fn cleared_bal(&self, id: u32) -> f64 {
        self.balances().get(&id).map_or(0.0, |b| b.1)
    }

    fn find_visible_rows(&self, use_cat_filter: bool) -> Vec<Row> {
        let needle = self.search.to_lowercase();
        let only = self.cat_only_on();
        let mut rows = self.all_rows();
        // A band clicked in the Flow chart: exactly the transactions it counts.
        let flow_ids = self.flow_ids.as_ref().map(|(_, ids)| ids);
        rows.retain(|r| {
            let t = &self.ledger.transactions[r.txn];
            let tab_ok = match self.reg_tab {
                RegTab::Transactions | RegTab::Subscriptions => true,
                RegTab::Spending => self.is_spending(t),
                RegTab::Income => self.is_income(t),
                // (The Flow tab shows no list; these are its transfers.)
                RegTab::Flow => t.transfer.is_some() || t.parts().iter().any(|(c, _)| is_transfer_category(c)),
            } && flow_ids.is_none_or(|ids| ids.contains(&t.id))
                // Savings, Loan payments... clicked in the Flow chart: those accounts' lines.
                && self.flow_accts.as_ref().is_none_or(|(_, ids)| ids.contains(&r.account));
            let cat_ok = !use_cat_filter
                || self.cat_filter.as_ref().is_none_or(|c| {
                    // From Categories › Show Transactions: only lines filed directly
                    // under the category, not under its subcategories.
                    if only {
                        return t.transfer.is_none() && t.parts().iter().any(|(p, _)| Self::part_name(p) == *c);
                    }
                    *c == self.chart_name(t, r.account)
                        || t.splits.iter().any(|s| cat_top(&Self::part_name(&s.category)) == c.as_str())
                        // The Category pull-down: a category takes in its subcategories.
                        || (t.transfer.is_none() && t.parts().iter().any(|(p, _)| cat_within(&Self::part_name(p), c)))
                });
            tab_ok
                && cat_ok
                && self.svc_filter.as_ref().is_none_or(|(_, ids)| ids.contains(&t.id))
                && self.date_filter.keeps(t.date)
                && self.status_filter.keeps(t.cleared)
                && (needle.is_empty()
                    || t.payee.to_lowercase().contains(&needle)
                    || t.memo.to_lowercase().contains(&needle)
                    || t.splits.iter().any(|s| s.category.to_lowercase().contains(&needle) || s.memo.to_lowercase().contains(&needle))
                    || t.number.contains(&needle)
                    || self.category_text(t, r.account).to_lowercase().contains(&needle)
                    || self.ledger.account_name(r.account).to_lowercase().contains(&needle)
                    || num(r.amount).contains(&needle))
        });
        // Newest first; the sort levels go on top of that, so lines that tie
        // on every level (the same payee, say) stay newest first.
        rows.reverse();
        let levels = self.reg_sort.clone();
        let txns = &self.ledger.transactions;
        let text = |s: &str| s.trim().to_lowercase();
        let cmp = |col: SortCol, a: &Row, b: &Row| -> std::cmp::Ordering {
            let (ta, tb) = (&txns[a.txn], &txns[b.txn]);
            match col {
                SortCol::Date => (ta.date, ta.id).cmp(&(tb.date, tb.id)),
                SortCol::Status => (ta.cleared as u8).cmp(&(tb.cleared as u8)),
                SortCol::Number => {
                    // Check numbers in number order; blank ones last.
                    let key = |t: &Transaction| (t.number.trim().is_empty(), t.number.trim().parse::<u64>().ok(), text(&t.number));
                    key(ta).cmp(&key(tb))
                }
                SortCol::Payee => (ta.payee.trim().is_empty(), text(&ta.payee)).cmp(&(tb.payee.trim().is_empty(), text(&tb.payee))),
                SortCol::Category => {
                    let key = |t: &Transaction, acct: u32| {
                        let c = if t.category.is_empty() && t.transfer.is_none() && t.splits.is_empty() { String::new() } else { text(&self.category_text(t, acct)) };
                        (c.is_empty(), c)
                    };
                    key(ta, a.account).cmp(&key(tb, b.account))
                }
                SortCol::Amount => a.amount.total_cmp(&b.amount),
                SortCol::Balance => a.balance.total_cmp(&b.balance),
                SortCol::Account => text(&self.ledger.account_name(a.account)).cmp(&text(&self.ledger.account_name(b.account))),
            }
        };
        match levels.as_slice() {
            // Already newest first.
            [(SortCol::Date, true)] => {}
            [(SortCol::Date, false)] => rows.reverse(),
            _ => rows.sort_by(|a, b| {
                // The first level that tells two lines apart decides.
                for &(col, desc) in &levels {
                    let o = if desc { cmp(col, b, a) } else { cmp(col, a, b) };
                    if o != std::cmp::Ordering::Equal {
                        return o;
                    }
                }
                std::cmp::Ordering::Equal
            }),
        }
        rows
    }

    pub(super) fn register(&mut self, ui: &mut egui::Ui) {
        let (title, subtitle, label, total) = match self.acct_filter.and_then(|id| self.ledger.account(id)) {
            Some(a) => (
                a.name.clone(),
                {
                    let base = format!("{} account  ·  cleared balance {}", a.kind.label(), money(self.cleared_bal(a.id)));
                    match self.plaid_note(a.id) {
                        Some(n) => format!("{base}  ·  {n}"),
                        None => base,
                    }
                },
                "Balance",
                self.bal(a.id),
            ),
            None => {
                let ids: Vec<u32> = self.ledger.accounts.iter().filter(|a| self.in_scope(a)).map(|a| a.id).collect();
                let n = ids.len();
                let title = self.scope.map_or("All Transactions", |s| s.title()).to_string();
                let total: f64 = ids.iter().map(|id| self.bal(*id)).sum();
                let plural = if n == 1 { "account" } else { "accounts" };
                (title, format!("Account Group ({n} {plural})"), "Total", total)
            }
        };
        // Opened from Home (a transaction, category or payee): a way back, above the title.
        // Opened from a report (Show in Register, a Details line): back to that report.
        // Opened from a band in the Flow chart: back to the chart.
        if let Some((acct, scope, dates)) = self.back_flow {
            let back = ui.add(egui::Button::new(RichText::new("‹  Back to Flow").size(14.0).color(ACCENT)).frame(false));
            if back.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Return to the Flow chart, as you left it").clicked() {
                match scope {
                    Some(s) => self.open_scope(s),
                    None => self.open_register(acct),
                }
                self.date_filter = dates;
                self.cat_filter = None;
                self.flow_ids = None;
                self.reg_tab = RegTab::Flow;
            }
            ui.add_space(-2.0);
        } else if self.back_home == Some(self.acct_filter) && self.scope.is_none() {
            if let Some((acct, scope)) = self.back_subs {
                let back = ui.add(egui::Button::new(RichText::new("‹  Back to Subscriptions").size(14.0).color(ACCENT)).frame(false));
                if back.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Return to the Subscriptions tab, as you left it").clicked() {
                    match scope {
                        Some(s) => self.open_scope(s),
                        None => self.open_register(acct),
                    }
                    self.reg_tab = RegTab::Subscriptions;
                }
            } else if let Some((month, had_home)) = self.back_budget {
                let back = ui.add(egui::Button::new(RichText::new("‹  Back to Budget").size(14.0).color(ACCENT)).frame(false));
                if back.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("Return to the budget for {}", month.format("%B %Y"))).clicked() {
                    self.go(View::Budget);
                    self.budget_month = month;
                    if had_home {
                        self.back_home = Some(None);
                    }
                }
            } else if self.back_categories {
                let back = ui.add(egui::Button::new(RichText::new("‹  Back to Categories").size(14.0).color(ACCENT)).frame(false));
                if back.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Return to the Categories page, as you left it").clicked() {
                    self.go(View::Categories);
                }
            } else if let Some(name) = self.back_report.clone() {
                let back = ui.add(egui::Button::new(RichText::new(format!("‹  Back to {name}")).size(14.0).color(ACCENT)).frame(false));
                if back.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Return to the report").clicked() {
                    self.go(View::Reports);
                }
            } else {
                let back = ui.add(egui::Button::new(RichText::new("‹  Back to Home").size(14.0).color(ACCENT)).frame(false));
                if back.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Return to the Home screen, with this transaction highlighted").clicked() {
                    self.back_to_home();
                }
            }
            ui.add_space(-2.0);
        }
        page_title(ui, &title, &subtitle, Some((label, money(total), amount_color(total))));
        ui.add_space(10.0);

        let rows = self.visible_rows(true);
        let shown_total: f64 = rows.iter().map(|r| r.amount).sum();
        let mut clear = false;
        band(ui, |ui| {
            ui.horizontal(|ui| {
                for (tab, label) in [
                    (RegTab::Transactions, "Transactions"),
                    (RegTab::Spending, "Spending"),
                    (RegTab::Income, "Income"),
                    (RegTab::Flow, "Flow"),
                    (RegTab::Subscriptions, "Subscriptions"),
                ] {
                    if tab_pill(ui, label, self.reg_tab == tab).clicked() && self.reg_tab != tab {
                        self.reg_tab = tab;
                        // Keep the chosen category when the new tab still offers it.
                        if self.cat_filter.as_deref().is_some_and(|c| !self.tab_offers(c)) {
                            self.cat_filter = None;
                        }
                    }
                }
                // The Flow tab has no list to search.
                if self.reg_tab != RegTab::Flow {
                    right_or_after(ui, 320.0, |ui| {
                        let hint = if self.reg_tab == RegTab::Subscriptions { "🔍 Search Services" } else { "🔍 Search All Visible Columns" };
                        search_box(ui, &mut self.search, hint, 320.0, None);
                    });
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                // Subscriptions: a year and the accounts, nothing else.
                if self.reg_tab == RegTab::Subscriptions {
                    self.subscription_filters(ui);
                    return;
                }
                let span = self.ledger.date_span();
                let custom = matches!(self.date_filter, DateFilter::Custom(..));
                egui::ComboBox::from_id_salt("date_filter").width(if custom { 130.0 } else { 170.0 }).selected_text(self.date_filter.label()).show_ui(ui, |ui| {
                    for f in DateFilter::ALL {
                        let r = ui.selectable_label(self.date_filter == f, f.label());
                        let r = if f == DateFilter::All {
                            r.on_hover_text(format!("From the first transaction ({}) to the latest ({})", fmt_date(span.0), fmt_date(span.1)))
                        } else {
                            r
                        };
                        if r.clicked() {
                            self.date_filter = f;
                        }
                    }
                    ui.separator();
                    // Starts from the dates showing, then From/To calendars appear beside it.
                    if ui.selectable_label(custom, CUSTOM_DATES).clicked() && !custom {
                        let (a, b) = self.date_filter.range(span);
                        self.date_filter = DateFilter::Custom(a, b);
                    }
                });
                if let DateFilter::Custom(mut a, mut b) = self.date_filter
                    && custom_range(ui, "reg_dates", &mut a, &mut b)
                {
                    self.date_filter = DateFilter::Custom(a, b);
                }
                self.account_picker(ui, if custom { 150.0 } else { 200.0 });
                // The Flow chart only goes by dates and accounts.
                if self.reg_tab == RegTab::Flow {
                    let dates_or_group = self.date_filter != DateFilter::All || (self.acct_filter.is_none() && self.scope.is_some());
                    if dates_or_group && green_button(ui, "Clear Filters").clicked() {
                        clear = true;
                    }
                    return;
                }
                // Category, between Accounts and Status, as in Quicken.
                let cat_label = match &self.cat_filter {
                    // Only its own transactions: say so, when it has subcategories.
                    Some(c) if self.cat_only_on() && self.ledger.has_subcategories(c) => format!("{} only", cat_leaf(c)),
                    Some(c) => c.clone(),
                    None => "All Categories".into(),
                };
                let mut cat_pick: Option<Option<String>> = None;
                egui::ComboBox::from_id_salt("cat_filter").width(if custom { 140.0 } else { 180.0 }).height(500.0).selected_text(cat_label).show_ui(ui, |ui| {
                    if ui.selectable_label(self.cat_filter.is_none(), "All Categories").clicked() {
                        cat_pick = Some(None);
                    }
                    ui.separator();
                    let names: Vec<String> = self.ledger.categories.iter().map(|c| c.name.clone()).filter(|n| self.tab_offers(n)).collect();
                    for name in names.iter().map(String::as_str).chain(["Uncategorized"]) {
                        let on = self.cat_filter.as_deref() == Some(name);
                        if ui.selectable_label(on, tree_label(name)).on_hover_text(name).clicked() {
                            cat_pick = Some(Some(name.to_string()));
                        }
                    }
                });
                if let Some(p) = cat_pick {
                    // A pick here takes in subcategories again.
                    self.cat_only = None;
                    self.cat_filter = p;
                }
                // Each status has the dot the register shows for it, left of its name.
                let pad = "      ";
                let current = self.status_filter;
                let combo = egui::ComboBox::from_id_salt("status_filter")
                    .width(if custom { 124.0 } else { 144.0 })
                    .selected_text(format!("{pad}{}", current.label()))
                    .show_ui(ui, |ui| {
                        for f in StatusFilter::ALL {
                            let r = ui.selectable_value(&mut self.status_filter, f, format!("{pad}{}", f.label()));
                            status_dot(ui.painter(), egui::pos2(r.rect.left() + 12.0, r.rect.center().y), f, r.highlighted() || current == f);
                        }
                    });
                let r = combo.response.rect;
                status_dot(ui.painter(), egui::pos2(r.left() + 13.0, r.center().y), current, false);
                // CHECKEN_OPEN_STATUS=1 opens this list once (for checks).
                if std::env::var("CHECKEN_OPEN_STATUS").as_deref() == Ok("1") && !ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::unique("status_opened")).unwrap_or(false)) {
                    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("status_opened"), true));
                    egui::Popup::open_id(ui.ctx(), combo.response.id.with("popup"));
                }
                // As in Quicken, Clear Filters is only there while a filter is on.
                if self.filters_on() && green_button(ui, "Clear Filters").clicked() {
                    clear = true;
                }
                let count = RichText::new(format!("{} item{} ({})", rows.len(), if rows.len() == 1 { "" } else { "s" }, num(shown_total))).color(Color32::from_gray(80));
                let w = ui.painter().layout_no_wrap(count.text().to_string(), FontId::proportional(14.0), Color32::BLACK).size().x;
                right_or_after(ui, w, |ui| {
                    ui.add(egui::Label::new(count).extend());
                });
            });
            // One transfer band's transactions, clicked in the Flow chart.
            if self.reg_tab != RegTab::Flow {
                self.flow_pick_chip(ui);
            }
            // One subscription's transactions, picked on the Subscriptions tab.
            if self.reg_tab != RegTab::Subscriptions
                && let Some((name, _)) = &self.svc_filter
            {
                let name = name.clone();
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Only the {name} subscription")).strong().color(NAVY));
                    if ui.small_button("Show All Payees").on_hover_text("Show every transaction again (the dates stay)").clicked() {
                        self.svc_filter = None;
                    }
                    ui.add_space(10.0);
                    let back = ui.add(egui::Button::new(RichText::new("‹  Back to Subscriptions").color(ACCENT)).frame(false));
                    if back.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Return to the Subscriptions tab, as you left it").clicked() {
                        self.svc_filter = None;
                        self.date_filter = DateFilter::All;
                        self.reg_tab = RegTab::Subscriptions;
                    }
                });
            }
        });
        if clear {
            self.date_filter = DateFilter::All;
            self.status_filter = StatusFilter::Any;
            self.search.clear();
            self.cat_filter = None;
            self.svc_filter = None;
            self.flow_ids = None;
            self.flow_accts = None;
            // A group of accounts ("All Banking Accounts") goes back to All Accounts;
            // a single account's register stays that account's.
            if self.acct_filter.is_none() {
                self.scope = None;
            }
        }

        if self.reg_tab == RegTab::Subscriptions {
            self.subscriptions_tab(ui);
            return;
        }
        // The Flow tab is the chart alone, filling the screen.
        if self.reg_tab == RegTab::Flow {
            self.flow_tab(ui);
            return;
        }
        if self.reg_tab != RegTab::Transactions {
            self.category_chart(ui);
        }
        // The headings sit right under the filter bar, as in Quicken.
        if self.reg_tab == RegTab::Transactions {
            ui.add_space(-ui.spacing().item_spacing.y);
        } else {
            ui.add_space(4.0);
        }
        // With several sort levels: what they are, and a way back to one.
        if self.reg_sort.len() > 1 {
            let mut reset = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add_space(8.0);
                ui.label(RichText::new("Sorted by").color(MUTED));
                for (i, (c, desc)) in self.reg_sort.iter().enumerate() {
                    if i > 0 {
                        ui.label(RichText::new("›").color(MUTED));
                    }
                    let arrow = if *desc { "↓" } else { "↑" };
                    ui.label(RichText::new(format!("{} {}", c.name(), arrow)).color(ACCENT).strong());
                }
                ui.add_space(8.0);
                let b = ui.add(egui::Button::new(RichText::new("Reset Sort").color(ACCENT)).frame(false));
                if b.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Back to newest first").clicked() {
                    reset = true;
                }
                ui.label(RichText::new("·  Shift-click a heading to add or reverse a level").color(MUTED).size(12.5));
            });
            if reset {
                self.reg_sort = vec![(SortCol::Date, true)];
            }
        }
        self.register_table(ui, &rows);
    }

    /// The Accounts pull-down of the filter row: All Accounts, each heading,
    /// each kind and each account, as in the sidebar.
    pub(super) fn account_picker(&mut self, ui: &mut egui::Ui, width: f32) {
        let acct_label = match (self.acct_filter, self.scope) {
            (Some(id), _) => self.ledger.account_name(id),
            (None, Some(s)) => format!("All {} Accounts", s.title()),
            (None, None) => "All Accounts".into(),
        };
        let mut pick: Option<Option<u32>> = None;
        let mut pick_scope: Option<Scope> = None;
        egui::ComboBox::from_id_salt("acct_filter").width(width).height(500.0).selected_text(acct_label).show_ui(ui, |ui| {

            if ui.selectable_label(self.acct_filter.is_none() && self.scope.is_none(), "All Accounts").clicked() {
                pick = Some(None);
            }
            // Each heading, then its kinds, then their accounts, as in the sidebar.
            for group in LIST_GROUPS {
                if !self.ledger.accounts.iter().any(|a| !a.closed && a.kind.list_group() == group) {
                    continue;
                }
                ui.separator();
                let s = Scope::Group(group);
                if ui.selectable_label(self.acct_filter.is_none() && self.scope == Some(s), format!("All {group} Accounts")).clicked() {
                    pick_scope = Some(s);
                }
                for kind in AccountKind::LIST_ORDER.iter().copied().filter(|k| k.list_group() == group) {
                    let accts = self.list_accounts(kind);
                    if accts.is_empty() {
                        continue;
                    }
                    let s = Scope::Kind(kind);
                    if ui.selectable_label(self.acct_filter.is_none() && self.scope == Some(s), format!("  All {} Accounts", kind.label())).clicked() {
                        pick_scope = Some(s);
                    }
                    for a in accts {
                        if ui.selectable_label(self.acct_filter == Some(a.id), format!("      {}", a.name)).clicked() {
                            pick = Some(Some(a.id));
                        }
                    }
                }
            }
        });
        if let Some(p) = pick {
            self.open_register(p);
        }
        if let Some(s) = pick_scope {
            self.open_scope(s);
        }
    }

    fn category_chart(&mut self, ui: &mut egui::Ui) {
        let spending = self.reg_tab == RegTab::Spending;
        // Each part with its full category (true), or the label a transfer or
        // an uncategorized line shows (false).
        let mut raw: Vec<(String, f64, bool)> = Vec::new();
        for r in self.visible_rows(false) {
            let t = &self.ledger.transactions[r.txn];
            if t.splits.is_empty() {
                if t.transfer.is_some() || t.category.is_empty() {
                    raw.push((self.category_text(t, r.account), r.amount, false));
                } else {
                    raw.push((t.category.clone(), r.amount, true));
                }
            } else {
                for s in t.splits.iter().filter(|s| (self.ledger.category_kind(&s.category) == Some(CatKind::Income)) != spending) {
                    raw.push((Self::part_name(&s.category), s.amount, !s.category.is_empty()));
                }
            }
        }
        // Slices are top categories, as Quicken's are; but when everything is
        // under one top category (income usually is all "Income"), its
        // subcategories instead, so the ring shows how it divides.
        let tops: std::collections::BTreeSet<&str> = raw.iter().filter(|p| p.2).map(|p| cat_top(&p.0)).collect();
        let single = tops.iter().next().copied().filter(|t| tops.len() == 1 && self.ledger.has_subcategories(t)).map(str::to_string);
        let mut slices: Vec<Slice> = Vec::new();
        for (full, amount, is_cat) in raw {
            let (name, label) = match (&single, is_cat) {
                (Some(top), true) if full.contains(':') => {
                    let child = full.split(':').take(2).collect::<Vec<_>>().join(":");
                    let label = cat_leaf(&child).to_string();
                    (child, label)
                }
                (Some(top), true) => (top.clone(), format!("{} (general)", cat_leaf(top))),
                (None, true) => (cat_top(&full).to_string(), cat_top(&full).to_string()),
                (_, false) => (full.clone(), full),
            };
            let v = if spending { -amount } else { amount };
            match slices.iter_mut().find(|s| s.name == name) {
                Some(s) => {
                    s.count += 1;
                    s.value += v;
                }
                None => slices.push(Slice { name, label, count: 1, value: v }),
            }
        }
        // The ring keeps largest-first order (and so each category's colour)
        // whatever order the table is sorted in.
        slices.sort_by(|a, b| b.value.total_cmp(&a.value));
        let charted: f64 = slices.iter().filter(|s| s.value > 0.0).map(|s| s.value).sum();
        let (sort_col, desc) = self.cat_sort;
        let mut order: Vec<usize> = (0..slices.len()).collect();
        order.sort_by(|&a, &b| {
            let (x, y) = (&slices[a], &slices[b]);
            let o = match sort_col {
                CatCol::Category => x.label.to_lowercase().cmp(&y.label.to_lowercase()),
                CatCol::Count => x.count.cmp(&y.count),
                // Percent is the value's share, so it sorts the same way.
                CatCol::Value | CatCol::Percent => x.value.total_cmp(&y.value),
            };
            // Ties keep the ring's order.
            (if desc { o.reverse() } else { o }).then(a.cmp(&b))
        });
        let chosen = slices.iter().position(|s| self.cat_filter.as_deref() == Some(s.name.as_str()));
        let mut pick: Option<Option<String>> = None;
        let mut sort_click: Option<CatCol> = None;
        let mut row_hover: Option<usize> = None;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.set_height(300.0);
            // The ring and its total; a slice opens its transactions like a table row.
            let (rect, ring) = ui.allocate_exact_size(egui::vec2(330.0, 300.0), Sense::click());
            let title = if spending { "Spending" } else { "Income" };
            ui.painter().text(rect.left_top() + egui::vec2(16.0, 4.0), egui::Align2::LEFT_TOP, title, FontId::proportional(15.0), MUTED);
            let center = egui::pos2(rect.center().x, rect.top() + 140.0);
            let values: Vec<f64> = slices.iter().map(|s| s.value).collect();
            let (outer, inner) = (112.0, 56.0);
            let wedge = ring.hover_pos().and_then(|p| donut_slice_at(center, outer, inner, &values, p));
            if let Some(i) = wedge {
                let s = &slices[i];
                let pct = if charted > 0.0 { s.value / charted * 100.0 } else { 0.0 };
                let verb = if chosen == Some(i) { "Click to show every category" } else { "Click to show only these transactions" };
                let ring = ring.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
                ring.on_hover_text(format!("{}  ·  {}  ·  {:.2}%\n{} transaction{}\n{verb}", s.label, money(s.value), pct, s.count, if s.count == 1 { "" } else { "s" }));
            }
            if ring.clicked()
                && let Some(i) = wedge
            {
                pick = Some(if chosen == Some(i) { None } else { Some(slices[i].name.clone()) });
            }
            ui.painter().text(egui::pos2(center.x, rect.top() + 262.0), egui::Align2::CENTER_CENTER, money(charted), semibold_font(24.0), NAVY);
            if slices.iter().any(|s| s.value < 0.0) {
                ui.painter().text(egui::pos2(center.x, rect.top() + 288.0), egui::Align2::CENTER_CENTER, "Negative values not charted", FontId::proportional(14.0), MUTED);
            }
            ui.add_space(16.0);
            // The category table.
            ui.vertical(|ui| {
                let width = ui.available_width().min(780.0);
                let cols = |r: egui::Rect| (r.left() + 34.0, r.left() + width * 0.62, r.left() + width * 0.82, r.right() - 6.0);
                let (hr, _) = ui.allocate_exact_size(egui::vec2(width, 26.0), Sense::hover());
                let (cn, cc, cv, cp) = cols(hr);
                // Each heading sorts; the sorted one is blue with a chevron.
                let spans = [(cn - 34.0, cc - width * 0.28), (cc - width * 0.24, cc), (cc + 4.0, cv), (cv + 4.0, cp + 6.0)];
                for (k, c) in CatCol::ORDER.into_iter().enumerate() {
                    let (x0, x1) = spans[k];
                    let r = egui::Rect::from_min_max(egui::pos2(x0, hr.top()), egui::pos2(x1, hr.bottom()));
                    let resp = ui.interact(r, ui.scope_id().with(("cat_sort", k)), Sense::click());
                    let sorted = c == sort_col;
                    let hc = if sorted { ACCENT } else if resp.hovered() { Color32::from_gray(30) } else { Color32::from_gray(90) };
                    let hf = if sorted { semibold_font(11.5) } else { FontId::proportional(11.5) };
                    let p = ui.painter();
                    let (x, align) = match c {
                        CatCol::Category => (cn, egui::Align2::LEFT_CENTER),
                        CatCol::Count => (cc - if sorted { 14.0 } else { 0.0 }, egui::Align2::RIGHT_CENTER),
                        CatCol::Value => (cv - if sorted { 14.0 } else { 0.0 }, egui::Align2::RIGHT_CENTER),
                        CatCol::Percent => (cp - if sorted { 14.0 } else { 0.0 }, egui::Align2::RIGHT_CENTER),
                    };
                    let g = p.text(egui::pos2(x, hr.center().y), align, c.label(), hf, hc);
                    if sorted {
                        let cx = if c == CatCol::Category { g.right() + 9.0 } else { x + 8.0 };
                        super::home::chevron(p, egui::pos2(cx, hr.center().y), desc, ACCENT);
                    }
                    let tip = format!("Sort by {}", c.label().to_lowercase());
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                        sort_click = Some(c);
                    }
                }
                ui.painter().hline(hr.x_range(), hr.bottom(), Stroke::new(1.0, LINE));
                egui::ScrollArea::vertical().id_salt("cat_table").max_height(268.0).show(ui, |ui| {
                    if slices.is_empty() {
                        ui.label(RichText::new("Nothing in this view yet.").color(MUTED));
                    }
                    for &i in &order {
                        let s = &slices[i];
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(width, 32.0), Sense::click());
                        let (cn, cc, cv, cp) = cols(r);
                        let p = ui.painter();
                        let selected = chosen == Some(i);
                        if resp.hovered() {
                            row_hover = Some(i);
                        }
                        if selected {
                            p.rect_filled(r, 3.0, Color32::from_rgb(0xd3, 0xe3, 0xfa));
                        } else if resp.hovered() || wedge == Some(i) {
                            p.rect_filled(r, 3.0, Color32::from_gray(245));
                        }
                        let col = slice_color(i);
                        p.circle_filled(egui::pos2(r.left() + 16.0, r.center().y), 7.0, col);
                        let f = FontId::proportional(15.5);
                        let dark = Color32::from_gray(20);
                        p.text(egui::pos2(cn, r.center().y), egui::Align2::LEFT_CENTER, &s.label, f.clone(), dark);
                        p.text(egui::pos2(cc, r.center().y), egui::Align2::RIGHT_CENTER, s.count.to_string(), f.clone(), dark);
                        p.text(egui::pos2(cv, r.center().y), egui::Align2::RIGHT_CENTER, money(s.value), f.clone(), amount_color(s.value));
                        let pct = if charted > 0.0 && s.value > 0.0 { format!("{:.2}%", s.value / charted * 100.0) } else { "—".into() };
                        let g = p.layout_no_wrap(pct, f, dark);
                        let badge = egui::Rect::from_min_max(
                            egui::pos2(cp - g.size().x - 10.0, r.center().y - 12.0),
                            egui::pos2(cp + 2.0, r.center().y + 12.0),
                        );
                        if s.value > 0.0 {
                            p.rect_filled(badge, 3.0, col.gamma_multiply(0.75));
                        }
                        p.galley(egui::pos2(badge.left() + 5.0, r.center().y - g.size().y / 2.0), g, dark);
                        p.hline(r.x_range(), r.bottom(), Stroke::new(1.0, Color32::from_gray(238)));
                        if resp.on_hover_text("Click to show only this category").clicked() {
                            pick = Some(if selected { None } else { Some(s.name.clone()) });
                        }
                    }
                });
            });
            // Drawn last, so a table row under the pointer can lift its slice too.
            donut_with(ui, center, outer, inner, &values, chosen, wedge.or(row_hover));
        });
        if let Some(p) = pick {
            self.cat_filter = p;
        }
        if let Some(c) = sort_click {
            self.cat_sort = if c == sort_col { (c, !desc) } else { (c, c.starts_descending()) };
        }
    }

    fn register_table(&mut self, ui: &mut egui::Ui, rows: &[Row]) {
        let all = self.acct_filter.is_none();
        let mut clicked: Option<(u64, u32, usize)> = None;
        let mut double: Option<(u64, u32)> = None;
        // A right-click on a line, and what its menu chose (Edit or Delete).
        let mut right: Option<(u64, u32)> = None;
        let mut menu_act: Option<RowMenu> = None;
        let mut hook_menu: Option<(egui::Pos2, usize)> = None;
        // Where the Category column is, so a double-click there starts in the category field.
        let mut cat_column: Option<egui::Rangef> = None;
        let mut toggle: Option<usize> = None;
        let selected = self.selected;
        let selected_acct = self.selected_acct;
        let multi = self.multi.clone();
        // The row being edited replaces its line; a new one goes on top.
        let mut form = self.form.take();
        let mut items: Vec<Option<usize>> = (0..rows.len()).map(Some).collect();
        let mut edit_at: Option<usize> = None;
        if let Some(f) = &form {
            let txns = &self.ledger.transactions;
            let pos = f.editing.and_then(|id| {
                rows.iter()
                    .position(|r| txns[r.txn].id == id && r.account == f.account)
                    .or_else(|| rows.iter().position(|r| txns[r.txn].id == id))
            });
            match pos {
                Some(p) => items[p] = None,
                None => items.insert(0, None),
            }
            edit_at = Some(pos.unwrap_or(0));
        }
        let scroll_to = edit_at.filter(|_| form.as_ref().is_some_and(|f| f.scroll));
        if let Some(f) = form.as_mut() {
            f.scroll = false;
        }
        // A line picked elsewhere (Home, Subscriptions, Undelete) is brought
        // into view once; the register otherwise keeps where it was scrolled,
        // which could leave the picked line out of sight.
        let reveal = if std::mem::take(&mut self.reg_reveal) && scroll_to.is_none() {
            let txns = &self.ledger.transactions;
            self.selected
                .and_then(|id| {
                    rows.iter()
                        .position(|r| txns[r.txn].id == id && Some(r.account) == self.selected_acct)
                        .or_else(|| rows.iter().position(|r| txns[r.txn].id == id))
                })
                .map(|p| items.iter().position(|it| *it == Some(p)).unwrap_or(p))
        } else {
            None
        };
        let scroll_to = scroll_to.or(reveal);
        let clip = ui.clip_rect();
        let body_top = ui.cursor().top() + 26.0 + ui.spacing().item_spacing.y;
        let body_clip = egui::Rect::from_min_max(egui::pos2(clip.left(), body_top.max(clip.top())), clip.max);
        // The selection band stays within the table's own width.
        let sel_clip = body_clip.intersect(ui.max_rect().expand2(egui::vec2(0.0, 4000.0)));
        let mut out = entry::EditOutcome::default();
        let mut table = TableBuilder::new(ui)
            .striped(true)
            .resizable(false)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact(26.0))
            .column(Column::exact(90.0))
            .column(Column::exact(70.0))
            .column(Column::remainder().at_least(120.0).clip(true))
            .column(Column::exact(if all { 180.0 } else { 220.0 }).clip(true))
            .column(Column::exact(100.0))
            .column(Column::exact(if all { 116.0 } else { 124.0 }));
        if all {
            table = table.column(Column::exact(160.0).clip(true));
        }
        // A list opened from the Flow chart starts at its top, not wherever
        // the register was last scrolled.
        let to_top = std::mem::take(&mut self.reg_to_top);
        if let Some(i) = scroll_to {
            table = table.scroll_to_row(i, Some(Align::Center));
        } else if to_top && !items.is_empty() {
            table = table.scroll_to_row(0, Some(Align::TOP));
        }
        let mut names = vec!["", "DATE", "CHECK #", "PAYEE", "CATEGORY", "AMOUNT", "BALANCE"];
        if all {
            names.push("ACCOUNT");
        }
        let levels = self.reg_sort.clone();
        let multi_sort = levels.len() > 1;
        let mut sort_click: Option<(SortCol, bool)> = None;
        table
            .header(26.0, |mut h| {
                for (i, name) in names.iter().enumerate() {
                    let this = SortCol::ORDER[i];
                    let level = levels.iter().position(|(c, _)| *c == this);
                    let sorted = level.is_some();
                    let sort_desc = level.is_some_and(|l| levels[l].1);
                    // The first level is drawn strong; later ones lighter.
                    let first = level == Some(0);
                    let last = i + 1 == names.len();
                    let (_, resp) = h.col(|ui| {
                        let color = if sorted { ACCENT } else { Color32::from_gray(80) };
                        let rule = if first { ACCENT } else { ACCENT.gamma_multiply(0.5) };
                        let text = if sorted { col_header(name, color).font(semibold_font(10.5)) } else { col_header(name, color) };
                        let r = ui.max_rect();
                        // Quicken's heading row: a thin rule above and below
                        // across the whole table, and a short divider at each
                        // column's right edge.
                        let (sx, sy) = (ui.spacing().item_spacing.x / 2.0, ui.spacing().item_spacing.y);
                        let line = Stroke::new(1.0, Color32::from_gray(212));
                        let span = r.left() - sx..=r.right() + sx;
                        // Each cell clips to itself; the rules reach into the gaps between cells.
                        let mut p = ui.painter().clone();
                        p.set_clip_rect(clip);
                        p.hline(span.clone(), r.top(), line);
                        p.hline(span.clone(), r.bottom() + sy / 2.0, line);
                        if !last {
                            p.vline(r.right() + sx, r.top() + 6.0..=r.bottom() - 6.0, line);
                        }
                        // The sorted column: a blue rule above it and a chevron
                        // at its right edge (down: descending, up: ascending).
                        let numeric = i == 5 || i == 6;
                        let chevron_w = match (sorted && i != 0, multi_sort) {
                            (true, true) => 30.0,
                            (true, false) => 20.0,
                            _ => 0.0,
                        };
                        if numeric {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(chevron_w);
                                ui.label(text);
                            });
                        } else if i == 0 {
                            ui.painter().circle_filled(r.center(), 3.5, if sorted { ACCENT } else { Color32::from_gray(70) });
                        } else {
                            ui.label(text);
                        }
                        if let Some(l) = level {
                            p.hline(span, r.top() + 0.5, Stroke::new(2.0, rule));
                            if i != 0 {
                                let c = egui::pos2(r.right() - 8.0, r.center().y);
                                let (dy, w) = (if sort_desc { 3.0 } else { -3.0 }, 5.5);
                                let pts = vec![egui::pos2(c.x - w, c.y - dy), egui::pos2(c.x, c.y + dy), egui::pos2(c.x + w, c.y - dy)];
                                ui.painter().add(egui::Shape::line(pts, Stroke::new(1.3, rule)));
                            }
                            // With more than one level, each sorted heading shows its level number.
                            if multi_sort {
                                let at = if i == 0 { egui::pos2(r.center().x + 8.0, r.center().y - 4.0) } else { egui::pos2(r.right() - 20.0, r.center().y) };
                                ui.painter().text(at, Align2::CENTER_CENTER, (l + 1).to_string(), semibold_font(10.0), rule);
                            }
                        }
                    });
                    let dir = if sort_desc { "descending" } else { "ascending" };
                    let col_name = this.name().to_lowercase();
                    let tip = match level {
                        Some(l) if multi_sort => format!("Sort level {} by {col_name}, {dir}. Shift-click to reverse it; click to sort by {col_name} only.", l + 1),
                        Some(_) => format!("Sorted by {col_name}, {dir}. Click to reverse. Shift-click another heading to sort within it."),
                        None => format!("Sort by {col_name}. Shift-click to add it as the next sort level."),
                    };
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
                    if resp.clicked() {
                        let add = resp.ctx.input(|i| i.modifiers.shift || i.modifiers.command);
                        sort_click = Some((this, add));
                    }
                }
            })
            .body(|body| {
                let edit_h = form.as_ref().map(|f| f.row_height()).unwrap_or(entry::EDIT_ROW_HEIGHT);
                let heights = items.iter().map(|i| if i.is_none() { edit_h } else { 28.0 });
                body.heterogeneous_rows(heights, |mut row| {
                    let Some(ri) = items[row.index()] else {
                        if let Some(f) = form.as_mut() {
                            entry::edit_row(&self.ledger, f, &mut row, all, body_clip, &mut out);
                        }
                        return;
                    };
                    let r = &rows[ri];
                    let t = &self.ledger.transactions[r.txn];
                    // The other side of a transfer being edited stays unhighlighted.
                    let being_edited = form.as_ref().and_then(|f| f.editing) == Some(t.id);
                    // The selected line is a solid dark-blue band with white text,
                    // the same as a selected report.
                    let hl = if multi.len() > 1 {
                        multi.contains(&t.id) && !being_edited
                    } else {
                        selected == Some(t.id) && selected_acct.is_none_or(|a| a == r.account) && !being_edited
                    };
                    let last_col = if all { 7 } else { 6 };
                    let mut col = 0;
                    let mut band = |ui: &egui::Ui| {
                        if hl {
                            let cell = ui.max_rect();
                            let left = if col == 0 { sel_clip.left() } else { cell.left() - ui.spacing().item_spacing.x };
                            let right = if col == last_col { sel_clip.right() } else { cell.right() };
                            let mut p = ui.painter().clone();
                            p.set_clip_rect(sel_clip);
                            // Reach half the row spacing up and down (as the grid's stripes do), so
                            // neighbouring selected rows join into one solid block like Quicken's.
                            let gap = ui.spacing().item_spacing.y / 2.0 + 0.5;
                            let ys = egui::Rangef::new(cell.top() - gap, cell.bottom() + gap);
                            p.rect_filled(egui::Rect::from_x_y_ranges(left..=right, ys), 0.0, entry::EDIT_BLUE);
                        }
                        col += 1;
                    };
                    let text = if hl { Color32::WHITE } else { Color32::from_gray(20) };
                    let soft = if hl { Color32::from_rgb(0xc9, 0xd7, 0xef) } else { MUTED };
                    let plus = if hl { Color32::from_rgb(0xa8, 0xf0, 0xb4) } else { GREEN };
                    row.col(|ui| {
                        band(ui);
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), Sense::click());
                        let c = rect.center();
                        match (t.cleared, hl) {
                            (Cleared::No, false) => ui.painter().circle_filled(c, 4.5, DOT_BLUE),
                            (Cleared::No, true) => ui.painter().circle_filled(c, 4.5, Color32::WHITE),
                            (Cleared::Cleared, _) => ui.painter().circle_stroke(c, 4.0, Stroke::new(1.5, if hl { Color32::WHITE } else { Color32::from_gray(150) })),
                            (Cleared::Reconciled, _) => ui.painter().circle_filled(c, 4.5, plus),
                        };
                        let tip = match t.cleared {
                            Cleared::No => "New, not cleared yet. Click to mark cleared.",
                            Cleared::Cleared => "Cleared. Click to mark reconciled.",
                            Cleared::Reconciled => "Reconciled. Click to mark not cleared.",
                        };
                        if resp.on_hover_text(tip).clicked() {
                            toggle = Some(r.txn);
                        }
                    });
                    row.col(|ui| {
                        band(ui);
                        ui.label(RichText::new(t.date.format("%m/%d/%y").to_string()).color(text));
                    });
                    row.col(|ui| {
                        band(ui);
                        ui.label(RichText::new(&t.number).color(text));
                    });
                    row.col(|ui| {
                        band(ui);
                        ui.label(RichText::new(&t.payee).color(text));
                        if !t.memo.is_empty() {
                            ui.label(RichText::new(&t.memo).color(soft));
                        }
                    });
                    row.col(|ui| {
                        band(ui);
                        cat_column = Some(ui.max_rect().x_range());
                        if t.category.is_empty() && t.transfer.is_none() {
                            ui.label(italic("Uncategorized").color(soft));
                        } else {
                            // A subcategory shows its own name, as in Quicken's
                            // register; the full "Parent:Sub" path is on hover.
                            let plain = t.transfer.is_none() && t.splits.is_empty();
                            let shown = if plain { cat_leaf(&t.category).to_string() } else { self.category_text(t, r.account) };
                            let l = ui.label(RichText::new(shown).color(text));
                            let l = if plain && cat_depth(&t.category) > 0 { l.on_hover_text(&t.category) } else { l };
                            if !t.splits.is_empty() {
                                let lines: Vec<String> =
                                    t.splits.iter().map(|s| format!("{}  {}", Self::part_name(&s.category), num(s.amount))).collect();
                                l.on_hover_text(lines.join("\n"));
                            }
                        }
                    });
                    row.col(|ui| {
                        band(ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let c = if r.amount > 0.0 { plus } else { text };
                            ui.label(RichText::new(num(r.amount)).color(c));
                        });
                    });
                    row.col(|ui| {
                        band(ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let c = if hl { soft } else { Color32::from_gray(120) };
                            ui.label(italic(num(r.balance)).color(c));
                        });
                    });
                    if all {
                        row.col(|ui| {
                            band(ui);
                            ui.label(RichText::new(self.ledger.account_name(r.account)).color(text));
                        });
                    }
                    let resp = row.response();
                    if resp.double_clicked() {
                        double = Some((t.id, r.account));
                    } else if resp.clicked() {
                        clicked = Some((t.id, r.account, ri));
                    } else if resp.secondary_clicked() {
                        right = Some((t.id, r.account));
                    }
                    // Right-click: Edit or Delete the selected lines (this one, if it
                    // isn't among them), as Quicken's register menu offers.
                    let n = if multi.len() > 1 && multi.contains(&t.id) { multi.len() } else { 1 };
                    // CHECKEN_ROW_MENU=1 opens the menu on the group's first line (for checks).
                    if n > 1 && multi.first() == Some(&t.id) && row_menu_hook() {
                        hook_menu = Some((resp.rect.left_top() + egui::vec2(300.0, 14.0), n));
                    }
                    resp.context_menu(|ui| row_menu_items(ui, n, &mut menu_act));
                });
            });
        // (Escape in the New Category window closes only that window.)
        if !self.category_dialog_open() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            out.cancel = true;
            // With no line being edited, Escape lets a group of lines go.
            if form.is_none() && self.multi.len() > 1 {
                self.multi.clear();
                self.note_selection();
            }
        }
        // ⌘A selects every line showing (when no field has the cursor).
        if form.is_none()
            && self.multi_edit.is_none()
            && ui.memory(|m| m.focused().is_none())
            && !rows.is_empty()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A))
        {
            let txns = &self.ledger.transactions;
            self.multi = rows.iter().map(|r| txns[r.txn].id).collect();
            self.selected = Some(txns[rows[0].txn].id);
            self.selected_acct = Some(rows[0].account);
            self.note_selection();
        }
        if let Some(f) = form {
            self.finish_edit(f, out);
        }
        if let Some((at, n)) = hook_menu.filter(|(at, _)| at.is_finite()) {
            egui::Area::new(egui::Id::unique("row_menu_hook")).order(egui::Order::Tooltip).fixed_pos(at).show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| row_menu_items(ui, n, &mut menu_act));
            });
        }
        if let Some(act) = menu_act {
            self.row_menu(act);
        }
        if rows.is_empty() && self.form.is_none() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("No transactions match. Try Clear Filters, or click New below to add one.").color(MUTED));
            });
        }
        // A heading click sorts by that column alone (the sorted one reverses).
        // Shift-click (or ⌘-click) adds the column as the next sort level, or
        // reverses it if it's already a level.
        if let Some((c, add)) = sort_click {
            let at = self.reg_sort.iter().position(|(x, _)| *x == c);
            if add {
                match at {
                    Some(l) => self.reg_sort[l].1 = !self.reg_sort[l].1,
                    None => {
                        // Sorting by Date first means nothing below it could
                        // ever matter, so a newly added level replaces it.
                        if self.reg_sort == [(SortCol::Date, true)] {
                            self.reg_sort.clear();
                        }
                        self.reg_sort.push((c, c.starts_descending()));
                    }
                }
            } else {
                self.reg_sort = match (self.reg_sort.as_slice(), at) {
                    ([(_, desc)], Some(0)) => vec![(c, !desc)],
                    _ => vec![(c, c.starts_descending())],
                };
            }
        }
        if let Some(i) = toggle {
            let t = &mut self.ledger.transactions[i];
            t.cleared = t.cleared.next();
            self.dirty = true;
        } else if let Some((id, acct)) = double {
            if self.leave_edit() {
                self.selected = Some(id);
                self.selected_acct = Some(acct);
                self.edit_transaction(id);
                if let Some(f) = self.form.as_mut() {
                    f.scroll = false;
                }
                let x = ui.input(|i| i.pointer.interact_pos()).map(|p| p.x);
                if x.is_some_and(|x| cat_column.is_some_and(|c| c.contains(x))) {
                    self.focus_category();
                }
            }
        } else if let Some((id, acct)) = right {
            // A right-click on a line outside the group selects just that line.
            if !(self.multi.len() > 1 && self.multi.contains(&id)) && self.selected != Some(id) && self.leave_edit() {
                self.multi.clear();
                self.selected = Some(id);
                self.selected_acct = Some(acct);
                self.confirm_delete = false;
                self.note_selection();
            }
        } else if let Some((id, acct, ri)) = clicked {
            let m = ui.input(|i| i.modifiers);
            if self.leave_edit() {
                let txns = &self.ledger.transactions;
                let anchor = self.selected.and_then(|a| rows.iter().position(|r| txns[r.txn].id == a));
                if m.command {
                    // ⌘-click adds a line to the group, or takes it out.
                    if self.multi.is_empty()
                        && let Some(s) = self.selected
                    {
                        self.multi.insert(s);
                    }
                    if !self.multi.remove(&id) {
                        self.multi.insert(id);
                        self.selected = Some(id);
                        self.selected_acct = Some(acct);
                    }
                    if self.multi.len() <= 1 {
                        self.selected = self.multi.iter().next().copied();
                        self.multi.clear();
                    }
                } else if let (true, Some(a)) = (m.shift, anchor) {
                    // Shift-click: every line from the selected one to this one.
                    let (lo, hi) = (a.min(ri), a.max(ri));
                    self.multi = rows[lo..=hi].iter().map(|r| txns[r.txn].id).collect();
                    if self.multi.len() <= 1 {
                        self.multi.clear();
                    }
                } else {
                    self.multi.clear();
                    self.selected = Some(id);
                    self.selected_acct = Some(acct);
                }
                self.confirm_delete = false;
                self.note_selection();
            }
        }
    }

    /// The right-click menu's choice, for the selected lines.
    fn row_menu(&mut self, act: RowMenu) {
        let picked = self.selection();
        match act {
            RowMenu::Edit if picked.len() > 1 => self.open_multi_edit(),
            RowMenu::Edit => {
                if let Some(&id) = picked.first()
                    && self.leave_edit()
                {
                    self.edit_transaction(id);
                    if let Some(f) = self.form.as_mut() {
                        f.scroll = false;
                    }
                }
            }
            RowMenu::Remove if !picked.is_empty() => self.pending_delete_txns = Some(picked),
            RowMenu::Remove => {}
        }
    }

    pub(super) fn register_toolbar_left(&mut self, ui: &mut egui::Ui) {
        if toolbar_button(ui, Icon::New, "New", true, false).on_hover_text("Add a transaction (⌘N)").clicked() {
            self.new_transaction();
        }
        let picked = self.selection();
        let group = picked.len() > 1;
        let sel = if group { None } else { picked.first().copied() };
        let edit = toolbar_button(ui, Icon::Edit, "Edit", !picked.is_empty(), false);
        let edit = if group { edit.on_hover_text(format!("Change the {} selected transactions together", picked.len())) } else { edit };
        if edit.clicked() {
            if group {
                self.open_multi_edit();
            } else if let Some(id) = sel {
                self.edit_transaction(id);
            }
        }
        let can_split = sel.is_some() || self.form.is_some();
        if toolbar_button(ui, Icon::Split, "Split", can_split, false).on_hover_text("Split a transaction across categories").clicked() {
            self.split_selected();
        }
        let label = if self.confirm_delete { "Confirm" } else { "Delete" };
        let del = toolbar_button(ui, Icon::Delete, label, !picked.is_empty(), self.confirm_delete);
        let tip = if group { format!("Click twice to delete the {} selected transactions", picked.len()) } else { "Click twice to delete the selected transaction".into() };
        if del.on_hover_text(tip).clicked() && !picked.is_empty() {
            if self.confirm_delete {
                self.delete_txns(&picked);
            } else {
                self.confirm_delete = true;
            }
        }
        // Puts the most recent deletion back.
        let n = self.last_deleted.len();
        let tip = match n {
            0 => "Nothing deleted to put back".to_string(),
            1 => "Put back the transaction you just deleted (⌘Z)".to_string(),
            _ => format!("Put back the {n} transactions you just deleted (⌘Z)"),
        };
        if toolbar_button(ui, Icon::Undo, "Undelete", self.can_undelete(), false).on_hover_text(tip).clicked() {
            self.undelete();
        }
    }

    pub(super) fn register_toolbar_right(&mut self, ui: &mut egui::Ui) {
        let rec = toolbar_button(ui, Icon::Reconcile, "Reconcile", self.acct_filter.is_some(), false)
            .on_hover_text("Lock in every cleared transaction in this account");
        if rec.clicked() {
            if let Some(a) = self.acct_filter {
                let mut n = 0;
                for t in self.ledger.transactions.iter_mut().filter(|t| t.account == a || t.transfer == Some(a)) {
                    if t.cleared == Cleared::Cleared {
                        t.cleared = Cleared::Reconciled;
                        n += 1;
                    }
                }
                self.status = if n == 0 {
                    "Nothing to reconcile: mark transactions cleared first by clicking their dots.".into()
                } else {
                    self.dirty = true;
                    format!("Reconciled {n} transactions. Cleared balance {}.", money(self.cleared_bal(a)))
                };
            }
        }
        if toolbar_button(ui, Icon::Copy, "Copy", true, false).on_hover_text("Copy the shown transactions for a spreadsheet").clicked() {
            let mut out = String::from("Date,Check,Payee,Category,Memo,Amount,Balance,Account\n");
            for r in self.visible_rows(true) {
                let t = &self.ledger.transactions[r.txn];
                let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
                out += &format!(
                    "{},{},{},{},{},{:.2},{:.2},{}\n",
                    fmt_date(t.date),
                    q(&t.number),
                    q(&t.payee),
                    q(&self.category_text(t, r.account)),
                    q(&t.memo),
                    r.amount,
                    r.balance,
                    q(&self.ledger.account_name(r.account))
                );
            }
            ui.ctx().copy_text(out);
            self.status = "Copied the shown transactions. Paste them into a spreadsheet.".into();
        }
    }
}

/// What a line's right-click menu offers.
#[derive(Clone, Copy)]
enum RowMenu {
    Edit,
    Remove,
}

/// A line's right-click menu, for `n` selected lines.
fn row_menu_items(ui: &mut egui::Ui, n: usize, act: &mut Option<RowMenu>) {
    ui.set_min_width(190.0);
    // Plain menu lines (no button boxes), the width of the menu.
    let w = &mut ui.style_mut().visuals.widgets;
    w.inactive.weak_bg_fill = Color32::TRANSPARENT;
    w.inactive.bg_stroke = Stroke::NONE;
    ui.style_mut().spacing.button_padding = egui::vec2(8.0, 4.0);
    ui.style_mut().spacing.item_spacing.y = 2.0;
    let (edit, del) = if n > 1 {
        (format!("Edit {n} Transactions…"), format!("Delete {n} Transactions…"))
    } else {
        ("Edit Transaction".to_string(), "Delete Transaction…".to_string())
    };
    ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
        if ui.button(edit).clicked() {
            *act = Some(RowMenu::Edit);
            ui.close();
        }
        if ui.button(RichText::new(del).color(RED)).clicked() {
            *act = Some(RowMenu::Remove);
            ui.close();
        }
    });
}

/// CHECKEN_ROW_MENU=1: show the right-click menu open (for screenshots).
fn row_menu_hook() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("CHECKEN_ROW_MENU").as_deref() == Ok("1"))
}

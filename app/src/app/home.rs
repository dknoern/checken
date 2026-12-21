//! The Home screen: a dashboard of cards on a light grey page, laid out the
//! way Quicken's is (Budget, Income & Expense, Net Worth; Spending by
//! Category and Recent Transactions; Account Balances, Top Spending Payees
//! and Uncategorized Transactions). The cards aren't configurable yet.
//!
//! Recent Transactions can be searched, sorted by clicking a column heading
//! (click again to reverse) and scrolled through every transaction in the
//! chosen period; only the lines on screen are drawn, so long lists stay quick.

use super::*;
use chrono::Datelike;
use egui::{Align2, FontId, Pos2, Rect, Sense, StrokeKind, UiBuilder, pos2, vec2};

/// The dashboard's page colour, behind the white cards.
pub const DASH_BG: Color32 = Color32::from_rgb(0xf2, 0xf3, 0xf5);
const CARD_LINE: Color32 = Color32::from_rgb(0xdc, 0xde, 0xe2);
const GAP: f32 = 14.0;
const PILL_BG: Color32 = Color32::from_rgb(0xe9, 0xf1, 0xfb);
const PILL_FG: Color32 = Color32::from_rgb(0x2f, 0x76, 0xc5);
const INCOME_BAR: Color32 = Color32::from_rgb(0x5b, 0x8d, 0xbd);
const EXPENSE_BAR: Color32 = Color32::from_rgb(0xa9, 0xca, 0xea);
const PAYEE_BAR: Color32 = Color32::from_rgb(0x2f, 0x5f, 0xb3);
/// The line opened in the register, in the register's own selection blue.
const PICKED: Color32 = Color32::from_rgb(0xd3, 0xe3, 0xfa);
/// A line under the pointer that opens something.
const HOVER: Color32 = Color32::from_rgb(0xee, 0xf4, 0xfc);

/// The column Recent Transactions is sorted by.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecentSort {
    Date,
    Payee,
    Category,
    Account,
    Amount,
}

impl RecentSort {
    fn label(self) -> &'static str {
        match self {
            RecentSort::Date => "DATE",
            RecentSort::Payee => "PAYEE",
            RecentSort::Category => "CATEGORY",
            RecentSort::Account => "ACCOUNT",
            RecentSort::Amount => "AMOUNT",
        }
    }
    /// Dates start newest first; everything else starts A–Z / smallest first.
    fn starts_descending(self) -> bool {
        self == RecentSort::Date
    }
}

/// How far back Recent Transactions looks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecentPeriod {
    Last30,
    Last90,
    ThisYear,
    /// All of last calendar year.
    LastYear,
    Last12Months,
    All,
    /// Dates the person picked (both included).
    Custom(NaiveDate, NaiveDate),
}

impl RecentPeriod {
    const ALL: [RecentPeriod; 6] =
        [RecentPeriod::Last30, RecentPeriod::Last90, RecentPeriod::ThisYear, RecentPeriod::LastYear, RecentPeriod::Last12Months, RecentPeriod::All];
    fn label(self) -> &'static str {
        match self {
            RecentPeriod::Last30 => "Last 30 Days",
            RecentPeriod::Last90 => "Last 90 Days",
            RecentPeriod::ThisYear => "This Year",
            RecentPeriod::LastYear => "Last Year",
            RecentPeriod::Last12Months => "Last 12 Months",
            RecentPeriod::All => "All Dates",
            RecentPeriod::Custom(..) => "Custom Dates",
        }
    }
    fn start(self, t: NaiveDate) -> Option<NaiveDate> {
        match self {
            RecentPeriod::Last30 => Some(t - chrono::Days::new(29)),
            RecentPeriod::Last90 => Some(t - chrono::Days::new(89)),
            RecentPeriod::ThisYear => NaiveDate::from_ymd_opt(t.year(), 1, 1),
            RecentPeriod::LastYear => NaiveDate::from_ymd_opt(t.year() - 1, 1, 1),
            RecentPeriod::Last12Months => Some(t - chrono::Months::new(12)),
            RecentPeriod::All => None,
            RecentPeriod::Custom(a, _) => Some(a),
        }
    }
    /// The last day shown: today, or the custom range's end.
    fn end(self, t: NaiveDate) -> NaiveDate {
        match self {
            RecentPeriod::Custom(_, b) => b,
            RecentPeriod::LastYear => NaiveDate::from_ymd_opt(t.year() - 1, 12, 31).unwrap_or(t),
            _ => t,
        }
    }
}

/// What the Recent Transactions card remembers between frames.
pub struct HomeState {
    pub search: String,
    pub sort: (RecentSort, bool),
    pub period: RecentPeriod,
    /// The Spending by Category card's dates (This Month to start).
    pub spend_dates: register::DateFilter,
    /// The Budget card's dates (This Month to start).
    pub budget_period: Period,
    /// The Uncategorized Transactions card's dates (Last 90 Days to start).
    pub uncat_dates: register::DateFilter,
    /// Opens one Income & Expense figure's breakdown at start (0 income,
    /// 1 expense, 2 net; CHECKEN_HOME_IE_DETAIL=income|expense|net, for checks).
    pub ie_detail_once: Option<usize>,
    /// Likewise for Net Worth's figures (0 net worth, 1 assets, 2 liabilities;
    /// CHECKEN_HOME_NW_DETAIL=networth|assets|liabilities, for checks).
    pub nw_detail_once: Option<usize>,
    /// Account Balances' sort: None keeps the sidebar's order (by type, then
    /// name); else the column and whether it runs descending.
    pub bal_sort: Option<(BalSort, bool)>,
    /// The Top Spending Payees card's dates (Quarter to Date to start).
    pub payee_dates: register::DateFilter,
    /// The Income & Expense card's dates (Last 3 Months to start).
    pub ie_period: Period,
    /// The Net Worth card's dates (Last 12 Months to start).
    pub nw_period: Period,
    /// The transaction last opened from the dashboard; it stays highlighted.
    pub picked: Option<u64>,
    /// Scroll the Recent / Uncategorized lists to it once, on the way back.
    pub scroll_recent: bool,
    pub scroll_uncat: bool,
}

impl Default for HomeState {
    /// Newest first over the last 90 days, as Quicken's card opens.
    /// CHECKEN_HOME_SORT=<date|payee|category|account|amount>[-up|-down],
    /// CHECKEN_HOME_SEARCH=<text> and CHECKEN_HOME_PERIOD=<30|90|year|12|all>
    /// set it for checks.
    fn default() -> Self {
        let sort = match std::env::var("CHECKEN_HOME_SORT") {
            Ok(v) => {
                let v = v.to_lowercase();
                let (name, dir) = v.split_once('-').map_or((v.as_str(), None), |(a, b)| (a, Some(b)));
                let col = match name {
                    "payee" => RecentSort::Payee,
                    "category" => RecentSort::Category,
                    "account" => RecentSort::Account,
                    "amount" => RecentSort::Amount,
                    _ => RecentSort::Date,
                };
                (col, dir.map_or(col.starts_descending(), |d| d == "down"))
            }
            Err(_) => (RecentSort::Date, true),
        };
        let period = match std::env::var("CHECKEN_HOME_PERIOD").as_deref() {
            Ok("30") => RecentPeriod::Last30,
            Ok("year") => RecentPeriod::ThisYear,
            Ok("last-year") => RecentPeriod::LastYear,
            Ok("12") => RecentPeriod::Last12Months,
            Ok("all") => RecentPeriod::All,
            _ => RecentPeriod::Last90,
        };
        HomeState {
            search: std::env::var("CHECKEN_HOME_SEARCH").unwrap_or_default(),
            sort,
            period,
            // CHECKEN_HOME_SPEND=<as CHECKEN_DATES> sets it for checks.
            spend_dates: std::env::var("CHECKEN_HOME_SPEND").ok().and_then(|v| register::DateFilter::parse(&v)).unwrap_or(register::DateFilter::ThisMonth),
            // CHECKEN_HOME_BUDGET=<as CHECKEN_HOME_IE>, CHECKEN_HOME_UNCAT=<as CHECKEN_DATES> (for checks).
            budget_period: std::env::var("CHECKEN_HOME_BUDGET").ok().and_then(|v| Period::parse(&v)).unwrap_or(Period::ThisMonth),
            uncat_dates: std::env::var("CHECKEN_HOME_UNCAT").ok().and_then(|v| register::DateFilter::parse(&v)).unwrap_or(register::DateFilter::Last90),
            ie_detail_once: match std::env::var("CHECKEN_HOME_IE_DETAIL").as_deref() {
                Ok("income") => Some(0),
                Ok("expense") => Some(1),
                Ok("net") => Some(2),
                _ => None,
            },
            nw_detail_once: match std::env::var("CHECKEN_HOME_NW_DETAIL").as_deref() {
                Ok("networth") => Some(0),
                Ok("assets") => Some(1),
                Ok("liabilities") => Some(2),
                _ => None,
            },
            // CHECKEN_HOME_BAL_SORT=<name|balance>[-up|-down] sorts Account Balances for checks.
            bal_sort: std::env::var("CHECKEN_HOME_BAL_SORT").ok().and_then(|v| {
                let (name, dir) = v.split_once('-').map_or((v.as_str(), None), |(a, b)| (a, Some(b)));
                let col = match name {
                    "name" => BalSort::Name,
                    "balance" => BalSort::Balance,
                    _ => return None,
                };
                Some((col, dir.map_or(col == BalSort::Balance, |d| d == "down")))
            }),
            // CHECKEN_HOME_PAYEES=<as CHECKEN_DATES> sets it for checks.
            payee_dates: std::env::var("CHECKEN_HOME_PAYEES").ok().and_then(|v| register::DateFilter::parse(&v)).unwrap_or(register::DateFilter::ThisQuarter),
            // CHECKEN_HOME_IE / CHECKEN_HOME_NW=month|last-month|3|ytd|12|all|custom:<from>:<to>.
            ie_period: std::env::var("CHECKEN_HOME_IE").ok().and_then(|v| Period::parse(&v)).unwrap_or(Period::Last3),
            nw_period: std::env::var("CHECKEN_HOME_NW").ok().and_then(|v| Period::parse(&v)).unwrap_or(Period::Last12),
            picked: None,
            scroll_recent: false,
            scroll_uncat: false,
        }
    }
}

/// An Account Balances column that sorts when its heading is clicked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum BalSort {
    Name,
    Balance,
}

/// Where a click on the dashboard leads.
enum Nav {
    View(View),
    Account(u32),
    Txn(u32, u64),
    /// All Transactions for one category this month (Spending by Category).
    Category(String),
    /// All Transactions for one payee this quarter (Top Spending Payees).
    Payee(String),
    /// One month's income (Income tab) or expenses (Spending tab), from a bar
    /// of Income & Expense: its first and last day inside the card's dates.
    Month { from: NaiveDate, to: NaiveDate, income: bool },
    /// The Budgets page at this month, with a way back to Home.
    Budget(NaiveDate),
}

/// Spending by Category's last slice, holding the smaller categories.
const OTHER: &str = "Other";
/// Top Spending Payees' name for lines with no payee (not searchable).
const NO_PAYEE: &str = "(No payee)";

#[derive(Clone, Copy)]
enum Card {
    Budget,
    IncomeExpense,
    NetWorth,
    Spending,
    Recent,
    Balances,
    Payees,
    Uncategorized,
}

impl Card {
    /// Left to right, top to bottom: Spending by Category first, Account
    /// Balances beside Recent Transactions, Budget on the third row.
    const ORDER: [Card; 8] = [
        Card::Spending,
        Card::IncomeExpense,
        Card::NetWorth,
        Card::Balances,
        Card::Recent,
        Card::Budget,
        Card::Payees,
        Card::Uncategorized,
    ];
    fn height(self) -> f32 {
        match self {
            Card::Budget | Card::IncomeExpense | Card::NetWorth => 300.0,
            Card::Spending | Card::Recent => 420.0,
            _ => 330.0,
        }
    }
    fn span(self) -> usize {
        if matches!(self, Card::Recent) { 2 } else { 1 }
    }
}

impl App {
    pub(super) fn home(&mut self, ui: &mut egui::Ui) {
        // The tab strip, as Quicken's dashboard has.
        ui.horizontal(|ui| {
            tab_pill(ui, "Dashboard", true);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(today().format("%A, %B %-d, %Y").to_string()).color(MUTED));
            });
        });
        ui.add_space(10.0);
        let mut nav: Option<Nav> = None;
        let mut area = egui::ScrollArea::vertical().id_salt("dashboard").auto_shrink([false, false]);
        // CHECKEN_HOME_SCROLL=<points> scrolls the dashboard down (for checks of the lower cards).
        if let Some(y) = std::env::var("CHECKEN_HOME_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
            area = area.vertical_scroll_offset(y);
        }
        area.show(ui, |ui| {
            let width = ui.available_width() - 4.0;
            let cols = if width >= 860.0 {
                3
            } else if width >= 560.0 {
                2
            } else {
                1
            };
            let col_w = (width - GAP * (cols as f32 - 1.0)) / cols as f32;
            // Lay the cards out in rows, left to right.
            let mut rows: Vec<Vec<Card>> = vec![Vec::new()];
            let mut used = 0;
            for c in Card::ORDER {
                let span = c.span().min(cols);
                if used + span > cols {
                    rows.push(Vec::new());
                    used = 0;
                }
                rows.last_mut().unwrap().push(c);
                used += span;
            }
            for row in rows {
                let h = row.iter().map(|c| c.height()).fold(0.0, f32::max);
                let (row_rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
                let mut x = row_rect.left();
                for c in row {
                    let span = c.span().min(cols) as f32;
                    let w = col_w * span + GAP * (span - 1.0);
                    let rect = Rect::from_min_size(pos2(x, row_rect.top()), vec2(w, h));
                    if let Some(n) = self.dash_card(ui, c, rect) {
                        nav = Some(n);
                    }
                    x += w + GAP;
                }
                ui.add_space(GAP - ui.spacing().item_spacing.y);
            }
        });
        match nav {
            Some(Nav::View(v)) => self.go(v),
            Some(Nav::Account(a)) => {
                // With a "‹ Back to Home" link over its register.
                self.open_register(Some(a));
                self.back_home = Some(Some(a));
            }
            Some(Nav::Txn(a, id)) => self.open_from_home(a, id),
            Some(Nav::Category(c)) => self.drill_down(self.home.spend_dates, Some(c), None),
            Some(Nav::Payee(p)) => self.drill_down(self.home.payee_dates, None, Some(p)),
            Some(Nav::Budget(m)) => {
                self.go(View::Budget);
                self.budget_month = m;
                self.back_home = Some(None);
            }
            Some(Nav::Month { from, to, income }) => {
                self.drill_down(register::DateFilter::Custom(from, to), None, None);
                self.reg_tab = if income { register::RegTab::Income } else { register::RegTab::Spending };
            }
            None => {}
        }
    }

    /// Opens All Transactions with only the lines behind a dashboard figure:
    /// one category over the card's dates, or one payee's (shown as the search,
    /// so it's plain to see and clear). "Other" in Spending by Category opens
    /// the Spending tab for the month. Back to Home returns.
    pub(super) fn drill_down(&mut self, dates: register::DateFilter, category: Option<String>, payee: Option<String>) {
        self.open_register(None);
        self.date_filter = dates;
        self.status_filter = register::StatusFilter::Any;
        self.selected = None;
        self.form = None;
        let other = category.as_deref() == Some(OTHER);
        self.reg_tab = if other { register::RegTab::Spending } else { register::RegTab::Transactions };
        self.cat_filter = category.filter(|_| !other);
        self.search = payee.unwrap_or_default();
        self.flow_ids = None;
        self.back_home = Some(None);
        self.back_report = None;
        self.back_subs = None;
        self.back_budget = None;
        self.back_categories = false;
        self.back_flow = None;
        self.flow_accts = None;
    }

    /// Opens a transaction picked on the dashboard in its account's register,
    /// selected, with a "Back to Home" link that returns to it.
    pub(super) fn open_from_home(&mut self, account: u32, id: u64) {
        self.open_register(Some(account));
        // Make sure the line passes the register's filters.
        if let Some(t) = self.ledger.transactions.iter().find(|t| t.id == id) {
            if !self.date_filter.keeps(t.date) {
                self.date_filter = register::DateFilter::All;
            }
            if !self.status_filter.keeps(t.cleared) {
                self.status_filter = register::StatusFilter::Any;
            }
        }
        self.search.clear();
        self.cat_filter = None;
        self.reg_tab = register::RegTab::Transactions;
        self.selected = Some(id);
        self.selected_acct = Some(account);
        // Scroll it into view: the register may still be scrolled elsewhere.
        self.reg_reveal = true;
        self.home.picked = Some(id);
        self.back_home = Some(Some(account));
        self.back_report = None;
        self.back_subs = None;
        self.back_budget = None;
        self.back_categories = false;
        self.back_flow = None;
        self.flow_accts = None;
    }

    /// The "Back to Home" link: the dashboard again, the transaction that was
    /// opened from it highlighted and scrolled into view.
    pub(super) fn back_to_home(&mut self) {
        self.go(View::Home);
        self.home.scroll_recent = true;
        self.home.scroll_uncat = true;
    }

    fn dash_card(&mut self, ui: &mut egui::Ui, card: Card, rect: Rect) -> Option<Nav> {
        match card {
            Card::Budget => self.budget_card(ui, rect),
            Card::IncomeExpense => self.income_expense_card(ui, rect),
            Card::NetWorth => self.net_worth_card(ui, rect),
            Card::Spending => self.spending_card(ui, rect),
            Card::Recent => self.recent_card(ui, rect),
            Card::Balances => self.balances_card(ui, rect),
            Card::Payees => self.payees_card(ui, rect),
            Card::Uncategorized => self.uncategorized_card(ui, rect),
        }
    }

    fn is_income_cat(&self, c: &str) -> bool {
        self.ledger.category_kind(c) == Some(CatKind::Income)
    }

    /// Income and spending between two dates (both positive).
    fn income_spending(&self, from: NaiveDate, to: NaiveDate) -> (f64, f64) {
        let actual = self.ledger.actuals(from, to);
        let income = actual.iter().filter(|(c, _)| self.is_income_cat(c)).map(|(_, v)| v).sum();
        let spent = actual.iter().filter(|(c, _)| !self.is_income_cat(c)).map(|(_, v)| v).sum();
        (income, spent)
    }

    fn budget_card(&mut self, ui: &mut egui::Ui, rect: Rect) -> Option<Nav> {
        // Budgets are by month, so the dates are the report choices (whole months).
        let (m0, m1) = self.home.budget_period.range(&self.ledger);
        let months = |a: NaiveDate, b: NaiveDate| {
            if first_of_month(a) == first_of_month(b) {
                a.format("%b %Y").to_string()
            } else if a.year() == b.year() {
                format!("{} – {}", a.format("%b"), b.format("%b %Y"))
            } else {
                format!("{} – {}", a.format("%b %Y"), b.format("%b %Y"))
            }
        };
        let (shell, mut body) = card_shell(ui, rect, "Budget", &months(m0, m1));
        let mut period = self.home.budget_period;
        card_period(ui, shell, &mut body, "budget_period", &mut period, &self.ledger);
        self.home.budget_period = period;
        let mut nav = None;
        // View Budget sits on the title line, leaving the subtitle line to the dates.
        let title_line = Rect::from_min_max(pos2(rect.left() + 120.0, rect.top() + 8.0), pos2(rect.right() - 16.0, rect.top() + 30.0));
        let mut top = child(ui, title_line, "budget_view", Layout::right_to_left(Align::Center));
        // Opens the Budgets page at the last month shown (never past this one).
        let open_at = first_of_month(m1.min(last_of_month(today())));
        if top.link(RichText::new("View Budget").size(13.0)).on_hover_text(format!("Open the budget for {}", open_at.format("%B %Y"))).clicked() {
            nav = Some(Nav::Budget(open_at));
        }
        let (income, spent) = self.income_spending(m0, m1);
        let plan = |kind: CatKind| -> f64 {
            self.ledger.categories.iter().filter(|c| c.kind == kind).map(|c| self.ledger.budgeted(&c.name, m0, m1)).sum()
        };
        let (plan_in, plan_out) = (plan(CatKind::Income), plan(CatKind::Expense));
        let mut b = child(ui, body, "budget_body", Layout::top_down(Align::Min));
        b.add_space(4.0);
        // The actual part of each bar opens those transactions (Income or
        // Spending tab over these months), with "‹ Back to Home".
        let when = months(m0, m1);
        if budget_bar(&mut b, "Budgeted Income", plan_in, income, GREEN_BAR, true, &format!("Show the income for {when}")) {
            nav = Some(Nav::Month { from: m0, to: m1, income: true });
        }
        b.add_space(14.0);
        if budget_bar(&mut b, "Budgeted Expenses", plan_out, spent, if spent > plan_out + 0.004 { RED_BAR } else { BLUE_BAR }, false, &format!("Show the expenses for {when}")) {
            nav = Some(Nav::Month { from: m0, to: m1, income: false });
        }
        nav
    }

    fn income_expense_card(&mut self, ui: &mut egui::Ui, rect: Rect) -> Option<Nav> {
        let (shell, mut body) = card_shell(ui, rect, "Income & Expense", "By month");
        let mut period = self.home.ie_period;
        card_period(ui, shell, &mut body, "ie_period", &mut period, &self.ledger);
        self.home.ie_period = period;
        // One pair of bars per month; the first and last months count only
        // the days inside the dates.
        let (from, to) = period.range(&self.ledger);
        let data: Vec<(NaiveDate, f64, f64)> = reports::months_in(from, to)
            .into_iter()
            .map(|m| {
                let (i, s) = self.income_spending(m.max(from), last_of_month(m).min(to));
                (m, i, s)
            })
            .collect();
        let foot_h = 44.0;
        let plot = Rect::from_min_max(body.min, pos2(body.right(), body.bottom() - foot_h - 6.0));
        let p = ui.painter().with_clip_rect(rect);
        let top = data.iter().map(|d| d.1.max(d.2)).fold(0.0, f64::max);
        let (max, step) = nice_scale(top);
        let label_w = 52.0;
        let axis_bottom = plot.bottom() - 30.0;
        let plot_top = plot.top() + 8.0;
        let y_of = |v: f64| axis_bottom - (v / max) as f32 * (axis_bottom - plot_top);
        let mut v = 0.0;
        while v <= max + 0.5 {
            let y = y_of(v);
            p.hline(plot.left() + label_w..=plot.right(), y, Stroke::new(1.0, Color32::from_gray(232)));
            p.text(pos2(plot.left() + label_w - 8.0, y), Align2::RIGHT_CENTER, short_money(v), FontId::proportional(11.5), MUTED);
            v += step;
        }
        let gw = (plot.width() - label_w) / data.len().max(1) as f32;
        let bw = (gw * 0.2).min(30.0).max((gw * 0.42).min(8.0));
        let every = label_every(data.len(), plot.width() - label_w);
        let mut nav = None;
        for (k, (m, inc, exp)) in data.iter().enumerate() {
            let cx = plot.left() + label_w + gw * (k as f32 + 0.5);
            let (a, b) = ((*m).max(from), last_of_month(*m).min(to));
            for (income, val, col, dx) in [(true, *inc, INCOME_BAR, -bw - 1.0), (false, *exp, EXPENSE_BAR, 1.0)] {
                // Each bar opens its month's income or expenses; its half of the
                // month's column (with the month label) is the place to click.
                let half = if income { cx - gw / 2.0..=cx } else { cx..=cx + gw / 2.0 };
                let hit = Rect::from_x_y_ranges(half, plot_top..=axis_bottom + 30.0);
                let resp = ui.interact(hit, ui.scope_id().with(("ie_bar", k, income)), Sense::click());
                if resp.hovered() {
                    let band = Rect::from_min_max(pos2(cx + dx - 3.0, plot_top), pos2(cx + dx + bw + 3.0, axis_bottom));
                    p.rect_filled(band, 3.0, HOVER);
                }
                let what = if income { "income" } else { "expenses" };
                let tip = format!("{}: {} {}\nShow these transactions", m.format("%B %Y"), money(val), what);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                    nav = Some(Nav::Month { from: a, to: b, income });
                }
                let r = Rect::from_min_max(pos2(cx + dx, y_of(val)), pos2(cx + dx + bw, axis_bottom));
                if r.height() > 0.5 {
                    p.rect_filled(r, egui::CornerRadius { nw: 2, ne: 2, sw: 0, se: 0 }, col);
                }
            }
            if (data.len() - 1 - k) % every != 0 {
                continue;
            }
            p.text(pos2(cx, axis_bottom + 4.0), Align2::CENTER_TOP, m.format("%b").to_string(), FontId::proportional(11.5), MUTED);
            p.text(pos2(cx, axis_bottom + 17.0), Align2::CENTER_TOP, m.format("'%y").to_string(), FontId::proportional(11.5), MUTED);
        }
        let (ti, te): (f64, f64) = (data.iter().map(|d| d.1).sum(), data.iter().map(|d| d.2).sum());
        let net = ti - te;
        let foot = Rect::from_min_max(pos2(body.left(), body.bottom() - foot_h), body.max);
        let third = foot.width() / 3.0;
        // Each figure (label and number) opens what makes it up: income or
        // expenses by category, or the net month by month, with a way on to
        // the transactions themselves.
        let detail = self.ie_breakdown(from, to, &data);
        // The check hook keeps its figure open every frame, so a stray pointer
        // during a screenshot run can't close it.
        let open_now = self.home.ie_detail_once;
        for (k, hit) in [
            Rect::from_min_max(pos2(foot.left() - 6.0, foot.top() - 4.0), pos2(foot.left() + third - 4.0, foot.bottom() + 4.0)),
            Rect::from_min_max(pos2(foot.left() + third - 2.0, foot.top() - 4.0), pos2(foot.right() - third + 2.0, foot.bottom() + 4.0)),
            Rect::from_min_max(pos2(foot.right() - third + 4.0, foot.top() - 4.0), pos2(foot.right() + 6.0, foot.bottom() + 4.0)),
        ]
        .into_iter()
        .enumerate()
        {
            let resp = ui.interact(hit, ui.scope_id().with(("ie_figure", k)), Sense::click());
            let popup_id = ui.scope_id().with(("ie_figure_popup", k));
            if open_now == Some(k) {
                egui::Popup::open_id(ui.ctx(), popup_id);
            }
            let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
            if resp.hovered() || open {
                p.rect_filled(hit, 4.0, HOVER);
            }
            let what = ["income", "expenses", "net income"][k];
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("See what makes up the {what}"));
            egui::Popup::from_toggle_button_response(&resp)
                .id(popup_id)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .width(300.0)
                .show(|ui| {
                    if let Some(n) = ie_breakdown_ui(ui, k, &detail) {
                        nav = Some(n);
                        egui::Popup::close_id(ui.ctx(), popup_id);
                    }
                });
        }
        footer_figure(&p, foot.left(), foot, "Total Income", &money_whole(ti), Color32::from_gray(25), Some(INCOME_BAR), false);
        footer_figure(&p, foot.left() + third, foot, "Total Expense", &money_whole(-te), Color32::from_gray(25), Some(EXPENSE_BAR), false);
        footer_figure(&p, foot.right(), foot, "Net Income", &money_whole(net), if net < 0.0 { RED } else { GREEN }, None, true);
        nav
    }

    /// What makes up Income & Expense's totals over its dates: income and
    /// expenses by top category (largest first) and each month's figures.
    fn ie_breakdown(&self, from: NaiveDate, to: NaiveDate, months: &[(NaiveDate, f64, f64)]) -> IeBreakdown {
        let tops = reports::top_totals(&self.ledger.actuals(from, to));
        let mut income: Vec<(String, f64)> = tops.iter().filter(|(c, v)| self.is_income_cat(c) && v.abs() > 0.004).map(|(c, v)| (c.clone(), *v)).collect();
        let mut expense: Vec<(String, f64)> = tops.iter().filter(|(c, v)| !self.is_income_cat(c) && v.abs() > 0.004).map(|(c, v)| (c.clone(), *v)).collect();
        income.sort_by(|a, b| b.1.total_cmp(&a.1));
        expense.sort_by(|a, b| b.1.total_cmp(&a.1));
        IeBreakdown { from, to, income, expense, months: months.to_vec() }
    }

    fn net_worth_card(&mut self, ui: &mut egui::Ui, rect: Rect) -> Option<Nav> {
        let (shell, mut body) = card_shell(ui, rect, "Net Worth", "Month ends");
        let mut period = self.home.nw_period;
        card_period(ui, shell, &mut body, "nw_period", &mut period, &self.ledger);
        self.home.nw_period = period;
        let t = today();
        // Each month's end in the dates (the last one cut to the end of the
        // dates, never past today); with only one, the day before they start too.
        let (from, to) = period.range(&self.ledger);
        let end = to.min(t);
        let mut dates: Vec<NaiveDate> = reports::months_in(from, end).into_iter().map(|m| last_of_month(m).min(end)).collect();
        dates.dedup();
        if dates.len() < 2 {
            let start = from.min(end) - chrono::Days::new(1);
            dates.insert(0, start);
            if dates.len() < 2 {
                dates.push(end);
            }
        }
        let split = |d: NaiveDate| -> (f64, f64) {
            let (mut a, mut l) = (0.0, 0.0);
            for acct in &self.ledger.accounts {
                let b = self.ledger.balance_at(acct.id, Some(d));
                if b >= 0.0 { a += b } else { l += b }
            }
            (a, l)
        };
        let pts: Vec<(f64, f64)> = dates.iter().map(|d| split(*d)).collect();
        let foot_h = 44.0;
        let plot = Rect::from_min_max(body.min, pos2(body.right(), body.bottom() - foot_h - 6.0));
        let p = ui.painter().with_clip_rect(rect);
        let hi = pts.iter().map(|x| x.0).fold(0.0, f64::max);
        let lo = pts.iter().map(|x| x.1).fold(0.0, f64::min);
        let (top, step) = nice_scale(hi.max(-lo));
        let bottom = if lo < 0.0 { -((-lo / step).ceil() * step) } else { 0.0 };
        let label_w = 52.0;
        let axis_bottom = plot.bottom() - 30.0;
        let plot_top = plot.top() + 8.0;
        let left = plot.left() + label_w;
        let y_of = |v: f64| axis_bottom - ((v - bottom) / (top - bottom).max(1.0)) as f32 * (axis_bottom - plot_top);
        let x_of = |i: usize| left + (plot.right() - left) * i as f32 / (pts.len() - 1) as f32;
        let mut v = bottom;
        while v <= top + 0.5 {
            let y = y_of(v);
            let col = if v.abs() < 0.5 { Color32::from_gray(200) } else { Color32::from_gray(232) };
            p.hline(left..=plot.right(), y, Stroke::new(1.0, col));
            p.text(pos2(left - 8.0, y), Align2::RIGHT_CENTER, short_money(v), FontId::proportional(11.5), MUTED);
            v += step;
        }
        let nw: Vec<Pos2> = pts.iter().enumerate().map(|(i, (a, l))| pos2(x_of(i), y_of(a + l))).collect();
        // A soft grey fill under the net worth line.
        let base = y_of(0.0_f64.max(bottom));
        let mut mesh = egui::Mesh::default();
        let fill = Color32::from_rgba_unmultiplied(120, 120, 130, 40);
        for w in nw.windows(2) {
            let i = mesh.vertices.len() as u32;
            mesh.colored_vertex(w[0], fill);
            mesh.colored_vertex(w[1], fill);
            mesh.colored_vertex(pos2(w[1].x, base), fill);
            mesh.colored_vertex(pos2(w[0].x, base), fill);
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i, i + 2, i + 3);
        }
        p.add(egui::Shape::mesh(mesh));
        let line = |vals: Vec<Pos2>, col: Color32, w: f32| egui::Shape::line(vals, Stroke::new(w, col));
        p.add(line(pts.iter().enumerate().map(|(i, x)| pos2(x_of(i), y_of(x.0))).collect(), ASSET_LINE, 1.8));
        p.add(line(pts.iter().enumerate().map(|(i, x)| pos2(x_of(i), y_of(x.1))).collect(), LIAB_LINE, 1.8));
        p.add(line(nw, Color32::from_gray(70), 2.0));
        // As many month labels as fit (every other one at the usual size), ending with the last.
        let every = label_every(dates.len(), plot.right() - left).max(if dates.len() > 6 { 2 } else { 1 });
        for (i, d) in dates.iter().enumerate() {
            if (dates.len() - 1 - i) % every != 0 {
                continue;
            }
            p.text(pos2(x_of(i), axis_bottom + 4.0), Align2::CENTER_TOP, d.format("%b").to_string(), FontId::proportional(11.5), MUTED);
            p.text(pos2(x_of(i), axis_bottom + 17.0), Align2::CENTER_TOP, d.format("%Y").to_string(), FontId::proportional(11.5), MUTED);
        }
        let (a, l) = *pts.last().unwrap();
        let foot = Rect::from_min_max(pos2(body.left(), body.bottom() - foot_h), body.max);
        let third = foot.width() / 3.0;
        let nw_label = if foot.width() >= 360.0 && end == t { "Net Worth (Today)" } else { "Net Worth" };
        // Each figure (label and number) opens what makes it up: the accounts
        // on each side, or net worth month end by month end.
        let mut nav = None;
        let mut accounts: Vec<(u32, String, &'static str, f64)> = self
            .ledger
            .accounts
            .iter()
            .map(|acct| (acct.id, acct.name.clone(), acct.kind.label(), self.ledger.balance_at(acct.id, Some(end))))
            .filter(|x| x.3.abs() > 0.004)
            .collect();
        accounts.sort_by(|x, y| y.3.abs().total_cmp(&x.3.abs()));
        let detail = NwBreakdown { start: dates[0], end, accounts, points: dates.iter().copied().zip(pts.iter().copied()).collect() };
        let open_now = self.home.nw_detail_once;
        let split1 = foot.left() + third * 1.15;
        for (k, hit) in [
            Rect::from_min_max(pos2(foot.left() - 6.0, foot.top() - 4.0), pos2(split1 - 6.0, foot.bottom() + 4.0)),
            Rect::from_min_max(pos2(split1 - 4.0, foot.top() - 4.0), pos2(foot.right() - third + 2.0, foot.bottom() + 4.0)),
            Rect::from_min_max(pos2(foot.right() - third + 4.0, foot.top() - 4.0), pos2(foot.right() + 6.0, foot.bottom() + 4.0)),
        ]
        .into_iter()
        .enumerate()
        {
            let resp = ui.interact(hit, ui.scope_id().with(("nw_figure", k)), Sense::click());
            let popup_id = ui.scope_id().with(("nw_figure_popup", k));
            if open_now == Some(k) {
                egui::Popup::open_id(ui.ctx(), popup_id);
            }
            if resp.hovered() || egui::Popup::is_id_open(ui.ctx(), popup_id) {
                p.rect_filled(hit, 4.0, HOVER);
            }
            let what = ["net worth", "assets", "liabilities"][k];
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("See what makes up the {what}"));
            egui::Popup::from_toggle_button_response(&resp)
                .id(popup_id)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .width(330.0)
                .show(|ui| {
                    if let Some(n) = nw_breakdown_ui(ui, k, &detail) {
                        nav = Some(n);
                        egui::Popup::close_id(ui.ctx(), popup_id);
                    }
                });
        }
        footer_figure(&p, foot.left(), foot, nw_label, &money_whole(a + l), amount_color(a + l), Some(Color32::from_gray(70)), false);
        footer_figure(&p, split1, foot, "Assets", &money_whole(a), Color32::from_gray(25), Some(ASSET_LINE), false);
        footer_figure(&p, foot.right(), foot, "Liabilities", &money_whole(l), amount_color(l), Some(LIAB_LINE), true);
        nav
    }

    fn spending_card(&mut self, ui: &mut egui::Ui, rect: Rect) -> Option<Nav> {
        let span = self.ledger.date_span();
        let dates = self.home.spend_dates;
        let (from, to) = dates.range(span);
        let actual = self.ledger.actuals(from, to);
        let mut rows: Vec<(String, f64)> = reports::top_totals(&actual)
            .into_iter()
            .filter(|(c, v)| !self.is_income_cat(c) && *v > 0.0)
            .map(|(c, v)| (if c.is_empty() { "Uncategorized".into() } else { c }, v))
            .collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        if rows.len() > 8 {
            let other: f64 = rows[7..].iter().map(|r| r.1).sum();
            rows.truncate(7);
            rows.push((OTHER.into(), other));
        }
        let total: f64 = rows.iter().map(|r| r.1).sum();
        let (shell, mut body) = card_shell(ui, rect, "Spending by Category", &format!("Total: {}", money(total)));
        let mut nav = None;
        // The dates pull-down (as Recent Transactions has).
        let mut dates_now = dates;
        card_dates(ui, shell, &mut body, "spend_dates", &mut dates_now, span, (from, to));
        self.home.spend_dates = dates_now;
        // Open Reports sits on the title line, leaving the subtitle line to the dates.
        let title_line = Rect::from_min_max(pos2(rect.left() + 180.0, rect.top() + 8.0), pos2(rect.right() - 16.0, rect.top() + 30.0));
        let mut top = child(ui, title_line, "spend_reports", Layout::right_to_left(Align::Center));
        if top.link(RichText::new("Open Reports").size(13.0)).clicked() {
            nav = Some(Nav::View(View::Reports));
        }
        let when = match dates {
            register::DateFilter::Custom(a, b) => format!("{} – {}", fmt_date(a), fmt_date(b)),
            f => f.label().to_string(),
        };
        let p = ui.painter().with_clip_rect(rect);
        if rows.is_empty() {
            let msg = if dates == register::DateFilter::ThisMonth { "No spending yet this month." } else { "No spending in these dates." };
            p.text(body.center(), Align2::CENTER_CENTER, msg, FontId::proportional(14.0), MUTED);
            return nav;
        }
        let wide = body.width() >= 420.0;
        let (ring_c, outer) = if wide {
            let r = (body.width() * 0.2).min(body.height() * 0.38).min(110.0);
            (pos2(body.left() + r + 8.0, body.center().y), r)
        } else {
            let r = (body.height() * 0.16).min(56.0);
            (pos2(body.center().x, body.top() + r + 4.0), r)
        };
        // A wedge opens its transactions, as its line in the list does.
        let values: Vec<f64> = rows.iter().map(|r| r.1).collect();
        let inner = outer * 0.55;
        let ring_rect = Rect::from_center_size(ring_c, vec2(outer * 2.0 + 12.0, outer * 2.0 + 12.0));
        let ring = ui.interact(ring_rect, ui.scope_id().with("spend_ring"), Sense::click());
        let wedge = ring.hover_pos().and_then(|pos| donut_slice_at(ring_c, outer, inner, &values, pos));
        if let Some(i) = wedge {
            let (name, v) = &rows[i];
            let tip = if dates == register::DateFilter::ThisMonth {
                if name == OTHER { "Show this month's spending".to_string() } else { format!("Show this month's {name} transactions") }
            } else if name == OTHER {
                format!("Show the spending, {when}")
            } else {
                format!("Show the {name} transactions, {when}")
            };
            ring.clone()
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("{name}  ·  {}  ·  {:.2}%\n{tip}", money(*v), v / total * 100.0));
            if ring.clicked() {
                nav = Some(Nav::Category(name.clone()));
            }
        }
        let mut row_hover = None;
        let list = if wide {
            Rect::from_min_max(pos2(ring_c.x + outer + 28.0, body.top()), body.max)
        } else {
            Rect::from_min_max(pos2(body.left(), ring_c.y + outer + 12.0), body.max)
        };
        let row_h = if wide { 26.0 } else { 24.0 };
        let mut y = list.top() + if wide { ((list.height() - row_h * (rows.len() as f32 + 1.0)) / 2.0).max(0.0) } else { 0.0 };
        p.text(pos2(list.left() + 22.0, y + row_h / 2.0), Align2::LEFT_CENTER, "CATEGORY", head_font(), MUTED);
        p.text(pos2(list.right(), y + row_h / 2.0), Align2::RIGHT_CENTER, "PERCENT", head_font(), MUTED);
        y += row_h;
        p.hline(list.x_range(), y - 2.0, Stroke::new(1.0, Color32::from_gray(225)));
        for (i, (name, v)) in rows.iter().enumerate() {
            if y + row_h > list.bottom() + 2.0 {
                break;
            }
            let cy = y + row_h / 2.0;
            // Each line opens the transactions behind it.
            let hit = Rect::from_min_max(pos2(list.left() - 6.0, y), pos2(list.right() + 4.0, y + row_h - 1.0));
            let resp = ui.interact(hit, ui.scope_id().with(("spend_row", i)), Sense::click());
            if resp.hovered() {
                row_hover = Some(i);
            }
            // The line lights up with its wedge, and the wedge with its line.
            if resp.hovered() || wedge == Some(i) {
                p.rect_filled(hit, 3.0, HOVER);
            }
            let tip = if dates == register::DateFilter::ThisMonth {
                if name == OTHER { "Show this month's spending".to_string() } else { format!("Show this month's {name} transactions") }
            } else if name == OTHER {
                format!("Show the spending, {when}")
            } else {
                format!("Show the {name} transactions, {when}")
            };
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                nav = Some(Nav::Category(name.clone()));
            }
            p.circle_filled(pos2(list.left() + 7.0, cy), 6.0, slice_color(i));
            let pct = format!("{:.2}%", v / total * 100.0);
            let pg = p.layout_no_wrap(pct, FontId::proportional(13.5), Color32::from_gray(25));
            let pr = Rect::from_min_size(pos2(list.right() - pg.size().x - 8.0, cy - 10.0), vec2(pg.size().x + 8.0, 20.0));
            p.rect_filled(pr, 3.0, tint(slice_color(i)));
            p.galley(pos2(pr.left() + 4.0, cy - pg.size().y / 2.0), pg, Color32::from_gray(25));
            truncated(&p, pos2(list.left() + 22.0, cy), pr.left() - list.left() - 30.0, name, FontId::proportional(14.0), Color32::from_gray(25), false);
            p.hline(list.x_range(), y + row_h - 1.0, Stroke::new(1.0, Color32::from_gray(238)));
            y += row_h;
        }
        donut_with(ui, ring_c, outer, inner, &values, None, wedge.or(row_hover));
        nav
    }

    /// Recent Transactions: searchable, sortable by any column, scrolling
    /// through every transaction in the period.
    fn recent_card(&mut self, ui: &mut egui::Ui, rect: Rect) -> Option<Nav> {
        let t = today();
        let from = self.home.period.start(t);
        let needle = self.home.search.trim().to_lowercase();
        let mut rows: Vec<(usize, String, String)> = Vec::new();
        for (i, x) in self.ledger.transactions.iter().enumerate() {
            // Custom dates and Last Year stop at their own end; the rest run to today (and future-dated ones).
            let until = if matches!(self.home.period, RecentPeriod::Custom(..) | RecentPeriod::LastYear) { self.home.period.end(t) } else { t + chrono::Days::new(366) };
            if from.is_some_and(|f| x.date < f) || x.date > until {
                continue;
            }
            let cat = self.category_text(x, x.account);
            let acct = self.ledger.account_name(x.account);
            if !needle.is_empty() {
                let hay = format!("{} {} {} {} {} {}", x.payee, cat, acct, x.memo, x.number, num(x.amount)).to_lowercase();
                if !hay.contains(&needle) {
                    continue;
                }
            }
            rows.push((i, cat, acct));
        }
        let (col, desc) = self.home.sort;
        let txns = &self.ledger.transactions;
        // Newest first breaks ties, whatever the column.
        rows.sort_by(|a, b| (txns[b.0].date, txns[b.0].id).cmp(&(txns[a.0].date, txns[a.0].id)));
        let blank_last = |a: &str, b: &str| -> std::cmp::Ordering {
            match (a.is_empty(), b.is_empty()) {
                (true, false) => std::cmp::Ordering::Greater,
                (false, true) => std::cmp::Ordering::Less,
                _ => a.to_lowercase().cmp(&b.to_lowercase()),
            }
        };
        match col {
            RecentSort::Date => {
                if !desc {
                    rows.reverse();
                }
            }
            _ => {
                let cmp = |a: &(usize, String, String), b: &(usize, String, String)| match col {
                    RecentSort::Payee => blank_last(&txns[a.0].payee, &txns[b.0].payee),
                    RecentSort::Category => {
                        let key = |r: &(usize, String, String)| if r.1 == "Uncategorized" { String::new() } else { r.1.clone() };
                        blank_last(&key(a), &key(b))
                    }
                    RecentSort::Account => a.2.to_lowercase().cmp(&b.2.to_lowercase()),
                    _ => txns[a.0].amount.total_cmp(&txns[b.0].amount),
                };
                if desc { rows.sort_by(|a, b| cmp(b, a)) } else { rows.sort_by(cmp) }
            }
        }

        let n = rows.len();
        let sub = format!("{} Transaction{}", n, if n == 1 { "" } else { "s" });
        let (shell, body) = card_shell(ui, rect, "Recent Transactions", &sub);
        // Period picker and search box on the subtitle line.
        let mut head = child(ui, shell, "recent_head", Layout::left_to_right(Align::Center));
        head.spacing_mut().interact_size.y = 22.0;
        let sep = head.cursor().left();
        head.painter().vline(sep - 5.0, shell.top() + 4.0..=shell.bottom() - 4.0, Stroke::new(1.0, Color32::from_gray(215)));
        let custom = matches!(self.home.period, RecentPeriod::Custom(..));
        let span = self.ledger.date_span();
        egui::ComboBox::from_id_salt("recent_period").selected_text(RichText::new(self.home.period.label()).size(13.0)).width(130.0).show_ui(
            &mut head,
            |ui| {
                for p in RecentPeriod::ALL {
                    let r = ui.selectable_label(self.home.period == p, p.label());
                    let r = if p == RecentPeriod::All {
                        r.on_hover_text(format!("From the first transaction ({}) to the latest ({})", fmt_date(span.0), fmt_date(span.1)))
                    } else {
                        r
                    };
                    if r.clicked() {
                        self.home.period = p;
                    }
                }
                ui.separator();
                // Starts from the dates showing; From/To calendars appear beside it.
                if ui.selectable_label(custom, CUSTOM_DATES).clicked() && !custom {
                    let from = self.home.period.start(t).unwrap_or(span.0);
                    let to = if matches!(self.home.period, RecentPeriod::LastYear) { self.home.period.end(t) } else { t.max(span.1) };
                    self.home.period = RecentPeriod::Custom(from, to);
                }
            },
        );
        if let RecentPeriod::Custom(mut a, mut b) = self.home.period
            && custom_range(&mut head, "recent_dates", &mut a, &mut b)
        {
            self.home.period = RecentPeriod::Custom(a, b);
        }
        head.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let w = ui.available_width().min(240.0).max(90.0);
            search_box(ui, &mut self.home.search, "🔍 Search", w, Some(FontId::proportional(13.0)));
        });

        // Columns: date pill, payee, category, account, amount.
        let w = body.width() + 16.0;
        let left = body.left() - 8.0;
        let narrow = w < 520.0;
        let date_w = 92.0;
        let amt_w = 104.0;
        let (cat_w, acct_w) = if narrow { (0.0, 0.0) } else { (((w - date_w - amt_w) * 0.27).min(200.0), ((w - date_w - amt_w) * 0.24).min(170.0)) };
        let payee_w = w - date_w - amt_w - cat_w - acct_w;
        let mut cols: Vec<(RecentSort, f32, f32, bool)> = vec![(RecentSort::Date, left, date_w, false), (RecentSort::Payee, left + date_w, payee_w, false)];
        if !narrow {
            cols.push((RecentSort::Category, left + date_w + payee_w, cat_w, false));
            cols.push((RecentSort::Account, left + date_w + payee_w + cat_w, acct_w, false));
        }
        cols.push((RecentSort::Amount, left + w - amt_w, amt_w, true));

        // Headings: click to sort, click again to reverse.
        let head_h = 26.0;
        let head_rect = Rect::from_min_size(pos2(left, body.top() - 6.0), vec2(w, head_h));
        let p = ui.painter().with_clip_rect(rect);
        p.hline(rect.x_range(), head_rect.bottom(), Stroke::new(1.0, Color32::from_gray(225)));
        let mut clicked = None;
        for (c, x, cw, right) in &cols {
            let r = Rect::from_min_size(pos2(*x, head_rect.top()), vec2(*cw, head_h));
            let resp = ui.interact(r, ui.scope_id().with(("recent_sort", c.label())), Sense::click());
            let sorted = *c == col;
            let colr = if sorted { ACCENT } else if resp.hovered() { Color32::from_gray(40) } else { MUTED };
            let font = if sorted { FontId::new(11.5, egui::FontFamily::Name(SEMIBOLD.into())) } else { head_font() };
            let tx = if *right { r.right() - 8.0 - if sorted { 14.0 } else { 0.0 } } else { r.left() + 8.0 };
            let g = p.text(pos2(tx, r.center().y), if *right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER }, c.label(), font, colr);
            if sorted {
                chevron(&p, pos2(if *right { r.right() - 12.0 } else { g.right() + 9.0 }, r.center().y), desc, ACCENT);
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("Sort by {}", c.label().to_lowercase())).clicked() {
                clicked = Some(*c);
            }
        }
        if let Some(c) = clicked {
            self.home.sort = if c == col { (c, !desc) } else { (c, c.starts_descending()) };
        }

        // The lines, scrolled; only the ones on screen are drawn.
        let list = Rect::from_min_max(pos2(left, head_rect.bottom() + 1.0), pos2(left + w, rect.bottom() - 6.0));
        let mut lu = child(ui, list, "recent_list", Layout::top_down(Align::Min));
        lu.spacing_mut().item_spacing.y = 0.0;
        let row_h = 34.0;
        let mut nav = None;
        if rows.is_empty() {
            lu.add_space(20.0);
            lu.vertical_centered(|ui| {
                ui.label(RichText::new(if needle.is_empty() { "No transactions in this period." } else { "No transactions match the search." }).color(MUTED));
            });
            return None;
        }
        let this_year = t.year();
        let picked = self.home.picked;
        let mut area = egui::ScrollArea::vertical().id_salt("recent_scroll").auto_shrink([false, false]);
        if std::mem::take(&mut self.home.scroll_recent)
            && let Some(k) = rows.iter().position(|(i, _, _)| Some(self.ledger.transactions[*i].id) == picked)
        {
            // Bring the line back into view, a little below the top.
            area = area.vertical_scroll_offset((k as f32 * row_h - list.height() / 3.0).max(0.0));
        }
        area.show_rows(&mut lu, row_h, n, |ui, range| {
            for k in range {
                let (i, cat, acct) = &rows[k];
                let x = &self.ledger.transactions[*i];
                let (r, resp) = ui.allocate_exact_size(vec2(w, row_h), Sense::click());
                let p = ui.painter();
                if picked == Some(x.id) {
                    // The line opened from here, as the register selects it.
                    p.rect_filled(r, 0.0, PICKED);
                } else if resp.hovered() {
                    p.rect_filled(r, 0.0, Color32::from_rgb(0xee, 0xf4, 0xfc));
                } else if k % 2 == 1 {
                    p.rect_filled(r, 0.0, Color32::from_gray(248));
                }
                p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, Color32::from_gray(236)));
                let cy = r.center().y;
                let date = if x.date.year() == this_year { x.date.format("%b %-d").to_string() } else { x.date.format("%m/%d/%y").to_string() };
                date_pill(p, pos2(r.left() + 8.0, cy), &date);
                let font = FontId::proportional(14.0);
                truncated(p, pos2(cols[1].1 + 8.0, cy), cols[1].2 - 14.0, &x.payee, font.clone(), Color32::from_gray(25), false);
                if !narrow {
                    let cat_col = if cat == "Uncategorized" { ORANGE } else { MUTED };
                    truncated(p, pos2(cols[2].1 + 8.0, cy), cols[2].2 - 14.0, cat, FontId::proportional(13.5), cat_col, false);
                    truncated(p, pos2(cols[3].1 + 8.0, cy), cols[3].2 - 14.0, acct, FontId::proportional(13.5), MUTED, false);
                }
                let ac = if x.amount > 0.004 { GREEN } else { Color32::from_gray(25) };
                p.text(pos2(r.right() - 10.0, cy), Align2::RIGHT_CENTER, money(x.amount), font, ac);
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let resp = resp.on_hover_text(format!("{}  ·  {}  ·  {}\nClick to open it in the register", x.payee, cat, acct));
                if resp.clicked() {
                    nav = Some(Nav::Txn(x.account, x.id));
                }
            }
        });
        nav
    }

    fn balances_card(&mut self, ui: &mut egui::Ui, rect: Rect) -> Option<Nav> {
        let mut accts: Vec<&Account> = self.ledger.accounts.iter().filter(|a| !a.closed).collect();
        accts.sort_by_key(|a| (a.kind.group(), a.name.to_lowercase()));
        // Name A–Z or balance largest first on the first click; ties keep the type order.
        match self.home.bal_sort {
            Some((BalSort::Name, desc)) => {
                accts.sort_by_key(|a| a.name.to_lowercase());
                if desc {
                    accts.reverse();
                }
            }
            Some((BalSort::Balance, desc)) => {
                let bal = |a: &Account| self.bal(a.id);
                accts.sort_by(|a, b| if desc { bal(b).total_cmp(&bal(a)) } else { bal(a).total_cmp(&bal(b)) });
            }
            None => {}
        }
        let (_, body) = card_shell(ui, rect, "Account Balances", &format!("{} Accounts", accts.len()));
        // Headings: Account and Balance sort (again to reverse, a third time
        // back to the sidebar's order).
        let head = Rect::from_min_max(pos2(body.left(), body.top() - 6.0), pos2(body.right(), body.top() + 16.0));
        let mut clicked: Option<BalSort> = None;
        for (col, label, left) in [(BalSort::Name, "ACCOUNT", true), (BalSort::Balance, "BALANCE", false)] {
            let p = ui.painter().with_clip_rect(rect);
            let sorted = self.home.bal_sort.filter(|s| s.0 == col);
            let color = if sorted.is_some() { ACCENT } else { MUTED };
            let g = p.layout_no_wrap(label.to_string(), head_font(), color);
            let w = g.size().x;
            let (x, align) = if left { (head.left(), Align2::LEFT_CENTER) } else { (head.right() - if sorted.is_some() { 14.0 } else { 0.0 }, Align2::RIGHT_CENTER) };
            let tr = p.text(pos2(x, head.center().y), align, label, head_font(), color);
            if let Some((_, desc)) = sorted {
                chevron(&p, pos2(tr.right() + 8.0, head.center().y), desc, ACCENT);
            }
            let hit = Rect::from_min_max(pos2(tr.left() - 4.0, head.top()), pos2(tr.left() + w + 18.0, head.bottom()));
            let tip = match sorted {
                Some(_) => format!("Sorted by {}. Click to reverse; again for the usual order", label.to_lowercase()),
                None => format!("Sort by {}", label.to_lowercase()),
            };
            let resp = ui.interact(hit, ui.scope_id().with(("bal_head", label)), Sense::click());
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                clicked = Some(col);
            }
        }
        if let Some(col) = clicked {
            let first = col == BalSort::Balance;
            self.home.bal_sort = match self.home.bal_sort {
                Some((c, d)) if c == col && d == first => Some((col, !first)),
                Some((c, _)) if c == col => None,
                _ => Some((col, first)),
            };
        }
        ui.painter().with_clip_rect(rect).hline(body.left() - 8.0..=body.right() + 8.0, head.bottom() + 2.0, Stroke::new(1.0, Color32::from_gray(225)));
        let list = Rect::from_min_max(pos2(body.left() - 8.0, head.bottom() + 3.0), pos2(body.right() + 8.0, rect.bottom() - 6.0));
        let mut lu = child(ui, list, "bal_list", Layout::top_down(Align::Min));
        lu.spacing_mut().item_spacing.y = 0.0;
        let mut nav = None;
        let mut act: Option<AcctAct> = None;
        let ids: Vec<(u32, String, &'static str, f64, Option<String>)> = accts
            .iter()
            .map(|a| (a.id, a.name.clone(), a.kind.label(), self.bal(a.id), self.ledger.plaid.links.get(&a.id).map(|l| l.item_id.clone())))
            .collect();
        egui::ScrollArea::vertical().id_salt("bal_scroll").auto_shrink([false, false]).show(&mut lu, |ui| {
            for (id, name, kind, bal, linked) in ids {
                let (r, resp) = ui.allocate_exact_size(vec2(list.width(), 44.0), Sense::click());
                let p = ui.painter();
                if resp.hovered() || resp.context_menu_opened() {
                    p.rect_filled(r, 0.0, Color32::from_rgb(0xee, 0xf4, 0xfc));
                }
                p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, Color32::from_gray(236)));
                let money_g = p.layout_no_wrap(money(bal), FontId::proportional(14.0), amount_color(bal));
                let right = r.right() - 10.0 - money_g.size().x;
                p.galley(pos2(right, r.center().y - money_g.size().y / 2.0), money_g, Color32::BLACK);
                truncated(p, pos2(r.left() + 8.0, r.top() + 14.0), right - r.left() - 20.0, &name, FontId::proportional(14.0), ACCENT, false);
                p.text(pos2(r.left() + 8.0, r.top() + 31.0), Align2::LEFT_CENTER, kind, FontId::proportional(12.5), MUTED);
                // Right-click: the sidebar's account menu.
                resp.context_menu(|ui| super::account_menu(ui, id, linked.as_deref(), &mut act));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open its register (right-click for more)").clicked() {
                    nav = Some(Nav::Account(id));
                }
            }
        });
        if let Some(a) = act {
            let ctx = ui.ctx().clone();
            self.account_act(&ctx, a);
        }
        nav
    }

    fn payees_card(&mut self, ui: &mut egui::Ui, rect: Rect) -> Option<Nav> {
        let span = self.ledger.date_span();
        let dates = self.home.payee_dates;
        let (from, to) = dates.range(span);
        let mut by: BTreeMap<String, f64> = BTreeMap::new();
        let mut all = 0.0;
        for x in &self.ledger.transactions {
            if x.date < from || x.date > to || x.transfer.is_some() {
                continue;
            }
            let spent: f64 = x
                .parts()
                .iter()
                .filter(|(c, _)| !crate::model::is_transfer_category(c) && !self.is_income_cat(c))
                .map(|(_, a)| -a)
                .sum();
            if spent > 0.0 {
                all += spent;
                *by.entry(if x.payee.is_empty() { NO_PAYEE.into() } else { x.payee.clone() }).or_insert(0.0) += spent;
            }
        }
        let mut rows: Vec<(String, f64)> = by.into_iter().collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        rows.truncate(10);
        let shown: f64 = rows.iter().map(|r| r.1).sum();
        let (shell, mut body) = card_shell(ui, rect, "Top Spending Payees", &format!("{} of {}", money_whole(shown), money_whole(all)));
        let mut dates_now = dates;
        card_dates(ui, shell, &mut body, "payee_dates", &mut dates_now, span, (from, to));
        self.home.payee_dates = dates_now;
        let when = match dates {
            register::DateFilter::Custom(a, b) => format!("{} – {}", fmt_date(a), fmt_date(b)),
            f => f.label().to_lowercase(),
        };
        let p = ui.painter().with_clip_rect(rect);
        if rows.is_empty() {
            let msg = if dates == register::DateFilter::ThisQuarter { "No spending yet this quarter." } else { "No spending in these dates." };
            p.text(body.center(), Align2::CENTER_CENTER, msg, FontId::proportional(14.0), MUTED);
            return None;
        }
        let max = rows[0].1.max(1.0);
        let row_h = ((body.height() + 6.0) / rows.len() as f32).min(28.0);
        let name_w = (body.width() * 0.38).min(190.0);
        let amt_w = 92.0;
        let mut nav = None;
        for (k, (name, v)) in rows.iter().enumerate() {
            let cy = body.top() - 2.0 + row_h * (k as f32 + 0.5);
            // Each payee opens its transactions in the card's dates.
            if name != NO_PAYEE {
                let hit = Rect::from_min_max(pos2(body.left() - 6.0, cy - row_h / 2.0), pos2(body.right() + 6.0, cy + row_h / 2.0 - 1.0));
                let resp = ui.interact(hit, ui.scope_id().with(("payee_row", k)), Sense::click());
                if resp.hovered() {
                    p.rect_filled(hit, 3.0, HOVER);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("Show {name} transactions, {when}")).clicked() {
                    nav = Some(Nav::Payee(name.clone()));
                }
            }
            truncated(&p, pos2(body.left(), cy), name_w - 10.0, name, FontId::proportional(14.0), Color32::from_gray(25), false);
            let track = Rect::from_min_max(pos2(body.left() + name_w, cy - 3.5), pos2(body.right() - amt_w - 6.0, cy + 3.5));
            p.rect_filled(track, 3.5, Color32::from_gray(232));
            let mut bar = track;
            bar.set_width((track.width() * (*v / max) as f32).max(4.0));
            p.rect_filled(bar, 3.5, PAYEE_BAR);
            p.text(pos2(body.right(), cy), Align2::RIGHT_CENTER, money(*v), FontId::proportional(14.0), Color32::from_gray(25));
        }
        nav
    }

    fn uncategorized_card(&mut self, ui: &mut egui::Ui, rect: Rect) -> Option<Nav> {
        let t = today();
        let span = self.ledger.date_span();
        let dates = self.home.uncat_dates;
        let (from, to) = dates.range(span);
        let mut idx: Vec<usize> = (0..self.ledger.transactions.len())
            .filter(|&i| {
                let x = &self.ledger.transactions[i];
                x.date >= from && x.date <= to && x.transfer.is_none() && x.splits.is_empty() && x.category.is_empty()
            })
            .collect();
        idx.sort_by_key(|&i| std::cmp::Reverse((self.ledger.transactions[i].date, self.ledger.transactions[i].id)));
        let n = idx.len();
        let (shell, mut body) = card_shell(ui, rect, "Uncategorized Transactions", &format!("{} Transaction{}", n, if n == 1 { "" } else { "s" }));
        let mut dates_now = dates;
        card_dates(ui, shell, &mut body, "uncat_dates", &mut dates_now, span, (from, to));
        self.home.uncat_dates = dates_now;
        if idx.is_empty() {
            ui.painter().with_clip_rect(rect).text(body.center(), Align2::CENTER_CENTER, "Everything has a category.", FontId::proportional(14.0), MUTED);
            return None;
        }
        let list = Rect::from_min_max(pos2(body.left() - 8.0, body.top() - 6.0), pos2(body.right() + 8.0, rect.bottom() - 6.0));
        let mut lu = child(ui, list, "uncat_list", Layout::top_down(Align::Min));
        lu.spacing_mut().item_spacing.y = 0.0;
        let mut nav = None;
        let this_year = t.year();
        let picked = self.home.picked;
        let mut area = egui::ScrollArea::vertical().id_salt("uncat_scroll").auto_shrink([false, false]);
        if std::mem::take(&mut self.home.scroll_uncat)
            && let Some(k) = idx.iter().position(|&i| Some(self.ledger.transactions[i].id) == picked)
        {
            area = area.vertical_scroll_offset((k as f32 * 48.0 - list.height() / 3.0).max(0.0));
        }
        area.show_rows(&mut lu, 48.0, n, |ui, range| {
            for k in range {
                let x = &self.ledger.transactions[idx[k]];
                let (r, resp) = ui.allocate_exact_size(vec2(list.width(), 48.0), Sense::click());
                let p = ui.painter();
                if picked == Some(x.id) {
                    p.rect_filled(r, 0.0, PICKED);
                } else if resp.hovered() {
                    p.rect_filled(r, 0.0, Color32::from_rgb(0xee, 0xf4, 0xfc));
                }
                p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, Color32::from_gray(236)));
                let date = if x.date.year() == this_year { x.date.format("%b %-d").to_string() } else { x.date.format("%m/%d/%y").to_string() };
                date_pill(p, pos2(r.left() + 8.0, r.center().y), &date);
                let ac = if x.amount > 0.004 { GREEN } else { Color32::from_gray(25) };
                let mg = p.layout_no_wrap(money(x.amount), FontId::proportional(14.0), ac);
                let right = r.right() - 10.0 - mg.size().x;
                p.galley(pos2(right, r.top() + 15.0 - mg.size().y / 2.0), mg, ac);
                let tx = r.left() + 104.0;
                truncated(p, pos2(tx, r.top() + 15.0), right - tx - 10.0, &x.payee, FontId::proportional(14.0), Color32::from_gray(25), false);
                truncated(p, pos2(tx, r.top() + 33.0), right - tx - 10.0, &self.ledger.account_name(x.account), FontId::proportional(12.5), MUTED, false);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open it in the register to give it a category").clicked() {
                    nav = Some(Nav::Txn(x.account, x.id));
                }
            }
        });
        nav
    }
}

const GREEN_BAR: Color32 = Color32::from_rgb(0x66, 0xbb, 0x77);
const RED_BAR: Color32 = Color32::from_rgb(0xec, 0x68, 0x72);
const BLUE_BAR: Color32 = Color32::from_rgb(0x5b, 0x9b, 0xd8);
const ASSET_LINE: Color32 = Color32::from_rgb(0x7c, 0xc3, 0x7a);
const LIAB_LINE: Color32 = Color32::from_rgb(0xe5, 0x73, 0x73);

fn head_font() -> FontId {
    FontId::proportional(11.5)
}

/// A card: white, rounded, with its title, a grey subtitle and a rule under
/// them. Returns the room right of the subtitle (for its controls) and the
/// card's body.
fn card_shell(ui: &egui::Ui, rect: Rect, title: &str, subtitle: &str) -> (Rect, Rect) {
    let p = ui.painter().with_clip_rect(rect.expand(2.0).intersect(ui.clip_rect()));
    p.rect(rect, 8.0, Color32::WHITE, Stroke::new(1.0, CARD_LINE), StrokeKind::Inside);
    let l = rect.left() + 16.0;
    p.text(pos2(l, rect.top() + 13.0), Align2::LEFT_TOP, title, semibold_font(15.5), NAVY);
    let sub = p.text(pos2(l, rect.top() + 44.0), Align2::LEFT_CENTER, subtitle, FontId::proportional(12.5), MUTED);
    p.hline(rect.left() + 1.0..=rect.right() - 1.0, rect.top() + 62.0, Stroke::new(1.0, Color32::from_gray(228)));
    let controls = Rect::from_min_max(pos2(sub.right() + 12.0, rect.top() + 32.0), pos2(rect.right() - 16.0, rect.top() + 56.0));
    let body = Rect::from_min_max(pos2(l, rect.top() + 74.0), pos2(rect.right() - 16.0, rect.bottom() - 12.0));
    (controls, body)
}

/// Income & Expense's figures broken down (see App::ie_breakdown).
struct IeBreakdown {
    from: NaiveDate,
    to: NaiveDate,
    income: Vec<(String, f64)>,
    expense: Vec<(String, f64)>,
    months: Vec<(NaiveDate, f64, f64)>,
}

/// The popup under an Income & Expense figure (0 Total Income, 1 Total
/// Expense, 2 Net Income). Returns where its Show buttons lead.
fn ie_breakdown_ui(ui: &mut egui::Ui, which: usize, d: &IeBreakdown) -> Option<Nav> {
    let mut nav = None;
    let range = format!("{} – {}", fmt_date(d.from), fmt_date(d.to));
    let title = ["Total Income", "Total Expense", "Net Income"][which];
    ui.label(semibold(title).size(15.0).color(NAVY));
    ui.label(RichText::new(range).size(12.5).color(MUTED));
    ui.add_space(4.0);
    let line = |ui: &mut egui::Ui, name: &str, v: f64, bold: bool, color: Color32| {
        ui.horizontal(|ui| {
            let t = RichText::new(name).size(13.5);
            ui.label(if bold { t.strong() } else { t });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let t = RichText::new(money(v)).size(13.5).color(color);
                ui.label(if bold { t.strong() } else { t });
            });
        });
    };
    match which {
        0 | 1 => {
            let rows = if which == 0 { &d.income } else { &d.expense };
            let total: f64 = rows.iter().map(|r| r.1).sum();
            if rows.is_empty() {
                ui.label(RichText::new(if which == 0 { "No income in these dates." } else { "No expenses in these dates." }).color(MUTED));
            }
            egui::ScrollArea::vertical().id_salt(("ie_rows", which)).max_height(260.0).show(ui, |ui| {
                for (name, v) in rows {
                    let name = if name.is_empty() { "Uncategorized" } else { name.as_str() };
                    let share = if total.abs() > 0.004 { v / total * 100.0 } else { f64::NAN };
                    let pct = if share.is_nan() {
                        String::new()
                    } else if share.abs() < 0.5 && v.abs() > 0.004 {
                        "  <1%".to_string()
                    } else {
                        format!("  {share:.0}%")
                    };
                    line(ui, &format!("{name}{pct}"), *v, false, Color32::from_gray(30));
                }
            });
            ui.separator();
            line(ui, "Total", total, true, Color32::from_gray(20));
            ui.add_space(4.0);
            let label = if which == 0 { "Show Income Transactions" } else { "Show Expense Transactions" };
            if ui.button(label).clicked() {
                nav = Some(Nav::Month { from: d.from, to: d.to, income: which == 0 });
            }
        }
        _ => {
            egui::Grid::new("ie_net_grid").num_columns(4).spacing([14.0, 4.0]).striped(true).show(ui, |ui| {
                for h in ["Month", "Income", "Expense", "Net"] {
                    ui.label(RichText::new(h).size(12.5).strong().color(Color32::from_gray(80)));
                }
                ui.end_row();
                let (mut ti, mut te) = (0.0, 0.0);
                for (m, i, e) in &d.months {
                    ti += i;
                    te += e;
                    ui.label(RichText::new(m.format("%b %Y").to_string()).size(13.0));
                    ui.label(RichText::new(money(*i)).size(13.0));
                    ui.label(RichText::new(money(-*e)).size(13.0));
                    ui.label(RichText::new(money(i - e)).size(13.0).color(if i - e < 0.0 { RED } else { GREEN }));
                    ui.end_row();
                }
                ui.label(RichText::new("Total").size(13.0).strong());
                ui.label(RichText::new(money(ti)).size(13.0).strong());
                ui.label(RichText::new(money(-te)).size(13.0).strong());
                ui.label(RichText::new(money(ti - te)).size(13.0).strong().color(if ti - te < 0.0 { RED } else { GREEN }));
                ui.end_row();
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Net income is income minus expenses; transfers between your accounts aren't counted.").size(12.0).color(MUTED));
            ui.horizontal(|ui| {
                if ui.button("Show Income").clicked() {
                    nav = Some(Nav::Month { from: d.from, to: d.to, income: true });
                }
                if ui.button("Show Expenses").clicked() {
                    nav = Some(Nav::Month { from: d.from, to: d.to, income: false });
                }
            });
        }
    }
    nav
}

/// Net Worth's figures broken down: each account's balance on the last date
/// (above zero an asset, below a liability, as the chart counts them) and
/// the chart's points (date, assets, liabilities).
struct NwBreakdown {
    start: NaiveDate,
    end: NaiveDate,
    accounts: Vec<(u32, String, &'static str, f64)>,
    points: Vec<(NaiveDate, (f64, f64))>,
}

/// The popup under a Net Worth figure (0 Net Worth, 1 Assets, 2
/// Liabilities). Returns the account whose register to open.
fn nw_breakdown_ui(ui: &mut egui::Ui, which: usize, d: &NwBreakdown) -> Option<Nav> {
    let mut nav = None;
    let title = ["Net Worth", "Assets", "Liabilities"][which];
    ui.label(semibold(title).size(15.0).color(NAVY));
    ui.label(RichText::new(format!("As of {}", fmt_date(d.end))).size(12.5).color(MUTED));
    ui.add_space(4.0);
    let line = |ui: &mut egui::Ui, name: &str, v: f64, bold: bool, color: Color32| {
        ui.horizontal(|ui| {
            let t = RichText::new(name).size(13.5);
            ui.label(if bold { t.strong() } else { t });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let t = RichText::new(money(v)).size(13.5).color(color);
                ui.label(if bold { t.strong() } else { t });
            });
        });
    };
    let (a0, l0) = d.points.first().map_or((0.0, 0.0), |x| x.1);
    let (a1, l1) = d.points.last().map_or((0.0, 0.0), |x| x.1);
    let change = |ui: &mut egui::Ui, before: f64, now: f64| {
        let ch = now - before;
        let sign = if ch > 0.004 { "+" } else { "" };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Change since {}", fmt_date(d.start))).size(12.5).color(MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{sign}{}", money(ch))).size(12.5).color(if ch < -0.004 { RED } else if ch > 0.004 { GREEN } else { MUTED }));
            });
        });
    };
    match which {
        1 | 2 => {
            let rows: Vec<_> = d.accounts.iter().filter(|x| if which == 1 { x.3 > 0.0 } else { x.3 < 0.0 }).collect();
            let total: f64 = rows.iter().map(|x| x.3).sum();
            if rows.is_empty() {
                ui.label(RichText::new(if which == 1 { "No account has money in it." } else { "No account is owing anything." }).color(MUTED));
            }
            egui::ScrollArea::vertical().id_salt(("nw_rows", which)).max_height(260.0).show(ui, |ui| {
                for (id, name, kind, v) in rows {
                    let share = if total.abs() > 0.004 { v / total * 100.0 } else { 0.0 };
                    let pct = if share < 0.5 { "<1%".to_string() } else { format!("{share:.0}%") };
                    ui.horizontal(|ui| {
                        let r = ui.link(RichText::new(name).size(13.5)).on_hover_text("Open its register");
                        if r.clicked() {
                            nav = Some(Nav::Account(*id));
                        }
                        ui.label(RichText::new(format!("{kind} · {pct}")).size(12.0).color(MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(money(*v)).size(13.5).color(amount_color(*v)));
                        });
                    });
                }
            });
            ui.separator();
            line(ui, "Total", total, true, amount_color(total));
            if which == 1 { change(ui, a0, a1) } else { change(ui, l0, l1) }
            ui.add_space(2.0);
            ui.label(RichText::new("Click an account to see its transactions.").size(12.0).color(MUTED));
        }
        _ => {
            line(ui, "Assets", a1, false, Color32::from_gray(30));
            line(ui, "Liabilities", l1, false, amount_color(l1));
            ui.separator();
            line(ui, "Net Worth", a1 + l1, true, amount_color(a1 + l1));
            change(ui, a0 + l0, a1 + l1);
            ui.add_space(6.0);
            egui::ScrollArea::vertical().id_salt("nw_months").max_height(170.0).show(ui, |ui| {
                egui::Grid::new("nw_month_grid").num_columns(4).spacing([14.0, 4.0]).striped(true).show(ui, |ui| {
                    for h in ["Month End", "Assets", "Liabilities", "Net Worth"] {
                        ui.label(RichText::new(h).size(12.5).strong().color(Color32::from_gray(80)));
                    }
                    ui.end_row();
                    for (day, (a, l)) in d.points.iter().rev() {
                        ui.label(RichText::new(fmt_date(*day)).size(13.0));
                        ui.label(RichText::new(money(*a)).size(13.0));
                        ui.label(RichText::new(money(*l)).size(13.0).color(amount_color(*l)));
                        ui.label(RichText::new(money(a + l)).size(13.0).color(amount_color(a + l)));
                        ui.end_row();
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Accounts with money in them count as assets; accounts that owe count as liabilities. Open Assets or Liabilities to see each account.").size(12.0).color(MUTED));
        }
    }
    nav
}

/// A card's dates pull-down of register date choices (as Recent Transactions
/// has) on its subtitle line; with Custom Dates, From/To calendars take the
/// top of the body, which shrinks to make room. `shown` is the range now
/// showing, where Custom Dates starts.
fn card_dates(ui: &mut egui::Ui, shell: Rect, body: &mut Rect, id: &str, dates: &mut register::DateFilter, span: (NaiveDate, NaiveDate), shown: (NaiveDate, NaiveDate)) {
    let mut head = child(ui, shell, &format!("{id}_head"), Layout::left_to_right(Align::Center));
    head.spacing_mut().interact_size.y = 22.0;
    let sep = head.cursor().left();
    head.painter().vline(sep - 5.0, shell.top() + 4.0..=shell.bottom() - 4.0, Stroke::new(1.0, Color32::from_gray(215)));
    let custom = matches!(dates, register::DateFilter::Custom(..));
    egui::ComboBox::from_id_salt(id).selected_text(RichText::new(dates.label()).size(13.0)).width(118.0).show_ui(&mut head, |ui| {
        for f in register::DateFilter::ALL {
            let r = ui.selectable_label(*dates == f, f.label());
            let r = if f == register::DateFilter::All {
                r.on_hover_text(format!("From the first transaction ({}) to the latest ({})", fmt_date(span.0), fmt_date(span.1)))
            } else {
                r
            };
            if r.clicked() {
                *dates = f;
            }
        }
        ui.separator();
        // Starts from the dates showing; From/To calendars appear under it.
        if ui.selectable_label(custom, CUSTOM_DATES).clicked() && !custom {
            *dates = register::DateFilter::Custom(shown.0, shown.1);
        }
    });
    if let register::DateFilter::Custom(mut a, mut b) = *dates {
        // No room on the subtitle line: the From/To calendars sit at the top of the card.
        let strip = Rect::from_min_size(body.min, vec2(body.width(), 26.0));
        let mut row = child(ui, strip, &format!("{id}_custom"), Layout::left_to_right(Align::Center));
        if custom_range(&mut row, &format!("{id}_range"), &mut a, &mut b) {
            *dates = register::DateFilter::Custom(a, b);
        }
        body.min.y += 34.0;
    }
}

/// A card's dates pull-down on its subtitle line (the report choices, All
/// Dates and Custom Dates…); with Custom Dates, From/To calendars take the
/// top of the card's body, which shrinks to make room. True when it changed.
fn card_period(ui: &mut egui::Ui, shell: Rect, body: &mut Rect, id: &str, period: &mut Period, ledger: &Ledger) -> bool {
    let before = *period;
    let mut head = child(ui, shell, &format!("{id}_head"), Layout::left_to_right(Align::Center));
    head.spacing_mut().interact_size.y = 22.0;
    let sep = head.cursor().left();
    head.painter().vline(sep - 5.0, shell.top() + 4.0..=shell.bottom() - 4.0, Stroke::new(1.0, Color32::from_gray(215)));
    let custom = matches!(period, Period::Custom { .. });
    let shown = if custom { CUSTOM_DATES.trim_end_matches('…').to_string() } else { period.label() };
    egui::ComboBox::from_id_salt(id).selected_text(RichText::new(shown).size(13.0)).width(124.0).show_ui(&mut head, |ui| {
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
    if let Period::Custom { mut from, mut to } = *period {
        let strip = Rect::from_min_size(body.min, vec2(body.width(), 26.0));
        let mut row = child(ui, strip, &format!("{id}_custom"), Layout::left_to_right(Align::Center));
        if custom_range(&mut row, &format!("{id}_range"), &mut from, &mut to) {
            *period = Period::Custom { from, to };
        }
        body.min.y += 34.0;
    }
    *period != before
}

/// Which of `n` evenly spread x-axis labels to draw so they don't crowd
/// `width` (about 36 px each), always including the last.
fn label_every(n: usize, width: f32) -> usize {
    ((n as f32 * 36.0 / width.max(1.0)).ceil() as usize).max(1)
}

/// A child area of the page at `rect`, clipped to it.
fn child(ui: &mut egui::Ui, rect: Rect, salt: &str, layout: Layout) -> egui::Ui {
    let mut c = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(salt).layout(layout));
    c.set_clip_rect(rect.expand(2.0).intersect(ui.clip_rect()));
    c
}

/// One line of the Budget card: label and budget, a bar showing the actual
/// amount, and the difference under it. The actual part of the bar (with its
/// amount) takes a click; returns whether it was clicked. `tip` is its tooltip.
fn budget_bar(ui: &mut egui::Ui, label: &str, budget: f64, actual: f64, color: Color32, income: bool, tip: &str) -> bool {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
    let p = ui.painter();
    p.text(pos2(r.left(), r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(16.0), Color32::from_gray(25));
    p.text(pos2(r.right(), r.center().y), Align2::RIGHT_CENTER, money(budget), semibold_font(16.0), Color32::from_gray(25));
    let (bar, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
    let frac = if budget > 0.0 { (actual / budget).clamp(0.0, 1.0) } else if actual > 0.0 { 1.0 } else { 0.0 };
    let mut fill = bar;
    fill.set_width(bar.width() * frac as f32);
    let txt = money(actual);
    let tw = ui.painter().layout_no_wrap(txt.clone(), semibold_font(14.5), Color32::WHITE).size().x;
    let inside = fill.width() > tw + 20.0;
    // The click area: the coloured part, and the amount beside it when it
    // doesn't fit inside.
    let hit = if inside { fill } else { Rect::from_min_max(bar.min, pos2(fill.right().max(bar.left()) + tw + 16.0, bar.bottom())) };
    let resp = ui.interact(hit, ui.scope_id().with(("budget_actual", label)), Sense::click());
    let hovered = resp.hovered();
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
    let p = ui.painter();
    p.rect_filled(bar, 6.0, Color32::from_gray(234));
    if fill.width() > 1.0 {
        // A little darker under the pointer.
        let c = if hovered { Color32::from_rgb((color.r() as f32 * 0.85) as u8, (color.g() as f32 * 0.85) as u8, (color.b() as f32 * 0.85) as u8) } else { color };
        p.rect_filled(fill, 6.0, c);
    }
    if inside {
        p.text(pos2(fill.right() - 10.0, bar.center().y), Align2::RIGHT_CENTER, txt, semibold_font(14.5), Color32::WHITE);
    } else {
        let t = p.text(pos2(fill.right().max(bar.left()) + 8.0, bar.center().y), Align2::LEFT_CENTER, txt, semibold_font(14.5), if hovered { ACCENT } else { Color32::from_gray(60) });
        if hovered {
            p.hline(t.x_range(), t.bottom() - 1.0, Stroke::new(1.0, ACCENT));
        }
    }
    let diff = actual - budget;
    let (word, val, col) = if income {
        if diff >= 0.0 { ("Surplus: ", diff, Color32::from_gray(25)) } else { ("To go: ", -diff, Color32::from_gray(25)) }
    } else if diff > 0.004 {
        ("Over: ", diff, RED)
    } else {
        ("Left: ", -diff, Color32::from_gray(25))
    };
    let (r, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
    let p = ui.painter();
    let vg = p.text(pos2(r.right(), r.center().y), Align2::RIGHT_CENTER, money(val), semibold_font(14.5), col);
    p.text(pos2(vg.left(), r.center().y), Align2::RIGHT_CENTER, word, FontId::proportional(14.5), if col == RED { RED } else { MUTED });
    resp.clicked()
}

/// A labelled figure in a chart card's footer, with an optional coloured
/// key bar on its left.
#[allow(clippy::too_many_arguments)]
fn footer_figure(p: &egui::Painter, x: f32, foot: Rect, label: &str, value: &str, color: Color32, key: Option<Color32>, right: bool) {
    let (align_l, align_v) = if right { (Align2::RIGHT_TOP, Align2::RIGHT_BOTTOM) } else { (Align2::LEFT_TOP, Align2::LEFT_BOTTOM) };
    let mut tx = x;
    if let Some(k) = key {
        // The key bar sits left of the text, whichever side it's aligned to.
        let kx = if right {
            let lw = p.layout_no_wrap(label.to_string(), FontId::proportional(13.0), color).size().x;
            let vw = p.layout_no_wrap(value.to_string(), semibold_font(15.0), color).size().x;
            x - lw.max(vw) - 10.0
        } else {
            tx += 10.0;
            x
        };
        p.rect_filled(Rect::from_min_size(pos2(kx, foot.top() + 3.0), vec2(3.0, foot.height() - 6.0)), 1.0, k);
    }
    p.text(pos2(tx, foot.top() + 2.0), align_l, label, FontId::proportional(13.0), Color32::from_gray(60));
    p.text(pos2(tx, foot.bottom() - 1.0), align_v, value, semibold_font(15.0), color);
}

/// The short blue date tag at the start of a line, as Quicken shows dates.
fn date_pill(p: &egui::Painter, left_center: Pos2, text: &str) {
    let g = p.layout_no_wrap(text.to_string(), FontId::proportional(13.5), PILL_FG);
    let r = Rect::from_min_size(pos2(left_center.x, left_center.y - 11.0), vec2((g.size().x + 14.0).max(58.0), 22.0));
    p.rect_filled(r, 4.0, PILL_BG);
    p.galley(pos2(r.center().x - g.size().x / 2.0, r.center().y - g.size().y / 2.0), g, PILL_FG);
}

/// Text cut short with "…" to fit `width`.
pub(super) fn truncated(p: &egui::Painter, left_center: Pos2, width: f32, text: &str, font: FontId, color: Color32, _right: bool) {
    if width < 8.0 {
        return;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let g = p.layout_job(job);
    p.galley(pos2(left_center.x, left_center.y - g.size().y / 2.0), g, color);
}

/// A small chevron: pointing down for descending, up for ascending.
pub(super) fn chevron(p: &egui::Painter, c: Pos2, down: bool, col: Color32) {
    let (w, dy) = (4.5, if down { 2.5 } else { -2.5 });
    let s = Stroke::new(1.3, col);
    p.line_segment([pos2(c.x - w, c.y - dy), pos2(c.x, c.y + dy)], s);
    p.line_segment([pos2(c.x, c.y + dy), pos2(c.x + w, c.y - dy)], s);
}

/// A lighter shade of a chart colour, for the percent tags.
fn tint(c: Color32) -> Color32 {
    let m = |v: u8| ((v as u16 + 2 * 255) / 3) as u8;
    Color32::from_rgb(m(c.r()), m(c.g()), m(c.b()))
}

/// A round chart top and gridline step for values up to `v` (four steps).
fn nice_scale(v: f64) -> (f64, f64) {
    let v = v.max(1.0);
    let raw = v / 4.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    ((v / step).ceil() * step, step)
}

/// Axis labels: "$0", "$500", "$40K", "$1.5M".
fn short_money(v: f64) -> String {
    let (sign, a) = if v < 0.0 { ("-", -v) } else { ("", v) };
    let s = if a >= 1_000_000.0 {
        let m = a / 1_000_000.0;
        if (m - m.round()).abs() < 0.05 { format!("{:.0}M", m) } else { format!("{:.1}M", m) }
    } else if a >= 1_000.0 {
        let k = a / 1_000.0;
        if (k - k.round()).abs() < 0.05 { format!("{:.0}K", k) } else { format!("{:.1}K", k) }
    } else {
        format!("{:.0}", a)
    };
    format!("{sign}${s}")
}

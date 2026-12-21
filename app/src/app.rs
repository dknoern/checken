//! The window: account sidebar, top navigation, bottom toolbar, and the view switch.

mod accounts;
mod budget;
mod categories;
mod entry;
mod filemenu;
mod home;
mod importer;
mod link_window;
mod plaid_ui;
mod library;
mod multiedit;
mod print;
mod register;
mod settings;
mod subs;
mod transfer_flow;
mod reports;
mod qreports;
mod updates;
mod widgets;

use crate::model::*;
use chrono::NaiveDate;
use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Margin, RichText, Sense, Stroke};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
pub use widgets::*;
use accounts::CHOICE_BANKING;

/// Near-black text for titles.
pub const NAVY: Color32 = Color32::from_rgb(0x1d, 0x1d, 0x1f);
pub const ACCENT: Color32 = Color32::from_rgb(0x2b, 0x62, 0xc4);
pub const RED: Color32 = Color32::from_rgb(0xd0, 0x2c, 0x2c);
pub const GREEN: Color32 = Color32::from_rgb(0x2f, 0x9a, 0x3a);
pub const CLEAR_GREEN: Color32 = Color32::from_rgb(0x5c, 0xb5, 0x47);
pub const ORANGE: Color32 = Color32::from_rgb(0xf0, 0x8c, 0x2e);
pub const DOT_BLUE: Color32 = Color32::from_rgb(0x3d, 0x9b, 0xe9);
/// The sidebar's cool blue-grey, as in Quicken's.
pub const SIDEBAR: Color32 = Color32::from_rgb(0xea, 0xed, 0xf1);
pub const BAND: Color32 = Color32::from_rgb(0xf3, 0xf3, 0xf3);
pub const MUTED: Color32 = Color32::from_rgb(0x70, 0x70, 0x74);
pub const LINE: Color32 = Color32::from_rgb(0xdd, 0xdd, 0xdd);
pub const PAPER: Color32 = Color32::WHITE;

#[derive(Clone, Copy, PartialEq)]
enum View {
    Home,
    Register,
    Budget,
    Reports,
    Categories,
}

struct App {
    ledger: Ledger,
    view: View,
    /// Which account the register shows; None means all accounts.
    acct_filter: Option<u32>,
    /// With no single account: a heading's accounts ("Savings", "Banking"); None means all.
    scope: Option<Scope>,
    reg_tab: register::RegTab,
    /// The register's Subscriptions tab: year, ranking, the service picked.
    subs: subs::SubsState,
    date_filter: register::DateFilter,
    status_filter: register::StatusFilter,
    /// The register column the lines are sorted by, and whether descending.
    /// Sort levels, first one first: (column, descending). Shift-click a
    /// heading to add a level.
    reg_sort: Vec<(register::SortCol, bool)>,
    /// How the Spending / Income category table is sorted (largest value first).
    cat_sort: (register::CatCol, bool),
    /// The Home dashboard's Recent Transactions search, sort and period.
    home: home::HomeState,
    cat_filter: Option<String>,
    search: String,
    selected: Option<u64>,
    /// The account of the selected line, so only one side of a transfer lights up.
    selected_acct: Option<u32>,
    form: Option<entry::TxnForm>,
    confirm_delete: bool,
    collapsed: BTreeSet<String>,
    show_hidden: bool,
    /// The left pane folded down to a narrow strip of buttons.
    sidebar_collapsed: bool,
    /// Height of the top bar last frame, so the sidebar's divider lines up with it.
    top_h: f32,
    account_form: Option<accounts::AccountForm>,
    budget_month: NaiveDate,
    budget_buf: BTreeMap<String, String>,
    budget_buf_month: Option<NaiveDate>,
    /// Categories whose subcategories are folded away (Categories and Budgets).
    cat_collapsed: BTreeSet<String>,
    /// The row selected on the Categories screen.
    cat_selected: Option<String>,
    /// The New / Edit Category window, while open.
    cat_dialog: Option<categories::CatDialog>,
    /// The kind and date range of the report being viewed.
    report: ReportKind,
    period: Period,
    report_folder: library::Folder,
    report_sel: Option<library::ReportKey>,
    report_open: Option<library::ReportKey>,
    /// The open report's Details sorted by a column (report, column, descending).
    report_sort: Option<(library::ReportKey, usize, bool)>,
    report_search: String,
    report_editor: Option<library::ReportEditor>,
    /// Rows, columns, interval and what's left out of the open Transaction, Summary or Comparison report.
    report_opts: ReportOpts,
    /// The Customize window, when open.
    report_customize: Option<qreports::Customize>,
    /// Lines of the open report folded or opened away from how they start
    /// (sections start open, categories with subcategories folded).
    report_folds: BTreeSet<String>,
    report_confirm_delete: bool,
    standard_open: bool,
    recent_reports: Vec<library::ReportKey>,
    menu_bar: Option<filemenu::MenuBar>,
    pending_restore: Option<filemenu::PendingRestore>,
    /// File > Purge All Data's confirmation, while it's open.
    pending_purge: Option<filemenu::PurgeDialog>,
    /// The password window: Save a Backup, or opening a protected backup.
    pending_password: Option<filemenu::PasswordDialog>,
    /// The Settings window, while it's open.
    settings_window: Option<settings::SettingsWindow>,
    /// The register opened from a transaction on Home shows "Back to Home"
    /// (the register it opened: an account, or None for All Transactions; it
    /// goes when the register shows anything else).
    back_home: Option<Option<u32>>,
    /// With back_home: the register was opened from a report (its name), so
    /// the link reads "Back to <report>" and returns to it instead.
    back_report: Option<String>,
    /// With back_home: a transaction opened from the Subscriptions tab, and the
    /// accounts that tab showed (an account, or a heading), to go back to.
    back_subs: Option<(Option<u32>, Option<Scope>)>,
    /// With back_home: a category's transactions opened from the Budgets page
    /// (its month, and whether Budgets itself had "Back to Home"), to go back to.
    back_budget: Option<(NaiveDate, bool)>,
    /// With back_home: a category's transactions opened from the Categories
    /// page's right-click menu, for "‹ Back to Categories".
    back_categories: bool,
    /// The Category filter shows only transactions filed directly under this
    /// category, not its subcategories (from Categories › Show Transactions).
    /// It lapses as soon as the Category filter shows anything else.
    cat_only: Option<String>,
    /// Opened from a band in the Flow tab's chart: the register it was in
    /// (account, heading, dates), for "Back to Flow".
    back_flow: Option<(Option<u32>, Option<Scope>, register::DateFilter)>,
    /// The Transactions tab showing one subscription's transactions only:
    /// (the service's name, its transaction ids). Clear Filters, its ✕ or
    /// another register lets it go.
    svc_filter: Option<(String, BTreeSet<u64>)>,
    /// Lines picked with ⌘-click, Shift-click or ⌘A (two or more), for
    /// editing or deleting together; empty when one line (`selected`) is.
    multi: BTreeSet<u64>,
    /// How many times changes were saved: part of what the kept register
    /// lines and balances were worked out from.
    ledger_gen: u64,
    /// ledger_stamp() at the start of this frame.
    frame_stamp: std::cell::Cell<(u64, u64)>,
    /// The register's lines as last worked out (see register::visible_rows).
    rows_cache: std::cell::RefCell<Vec<(register::RowsKey, Vec<register::Row>)>>,
    /// Every account's (balance, cleared balance) as last worked out.
    bal_cache: std::cell::RefCell<Option<((u64, u64), std::rc::Rc<std::collections::HashMap<u32, (f64, f64)>>)>>,
    /// The Transaction Info window, changing the selected lines together.
    multi_edit: Option<multiedit::MultiEdit>,
    /// The "Delete transactions?" window from a line's right-click menu (their ids).
    pending_delete_txns: Option<Vec<u64>>,
    /// The most recent deletion, kept so Undelete can put it back as it was
    /// (each transaction with its place in the list). Kept until the next
    /// deletion or until Checken quits.
    last_deleted: Vec<(usize, Transaction)>,
    /// Savings, Loan payments or Moved to other accounts clicked in the Flow
    /// chart: (its name, its accounts); the list shows only their lines until
    /// Show All, Clear Filters or another register.
    flow_accts: Option<(String, Vec<u32>)>,
    /// A band clicked in the Flow chart (transfers between two accounts, or a
    /// group such as "Other income"): (what it is, the exact transactions it
    /// counts); the list shows only those until Show All, Clear Filters or
    /// Back to Flow.
    flow_ids: Option<(String, BTreeSet<u64>)>,
    /// Start the register list at the top the next time it's drawn (a band
    /// was clicked in the Flow chart).
    reg_to_top: bool,
    /// The Flow tab: also chart transfers whose other account is unknown.
    flow_unmatched: bool,
    /// The Flow tab: also chart income sources → Gross Income → accounts.
    flow_income: bool,
    /// The Flow tab's view: the whole picture, where the money went, or
    /// the transfers between accounts.
    flow_view: transfer_flow::FlowView,
    /// Scroll the register to the selected line the next time it's drawn (it
    /// was picked on Home, Subscriptions or by Undelete), then let it be.
    reg_reveal: bool,
    /// Help › Check for Updates: the check running and its window.
    updates: updates::Updates,
    pending_import: Option<importer::PendingImport>,
    /// "Can't import this file": a Quicken Transfer File (QXF) or another file
    /// Checken can't read, with what to export from Quicken instead.
    import_notice: Option<importer::ImportNotice>,
    /// Duplicate imported transactions waiting for the person to confirm.
    pending_dedupe: Option<Vec<u64>>,
    /// An account waiting for the person to confirm Delete….
    pending_delete_account: Option<u32>,
    /// The Merge Into… window: (the account to merge away, the one picked to keep).
    pending_merge: Option<(u32, Option<u32>)>,
    /// Bank connections through Plaid: background work and its windows.
    plaid: plaid_ui::PlaidUi,
    /// A Plaid action to start on the first frame (CHECKEN_PLAID, for checks).
    plaid_autostart: Option<String>,
    /// Frames a screenshot run has waited for bank work.
    plaid_wait: u32,
    /// A check run accepts the connect window's suggestions by itself.
    plaid_auto_accept: bool,
    plaid_ctx: Option<egui::Context>,
    dirty: bool,
    status: String,
    shot: Option<PathBuf>,
    frames: u32,
    shot_requested: bool,
    shot_img: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

impl App {
    fn new(shot: Option<PathBuf>) -> App {
        if shot.is_some() {
            // A screenshot run never writes the person's files, bank keys included.
            crate::plaid::practice_run();
            // Nor reads the Keychain: an encrypted data file shows the sample.
            crate::vault::practice_run();
        }
        // A screenshot run reads the data but never changes files.
        let mut ledger = Ledger::load_with(shot.is_none());
        // With no data file yet (a first launch, or after Purge All Data),
        // write it now, so ledger.json is always where the person expects it
        // even before they change anything. Screenshot runs never write.
        if shot.is_none() && !crate::model::data_path().exists() {
            let _ = ledger.save();
        }
        // CHECKEN_SAMPLE=1 shows the sample data in a screenshot run, whatever
        // the person's data holds (it's never saved).
        if shot.is_some() && std::env::var("CHECKEN_SAMPLE").as_deref() == Ok("1") {
            ledger = Ledger::sample();
        }
        // CHECKEN_SAMPLE_GROW=<n> adds n copies of the transactions, spread back
        // over the years and many with payees of their own, to check how the
        // screens cope with a big ledger (screenshot runs only; never saved).
        if shot.is_some()
            && let Some(n) = std::env::var("CHECKEN_SAMPLE_GROW").ok().and_then(|n| n.parse::<usize>().ok())
            && !ledger.transactions.is_empty()
        {
            let base = ledger.transactions.clone();
            let mut id = base.iter().map(|t| t.id).max().unwrap_or(0);
            for i in 0..n {
                let mut t = base[i % base.len()].clone();
                id += 1;
                t.id = id;
                t.transfer = None;
                t.date -= chrono::TimeDelta::days(((i / base.len()) * 9 % 2500) as i64);
                if i % 3 == 0 {
                    t.payee = format!("{} STORE {}", t.payee, i % 4000);
                }
                ledger.transactions.push(t);
            }
        }
        // CHECKEN_PLAID_SERVER points a check run at another Plaid server.
        if let Ok(server) = std::env::var("CHECKEN_PLAID_SERVER") {
            ledger.plaid.server_url = server;
        }
        // POCKET_LEDGER_VIEW picks the opening screen (handy for screenshots).
        let env = std::env::var("POCKET_LEDGER_VIEW").unwrap_or_default();
        let view = match env.as_str() {
            "home" => View::Home,
            "budget" => View::Budget,
            "reports" => View::Reports,
            "categories" => View::Categories,
            _ => View::Register,
        };
        // CHECKEN_ACCOUNT=<name> opens that account's register (for checks).
        let named = std::env::var("CHECKEN_ACCOUNT").ok().and_then(|n| ledger.accounts.iter().find(|a| a.name == n).map(|a| a.id));
        let acct_filter = if named.is_some() {
            named
        } else if env == "account" {
            ledger.accounts.iter().find(|a| !a.closed).map(|a| a.id)
        } else {
            None
        };
        // Start on My Reports when there are some saved, otherwise on all of them.
        let report_folder = if ledger.reports.is_empty() { library::Folder::All } else { library::Folder::Mine };
        let mut app = App {
            ledger,
            view,
            acct_filter,
            scope: None,
            // POCKET_LEDGER_VIEW=spending|income|subscriptions|flow opens the register on that tab (for checks).
            reg_tab: match env.as_str() {
                "spending" => register::RegTab::Spending,
                "income" => register::RegTab::Income,
                "subscriptions" => register::RegTab::Subscriptions,
                "flow" | "transfers" => register::RegTab::Flow,
                _ => register::RegTab::Transactions,
            },
            subs: subs::SubsState::from_env(),
            // All Dates, as Quicken opens a register, so no filter is on.
            date_filter: register::DateFilter::from_env().unwrap_or(register::DateFilter::All),
            status_filter: register::StatusFilter::Any,
            // Newest first, as Quicken opens a register. CHECKEN_SORT=<column>[-up|-down] for checks.
            reg_sort: register::SortCol::from_env(),
            // CHECKEN_CAT_SORT=<category|count|value|percent>[-up|-down] for checks.
            cat_sort: register::CatCol::from_env(),
            home: Default::default(),
            // CHECKEN_CAT_FILTER=<category> opens with that category chosen, for checks.
            cat_filter: std::env::var("CHECKEN_CAT_FILTER").ok().filter(|c| !c.is_empty()),
            search: String::new(),
            selected: None,
            selected_acct: None,
            form: None,
            confirm_delete: false,
            collapsed: BTreeSet::new(),
            show_hidden: false,
            sidebar_collapsed: std::env::var("POCKET_LEDGER_SIDEBAR").as_deref() == Ok("collapsed"),
            top_h: 61.0,
            account_form: None,
            budget_month: first_of_month(today()),
            budget_buf: BTreeMap::new(),
            budget_buf_month: None,
            cat_collapsed: BTreeSet::new(),
            cat_selected: None,
            cat_dialog: None,
            report: ReportKind::Transaction,
            period: Period::ThisMonth,
            report_folder,
            report_sel: None,
            report_open: None,
            // CHECKEN_REPORT_SORT=<column number>[-up|-down] sorts the open report (for checks).
            report_sort: None,
            report_search: String::new(),
            report_editor: None,
            report_opts: ReportOpts::default(),
            report_customize: None,
            report_folds: BTreeSet::new(),
            report_confirm_delete: false,
            standard_open: true,
            recent_reports: Vec::new(),
            menu_bar: None,
            pending_restore: None,
            pending_purge: None,
            pending_password: if std::env::var("CHECKEN_BACKUP_DIALOG").as_deref() == Ok("1") {
                // For checks: open Save a Backup's password window at start.
                Some(filemenu::PasswordDialog::backup(true))
            } else {
                None
            },
            back_home: None,
            back_report: None,
            back_subs: None,
            back_budget: None,
            back_categories: false,
            cat_only: None,
            back_flow: None,
            svc_filter: None,
            multi: BTreeSet::new(),
            ledger_gen: 0,
            frame_stamp: Default::default(),
            rows_cache: Default::default(),
            bal_cache: Default::default(),
            multi_edit: None,
            pending_delete_txns: None,
            last_deleted: Vec::new(),
            flow_ids: None,
            reg_to_top: false,
            flow_accts: None,
            flow_unmatched: false,
            flow_income: true,
            // CHECKEN_FLOW_VIEW=between starts the chart on transfers between accounts (for checks).
            flow_view: match std::env::var("CHECKEN_FLOW_VIEW").as_deref() {
                Ok("between") => transfer_flow::FlowView::Between,
                Ok("whole") => transfer_flow::FlowView::Whole,
                _ => transfer_flow::FlowView::Money,
            },
            reg_reveal: false,
            // CHECKEN_SETTINGS=1 opens Settings at start (for checks).
            settings_window: (std::env::var("CHECKEN_SETTINGS").as_deref() == Ok("1")).then(settings::SettingsWindow::new),
            updates: updates::Updates::default(),
            pending_import: None,
            import_notice: None,
            pending_dedupe: None,
            pending_delete_account: None,
            pending_merge: None,
            plaid: Default::default(),
            plaid_autostart: std::env::var("CHECKEN_PLAID").ok(),
            plaid_wait: 0,
            plaid_auto_accept: false,
            plaid_ctx: None,
            dirty: false,
            // A note from loading (couldn't unlock the data...) comes first.
            status: crate::model::take_note().unwrap_or_else(|| "Changes are saved automatically.".into()),
            shot,
            frames: 0,
            shot_requested: false,
            shot_img: Arc::new(Mutex::new(None)),
        };
        // CHECKEN_IMPORT=<file.csv> opens the import preview for that file at
        // start (handy for screenshots); CHECKEN_IMPORT_APPLY=1 also imports it.
        if let Some(path) = std::env::var_os("CHECKEN_IMPORT") {
            let src = if std::env::var("CHECKEN_IMPORT_BANK").as_deref() == Ok("1") { importer::Source::BankFile } else { importer::Source::Quicken };
            app.load_import(std::path::Path::new(&path), src);
            if std::env::var("CHECKEN_IMPORT_APPLY").as_deref() == Ok("1") {
                if let Some(p) = app.pending_import.take() {
                    app.finish_import(p);
                }
            }
        }
        // POCKET_LEDGER_VIEW=savings / banking opens that heading's register.
        match env.as_str() {
            "savings" => app.scope = Some(Scope::Kind(AccountKind::Savings)),
            "banking" => app.scope = Some(Scope::Group("Banking")),
            _ => {}
        }
        // CHECKEN_DELETE_ACCOUNT=<name> opens the Delete… confirmation for that account at start.
        if let Ok(name) = std::env::var("CHECKEN_DELETE_ACCOUNT") {
            app.pending_delete_account = app.ledger.accounts.iter().find(|a| a.name == name).map(|a| a.id);
        }
        // CHECKEN_MERGE=<from name>[><into name>] opens Merge Into… for that account (with the
        // other picked); CHECKEN_MERGE_NOW=1 then merges at once (for checks).
        if let Ok(v) = std::env::var("CHECKEN_MERGE") {
            let id = |n: &str| app.ledger.accounts.iter().find(|a| a.name == n.trim()).map(|a| a.id);
            let (from, into) = v.split_once('>').map_or((v.as_str(), None), |(a, b)| (a, Some(b)));
            if let Some(f) = id(from) {
                let into = into.and_then(id);
                if let (Some(i), Ok("1")) = (into, std::env::var("CHECKEN_MERGE_NOW").as_deref()) {
                    app.merge_account(f, i);
                } else {
                    app.pending_merge = Some((f, into));
                }
            }
        }
        // CHECKEN_CATEGORY=<name> selects that category on the Categories screen;
        // CHECKEN_CATEGORY_DIALOG=edit|new|sub opens its window (for checks).
        if let Ok(name) = std::env::var("CHECKEN_CATEGORY") {
            app.cat_selected = Some(name);
        }
        if let Ok(which) = std::env::var("CHECKEN_CATEGORY_DIALOG") {
            app.open_category_dialog(&which);
        }
        // CHECKEN_UPDATE=available|current|failed shows the Check for Updates
        // window in that state (for checks and screenshots).
        if let Ok(which) = std::env::var("CHECKEN_UPDATE") {
            app.updates.view = Some(match which.as_str() {
                "available" => updates::UpdateView::Available(crate::update::Latest {
                    version: "0.1.12".into(),
                    download: format!("{}downloads/Checken-mac.dmg", crate::update::SITE),
                }),
                "current" => updates::UpdateView::UpToDate(crate::update::current().into()),
                "failed" => updates::UpdateView::Failed("Couldn't reach checken.org (could not resolve host).".into()),
                _ => updates::UpdateView::Checking,
            });
        }
        // CHECKEN_PURGE=1 opens the Purge All Data confirmation at start (for checks).
        if std::env::var("CHECKEN_PURGE").as_deref() == Ok("1") {
            app.pending_purge = Some(filemenu::PurgeDialog::default());
        }
        // CHECKEN_HOME_PICK=<payee> acts as if the newest line with that payee was
        // clicked on Home: the register with Back to Home, or with
        // POCKET_LEDGER_VIEW=home, Home on the way back (for checks).
        // CHECKEN_HOME_PICK_OLDEST=1 picks the oldest such line instead (far down the register).
        if let Ok(payee) = std::env::var("CHECKEN_HOME_PICK") {
            let lines = app.ledger.transactions.iter().filter(|t| t.payee == payee);
            let pick = if std::env::var("CHECKEN_HOME_PICK_OLDEST").as_deref() == Ok("1") {
                lines.min_by_key(|t| (t.date, t.id))
            } else {
                lines.max_by_key(|t| (t.date, t.id))
            }
            .map(|t| (t.account, t.id));
            if let Some((account, id)) = pick {
                let home = app.view == View::Home;
                app.open_from_home(account, id);
                if home {
                    app.back_to_home();
                }
            }
        }
        // CHECKEN_HOME_DRILL=category:<name> | payee:<name> | account:<name> | budget:now | month:<YYYY-MM>:income|expenses acts as a click on that
        // line of Spending by Category / Top Spending Payees (for checks).
        if let Ok(v) = std::env::var("CHECKEN_HOME_DRILL") {
            match v.split_once(':') {
                Some(("category", c)) => app.drill_down(register::DateFilter::ThisMonth, Some(c.to_string()), None),
                Some(("payee", p)) => app.drill_down(register::DateFilter::ThisQuarter, None, Some(p.to_string())),
                // budget:<anything>, as a click on View Budget in the Budget card.
                Some(("budget", _)) => {
                    app.go(View::Budget);
                    app.back_home = Some(None);
                }
                // budgetcat:<name>, as a click on that category on the Budgets page (this month).
                Some(("budgetcat", c)) => {
                    app.go(View::Budget);
                    app.budget_category_txns(c.to_string(), first_of_month(today()));
                }
                // categorytxns:<name>, as Show Transactions in that category's right-click menu.
                Some(("categorytxns", c)) => {
                    app.go(View::Categories);
                    app.category_txns(c.to_string());
                }
                // account:<name>, as a click on that line of Account Balances.
                Some(("account", n)) => {
                    if let Some(id) = app.ledger.accounts.iter().find(|a| a.name == n).map(|a| a.id) {
                        app.open_register(Some(id));
                        app.back_home = Some(Some(id));
                    }
                }
                // month:<YYYY-MM>:income|expenses, as a click on that bar of Income & Expense.
                Some(("month", rest)) => {
                    if let Some((m, kind)) = rest.split_once(':')
                        && let Ok(from) = NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d")
                    {
                        app.drill_down(register::DateFilter::Custom(from, last_of_month(from)), None, None);
                        app.reg_tab = if kind == "income" { register::RegTab::Income } else { register::RegTab::Spending };
                    }
                }
                _ => {}
            }
        }
        // CHECKEN_SEARCH=<text> types it in the register's search box (for checks).
        if let Ok(s) = std::env::var("CHECKEN_SEARCH") {
            app.search = s;
        }
        // CHECKEN_DELETE_NEWEST=1 deletes the newest transaction at start;
        // =undo deletes it and puts it back (for checks of Undelete).
        if let Ok(v) = std::env::var("CHECKEN_DELETE_NEWEST") {
            let newest = app.ledger.transactions.iter().max_by_key(|t| (t.date, t.id)).map(|t| t.id);
            if let Some(id) = newest {
                let before = app.ledger.transactions.len();
                let place = app.ledger.transactions.iter().position(|t| t.id == id);
                app.delete_txns(&[id]);
                if v == "undo" {
                    app.undelete();
                    let ok = app.ledger.transactions.len() == before && app.ledger.transactions.iter().position(|t| t.id == id) == place;
                    eprintln!("undelete check: {}", if ok { "restored in place" } else { "NOT restored" });
                }
            }
        }
        // CHECKEN_FLOW_CLICK=category|other|account|transfer clicks a band in the
        // Flow chart (Salary, Other income, into account 1, the largest transfer), for checks.
        if let Ok(v) = std::env::var("CHECKEN_FLOW_CLICK") {
            let nav = match v.as_str() {
                "account" => Some(transfer_flow::FlowNav::Account(1)),
                "other" => Some(transfer_flow::FlowNav::Categories("Other income".into(), vec!["Income:Other Income".into()])),
                "transfer" => app.shown_flows().0.first().map(|f| transfer_flow::FlowNav::Txns(format!("transfers {} → {}", app.end_name(f.from), app.end_name(f.to)), f.txns.clone())),
                // The sample's savings accounts (Rainy Day Savings, Retirement Fund).
                "savings" => Some(transfer_flow::FlowNav::Accounts("Savings".into(), vec![2, 5])),
                "loan" => Some(transfer_flow::FlowNav::Accounts("Loan payments".into(), vec![6])),
                _ => Some(transfer_flow::FlowNav::Category("Income:Salary".into())),
            };
            if let Some(nav) = nav {
                app.flow_nav(nav);
            }
        }
        // CHECKEN_DEDUPE=1 opens the Remove Duplicate Imports check at start.
        if std::env::var("CHECKEN_DEDUPE").as_deref() == Ok("1") {
            app.find_import_duplicates();
        }
        app
    }

    fn go(&mut self, view: View) {
        if self.view != view {
            self.view = view;
            self.form = None;
            self.confirm_delete = false;
            self.back_home = None;
            self.back_report = None;
            self.back_subs = None;
            self.back_budget = None;
            self.back_categories = false;
            self.back_flow = None;
            self.flow_accts = None;
            self.svc_filter = None;
            self.multi.clear();
        }
    }

    /// Show the register for one account (or all of them).
    fn open_register(&mut self, account: Option<u32>) {
        self.view = View::Register;
        self.back_home = None;
        self.back_report = None;
        self.back_subs = None;
        self.back_budget = None;
        self.back_categories = false;
        self.back_flow = None;
        self.flow_accts = None;
        if self.acct_filter != account || self.scope.is_some() {
            self.acct_filter = account;
            self.scope = None;
            self.svc_filter = None;
            self.multi.clear();
            self.selected = None;
            self.form = None;
            self.cat_filter = None;
            self.confirm_delete = false;
        }
    }

    /// Show the register for every account under a heading, as Quicken does
    /// when "Savings" or "Banking" is selected.
    fn open_scope(&mut self, scope: Scope) {
        self.view = View::Register;
        self.back_home = None;
        self.back_report = None;
        self.back_subs = None;
        self.back_budget = None;
        self.back_categories = false;
        self.back_flow = None;
        self.flow_accts = None;
        if self.scope != Some(scope) || self.acct_filter.is_some() {
            self.acct_filter = None;
            self.scope = Some(scope);
            self.svc_filter = None;
            self.multi.clear();
            self.selected = None;
            self.form = None;
            self.cat_filter = None;
            self.confirm_delete = false;
        }
    }

    /// Whether the register (with no single account chosen) includes this account.
    fn in_scope(&self, a: &Account) -> bool {
        match self.scope {
            Some(s) => s.includes(a),
            None => !a.closed,
        }
    }

    /// Open accounts of one kind in list order (by name, as Quicken lists them).
    fn list_accounts(&self, kind: AccountKind) -> Vec<&Account> {
        let mut v: Vec<&Account> = self.ledger.accounts.iter().filter(|a| !a.closed && a.kind == kind).collect();
        v.sort_by_key(|a| a.name.to_lowercase());
        v
    }

    fn category_text(&self, t: &Transaction, viewing: u32) -> String {
        if !t.splits.is_empty() {
            return entry::SPLIT_LABEL.to_string();
        }
        if let Some(x) = t.transfer {
            let other = if t.account == viewing { x } else { t.account };
            format!("Transfer: {}", self.ledger.account_name(other))
        } else if t.category.is_empty() {
            "Uncategorized".into()
        } else {
            t.category.clone()
        }
    }

    fn has_uncleared(&self, account: u32) -> bool {
        self.ledger
            .transactions
            .iter()
            .any(|t| t.cleared == Cleared::No && (t.account == account || t.transfer == Some(account)))
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let tabs: [(&str, View); 4] = [("Home", View::Home), ("Reports", View::Reports), ("Budget", View::Budget), ("Categories", View::Categories)];
        let gap = 30.0;
        let widths: Vec<f32> = tabs
            .iter()
            .map(|(l, _)| ui.painter().layout_no_wrap(l.to_string(), semibold_font(14.5), NAVY).size().x)
            .collect();
        let total: f32 = widths.iter().sum::<f32>() + gap * (tabs.len() as f32 - 1.0);
        ui.horizontal(|ui| {
            ui.set_height(32.0);
            ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
            ui.spacing_mut().item_spacing.x = gap;
            for (label, v) in tabs {
                let sel = self.view == v;
                let text = semibold(label).size(14.5).color(if sel { ACCENT } else { NAVY });
                let r = ui.add(egui::Label::new(text).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
                if sel {
                    let rr = r.rect;
                    ui.painter().hline(rr.x_range(), rr.bottom() + 4.0, Stroke::new(2.0, ACCENT));
                }
                if r.clicked() {
                    self.go(v);
                }
            }
        });
    }

    /// The strip at the top of the left pane, as tall as the top bar, with a
    /// divider under it that lines up with the top bar's.
    fn sidebar_header(&mut self, ui: &mut egui::Ui, add: impl FnOnce(&mut Self, &mut egui::Ui)) {
        let panel = ui.max_rect().expand2(egui::vec2(8.0, 10.0));
        let line_y = panel.top() + self.top_h;
        ui.horizontal(|ui| {
            ui.set_height((line_y - ui.cursor().top() - 2.0).max(30.0));
            add(self, ui);
        });
        ui.painter().hline(panel.x_range(), line_y, Stroke::new(1.0, Color32::from_gray(212)));
        let gap = line_y + 10.0 - ui.cursor().top();
        if gap > 0.0 {
            ui.add_space(gap);
        }
    }

    fn more_menu(&mut self, more: &egui::Response) {
        egui::Popup::menu(more).show(|ui| {
            if ui.button("Add account…").clicked() {
                self.open_account_form(None);
            }
            if ui.add_enabled(self.can_undelete(), egui::Button::new("Undelete Transaction   ⌘Z")).clicked() {
                ui.close();
                self.undelete();
            }
            if ui.button("Save a Backup…").clicked() {
                ui.close();
                self.save_backup();
            }
            if ui.button("Restore from Backup…").clicked() {
                ui.close();
                self.choose_restore();
            }
            if ui.button("Import Quicken CSV File…").clicked() {
                ui.close();
                self.choose_import(importer::Source::Quicken);
            }
            if ui.button("Import Mint.com File (CSV)…").clicked() {
                ui.close();
                self.choose_import(importer::Source::Mint);
            }
            if ui.button("Import Fidelity Full View File (CSV)…").clicked() {
                ui.close();
                self.choose_import(importer::Source::Fidelity);
            }
            if ui.button("Import Bank File (QFX, OFX)…").clicked() {
                ui.close();
                self.choose_import(importer::Source::BankFile);
            }
            if ui.button("Remove Duplicate Imports…").clicked() {
                ui.close();
                self.find_import_duplicates();
            }
            ui.separator();
            if ui.button("Connect a Bank Account (Plaid)…").clicked() {
                ui.close();
                let ctx = ui.ctx().clone();
                self.plaid_connect(&ctx, None);
            }
            if ui.button("Update All Bank Accounts").clicked() {
                ui.close();
                let ctx = ui.ctx().clone();
                self.plaid_refresh(&ctx, None);
            }
            if ui.button("Bank Connections (Plaid)…").clicked() {
                ui.close();
                self.plaid_open_settings();
            }
            ui.separator();
            if ui.button("Settings…").clicked() {
                ui.close();
                self.open_settings();
            }
            if ui.button("Check for Updates…").clicked() {
                ui.close();
                let ctx = ui.ctx().clone();
                self.check_for_updates(&ctx, true);
            }
            ui.separator();
            if ui.button(RichText::new("Purge All Data…").color(RED)).clicked() {
                ui.close();
                self.pending_purge = Some(filemenu::PurgeDialog::default());
            }
            ui.separator();
            if let Some(id) = self.acct_filter {
                if ui.button("Edit this account…").clicked() {
                    self.open_account_form(Some(id));
                }
                if ui.button("Delete this account…").clicked() {
                    ui.close();
                    self.pending_delete_account = Some(id);
                }
            }
            let label = if self.show_hidden { "Hide closed accounts" } else { "Show closed accounts" };
            if ui.button(label).clicked() {
                self.show_hidden = !self.show_hidden;
                self.sidebar_collapsed = false;
            }
            let label = if self.sidebar_collapsed { "Show sidebar" } else { "Hide sidebar" };
            if ui.button(format!("{label}   ⌃⌘S")).clicked() {
                self.sidebar_collapsed = !self.sidebar_collapsed;
            }
        });
    }

    /// The left pane folded down: the toggle, then round buttons for the
    /// account list, adding an account, and the More menu.
    fn sidebar_rail(&mut self, ui: &mut egui::Ui) {
        self.sidebar_header(ui, |app, ui| {
            ui.add_space(((ui.available_width() - 34.0) / 2.0).max(0.0));
            if icon_button(ui, Icon::Sidebar, "Show the sidebar (⌃⌘S)").clicked() {
                app.sidebar_collapsed = false;
            }
        });
        let any_new = self.ledger.accounts.iter().any(|a| !a.closed && self.has_uncleared(a.id));
        let mut goto: Option<Option<u32>> = None;
        let mut goscope: Option<Scope> = None;
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let accts = circle_button_badge(ui, Icon::Dollar, "Accounts", any_new);
            egui::Popup::menu(&accts).show(|ui| {
                ui.set_min_width(300.0);
                ui.spacing_mut().item_spacing.y = 1.0;
                let on_register = self.view == View::Register;
                if account_row(ui, "All Transactions", None, None, on_register && self.acct_filter.is_none() && self.scope.is_none(), true).clicked() {
                    goto = Some(None);
                }
                for group in LIST_GROUPS {
                    let mut accts: Vec<&Account> = self.ledger.accounts.iter().filter(|a| !a.closed && a.kind.list_group() == group).collect();
                    if accts.is_empty() {
                        continue;
                    }
                    accts.sort_by_key(|a| (AccountKind::LIST_ORDER.iter().position(|k| *k == a.kind), a.name.to_lowercase()));
                    ui.add_space(4.0);
                    let total: f64 = accts.iter().map(|a| self.bal(a.id)).sum();
                    let sel = on_register && self.acct_filter.is_none() && self.scope == Some(Scope::Group(group));
                    if account_row(ui, group, Some(total), None, sel, true).clicked() {
                        goscope = Some(Scope::Group(group));
                    }
                    for a in accts {
                        let selected = on_register && self.acct_filter == Some(a.id);
                        let dot = self.has_uncleared(a.id).then_some(DOT_BLUE);
                        if account_row(ui, &a.name, Some(self.bal(a.id)), dot, selected, false).clicked() {
                            goto = Some(Some(a.id));
                        }
                    }
                }
            });
            if circle_button(ui, Icon::Plus, "Add an account").clicked() {
                self.open_account_form(None);
            }
            let more = circle_button(ui, Icon::More, "More");
            self.more_menu(&more);
        });
        if let Some(a) = goto {
            self.open_register(a);
        }
        if let Some(s) = goscope {
            self.open_scope(s);
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        self.sidebar_header(ui, |app, ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // The three round buttons sit centred across the sidebar, as in
            // Quicken (three 32-point buttons and two 8-point gaps).
            let buttons_w = 3.0 * 32.0 + 2.0 * 8.0;
            ui.add_space(((ui.available_width() - buttons_w) / 2.0).max(0.0) - ui.spacing().item_spacing.x);
            // Update every bank-connected account, as Quicken's ⟳ button does.
            let tip = if app.plaid.busy.is_some() { "Updating from the bank…" } else { "Update bank accounts" };
            // Its arrows turn while Checken is busy with the bank.
            if refresh_button(ui, tip, app.plaid.busy.is_some()).clicked() {
                let ctx = ui.ctx().clone();
                app.plaid_refresh(&ctx, None);
            }
            if circle_button(ui, Icon::Plus, "Add an account").clicked() {
                app.open_account_form(None);
            }
            let more = circle_button(ui, Icon::More, "More");
            app.more_menu(&more);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, Icon::Sidebar, "Hide the sidebar (⌃⌘S)").clicked() {
                    app.sidebar_collapsed = true;
                }
            });
        });

        let mut goto: Option<Option<u32>> = None;
        let mut open_edit: Option<u32> = None;
        let mut toggle_close: Option<u32> = None;
        let mut ask_delete: Option<u32> = None;
        let mut acct_act: Option<AcctAct> = None;
        let mut toggle_group: Option<String> = None;
        let mut goscope: Option<Scope> = None;
        let on_register = self.view == View::Register;
        // As in Quicken, the scroll bar gets its own lane at the right (the
        // amounts move left to make room for it) and a slim grey handle,
        // instead of floating over the balances.
        ui.spacing_mut().scroll = egui::style::ScrollStyle {
            bar_width: 7.0,
            bar_inner_margin: 6.0,
            bar_outer_margin: 1.0,
            handle_min_length: 28.0,
            ..egui::style::ScrollStyle::solid()
        };
        {
            let w = &mut ui.visuals_mut().widgets;
            w.inactive.bg_fill = Color32::from_rgb(0xb4, 0xba, 0xc4);
            w.hovered.bg_fill = Color32::from_rgb(0x9a, 0xa1, 0xad);
            w.active.bg_fill = Color32::from_rgb(0x84, 0x8c, 0x99);
        }
        ui.visuals_mut().extreme_bg_color = SIDEBAR;
        // The Total stays put at the bottom, as in Quicken; the accounts
        // scroll in the space above it.
        const TOTAL_H: f32 = 40.0;
        let scrolled = egui::ScrollArea::vertical().auto_shrink([false, false]).max_height((ui.available_height() - TOTAL_H).max(60.0)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            // Accounts picked from the Flow chart's Savings, Loan payments... are
            // highlighted themselves, instead of All Transactions.
            let flow_picked = |id: u32| on_register && self.acct_filter.is_none() && self.flow_accts.as_ref().is_some_and(|(_, ids)| ids.contains(&id));
            let all_selected = on_register && self.acct_filter.is_none() && self.scope.is_none() && self.flow_accts.is_none();
            if account_row(ui, "All Transactions", None, None, all_selected, true).clicked() {
                goto = Some(None);
            }
            ui.add_space(6.0);
            // Quicken's hierarchy: Banking > Checking, Savings, Credit Card, Cash;
            // Investing > Brokerage; Property & Debt > Asset, Loan. Every heading
            // can be selected to see its accounts' transactions together.
            for group in LIST_GROUPS {
                let accts: Vec<&Account> = self.ledger.accounts.iter().filter(|a| !a.closed && a.kind.list_group() == group).collect();
                if accts.is_empty() {
                    continue;
                }
                let total: f64 = accts.iter().map(|a| self.bal(a.id)).sum();
                let open = !self.collapsed.contains(group);
                let sel = on_register && self.acct_filter.is_none() && self.scope == Some(Scope::Group(group));
                let (resp, fold) = heading_row(ui, group, Some(total), Some(open), sel);
                if fold {
                    toggle_group = Some(group.to_string());
                } else if resp.clicked() {
                    goscope = Some(Scope::Group(group));
                }
                if !open {
                    ui.add_space(6.0);
                    continue;
                }
                for kind in AccountKind::LIST_ORDER.iter().copied().filter(|k| k.list_group() == group) {
                    let of_kind = self.list_accounts(kind);
                    if of_kind.is_empty() {
                        continue;
                    }
                    ui.add_space(2.0);
                    let sel = on_register && self.acct_filter.is_none() && self.scope == Some(Scope::Kind(kind));
                    if heading_row(ui, kind.label(), None, None, sel).0.clicked() {
                        goscope = Some(Scope::Kind(kind));
                    }
                    for a in of_kind {
                        let selected = (on_register && self.acct_filter == Some(a.id)) || flow_picked(a.id);
                        let dot = self.has_uncleared(a.id).then_some(DOT_BLUE);
                        let resp = account_row(ui, &a.name, Some(self.bal(a.id)), dot, selected, false);
                        if resp.clicked() {
                            goto = Some(Some(a.id));
                        }
                        // Right-click, as in Quicken's sidebar.
                        let linked = self.ledger.plaid.links.get(&a.id).map(|l| l.item_id.clone());
                        resp.context_menu(|ui| account_menu(ui, a.id, linked.as_deref(), &mut acct_act));
                    }
                }
                ui.add_space(8.0);
            }
            let closed: Vec<&Account> = self.ledger.accounts.iter().filter(|a| a.closed).collect();
            if !closed.is_empty() {
                let r = ui.horizontal(|ui| {
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(16.0, 22.0), Sense::click());
                    chevron(ui, rect.center(), self.show_hidden);
                    let l = ui.add(egui::Label::new(semibold("Hidden Accounts").size(14.0)).sense(Sense::click()));
                    resp.clicked() || l.clicked()
                });
                if r.inner {
                    self.show_hidden = !self.show_hidden;
                }
                if self.show_hidden {
                    for a in closed {
                        let selected = on_register && self.acct_filter == Some(a.id);
                        let resp = account_row(ui, &a.name, Some(self.bal(a.id)), None, selected, false);
                        if resp.clicked() {
                            goto = Some(Some(a.id));
                        }
                        resp.context_menu(|ui| {
                            if ui.button("Account Settings…").clicked() {
                                open_edit = Some(a.id);
                                ui.close();
                            }
                            if ui.button("Show in Account List").clicked() {
                                toggle_close = Some(a.id);
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Delete…").on_hover_text("Delete the account and its transactions").clicked() {
                                ask_delete = Some(a.id);
                                ui.close();
                            }
                        });
                    }
                }
            }
            ui.add_space(6.0);
        });
        // The pinned Total, under a line across the sidebar.
        let line = ui.cursor().top() + 3.0;
        let full = ui.max_rect().expand2(egui::vec2(8.0, 0.0)).x_range();
        ui.painter().hline(full, line, Stroke::new(1.0, Color32::from_rgb(0xcf, 0xd4, 0xdb)));
        ui.add_space(8.0);
        let nw = self.ledger.net_worth_at(None);
        ui.horizontal(|ui| {
            ui.set_height(26.0);
            ui.add_space(14.0);
            ui.label(semibold("Total").size(14.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Line up with the balances: left of the scroll bar's lane
                // (7 + 6 + 1 points) when the list scrolls, at the edge when it doesn't.
                let lane = if scrolled.content_size.y > scrolled.inner_rect.height() + 0.5 { 14.0 } else { 0.0 };
                ui.add_space(6.0 + lane);
                ui.label(semibold(money_whole(nw)).size(14.0).color(amount_color(nw)));
            });
        });
        if let Some(g) = toggle_group {
            if !self.collapsed.remove(&g) {
                self.collapsed.insert(g);
            }
        }
        if let Some(a) = goto {
            self.open_register(a);
        }
        if let Some(id) = open_edit {
            self.open_account_form(Some(id));
        }
        if ask_delete.is_some() {
            self.pending_delete_account = ask_delete;
        }
        if let Some(act) = acct_act {
            let ctx = ui.ctx().clone();
            self.account_act(&ctx, act);
        }
        if let Some(s) = goscope {
            self.open_scope(s);
        }
        if let Some(id) = toggle_close {
            if let Some(a) = self.ledger.accounts.iter_mut().find(|a| a.id == id) {
                a.closed = !a.closed;
                self.status = format!("{} is now {}.", a.name, if a.closed { "hidden" } else { "open" });
                self.dirty = true;
            }
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if self.view == View::Register {
                self.register_toolbar_left(ui);
            }
            ui.add_space(16.0);
            match &self.plaid.busy {
                Some(b) => {
                    ui.add(egui::Spinner::new().size(14.0));
                    ui.label(RichText::new(b).color(ACCENT));
                }
                None => {
                    ui.label(RichText::new(&self.status).color(MUTED));
                }
            }
            if self.view == View::Register {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.register_toolbar_right(ui));
            }
        });
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(path) = self.shot.clone() else { return };
        // Bank work started for a check gets up to a minute to finish first.
        if self.plaid.busy.is_some() && self.frames < 3600 {
            self.frames = self.frames.max(1);
            self.plaid_wait += 1;
            if self.plaid_wait < 3600 {
                ctx.request_repaint();
                return;
            }
        }
        self.frames += 1;
        ctx.request_repaint();
        if self.frames >= 120 && !self.shot_requested {
            self.shot_requested = true;
            let slot = self.shot_img.clone();
            ctx.request_screenshot(move |img| {
                *slot.lock().unwrap() = Some(img);
            });
        }
        let taken = self.shot_img.lock().unwrap().take();
        if let Some(img) = taken {
            let [w, h] = img.size;
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            let ok = image::RgbaImage::from_raw(w as u32, h as u32, bytes)
                .map(|buf| buf.save(&path).map_err(|e| eprintln!("could not save screenshot: {e}")).is_ok())
                .unwrap_or(false);
            std::process::exit(if ok { 0 } else { 1 });
        }
    }
}

/// Checken's icon as a texture, made once and kept, for windows that show it.
pub(super) fn icon_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique("checken_icon_texture");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let size = 96u32;
    let px = crate::icon::pixels(size);
    if px.len() != (size * size * 4) as usize {
        return None;
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([size as usize, size as usize], &px);
    let t = ctx.load_texture("checken-icon", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

fn chevron(ui: &egui::Ui, c: egui::Pos2, open: bool) {
    let s = 4.0;
    let st = Stroke::new(1.5, Color32::from_gray(90));
    let pts = if open {
        [egui::pos2(c.x - s, c.y - s / 2.0), egui::pos2(c.x, c.y + s / 2.0), egui::pos2(c.x + s, c.y - s / 2.0)]
    } else {
        [egui::pos2(c.x - s / 2.0, c.y - s), egui::pos2(c.x + s / 2.0, c.y), egui::pos2(c.x - s / 2.0, c.y + s)]
    };
    ui.painter().line_segment([pts[0], pts[1]], st);
    ui.painter().line_segment([pts[1], pts[2]], st);
}

/// A heading in the account list. A top heading ("Banking") has a chevron
/// that folds it and a total; a sub-heading ("Savings") has neither. Clicking
/// the name selects the heading (its accounts' transactions together);
/// clicking the chevron folds it. Returns the row and whether to fold.
/// A bank action picked from an account's right-click menu.
enum BankAct {
    Update(String),
    Unlink(u32),
    Connect(u32),
}

/// What a right-click on an account asked for (the sidebar, or Home's
/// Account Balances card).
enum AcctAct {
    Edit(u32),
    Bank(BankAct),
    Hide(u32),
    Merge(u32),
    Delete(u32),
}

/// An account's right-click menu, as in Quicken's sidebar: Account Settings…,
/// Rename…, the bank connection, Hide…, Delete…. `linked` is its Plaid item.
fn account_menu(ui: &mut egui::Ui, id: u32, linked: Option<&str>, act: &mut Option<AcctAct>) {
    if ui.button("Account Settings…").clicked() {
        *act = Some(AcctAct::Edit(id));
        ui.close();
    }
    if ui.button("Rename…").clicked() {
        *act = Some(AcctAct::Edit(id));
        ui.close();
    }
    ui.separator();
    match linked {
        Some(item) => {
            if ui.button("Update from Bank").clicked() {
                *act = Some(AcctAct::Bank(BankAct::Update(item.to_string())));
                ui.close();
            }
            if ui.button("Stop Updating from Bank").on_hover_text("Keep the account and its transactions; stop downloading").clicked() {
                *act = Some(AcctAct::Bank(BankAct::Unlink(id)));
                ui.close();
            }
        }
        None => {
            if ui.button("Connect to Bank (Plaid)…").on_hover_text("Download this account's transactions from the bank").clicked() {
                *act = Some(AcctAct::Bank(BankAct::Connect(id)));
                ui.close();
            }
        }
    }
    ui.separator();
    if ui.button("Hide…").on_hover_text("Keep the account and its transactions, but take it out of the list").clicked() {
        *act = Some(AcctAct::Hide(id));
        ui.close();
    }
    if ui.button("Merge Into…").on_hover_text("Move all its transactions into another account, then remove this one").clicked() {
        *act = Some(AcctAct::Merge(id));
        ui.close();
    }
    ui.separator();
    if ui.button("Delete…").on_hover_text("Delete the account and its transactions").clicked() {
        *act = Some(AcctAct::Delete(id));
        ui.close();
    }
}

impl App {
    /// Carries out what an account's right-click menu asked for.
    fn account_act(&mut self, ctx: &egui::Context, act: AcctAct) {
        match act {
            AcctAct::Edit(id) => self.open_account_form(Some(id)),
            AcctAct::Delete(id) => self.pending_delete_account = Some(id),
            AcctAct::Merge(id) => self.pending_merge = Some((id, None)),
            AcctAct::Hide(id) => {
                if let Some(a) = self.ledger.accounts.iter_mut().find(|a| a.id == id) {
                    a.closed = !a.closed;
                    self.status = format!("{} is now {}.", a.name, if a.closed { "hidden" } else { "open" });
                    self.dirty = true;
                }
            }
            AcctAct::Bank(BankAct::Update(item)) => self.plaid_refresh(ctx, Some(item)),
            AcctAct::Bank(BankAct::Unlink(id)) => self.plaid_unlink(id),
            AcctAct::Bank(BankAct::Connect(id)) => self.plaid_connect(ctx, Some(id)),
        }
    }
}

fn heading_row(ui: &mut egui::Ui, name: &str, total: Option<f64>, open: Option<bool>, selected: bool) -> (egui::Response, bool) {
    let top = open.is_some();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), if top { 25.0 } else { 22.0 }), Sense::click());
    let chev = open.map(|_| {
        let r = egui::Rect::from_min_size(rect.min, egui::vec2(18.0, rect.height()));
        ui.interact(r, resp.id.with("fold"), Sense::click())
    });
    let on_chev = chev.as_ref().is_some_and(|c| c.hovered());
    let p = ui.painter().clone();
    // Selected and hovered rows: darker shades of the sidebar's blue-grey.
    if selected {
        p.rect_filled(rect, 5.0, Color32::from_rgb(0xd6, 0xdb, 0xe2));
    } else if resp.hovered() && !on_chev {
        p.rect_filled(rect, 5.0, Color32::from_rgb(0xe0, 0xe4, 0xea));
    }
    if let Some(o) = open {
        chevron(ui, egui::pos2(rect.left() + 7.0, rect.center().y), o);
    }
    let (x, font, color) = if top {
        (rect.left() + 18.0, semibold_font(14.0), NAVY)
    } else {
        (rect.left() + 14.0, semibold_font(13.5), if selected { NAVY } else { Color32::from_gray(110) })
    };
    p.text(egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, name, font.clone(), color);
    if let Some(t) = total {
        p.text(egui::pos2(rect.right() - 6.0, rect.center().y), egui::Align2::RIGHT_CENTER, money_whole(t), font, amount_color(t));
    }
    let fold = chev.is_some_and(|c| c.clicked());
    (resp.on_hover_cursor(egui::CursorIcon::PointingHand), fold)
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.shot.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // What the data is this frame, worked out once: the kept register lines and
        // balances are used while it's the same (a change in the frame bypasses them).
        self.frame_stamp.set(self.ledger_stamp());
        self.handle_menu(&ctx);
        self.updates_poll();
        // A quiet check for a newer Checken at launch (never in a screenshot
        // run); it only says something, in the status line, if there is one.
        if !self.updates.launch_checked {
            self.updates.launch_checked = true;
            if self.shot.is_none() && std::env::var_os("CHECKEN_NO_UPDATE_CHECK").is_none() {
                self.check_for_updates(&ctx, false);
            }
        }
        self.plaid_poll();
        if let Some(what) = self.plaid_autostart.take() {
            match what.as_str() {
                "demo" => self.plaid_connect_from_server(&ctx),
                "demo-sync" => {
                    self.plaid_auto_accept = true;
                    self.plaid_ctx = Some(ctx.clone());
                    self.plaid_connect_from_server(&ctx);
                }
                "settings" => self.plaid_open_settings(),
                // Bank Connections with the test server picked, not saved yet (for checks).
                "settings-test" => {
                    self.plaid_open_settings();
                    if let Some(s) = self.plaid.settings.as_mut() {
                        s.0 = crate::plaid::TEST_SERVER.into();
                    }
                }
                // Shows the update button turning, as during a download (for checks).
                "spinning" => self.plaid.busy = Some("Updating from the bank…".into()),
                // The Bank Sync windows, with a made-up subscription (for checks and screenshots).
                // The window shown when the bank connection limit is reached.
                "limit" => {
                    self.plaid.limit_alert = Some(
                        "You've reached the limit of 5 bank connections for Bank Sync. To add another, remove one you no longer use in Bank Connections.".into(),
                    );
                }
                "subscribe" | "subscribe-code" | "subscribe-wait" | "settings-subscribed" | "settings-unused" | "settings-limit" => {
                    let mut b = crate::plaid::Billing {
                        enabled: true,
                        status: "none".into(),
                        amount_cents: 200,
                        currency: "usd".into(),
                        interval: "month".into(),
                        ..Default::default()
                    };
                    if what.starts_with("settings-") {
                        b.active = true;
                        b.status = "active".into();
                        b.can_manage = true;
                        b.period_end = chrono::Local::now().checked_add_months(chrono::Months::new(1)).map(|t| t.timestamp());
                        b.connections_max = Some(5);
                        b.connections_used = Some(if what == "settings-limit" { 5 } else { 3 });
                        self.plaid_open_settings();
                        self.plaid.billing = Some(Ok(Some(b)));
                        // Two made-up connections the server holds that this Checken doesn't use.
                        if what == "settings-unused" {
                            let item = |id: &str, bank: &str, elsewhere: bool, env: Option<&str>| crate::plaid::ServerItem {
                                id: id.into(),
                                bank: bank.into(),
                                elsewhere,
                                other_environment: env.map(Into::into),
                            };
                            self.plaid.server_items = Some(vec![
                                item("check-unused-1", "Tartan Bank", false, None),
                                item("check-unused-2", "First Platypus Bank", false, None),
                                item("check-elsewhere", "Chase", true, None),
                                item("check-production", "BECU", false, Some("production")),
                            ]);
                        }
                        if let Some(Ok(Some(billing))) = self.plaid.billing.as_mut() {
                            billing.email = Some("you@example.com".into());
                        }
                    } else {
                        // "subscribe": the sign-in step (no email yet); "subscribe-code":
                        // the code step; "subscribe-wait": signed in, waiting for Stripe.
                        if what == "subscribe-wait" {
                            b.email = Some("you@example.com".into());
                        }
                        let mut d = plaid_ui::SubscribeDialog::new(b, plaid_ui::After::Nothing);
                        d.checkout = (what == "subscribe-wait").then(|| "https://checkout.stripe.com/".to_string());
                        if what == "subscribe-code" {
                            d.email = "you@example.com".into();
                            d.code_sent = true;
                        }
                        self.plaid.subscribe = Some(d);
                    }
                }
                "refresh" => self.plaid_refresh(&ctx, None),
                // Opens Plaid's window and closes it after 3 s, as a person would (a check of the window).
                "connect-close" => {
                    self.plaid.test_close_after = Some(std::time::Instant::now());
                    self.plaid_connect(&ctx, None);
                }
                _ => {}
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::P)) {
            self.print_current();
        }
        if self.view == View::Register && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::N)) {
            self.new_transaction();
        }
        // ⌘Z puts back the last deleted transaction(s), unless a text box is
        // being typed in (there ⌘Z undoes typing, as usual).
        if self.can_undelete() && !ctx.egui_wants_keyboard_input() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
            self.undelete();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::CTRL, egui::Key::S)) {
            self.sidebar_collapsed = !self.sidebar_collapsed;
        }
        let side_frame =
            egui::Frame::new().fill(SIDEBAR).inner_margin(Margin::symmetric(8, 10)).stroke(Stroke::new(1.0, Color32::from_gray(212)));
        if self.sidebar_collapsed {
            egui::Panel::left("sidebar_rail")
                .resizable(false)
                .exact_size(68.0)
                .frame(side_frame)
                .show(ui, |ui| self.sidebar_rail(ui));
        } else {
            egui::Panel::left("sidebar").resizable(true).default_size(290.0).frame(side_frame).show(ui, |ui| self.sidebar(ui));
        }
        let top = egui::Panel::top("top")
            .frame(egui::Frame::new().fill(Color32::WHITE).inner_margin(Margin::symmetric(14, 8)))
            .show(ui, |ui| self.top_bar(ui));
        self.top_h = top.response.rect.height();
        ui.painter().hline(top.response.rect.x_range(), top.response.rect.bottom(), Stroke::new(1.0, LINE));
        let bottom = egui::Panel::bottom("toolbar")
            .frame(egui::Frame::new().fill(Color32::WHITE).inner_margin(Margin::symmetric(12, 4)))
            .show(ui, |ui| self.toolbar(ui));
        ui.painter().hline(bottom.response.rect.x_range(), bottom.response.rect.top(), Stroke::new(1.0, LINE));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(if self.view == View::Home { home::DASH_BG } else { PAPER }).inner_margin(Margin { left: 18, right: 18, top: 14, bottom: 0 }))
            .show(ui, |ui| match self.view {
                View::Home => self.home(ui),
                View::Register => self.register(ui),
                View::Budget => self.budget(ui),
                View::Reports => self.reports(ui),
                View::Categories => self.categories(ui),
            });
        self.account_dialog(&ctx);
        self.report_dialog(&ctx);
        self.report_customize_dialog(&ctx);
        self.restore_dialog(&ctx);
        self.password_dialog(&ctx);
        self.settings_window(&ctx);
        self.purge_dialog(&ctx);
        self.updates_dialog(&ctx);
        self.plaid_dialogs(&ctx);
        self.category_dialog(&ctx);
        self.multi_edit_dialog(&ctx);
        self.delete_txns_dialog(&ctx);
        self.import_dialog(&ctx);
        self.import_notice_dialog(&ctx);
        self.dedupe_dialog(&ctx);
        self.delete_account_dialog(&ctx);
        self.merge_account_dialog(&ctx);

        if self.dirty {
            self.dirty = false;
            self.ledger_gen += 1;
            // A screenshot run never touches the person's saved data.
            if self.shot.is_none() {
                if let Err(e) = self.ledger.save() {
                    self.status = format!("Couldn't save your data: {e}");
                } else if let Some(note) = crate::model::take_note() {
                    self.status = note;
                }
            }
        }
        self.screenshot_step(&ctx);
    }
}

pub fn run() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let shot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1)).map(PathBuf::from);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Checken")
        // CHECKEN_WIDTH picks the starting width (for checking a narrow window).
        .with_inner_size([std::env::var("CHECKEN_WIDTH").ok().and_then(|w| w.parse::<f32>().ok()).unwrap_or(1280.0).max(960.0), 800.0])
        .with_min_inner_size([960.0, 560.0])
        .with_icon(Arc::new(crate::icon::icon_data()));
    if shot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if shot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native(
        "Checken",
        options,
        Box::new(move |cc| {
            setup_style(&cc.egui_ctx);
            let screenshot = shot.is_some();
            let mut app = App::new(shot);
            // The menu bar is left alone during a screenshot run.
            if !screenshot || std::env::var_os("POCKET_LEDGER_MENU").is_some() {
                app.menu_bar = filemenu::install(&cc.egui_ctx);
            }
            // POCKET_LEDGER_EDIT=new|edit opens the editing row (handy for screenshots).
            match std::env::var("POCKET_LEDGER_EDIT").as_deref() {
                Ok("new") => app.new_transaction(),
                Ok("select") => {
                    let rows = app.visible_rows(true);
                    if let Some(r) = rows.get(2) {
                        app.selected = Some(app.ledger.transactions[r.txn].id);
                        app.selected_acct = Some(r.account);
                    }
                }
                Ok("split") => {
                    // Opens the Splits panel on the first ordinary (non-transfer) transaction.
                    let rows = app.visible_rows(true);
                    if let Some(r) = rows.iter().find(|r| app.ledger.transactions[r.txn].transfer.is_none() && !app.ledger.transactions[r.txn].payee.is_empty()) {
                        app.selected = Some(app.ledger.transactions[r.txn].id);
                        app.selected_acct = Some(r.account);
                        app.split_selected();
                    }
                }
                Ok("select_transfer") => {
                    let rows = app.visible_rows(true);
                    if let Some(r) = rows.iter().find(|r| app.ledger.transactions[r.txn].transfer.is_some()) {
                        app.selected = Some(app.ledger.transactions[r.txn].id);
                        app.selected_acct = Some(r.account);
                    }
                }
                // multi / multi_edit / multi_remove: selects four lines together (and opens
                // Transaction Info, or the right-click menu's "Delete 4 transactions?").
                Ok(which @ ("multi" | "multi_edit" | "multi_remove")) => {
                    let rows = app.visible_rows(true);
                    let ids: Vec<u64> = rows.iter().skip(4).take(4).map(|r| app.ledger.transactions[r.txn].id).collect();
                    app.selected = ids.first().copied();
                    app.multi = ids.into_iter().collect();
                    app.note_selection();
                    if which == "multi_edit" {
                        app.open_multi_edit();
                    }
                    if which == "multi_remove" {
                        app.pending_delete_txns = Some(app.selection());
                    }
                }
                Ok("edit") => {
                    let rows = app.visible_rows(true);
                    if let Some(r) = rows.get(3) {
                        let id = app.ledger.transactions[r.txn].id;
                        app.selected = Some(id);
                        app.edit_transaction(id);
                        // CHECKEN_CAT_TYPE=<text> types in its category field
                        // (empty: opens the whole list).
                        if let Ok(typed) = std::env::var("CHECKEN_CAT_TYPE") {
                            app.type_category(&typed);
                        }
                        // CHECKEN_ENTRY_NEW_CATEGORY=<name> clicks the + beside the split button;
                        // with a name ("Parent:Leaf" for a subcategory), also adds it (for checks).
                        if let Ok(name) = std::env::var("CHECKEN_ENTRY_NEW_CATEGORY") {
                            app.new_category_for_entry(CatKind::Expense);
                            if !name.is_empty() {
                                app.add_category_for_entry_check(&name);
                            }
                        }
                    }
                }
                _ => {}
            }
            // POCKET_LEDGER_ADD=choose|banking|edit opens the account window (for screenshots).
            match std::env::var("POCKET_LEDGER_ADD").as_deref() {
                Ok("choose") => app.open_account_form(None),
                Ok("banking") => {
                    app.open_account_form(None);
                    if let Some(f) = app.account_form.as_mut() {
                        f.pick(CHOICE_BANKING);
                    }
                }
                Ok("edit") => {
                    let id = app.ledger.accounts.first().map(|a| a.id);
                    app.open_account_form(id);
                }
                _ => {}
            }
            // CHECKEN_ACCOUNT_NAME=<name> types that name into it (for checks).
            if let (Ok(n), Some(f)) = (std::env::var("CHECKEN_ACCOUNT_NAME"), app.account_form.as_mut()) {
                f.type_name(&n);
            }
            // POCKET_LEDGER_REPORT=open|new|standard shows a report screen state (for screenshots).
            match std::env::var("POCKET_LEDGER_REPORT").as_deref() {
                Ok("open") => {
                    // CHECKEN_REPORT_BUILTIN=<0..4> opens a standard report instead.
                    let count = library::builtin().len();
                    let builtin = std::env::var("CHECKEN_REPORT_BUILTIN").ok().and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < count);
                    let key = match builtin {
                        Some(i) => library::ReportKey::Builtin(i),
                        None => app.ledger.reports.first().map(|r| library::ReportKey::Saved(r.id)).unwrap_or(library::ReportKey::Builtin(0)),
                    };
                    app.open_report(key);
                    // CHECKEN_REPORT_PERIOD=month|ytd|year|all|custom:<YYYY-MM-DD>:<YYYY-MM-DD>... (for checks).
                    if let Some(p) = std::env::var("CHECKEN_REPORT_PERIOD").ok().and_then(|v| Period::parse(&v)) {
                        app.period = p;
                    }
                    // CHECKEN_REPORT_FOLD=<category>,<category>... opens (or folds) those lines.
                    if let Ok(v) = std::env::var("CHECKEN_REPORT_FOLD") {
                        for s in v.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                            let key = if matches!(s, "Inflows" | "Outflows") { format!("{}{s}", qreports::SECTION) } else { s.to_string() };
                            app.report_folds.insert(key);
                        }
                    }
                    if let Ok(v) = std::env::var("CHECKEN_REPORT_SORT") {
                        let (col, dir) = v.split_once('-').map_or((v.as_str(), None), |(a, b)| (a, Some(b)));
                        if let Ok(col) = col.parse::<usize>() {
                            app.report_sort = Some((key, col, dir != Some("up")));
                        }
                    }
                    // CHECKEN_REPORT_DRILL=<category> opens a category line's transactions,
                    // as clicking it does (for checks).
                    if let (Ok(v), Some(e)) = (std::env::var("CHECKEN_REPORT_DRILL"), app.report_entry(key)) {
                        let (from, to) = qreports::report_range(app.period, &app.ledger);
                        app.open_report_link(reports::RowLink::Category(v), from, to, &e.name);
                    }
                }
                Ok("new") => {
                    app.new_report();
                    // CHECKEN_REPORT_NEW=transaction|summary|comparison goes on to that type's setup.
                    let kind = match std::env::var("CHECKEN_REPORT_NEW").as_deref() {
                        Ok("transaction") => Some(ReportKind::Transaction),
                        Ok("summary") => Some(ReportKind::Summary),
                        Ok("comparison") => Some(ReportKind::Comparison),
                        _ => None,
                    };
                    if let (Some(k), Some(ed)) = (kind, app.report_editor.as_mut()) {
                        ed.pick_type(k, &app.ledger);
                    }
                }
                Ok("customize") => {
                    // The Customize window over a standard report (CHECKEN_REPORT_BUILTIN, default the
                    // first Transaction report); CHECKEN_CUSTOMIZE_TAB=0..3 picks its tab.
                    let count = library::builtin().len();
                    let i = std::env::var("CHECKEN_REPORT_BUILTIN").ok().and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < count).unwrap_or(8);
                    app.open_report(library::ReportKey::Builtin(i));
                    app.customize_open();
                    if let (Ok(t), Some(c)) = (std::env::var("CHECKEN_CUSTOMIZE_TAB"), app.report_customize.as_mut()) {
                        c.set_tab(t.parse().unwrap_or(0));
                    }
                }
                Ok("standard") => app.report_folder = library::Folder::All,
                Ok("print") => {
                    // Writes the print page for a standard report (not opened in a screenshot run).
                    app.open_report(library::ReportKey::Builtin(0));
                    app.print_current();
                }
                Ok("select") => {
                    app.report_folder = library::Folder::All;
                    app.report_sel = Some(library::ReportKey::Builtin(2));
                }
                _ => {}
            }
            Ok(Box::new(app))
        }),
    )
}

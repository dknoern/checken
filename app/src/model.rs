//! The ledger data: accounts, categories, transactions and monthly budgets,
//! plus the sums the screens and reports need.

use chrono::{Datelike, Local, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AccountKind {
    Checking,
    Savings,
    CreditCard,
    Cash,
    Investment,
    Asset,
    Loan,
}

impl AccountKind {
    pub const ALL: [AccountKind; 7] = [
        AccountKind::Checking,
        AccountKind::Savings,
        AccountKind::CreditCard,
        AccountKind::Cash,
        AccountKind::Investment,
        AccountKind::Asset,
        AccountKind::Loan,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AccountKind::Checking => "Checking",
            AccountKind::Savings => "Savings",
            AccountKind::CreditCard => "Credit Card",
            AccountKind::Cash => "Cash",
            AccountKind::Investment => "Brokerage",
            AccountKind::Asset => "Asset",
            AccountKind::Loan => "Loan",
        }
    }

    pub fn group(self) -> &'static str {
        match self {
            AccountKind::Checking | AccountKind::Savings | AccountKind::Cash => "Banking",
            AccountKind::CreditCard => "Credit Cards",
            AccountKind::Investment => "Investments",
            AccountKind::Asset | AccountKind::Loan => "Property & Debt",
        }
    }
}

/// The account list's top headings, as Quicken's sidebar has them: Banking
/// holds checking, savings, credit cards and cash; then Investing; then
/// Property & Debt.
pub const LIST_GROUPS: [&str; 3] = ["Banking", "Investing", "Property & Debt"];

impl AccountKind {
    /// The sidebar heading this kind of account sits under.
    pub fn list_group(self) -> &'static str {
        match self {
            AccountKind::Checking | AccountKind::Savings | AccountKind::CreditCard | AccountKind::Cash => "Banking",
            AccountKind::Investment => "Investing",
            AccountKind::Asset | AccountKind::Loan => "Property & Debt",
        }
    }

    /// The sub-heading kinds in list order: Checking, Savings, Credit Card, Cash, ...
    pub const LIST_ORDER: [AccountKind; 7] = [
        AccountKind::Checking,
        AccountKind::Savings,
        AccountKind::CreditCard,
        AccountKind::Cash,
        AccountKind::Investment,
        AccountKind::Asset,
        AccountKind::Loan,
    ];
}

/// A heading in the account list that can be selected to see all its accounts
/// together: a top group ("Banking") or a kind ("Savings").
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scope {
    Group(&'static str),
    Kind(AccountKind),
}

impl Scope {
    pub fn includes(self, a: &Account) -> bool {
        !a.closed
            && match self {
                Scope::Group(g) => a.kind.list_group() == g,
                Scope::Kind(k) => a.kind == k,
            }
    }

    pub fn title(self) -> &'static str {
        match self {
            Scope::Group(g) => g,
            Scope::Kind(k) => k.label(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Account {
    pub id: u32,
    pub name: String,
    pub kind: AccountKind,
    pub opening_balance: f64,
    pub opening_date: NaiveDate,
    #[serde(default)]
    pub closed: bool,
    /// The bank it's at, when known (from a bank connection or a bank file),
    /// so connecting that bank again finds it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub institution: String,
    /// The last four digits of its number at the bank, when known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mask: String,
}

impl Account {
    /// The last four digits written in its name ("Checking ••1234",
    /// "Visa (...4004)"): a bank file's own account names carry them.
    pub fn mask_in_name(&self) -> Option<String> {
        let name = self.name.trim_end_matches([')', ' ']);
        let digits: String = name.chars().rev().take_while(|c| c.is_ascii_digit()).collect();
        if digits.len() != 4 {
            return None;
        }
        let before = name[..name.len() - 4].trim_end();
        let marked = ["••", "...", "***", "x", "X", "#", "*", "-", "…"].iter().any(|m| before.ends_with(m));
        marked.then(|| digits.chars().rev().collect())
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum CatKind {
    Income,
    Expense,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Category {
    pub name: String,
    pub kind: CatKind,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cleared {
    No,
    Cleared,
    Reconciled,
}

impl Cleared {
    pub fn next(self) -> Cleared {
        match self {
            Cleared::No => Cleared::Cleared,
            Cleared::Cleared => Cleared::Reconciled,
            Cleared::Reconciled => Cleared::No,
        }
    }
}

/// One transaction. `amount` is signed from the point of view of `account`:
/// money out is negative, money in is positive. A transfer also shows in
/// the `transfer` account with the opposite sign.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Transaction {
    pub id: u64,
    pub account: u32,
    pub date: NaiveDate,
    #[serde(default)]
    pub number: String,
    pub payee: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub memo: String,
    pub amount: f64,
    pub cleared: Cleared,
    #[serde(default)]
    pub transfer: Option<u32>,
    /// When not empty, the transaction is split across these categories and
    /// `amount` is their total.
    #[serde(default)]
    pub splits: Vec<Split>,
}

/// One part of a split transaction: its own category, amount and note.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Split {
    #[serde(default)]
    pub category: String,
    pub amount: f64,
    #[serde(default)]
    pub memo: String,
}

impl Transaction {
    /// The (category, amount) parts of a transaction: its splits, or itself.
    pub fn parts(&self) -> Vec<(&str, f64)> {
        if self.splits.is_empty() {
            vec![(self.category.as_str(), self.amount)]
        } else {
            self.splits.iter().map(|s| (s.category.as_str(), s.amount)).collect()
        }
    }

    /// Whether any part of the transaction uses this category.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn uses_category(&self, name: &str) -> bool {
        self.category == name || self.splits.iter().any(|s| s.category == name)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReportKind {
    /// Quicken's Transaction Report: every transaction, grouped by a row choice.
    Transaction,
    /// Quicken's Summary Report: totals per row, in columns over time (or by
    /// account or payee). Reports saved as the earlier kinds (budget vs.
    /// actual, spending, income vs. expense, net worth) open as Summary reports.
    #[serde(alias = "BudgetVsActual", alias = "Spending", alias = "IncomeExpense", alias = "NetWorth")]
    Summary,
    /// Quicken's Comparison Report: totals per row for two periods side by side.
    Comparison,
}

/// What a Transaction, Summary or Comparison report's rows are.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ReportRow {
    #[default]
    Category,
    Payee,
    Account,
    /// Transaction reports only: grouped by the report's time interval.
    Time,
}

/// A Summary report's columns.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ReportColumn {
    /// One column per time interval (a single Total with Interval None).
    #[default]
    Time,
    Account,
    Payee,
}

/// How a Summary report's time columns (or a Transaction report's Time
/// groups) are cut.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Interval {
    #[default]
    None,
    Week,
    TwoWeeks,
    HalfMonth,
    Month,
    Quarter,
    HalfYear,
    Year,
}

/// The earlier period a Comparison report sets beside its date range.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CompareTo {
    /// The same dates a year earlier (Quicken's "Prior Year Period").
    #[default]
    PriorYearPeriod,
    /// The period of the same length just before.
    PriorPeriod,
}

/// A report's layout and what it leaves out (Quicken's Customize window). Left
/// out rather than kept, so accounts, categories and payees added later show up.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ReportOpts {
    #[serde(default)]
    pub row: ReportRow,
    #[serde(default)]
    pub column: ReportColumn,
    #[serde(default)]
    pub interval: Interval,
    #[serde(default)]
    pub compare: CompareTo,
    #[serde(default)]
    pub skip_accounts: BTreeSet<u32>,
    /// Category names ("" for Uncategorized).
    #[serde(default)]
    pub skip_categories: BTreeSet<String>,
    #[serde(default)]
    pub skip_payees: BTreeSet<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Period {
    ThisMonth,
    LastMonth,
    Last3,
    YearToDate,
    Last12,
    /// From the first transaction to the latest.
    All,
    /// Dates the person picked (both included).
    Custom { from: NaiveDate, to: NaiveDate },
    /// January 1 to December 31 of this year.
    ThisYear,
    /// All of last year.
    LastYear,
}

/// A report the person saved under My Reports.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SavedReport {
    pub id: u64,
    pub name: String,
    pub kind: ReportKind,
    pub period: Period,
    #[serde(default)]
    pub description: String,
    /// Row, columns, interval and what's left out (Transaction, Summary and
    /// Comparison reports).
    #[serde(default)]
    pub opts: ReportOpts,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Ledger {
    pub accounts: Vec<Account>,
    pub categories: Vec<Category>,
    pub transactions: Vec<Transaction>,
    /// "YYYY-MM" -> category -> planned amount (always positive).
    pub budgets: BTreeMap<String, BTreeMap<String, f64>>,
    pub next_id: u64,
    #[serde(default)]
    pub reports: Vec<SavedReport>,
    /// Bank connections through Plaid and what they've downloaded. Bank access
    /// keys stay on the server; the Bank Sync key here is left out of backups.
    #[serde(default)]
    pub plaid: crate::plaid::PlaidData,
    /// The person's corrections to the Subscriptions summary.
    #[serde(default)]
    pub subscriptions: SubsPrefs,
}

/// Corrections to the Subscriptions summary (register, Subscriptions tab):
/// services counted or left out by hand, names given to them, and merchant
/// descriptions moved from one service to another.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct SubsPrefs {
    /// Services counted even though they weren't found on their own.
    #[serde(default)]
    pub include: BTreeSet<String>,
    /// Services left out of the summary.
    #[serde(default)]
    pub exclude: BTreeSet<String>,
    /// Service -> the name the person gave it.
    #[serde(default)]
    pub names: BTreeMap<String, String>,
    /// A merchant description (squashed: lower-case letters and digits) ->
    /// the service it belongs to, where the person moved it.
    #[serde(default)]
    pub moves: BTreeMap<String, String>,
}

/// A row of an account register: the transaction, its signed amount in this
/// account, and the running balance after it.
pub struct RegisterRow {
    pub txn: usize,
    pub amount: f64,
    pub balance: f64,
}

pub fn month_key(d: NaiveDate) -> String {
    format!("{:04}-{:02}", d.year(), d.month())
}

pub fn first_of_month(d: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap()
}

pub fn last_of_month(d: NaiveDate) -> NaiveDate {
    first_of_month(d) + Months::new(1) - chrono::Days::new(1)
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// Makes a folder only the person can open (0700 on Mac and Linux), and
/// tightens one that already exists. Other systems keep their own rules.
pub fn private_dir(dir: &std::path::Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(|e| e.to_string())?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())
    }
}

/// Writes a new file only the person can read (0600 on Mac and Linux),
/// replacing any file already there.
pub fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let _ = std::fs::remove_file(path);
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Checken's own folder: where the data lives unless Settings moved it, and
/// where settings.json (which says where it went) always stays.
/// CHECKEN_DATA_DIR puts it somewhere else (for developers testing without
/// touching their real data).
pub fn base_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CHECKEN_DATA_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    let home = home_dir();
    if cfg!(target_os = "macos") { home.join("Library/Application Support/Checken") } else { home.join(".checken") }
}

/// Checken's settings that live outside the data file: where the data file
/// is, and where Save a Backup starts.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Settings {
    /// The folder holding ledger.json and its safety copies; the base folder when None.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_folder: Option<PathBuf>,
    /// Where Save a Backup and Restore from Backup open; Documents when None.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_folder: Option<PathBuf>,
}

fn settings_path() -> PathBuf {
    base_dir().join("settings.json")
}

static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);

pub fn settings() -> Settings {
    let mut s = SETTINGS.lock().unwrap();
    s.get_or_insert_with(|| std::fs::read_to_string(settings_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
        .clone()
}

pub fn save_settings(new: &Settings) -> Result<(), String> {
    private_dir(&base_dir())?;
    let text = serde_json::to_string_pretty(new).map_err(|e| e.to_string())?;
    write_atomic(&settings_path(), text.as_bytes())?;
    *SETTINGS.lock().unwrap() = Some(new.clone());
    Ok(())
}

/// The folder the data file is in (Settings › Data File).
pub fn data_dir() -> PathBuf {
    settings().data_folder.unwrap_or_else(base_dir)
}

pub fn data_path() -> PathBuf {
    data_dir().join("ledger.json")
}

/// Whether the data folder was moved away from Checken's own folder.
pub fn data_moved() -> bool {
    settings().data_folder.is_some()
}

/// The folder a picked folder stands for: a folder named Checken is used as
/// it is, any other gets a Checken folder inside it, so the data file and its
/// safety copies never spill into Documents or a cloud folder's top level.
/// Checken's own folder means the default (None).
pub fn data_folder_for(picked: &std::path::Path) -> Option<PathBuf> {
    let dir = if picked.file_name().is_some_and(|n| n == "Checken") { picked.to_path_buf() } else { picked.join("Checken") };
    if same_dir(&dir, &base_dir()) { None } else { Some(dir) }
}

fn same_dir(a: &std::path::Path, b: &std::path::Path) -> bool {
    a == b || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

/// What a move of the data folder found.
pub enum MoveError {
    /// The folder already has a Checken data file; nothing was changed.
    HasData(PathBuf),
    Failed(String),
}

/// Settings › Data File › Change… / Reset: moves the data file and its safety
/// copies to `to` (Checken's own folder when None) and remembers it.
///
/// The ledger is written there first and read back to make sure it opens and
/// matches; only then does Checken switch to it and remove the old file, so a
/// failure anywhere leaves the data where it was. A folder that already has a
/// data file is refused (HasData), never overwritten.
pub fn move_data_folder(ledger: &Ledger, to: Option<PathBuf>) -> Result<String, MoveError> {
    let from_dir = data_dir();
    let to_dir = to.clone().unwrap_or_else(base_dir);
    if same_dir(&from_dir, &to_dir) {
        return Err(MoveError::Failed("your data is already in that folder".into()));
    }
    if data_locked() {
        return Err(MoveError::Failed("your data file couldn't be opened, so there's nothing to move; use \"Use a Data File There\" instead".into()));
    }
    let to_file = to_dir.join("ledger.json");
    if to_file.exists() {
        return Err(MoveError::HasData(to_dir));
    }
    let fail = |e: String| MoveError::Failed(e);
    private_dir(&to_dir).map_err(fail)?;
    write_atomic(&to_file, sealed_or_plain(ledger).map_err(fail)?.as_bytes()).map_err(fail)?;
    // Read it back: it must open and hold exactly what's in Checken now.
    let same = read_ledger_file(&to_file, None)
        .ok()
        .and_then(|l| Some(serde_json::to_string(&l).ok()? == serde_json::to_string(ledger).ok()?))
        .unwrap_or(false);
    let mut s = settings();
    s.data_folder = to;
    if !same {
        let _ = std::fs::remove_file(&to_file);
        return Err(fail("the copy written there didn't read back the same, so your data stayed where it was".into()));
    }
    if let Err(e) = save_settings(&s) {
        let _ = std::fs::remove_file(&to_file);
        return Err(fail(format!("couldn't remember the new folder ({e}), so your data stayed where it was")));
    }
    let _ = std::fs::remove_file(from_dir.join("ledger.json"));
    // Safety copies (and an older Checken's bank tokens) go along.
    let mut moved = 0;
    if let Ok(entries) = std::fs::read_dir(&from_dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let ours = (name.starts_with("ledger") && name.ends_with(".json")) || name == "plaid-tokens.json";
            if !ours || !e.path().is_file() || to_dir.join(&name).exists() {
                continue;
            }
            let dest = to_dir.join(&name);
            let ok = std::fs::rename(e.path(), &dest).is_ok()
                || (std::fs::copy(e.path(), &dest).is_ok() && std::fs::remove_file(e.path()).is_ok());
            if ok {
                moved += 1;
            }
        }
    }
    // A Checken folder the data was moved out of goes if it's now empty.
    if !same_dir(&from_dir, &base_dir()) {
        let _ = std::fs::remove_dir(&from_dir);
    }
    let copies = match moved {
        0 => String::new(),
        1 => " with its safety copy".into(),
        n => format!(" with its {n} safety copies"),
    };
    Ok(format!("Moved your data file{copies} to {}.", to_dir.display()))
}

/// Settings › Use a Data File There: points Checken at a folder's own data
/// file (or Checken's folder when None) without moving anything; the caller
/// loads it. The data where Checken was stays as it is.
pub fn use_data_folder(to: Option<PathBuf>) -> Result<(), String> {
    let mut s = settings();
    s.data_folder = to;
    save_settings(&s)?;
    LOCKED.store(false, Ordering::SeqCst);
    Ok(())
}

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set when the data file couldn't be unlocked: nothing is saved over it.
static LOCKED: AtomicBool = AtomicBool::new(false);
/// Something the person should know about loading or saving, shown once.
static NOTE: Mutex<Option<String>> = Mutex::new(None);
/// Whether the "saved without encryption" note was already given.
static PLAIN_NOTED: AtomicBool = AtomicBool::new(false);

fn set_note(text: String) {
    *NOTE.lock().unwrap() = Some(text);
}

/// A message about loading or saving the data (couldn't unlock it, saved
/// without encryption...), once.
pub fn take_note() -> Option<String> {
    NOTE.lock().unwrap().take()
}

/// Moves a data file that couldn't be unlocked aside as "ledger (locked)
/// <time>.json", so Purge or Restore can start a new one without losing it,
/// and lets Checken save again.
pub fn set_aside_locked_file() {
    if LOCKED.swap(false, Ordering::SeqCst) {
        let path = data_path();
        let stamp = Local::now().format("%Y-%m-%d %H%M%S");
        let _ = std::fs::rename(&path, path.with_file_name(format!("ledger (locked) {stamp}.json")));
    }
}

/// Whether the data file is locked (couldn't be unlocked, so it's left alone).
pub fn data_locked() -> bool {
    LOCKED.load(Ordering::SeqCst)
}

/// Why a file couldn't be read as a Checken ledger.
#[derive(Debug)]
pub enum ReadError {
    /// It's password-protected and no (or the wrong) password was given.
    NeedsPassword,
    WrongPassword,
    /// It couldn't be opened or isn't a Checken file.
    Other(String),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::NeedsPassword => write!(f, "it's protected with a password"),
            ReadError::WrongPassword => write!(f, "that password doesn't open it"),
            ReadError::Other(why) => write!(f, "{why}"),
        }
    }
}

/// Writes `text` to `path` through a temporary file only the person can read.
fn write_atomic(path: &std::path::Path, text: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    write_private(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// The ledger's JSON, encrypted with this computer's key. If the system's
/// password store can't be used, the plain JSON (with a note saying so,
/// once), so the person's work is never lost for want of a key.
fn sealed_or_plain(l: &Ledger) -> Result<String, String> {
    let text = serde_json::to_string_pretty(l).map_err(|e| e.to_string())?;
    match crate::vault::seal_with_store(text.as_bytes()) {
        Ok(sealed) => Ok(sealed),
        Err(e) => {
            if !PLAIN_NOTED.swap(true, Ordering::SeqCst) {
                set_note(format!(
                    "Your data is saved without encryption: the {} couldn't be used ({e}).",
                    crate::vault::store_name()
                ));
            }
            Ok(text)
        }
    }
}

/// Reads a ledger from a file: plain JSON, encrypted with this computer's
/// key, or protected with a password (which must be given).
pub fn read_ledger_file(path: &std::path::Path, password: Option<&str>) -> Result<Ledger, ReadError> {
    let text = std::fs::read_to_string(path).map_err(|e| ReadError::Other(e.to_string()))?;
    ledger_from_text(&text, password)
}

pub fn ledger_from_text(text: &str, password: Option<&str>) -> Result<Ledger, ReadError> {
    use crate::vault::{KeySource, OpenError};
    let plain = match crate::vault::key_source(text) {
        None => text.as_bytes().to_vec(),
        Some(KeySource::Keychain) => crate::vault::open_with_store(text).map_err(|e| ReadError::Other(format!("Checken couldn't open it: {e}")))?,
        Some(KeySource::Password) => match password {
            None => return Err(ReadError::NeedsPassword),
            Some(p) => crate::vault::open_with_password(text, p).map_err(|e| match e {
                OpenError::WrongPassword => ReadError::WrongPassword,
                e => ReadError::Other(format!("Checken couldn't open it: {e}")),
            })?,
        },
    };
    let mut l: Ledger = serde_json::from_slice(&plain).map_err(|_| ReadError::Other("it isn't a Checken backup".into()))?;
    l.normalize_categories();
    l.fix_duplicate_account_names();
    Ok(l)
}

/// Encrypts the plain copies an older Checken kept in the data folder
/// ("ledger before import ….json" and the like), so no readable copy is
/// left beside the encrypted data file.
fn encrypt_old_copies(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with("ledger") || !name.ends_with(".json") || name == "ledger.json" {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        if crate::vault::key_source(&text).is_some() {
            continue;
        }
        let Ok(l) = serde_json::from_str::<Ledger>(&text) else { continue };
        if let Ok(sealed) = crate::vault::seal_with_store(serde_json::to_string_pretty(&l).unwrap_or_default().as_bytes()) {
            let _ = write_atomic(&path, sealed.as_bytes());
        }
    }
}

impl Ledger {
    /// The person's data from data_path(). With no data file, Checken starts
    /// with sample accounts, transactions and budgets to explore (File > Purge
    /// All Data can start it empty instead). It no longer looks in the old
    /// "Pocket Ledger" folder: that data was carried over when the app was
    /// renamed.
    ///
    /// The file is encrypted with this computer's key (see vault.rs). A plain
    /// file from an older Checken is read and saved again encrypted at once.
    /// An encrypted file that can't be unlocked (the key is missing or was
    /// refused) is left exactly as it is: Checken starts empty and saves
    /// nothing until it's opened again with the key.
    ///
    /// A plain file that can't be read is set aside as "ledger (couldn't be
    /// read) <time>.json" before starting fresh, so a later save can never
    /// overwrite it. `may_write` is false for screenshot runs, which change
    /// nothing on disk and never use the password store (an encrypted file
    /// shows the sample data instead).
    pub fn load_with(may_write: bool) -> Ledger {
        use crate::vault::KeySource;
        let path = data_path();
        // A data folder chosen in Settings that isn't there (a drive that isn't
        // connected, a cloud folder that went away): nothing is saved until it's
        // back or Settings points elsewhere, so the data can't end up split.
        if may_write && data_moved() && !data_dir().is_dir() {
            LOCKED.store(true, Ordering::SeqCst);
            set_note(format!(
                "Checken can't find your data folder ({}). Connect the drive it's on and open Checken again, or choose it in Settings. Nothing is being saved.",
                data_dir().display()
            ));
            return Ledger::starter();
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            let mut l = Ledger::sample();
            l.normalize_categories();
            return l;
        };
        let mut l = match crate::vault::key_source(&text) {
            Some(KeySource::Keychain) if !may_write => Ledger::sample(),
            Some(KeySource::Keychain) => match ledger_from_text(&text, None) {
                Ok(l) => l,
                Err(e) => {
                    LOCKED.store(true, Ordering::SeqCst);
                    set_note(format!(
                        "Checken couldn't unlock your data and left it untouched: {e}. Quit Checken and open it again{}.",
                        if cfg!(target_os = "macos") { " (if the Mac asks for the Keychain, choose Always Allow)" } else { "" }
                    ));
                    Ledger::starter()
                }
            },
            Some(KeySource::Password) => {
                if may_write {
                    LOCKED.store(true, Ordering::SeqCst);
                    set_note("Your data file is a password-protected backup. Use File > Restore from Backup to open it; nothing was changed.".into());
                }
                Ledger::starter()
            }
            None => match serde_json::from_str::<Ledger>(&text) {
                Ok(l) => {
                    if may_write {
                        // Saved again below, encrypted; older plain copies too.
                        let mut l = l;
                        l.normalize_categories();
                        let _ = l.save();
                        if let Some(dir) = path.parent() {
                            encrypt_old_copies(dir);
                        }
                        return l;
                    }
                    l
                }
                Err(_) => {
                    if may_write {
                        let stamp = Local::now().format("%Y-%m-%d %H%M%S");
                        let _ = std::fs::rename(&path, path.with_file_name(format!("ledger (couldn't be read) {stamp}.json")));
                    }
                    Ledger::sample()
                }
            },
        };
        l.normalize_categories();
        // Accounts saved under the same name get names of their own.
        l.fix_duplicate_account_names();
        l
    }

    pub fn load() -> Ledger {
        Ledger::load_with(true)
    }

    /// A new, empty ledger: categories and saved reports to start from, no
    /// accounts or transactions.
    pub fn starter() -> Ledger {
        let s = Ledger::sample();
        Ledger { categories: s.categories, reports: s.reports, next_id: s.next_id, ..Default::default() }
    }

    /// Saves the data file, encrypted with this computer's key.
    pub fn save(&self) -> Result<(), String> {
        if data_locked() {
            return Err("your data file couldn't be unlocked, so Checken isn't saving over it".into());
        }
        let path = data_path();
        if let Some(dir) = path.parent() {
            private_dir(dir)?;
        }
        write_atomic(&path, sealed_or_plain(self)?.as_bytes())
    }

    /// Writes the whole ledger to a file as plain JSON, via a temporary file
    /// so a failed write never leaves half a file behind. The file can be
    /// read only by the person (0600 on Mac and Linux).
    pub fn save_to(&self, path: &std::path::Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(path, text.as_bytes())
    }

    /// The ledger as a backup keeps it: everything except this computer's
    /// Bank Sync key and bank server address. Those stay out of backups, so a
    /// backup copied to the cloud or shared never gives someone the key, and
    /// restoring someone else's backup can't tie your banks to their account.
    pub fn for_backup(&self) -> Ledger {
        let mut l = self.clone();
        l.plaid.subscriber_key.clear();
        l.plaid.server_url.clear();
        for p in l.plaid.parked.values_mut() {
            p.subscriber_key.clear();
        }
        l
    }

    /// Saves a backup copy (see `for_backup`): protected with `password`
    /// when one is given (it opens on any computer with the password),
    /// plain JSON otherwise.
    pub fn save_backup_to(&self, path: &std::path::Path, password: Option<&str>) -> Result<(), String> {
        let b = self.for_backup();
        match password.filter(|p| !p.is_empty()) {
            Some(pw) => {
                let text = serde_json::to_string_pretty(&b).map_err(|e| e.to_string())?;
                write_atomic(path, crate::vault::seal_with_password(text.as_bytes(), pw)?.as_bytes())
            }
            None => b.save_to(path),
        }
    }

    /// Saves a safety copy beside the data file (before an import, a
    /// restore...), encrypted with this computer's key like the data file.
    pub fn save_safety_to(&self, path: &std::path::Path) -> Result<(), String> {
        write_atomic(path, sealed_or_plain(&self.for_backup())?.as_bytes())
    }

    pub fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// The first and latest transaction dates (today for both when there are none).
    pub fn date_span(&self) -> (NaiveDate, NaiveDate) {
        let mut dates = self.transactions.iter().map(|t| t.date);
        let Some(first) = dates.next() else { return (today(), today()) };
        dates.fold((first, first), |(a, b), d| (a.min(d), b.max(d)))
    }

    pub fn account(&self, id: u32) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    /// The account (other than `except`) already called `name`, ignoring
    /// case and spaces at the ends.
    pub fn account_named(&self, name: &str, except: Option<u32>) -> Option<&Account> {
        let name = name.trim();
        self.accounts.iter().find(|a| Some(a.id) != except && a.name.trim().eq_ignore_ascii_case(name))
    }

    /// The bank and last four digits Checken knows for an account (blank when
    /// not known): its own record, else its bank connection's, else digits
    /// written in its name.
    pub fn bank_identity(&self, a: &Account) -> (String, String) {
        let link = self.plaid.links.get(&a.id);
        let mask = if !a.mask.is_empty() {
            a.mask.clone()
        } else if let Some(l) = link.filter(|l| !l.mask.is_empty()) {
            l.mask.clone()
        } else {
            a.mask_in_name().unwrap_or_default()
        };
        let institution = if !a.institution.is_empty() {
            a.institution.clone()
        } else {
            link.and_then(|l| self.plaid.item(&l.item_id)).map(|i| i.institution.clone()).unwrap_or_default()
        };
        (institution, mask)
    }

    /// `base`, or "base 2", "base 3"... the first no other account has.
    pub fn unique_account_name(&self, base: &str, except: Option<u32>) -> String {
        let base = base.trim();
        let mut name = base.to_string();
        let mut n = 2;
        while self.account_named(&name, except).is_some() {
            name = format!("{base} {n}");
            n += 1;
        }
        name
    }

    /// Gives any account that shares its name with an earlier one a name of
    /// its own ("Visa 2"), for data saved before names had to differ.
    /// Returns how many were renamed.
    pub fn fix_duplicate_account_names(&mut self) -> usize {
        let mut renamed = 0;
        for i in 0..self.accounts.len() {
            let (id, name) = (self.accounts[i].id, self.accounts[i].name.clone());
            let earlier = self.accounts[..i].iter().any(|a| a.name.trim().eq_ignore_ascii_case(name.trim()));
            if earlier {
                let fresh = self.unique_account_name(&name, Some(id));
                self.accounts[i].name = fresh;
                renamed += 1;
            }
        }
        renamed
    }

    /// Merges account `from` into `into` (one account imported twice under
    /// two names, say): its transactions move into `into`, transfers to it
    /// point at `into`, its opening balance is added to `into`'s (from the
    /// earlier of the two dates), and it's removed, so the total balance stays
    /// the same. A linked transfer between the two would now go from the
    /// account to itself, moving nothing, so it's removed. Returns (moved,
    /// removed).
    pub fn merge_accounts(&mut self, from: u32, into: u32) -> (usize, usize) {
        if from == into || self.account(into).is_none() {
            return (0, 0);
        }
        let Some(src) = self.account(from).cloned() else { return (0, 0) };
        let counts = self.merge_preview(from, into);
        for t in &mut self.transactions {
            if t.account == from {
                t.account = into;
            }
            if t.transfer == Some(from) {
                t.transfer = Some(into);
            }
        }
        self.transactions.retain(|t| !(t.account == into && t.transfer == Some(into)));
        if let Some(dst) = self.accounts.iter_mut().find(|a| a.id == into) {
            dst.opening_balance = ((dst.opening_balance + src.opening_balance) * 100.0).round() / 100.0;
            dst.opening_date = dst.opening_date.min(src.opening_date);
        }
        self.accounts.retain(|a| a.id != from);
        counts
    }

    /// How many transactions `merge_accounts(from, into)` would move, and
    /// how many transfers between the two it would remove.
    pub fn merge_preview(&self, from: u32, into: u32) -> (usize, usize) {
        let between = |t: &&Transaction| (t.account == from && t.transfer == Some(into)) || (t.account == into && t.transfer == Some(from));
        let removed = self.transactions.iter().filter(between).count();
        let own_removed = self.transactions.iter().filter(between).filter(|t| t.account == from).count();
        let own = self.transactions.iter().filter(|t| t.account == from).count();
        (own - own_removed, removed)
    }

    pub fn account_name(&self, id: u32) -> String {
        self.account(id).map(|a| a.name.clone()).unwrap_or_else(|| "(deleted)".into())
    }

    pub fn next_account_id(&self) -> u32 {
        self.accounts.iter().map(|a| a.id).max().unwrap_or(0) + 1
    }

    pub fn category_kind(&self, name: &str) -> Option<CatKind> {
        self.categories.iter().find(|c| c.name == name).map(|c| c.kind)
    }

    /// Signed effect of a transaction on an account (0 if unrelated).
    pub fn effect_on(t: &Transaction, account: u32) -> f64 {
        if t.account == account {
            t.amount
        } else if t.transfer == Some(account) {
            -t.amount
        } else {
            0.0
        }
    }

    pub fn balance_at(&self, account: u32, until: Option<NaiveDate>) -> f64 {
        let Some(a) = self.account(account) else { return 0.0 };
        let mut bal = if until.is_none_or(|d| a.opening_date <= d) { a.opening_balance } else { 0.0 };
        for t in &self.transactions {
            if until.is_none_or(|d| t.date <= d) {
                bal += Self::effect_on(t, account);
            }
        }
        bal
    }

    #[allow(dead_code)] // The app keeps these per frame (App::bal); this is the plain sum.
    pub fn balance(&self, account: u32) -> f64 {
        self.balance_at(account, None)
    }

    #[allow(dead_code)] // The app keeps these per frame (App::bal); this is the plain sum.
    pub fn cleared_balance(&self, account: u32) -> f64 {
        let open = self.account(account).map(|a| a.opening_balance).unwrap_or(0.0);
        open + self
            .transactions
            .iter()
            .filter(|t| t.cleared != Cleared::No)
            .map(|t| Self::effect_on(t, account))
            .sum::<f64>()
    }

    pub fn net_worth_at(&self, until: Option<NaiveDate>) -> f64 {
        self.accounts.iter().map(|a| self.balance_at(a.id, until)).sum()
    }

    /// Register rows for an account, oldest first, with running balances.
    pub fn register(&self, account: u32) -> Vec<RegisterRow> {
        let mut idx: Vec<usize> = (0..self.transactions.len())
            .filter(|&i| {
                let t = &self.transactions[i];
                t.account == account || t.transfer == Some(account)
            })
            .collect();
        idx.sort_by_key(|&i| (self.transactions[i].date, self.transactions[i].id));
        let mut bal = self.account(account).map(|a| a.opening_balance).unwrap_or(0.0);
        idx.into_iter()
            .map(|i| {
                let amount = Self::effect_on(&self.transactions[i], account);
                bal += amount;
                RegisterRow { txn: i, amount, balance: bal }
            })
            .collect()
    }

    /// Actual totals per category between two dates (inclusive). Expenses are
    /// returned as positive spending, income as positive earnings.
    pub fn actuals(&self, from: NaiveDate, to: NaiveDate) -> BTreeMap<String, f64> {
        let mut out = BTreeMap::new();
        let kinds: std::collections::HashMap<&str, CatKind> = self.categories.iter().map(|c| (c.name.as_str(), c.kind)).collect();
        for t in &self.transactions {
            if t.transfer.is_some() || t.date < from || t.date > to {
                continue;
            }
            // Each part of a split counts toward its own category.
            for (cat, amount) in t.parts() {
                // Money moving between the person's own accounts isn't spending or income.
                if cat.is_empty() || is_transfer_category(cat) {
                    continue;
                }
                let signed = match kinds.get(cat).copied() {
                    Some(CatKind::Income) => amount,
                    _ => -amount,
                };
                *out.entry(cat.to_string()).or_insert(0.0) += signed;
            }
        }
        out
    }

    /// Budgeted amount for a category summed over every month in the range.
    pub fn budgeted(&self, category: &str, from: NaiveDate, to: NaiveDate) -> f64 {
        let mut m = first_of_month(from);
        let mut total = 0.0;
        while m <= to {
            if let Some(b) = self.budgets.get(&month_key(m)) {
                total += b.get(category).copied().unwrap_or(0.0);
            }
            m = m + Months::new(1);
        }
        total
    }

    pub fn set_budget(&mut self, month: NaiveDate, category: &str, amount: f64) {
        let entry = self.budgets.entry(month_key(month)).or_default();
        if amount.abs() < 0.005 {
            entry.remove(category);
        } else {
            entry.insert(category.to_string(), amount);
        }
    }

    pub fn known_payees(&self) -> Vec<String> {
        let mut v: Vec<String> = self.transactions.iter().map(|t| t.payee.clone()).collect();
        v.sort_by_key(|p| p.to_lowercase());
        v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        v
    }

    /// The most recent transaction with this payee, for filling in a new one.
    pub fn last_for_payee(&self, payee: &str) -> Option<&Transaction> {
        self.transactions
            .iter()
            .filter(|t| t.payee.eq_ignore_ascii_case(payee))
            .max_by_key(|t| (t.date, t.id))
    }

    /// Renames a category, and moves its subcategories along with it
    /// ("Auto" → "Car" also makes "Auto:Fuel" → "Car:Fuel").
    pub fn rename_category(&mut self, old: &str, new: &str) {
        let moved = |name: &str| -> Option<String> {
            if name == old {
                Some(new.to_string())
            } else {
                name.strip_prefix(old).and_then(|rest| rest.strip_prefix(':')).map(|rest| format!("{new}:{rest}"))
            }
        };
        for c in &mut self.categories {
            if let Some(n) = moved(&c.name) {
                c.name = n;
            }
        }
        for t in &mut self.transactions {
            if let Some(n) = moved(&t.category) {
                t.category = n;
            }
            for s in &mut t.splits {
                if let Some(n) = moved(&s.category) {
                    s.category = n;
                }
            }
        }
        for m in self.budgets.values_mut() {
            let keys: Vec<String> = m.keys().filter(|k| moved(k).is_some()).cloned().collect();
            for k in keys {
                if let (Some(v), Some(n)) = (m.remove(&k), moved(&k)) {
                    m.insert(n, v);
                }
            }
        }
        self.normalize_categories();
    }

    /// Keeps the category list a proper tree, as Quicken's is: every
    /// subcategory's parent exists, a subcategory has its top category's type
    /// (income or expense), and the list is in tree order (each category
    /// followed by its subcategories, by name).
    pub fn normalize_categories(&mut self) {
        let mut have: std::collections::HashSet<String> = self.categories.iter().map(|c| c.name.clone()).collect();
        let mut missing: Vec<Category> = Vec::new();
        for c in &self.categories {
            let mut p = cat_parent(&c.name);
            while let Some(name) = p {
                if have.insert(name.to_string()) {
                    missing.push(Category { name: name.to_string(), kind: c.kind });
                }
                p = cat_parent(name);
            }
        }
        self.categories.extend(missing);
        let top_kind: std::collections::HashMap<String, CatKind> =
            self.categories.iter().filter(|c| cat_parent(&c.name).is_none()).map(|c| (c.name.clone(), c.kind)).collect();
        for c in &mut self.categories {
            if let Some(k) = top_kind.get(cat_top(&c.name)) {
                c.kind = *k;
            }
        }
        self.categories.sort_by_cached_key(|c| cat_sort_key(&c.name));
        self.categories.dedup_by(|a, b| a.name == b.name);
    }

    pub fn has_subcategories(&self, name: &str) -> bool {
        self.categories.iter().any(|c| cat_parent(&c.name) == Some(name))
    }

    /// Budgeted amount for a category and all its subcategories.
    pub fn budgeted_rolled(&self, category: &str, from: NaiveDate, to: NaiveDate) -> f64 {
        self.categories
            .iter()
            .filter(|c| cat_within(&c.name, category))
            .map(|c| self.budgeted(&c.name, from, to))
            .sum()
    }
}

/// Category names are paths, as Quicken writes them: "Auto & Transport" is a
/// category and "Auto & Transport:Auto Insurance" one of its subcategories.
pub fn cat_parent(name: &str) -> Option<&str> {
    name.rsplit_once(':').map(|(p, _)| p)
}

/// The category's own name, without its parents ("Auto Insurance").
pub fn cat_leaf(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, l)| l.trim_start())
}

/// The top category a category sits under ("Auto & Transport").
pub fn cat_top(name: &str) -> &str {
    name.split(':').next().unwrap_or(name)
}

/// How deep a category sits: 0 for a top category, 1 for a subcategory...
pub fn cat_depth(name: &str) -> usize {
    name.matches(':').count()
}

/// Whether `name` is `ancestor` or one of its subcategories (at any depth).
pub fn cat_within(name: &str, ancestor: &str) -> bool {
    name == ancestor || name.strip_prefix(ancestor).is_some_and(|r| r.starts_with(':'))
}

fn cat_sort_key(name: &str) -> Vec<String> {
    name.split(':').map(|s| s.trim().to_lowercase()).collect()
}

/// Adds every category's amount into each of its parents as well, so a
/// parent's figure includes its subcategories (Quicken's roll-up).
pub fn roll_up(own: &BTreeMap<String, f64>) -> BTreeMap<String, f64> {
    let mut out: BTreeMap<String, f64> = BTreeMap::new();
    for (name, v) in own {
        *out.entry(name.clone()).or_default() += v;
        let mut p = cat_parent(name);
        while let Some(parent) = p {
            *out.entry(parent.to_string()).or_default() += v;
            p = cat_parent(parent);
        }
    }
    out
}

impl Ledger {

    pub fn sample() -> Ledger {
        let mut l = Ledger::default();
        let today = today();
        let start = first_of_month(today) - Months::new(3);
        let acct = |id, name: &str, kind, opening| Account {
            id,
            name: name.into(),
            kind,
            opening_balance: opening,
            opening_date: start,
            closed: false,
            institution: String::new(),
            mask: String::new(),
        };
        l.accounts = vec![
            acct(1, "Everyday Checking", AccountKind::Checking, 2450.00),
            acct(2, "Rainy Day Savings", AccountKind::Savings, 8000.00),
            acct(3, "Rewards Card", AccountKind::CreditCard, -312.40),
            acct(4, "Wallet", AccountKind::Cash, 120.00),
            acct(5, "Retirement Fund", AccountKind::Investment, 41250.00),
            acct(6, "Car Loan", AccountKind::Loan, -9800.00),
        ];
        // Major categories with their subcategories, as Quicken's list has them.
        let cats: [(&str, CatKind); 29] = [
            ("Income", CatKind::Income),
            ("Income:Salary", CatKind::Income),
            ("Income:Interest", CatKind::Income),
            ("Income:Dividends", CatKind::Income),
            ("Income:Other Income", CatKind::Income),
            ("Home", CatKind::Expense),
            ("Home:Rent", CatKind::Expense),
            ("Home:Utilities", CatKind::Expense),
            ("Home:Phone & Internet", CatKind::Expense),
            ("Food & Dining", CatKind::Expense),
            ("Food & Dining:Groceries", CatKind::Expense),
            ("Food & Dining:Dining Out", CatKind::Expense),
            ("Food & Dining:Coffee", CatKind::Expense),
            ("Auto & Transport", CatKind::Expense),
            ("Auto & Transport:Gas & Fuel", CatKind::Expense),
            ("Auto & Transport:Auto Insurance", CatKind::Expense),
            ("Entertainment", CatKind::Expense),
            ("Entertainment:Movies", CatKind::Expense),
            ("Entertainment:Music & Streaming", CatKind::Expense),
            ("Entertainment:News", CatKind::Expense),
            ("Shopping", CatKind::Expense),
            ("Shopping:Online", CatKind::Expense),
            ("Shopping:Software", CatKind::Expense),
            ("Health & Fitness", CatKind::Expense),
            ("Health & Fitness:Pharmacy", CatKind::Expense),
            ("Gifts", CatKind::Expense),
            ("Travel", CatKind::Expense),
            ("Personal Care", CatKind::Expense),
            ("Personal Care:Hair", CatKind::Expense),
        ];
        l.categories = cats.iter().map(|(n, k)| Category { name: n.to_string(), kind: *k }).collect();

        // A small repeatable pseudo-random sequence so amounts look natural.
        let mut seed: u32 = 12345;
        let mut rnd = move |lo: f64, hi: f64| {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            let f = ((seed >> 8) % 10000) as f64 / 10000.0;
            ((lo + (hi - lo) * f) * 100.0).round() / 100.0
        };
        let add = |l: &mut Ledger, acc: u32, d: NaiveDate, payee: &str, cat: &str, amt: f64, xfer: Option<u32>| {
            if d > today {
                return;
            }
            let id = l.new_id();
            let cleared = if (today - d).num_days() > 6 { Cleared::Cleared } else { Cleared::No };
            l.transactions.push(Transaction {
                id,
                account: acc,
                date: d,
                number: String::new(),
                payee: payee.into(),
                category: if xfer.is_some() { String::new() } else { cat.into() },
                memo: String::new(),
                amount: amt,
                cleared,
                transfer: xfer,
                splits: Vec::new(),
            });
        };
        let day = |m: NaiveDate, d: u32| m.with_day(d.min(28)).unwrap();
        for k in 0..4 {
            let m = start + Months::new(k);
            add(&mut l, 1, day(m, 1), "Maple Street Apartments", "Home:Rent", -1450.00, None);
            add(&mut l, 1, day(m, 1), "Acme Corp Payroll", "Income:Salary", 2185.40, None);
            add(&mut l, 1, day(m, 15), "Acme Corp Payroll", "Income:Salary", 2185.40, None);
            add(&mut l, 1, day(m, 4), "City Power & Light", "Home:Utilities", -rnd(68.0, 112.0), None);
            add(&mut l, 1, day(m, 9), "Brightline Wireless", "Home:Phone & Internet", -95.00, None);
            add(&mut l, 1, day(m, 12), "Lakeside Auto Finance", "", -325.00, Some(6));
            add(&mut l, 1, day(m, 16), "Transfer to savings", "", -400.00, Some(2));
            add(&mut l, 1, day(m, 20), "Rewards Card payment", "", -rnd(300.0, 400.0), Some(3));
            add(&mut l, 1, day(m, 22), "Harbor Insurance", "Auto & Transport:Auto Insurance", -128.75, None);
            add(&mut l, 2, day(m, 28), "Interest earned", "Income:Interest", rnd(6.0, 9.5), None);
            // Dividends paid into the retirement fund each month.
            add(&mut l, 5, day(m, 26), "Index Fund Dividend", "Income:Dividends", rnd(95.0, 140.0), None);
            add(&mut l, 1, day(m, 6), "ATM withdrawal", "", -100.00, Some(4));
            for w in 0..4u32 {
                add(&mut l, 1, day(m, 3 + w * 7), "Green Basket Market", "Food & Dining:Groceries", -rnd(62.0, 148.0), None);
                add(&mut l, 3, day(m, 5 + w * 7), "Corner Bistro", "Food & Dining:Dining Out", -rnd(18.0, 64.0), None);
                add(&mut l, 4, day(m, 2 + w * 7), "Daily Grind Coffee", "Food & Dining:Coffee", -rnd(4.5, 9.0), None);
            }
            add(&mut l, 3, day(m, 7), "QuickFuel Station", "Auto & Transport:Gas & Fuel", -rnd(38.0, 55.0), None);
            add(&mut l, 3, day(m, 21), "QuickFuel Station", "Auto & Transport:Gas & Fuel", -rnd(38.0, 55.0), None);
            add(&mut l, 3, day(m, 11), "Starlight Cinema", "Entertainment:Movies", -rnd(24.0, 42.0), None);
            add(&mut l, 3, day(m, 18), "Online Marketplace", "Shopping:Online", -rnd(25.0, 140.0), None);
            add(&mut l, 3, day(m, 25), "Streamly", "Entertainment:Music & Streaming", -15.99, None);
            // A few more subscriptions, one billed under two descriptions.
            add(&mut l, 3, day(m, 8), "TuneWave Music", "Entertainment:Music & Streaming", -10.99, None);
            let news = if k == 2 { "DAILYLEDGER.COM*SUB" } else { "Daily Ledger Digital" };
            add(&mut l, 1, day(m, 3), news, "Entertainment:News", -4.00, None);
            add(&mut l, 1, day(m, 14), "Neighborhood Pharmacy", "Health & Fitness:Pharmacy", -rnd(12.0, 45.0), None);
            add(&mut l, 3, day(m, 19), "Clip & Curl Salon", "Personal Care:Hair", -32.00, None);
        }
        // A marketplace sale, a yearly backup plan, and a partial refund from Streamly.
        add(&mut l, 1, day(start + Months::new(2), 10), "Marketplace sale", "Income:Other Income", 180.00, None);
        add(&mut l, 3, day(start + Months::new(1), 17), "CloudVault Backup", "Shopping:Software", -99.00, None);
        add(&mut l, 3, day(start + Months::new(2), 27), "Streamly", "Entertainment:Music & Streaming", 5.00, None);
        // Transfers that chain on from savings, for the Flow chart's Between
        // Accounts view: Checking → Savings → Retirement Fund and → Car Loan,
        // and one that loops back (Retirement Fund → Checking).
        add(&mut l, 2, day(start + Months::new(1), 18), "IRA contribution", "", -500.00, Some(5));
        add(&mut l, 2, day(start + Months::new(2), 5), "Extra loan payment", "", -600.00, Some(6));
        add(&mut l, 5, day(start + Months::new(2), 24), "Retirement withdrawal", "", -250.00, Some(1));
        let plan: [(&str, f64); 16] = [
            ("Income:Salary", 4370.80),
            ("Income:Interest", 8.00),
            ("Income:Dividends", 115.00),
            ("Home:Rent", 1450.00),
            ("Food & Dining:Groceries", 450.00),
            ("Food & Dining:Dining Out", 200.00),
            ("Home:Utilities", 100.00),
            ("Home:Phone & Internet", 95.00),
            ("Auto & Transport:Gas & Fuel", 100.00),
            ("Auto & Transport:Auto Insurance", 130.00),
            ("Entertainment:Music & Streaming", 60.00),
            ("Shopping:Online", 100.00),
            ("Health & Fitness:Pharmacy", 40.00),
            ("Gifts", 50.00),
            ("Travel", 150.00),
            ("Personal Care:Hair", 30.00),
        ];
        for k in 0..4 {
            let m = start + Months::new(k);
            for (c, v) in plan {
                l.set_budget(m, c, v);
            }
        }
        for (name, kind, period, interval, description) in [
            ("Monthly Spending", ReportKind::Summary, Period::ThisMonth, Interval::None, "Where the money went this month, by category"),
            ("This Month's Transactions", ReportKind::Transaction, Period::ThisMonth, Interval::None, "Every transaction this month, by category"),
            ("Year at a Glance", ReportKind::Summary, Period::YearToDate, Interval::Month, "Income and expenses for each month this year"),
        ] {
            let id = l.new_id();
            let opts = ReportOpts { interval, ..ReportOpts::default() };
            l.reports.push(SavedReport { id, name: name.into(), kind, period, description: description.into(), opts });
        }
        l
    }
}

/// A transfer category (as Quicken and Mint exports name them): money moving
/// between the person's own accounts, which reports leave out of spending and income.
/// Whether two bank names can be the same bank: a blank one isn't known, so
/// it can be; otherwise one's words appear in the other's ("Chase" and
/// "JPMorgan Chase Bank, N.A."), ignoring case, punctuation and words like
/// "Bank" or "Credit Union".
pub fn same_bank(a: &str, b: &str) -> bool {
    const FILLER: [&str; 12] = ["bank", "the", "of", "na", "n", "a", "inc", "co", "credit", "union", "fcu", "financial"];
    let words = |s: &str| -> Vec<String> {
        s.split(|c: char| !c.is_alphanumeric()).map(str::to_lowercase).filter(|w| !w.is_empty() && !FILLER.contains(&w.as_str())).collect()
    };
    let (wa, wb) = (words(a), words(b));
    if wa.is_empty() || wb.is_empty() {
        return a.trim().is_empty() || b.trim().is_empty() || a.trim().eq_ignore_ascii_case(b.trim());
    }
    wa.iter().all(|w| wb.contains(w)) || wb.iter().all(|w| wa.contains(w))
}

pub fn is_transfer_category(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n == "transfer" || n.starts_with("transfer:") || n == "credit card payment" || (n.starts_with('[') && n.ends_with(']'))
}

pub fn money(v: f64) -> String {
    let neg = v < -0.004;
    let cents = (v.abs() * 100.0).round() as u64;
    let whole = (cents / 100).to_string();
    let mut grouped = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!("{}${}.{:02}", if neg { "-" } else { "" }, grouped, cents % 100)
}

pub fn parse_money(s: &str) -> Option<f64> {
    let clean: String = s.chars().filter(|c| !matches!(c, '$' | ',' | ' ')).collect();
    if clean.is_empty() {
        return Some(0.0);
    }
    clean.parse::<f64>().ok().map(|v| (v * 100.0).round() / 100.0)
}

pub fn fmt_date(d: NaiveDate) -> String {
    d.format("%m/%d/%Y").to_string()
}

/// Accepts 3/14/2026, 3/14 (this year), 2026-03-14 or "today".
pub fn parse_date(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("today") || s.eq_ignore_ascii_case("t") {
        return Some(today());
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(d);
    }
    let parts: Vec<&str> = s.split(['/', '-', '.']).collect();
    let num = |p: &str| p.trim().parse::<i32>().ok();
    match parts.as_slice() {
        [m, d] => NaiveDate::from_ymd_opt(today().year(), num(m)? as u32, num(d)? as u32),
        [m, d, y] => {
            let mut y = num(y)?;
            if y < 100 {
                y += 2000;
            }
            NaiveDate::from_ymd_opt(y, num(m)? as u32, num(d)? as u32)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_names_stay_different() {
        let d = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        let acct = |id, name: &str| Account { id, name: name.into(), kind: AccountKind::CreditCard, opening_balance: 0.0, opening_date: d, closed: false, institution: String::new(), mask: String::new() };
        let mut l = Ledger::default();
        l.accounts = vec![acct(1, "Visa"), acct(2, "visa "), acct(3, "Visa 2"), acct(4, "Amex")];
        // Taken ignoring case and spaces at the ends; an account's own name isn't.
        assert_eq!(l.account_named(" VISA", None).map(|a| a.id), Some(1));
        assert!(l.account_named("Amex", Some(4)).is_none());
        assert_eq!(l.unique_account_name("Amex", None), "Amex 2");
        assert_eq!(l.unique_account_name("Amex", Some(4)), "Amex");
        // Saved duplicates get names of their own, the first keeping its name.
        assert_eq!(l.fix_duplicate_account_names(), 1);
        let names: Vec<&str> = l.accounts.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Visa", "visa 3", "Visa 2", "Amex"]);
        assert_eq!(l.fix_duplicate_account_names(), 0);
    }

    #[test]
    fn merging_accounts_keeps_the_total() {
        let d = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        let acct = |id, kind, opening, day| Account { id, name: format!("A{id}"), kind, opening_balance: opening, opening_date: d + chrono::Days::new(day), closed: false, institution: String::new(), mask: String::new() };
        let txn = |id, account, amount, transfer: Option<u32>| Transaction {
            id,
            account,
            date: d,
            number: String::new(),
            payee: String::new(),
            category: if transfer.is_some() { String::new() } else { "Dining".into() },
            memo: String::new(),
            amount,
            cleared: Cleared::No,
            transfer,
            splits: Vec::new(),
        };
        let mut l = Ledger::default();
        // The same card imported twice: once as "checking" (2), once as a card (3).
        l.accounts = vec![acct(1, AccountKind::Checking, 1000.0, 0), acct(2, AccountKind::Checking, -50.0, 0), acct(3, AccountKind::CreditCard, -100.0, 5)];
        l.transactions = vec![
            txn(1, 2, -20.0, None),
            txn(2, 2, -30.0, None),
            txn(3, 3, -40.0, None),
            // A payment from checking into the duplicate: now into the card.
            txn(4, 1, -60.0, Some(2)),
            // A transfer between the two duplicates moves nothing once merged.
            txn(5, 2, -15.0, Some(3)),
        ];
        let total = |l: &Ledger| l.accounts.iter().map(|a| l.balance(a.id)).sum::<f64>();
        let before = total(&l);
        assert_eq!(l.merge_preview(2, 3), (2, 1));
        assert_eq!(l.merge_accounts(2, 3), (2, 1));
        assert!(l.account(2).is_none());
        let card = l.account(3).unwrap();
        assert_eq!((card.opening_balance, card.opening_date), (-150.0, d));
        assert!(l.transactions.iter().all(|t| t.account != 2 && t.transfer != Some(2)));
        assert_eq!(l.transactions.iter().find(|t| t.id == 4).unwrap().transfer, Some(3));
        assert!(l.transactions.iter().all(|t| t.id != 5));
        assert!((total(&l) - before).abs() < 0.001);
        // Into itself, or an account that isn't there: nothing happens.
        assert_eq!(l.merge_accounts(3, 3), (0, 0));
        assert_eq!(l.merge_accounts(3, 99), (0, 0));
    }

    /// Moving the data folder away and back, and refusing a folder that
    /// already has data. Uses the password store, so it runs only when asked,
    /// in a scratch folder: CHECKEN_DATA_DIR=<empty temp dir>
    /// CHECKEN_KEYCHAIN_SERVICE=Checken-dev-test cargo test -- --ignored moves_the_data_folder
    #[test]
    #[ignore]
    fn moves_the_data_folder() {
        let base = base_dir();
        assert!(std::env::var_os("CHECKEN_DATA_DIR").is_some(), "set CHECKEN_DATA_DIR to a scratch folder");
        let mut l = Ledger::sample();
        l.normalize_categories();
        l.save().unwrap();
        l.save_safety_to(&base.join("ledger before import 2026-01-01 000000.json")).unwrap();
        let away = base.join("Cloud").join("Checken");
        assert_eq!(data_folder_for(&base.join("Cloud")), Some(away.clone()));

        let note = move_data_folder(&l, Some(away.clone())).ok().unwrap();
        assert!(note.contains("safety copy"), "{note}");
        assert_eq!(data_path(), away.join("ledger.json"));
        assert!(!base.join("ledger.json").exists());
        assert!(away.join("ledger before import 2026-01-01 000000.json").exists());
        assert!(base.join("settings.json").exists());
        let back = read_ledger_file(&data_path(), None).ok().unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&l).unwrap());
        assert!(crate::vault::key_source(&std::fs::read_to_string(data_path()).unwrap()).is_some(), "still encrypted");

        // Back home; the emptied Checken folder goes.
        move_data_folder(&l, None).ok().unwrap();
        assert_eq!(data_path(), base.join("ledger.json"));
        assert!(base.join("ledger.json").exists() && !away.exists());

        // A folder that already has data is never overwritten.
        std::fs::create_dir_all(&away).unwrap();
        std::fs::write(away.join("ledger.json"), "{}").unwrap();
        assert!(matches!(move_data_folder(&l, Some(away.clone())), Err(MoveError::HasData(_))));
        assert_eq!(std::fs::read_to_string(away.join("ledger.json")).unwrap(), "{}");
        assert_eq!(data_path(), base.join("ledger.json"));
    }

    #[test]
    fn backups_leave_out_the_bank_sync_key() {
        let mut l = Ledger::sample();
        l.plaid.subscriber_key = "secret-key".into();
        l.plaid.server_url = "https://example.invalid".into();
        l.plaid.parked.insert("https://other.invalid".into(), crate::plaid::ParkedServer { subscriber_key: "other-key".into(), ..Default::default() });
        let b = l.for_backup();
        assert!(b.plaid.subscriber_key.is_empty() && b.plaid.server_url.is_empty());
        assert!(b.plaid.parked.values().all(|p| p.subscriber_key.is_empty()));
        assert_eq!(b.transactions.len(), l.transactions.len());
        let dir = std::env::temp_dir().join(format!("checken-perm-test-{}", std::process::id()));
        private_dir(&dir).unwrap();
        let path = dir.join("backup.json");
        l.save_backup_to(&path, None).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("secret-key") && !text.contains("example.invalid"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        }
    }

    #[test]
    fn categories_form_a_tree_like_quickens() {
        let mut l = Ledger::default();
        l.categories = vec![
            Category { name: "Auto & Transport:Auto Payment".into(), kind: CatKind::Expense },
            Category { name: "Auto & Transport:Auto Insurance".into(), kind: CatKind::Income },
            Category { name: "Salary".into(), kind: CatKind::Income },
        ];
        l.normalize_categories();
        let names: Vec<&str> = l.categories.iter().map(|c| c.name.as_str()).collect();
        // The missing parent is added, and the list is in tree order.
        assert_eq!(names, vec!["Auto & Transport", "Auto & Transport:Auto Insurance", "Auto & Transport:Auto Payment", "Salary"]);
        // Subcategories take their top category's type.
        assert!(l.categories[..3].iter().all(|c| c.kind == CatKind::Expense));
        assert!(l.has_subcategories("Auto & Transport"));
        assert_eq!(cat_leaf("Auto & Transport:Auto Insurance"), "Auto Insurance");
        assert_eq!(cat_top("Auto & Transport:Auto Insurance"), "Auto & Transport");
        // Roll-up: a parent's figure includes its subcategories.
        let own: BTreeMap<String, f64> =
            [("Auto & Transport".to_string(), 10.0), ("Auto & Transport:Auto Payment".to_string(), 300.0)].into_iter().collect();
        assert_eq!(roll_up(&own).get("Auto & Transport").copied(), Some(310.0));
        // Renaming a parent carries its subcategories along.
        let d = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
        l.set_budget(d, "Auto & Transport:Auto Payment", 300.0);
        l.rename_category("Auto & Transport", "Car");
        assert!(l.category_kind("Car:Auto Payment").is_some());
        assert_eq!(l.budgeted_rolled("Car", d, last_of_month(d)), 300.0);
    }

    #[test]
    fn split_parts_count_toward_their_own_categories() {
        let mut l = Ledger::default();
        l.categories = vec![
            Category { name: "Groceries".into(), kind: CatKind::Expense },
            Category { name: "Household".into(), kind: CatKind::Expense },
        ];
        let d = NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
        l.transactions.push(Transaction {
            id: 1,
            account: 1,
            date: d,
            number: String::new(),
            payee: "Market".into(),
            category: String::new(),
            memo: String::new(),
            amount: -100.0,
            cleared: Cleared::No,
            transfer: None,
            splits: vec![
                Split { category: "Groceries".into(), amount: -70.0, memo: String::new() },
                Split { category: "Household".into(), amount: -30.0, memo: "soap".into() },
            ],
        });
        let a = l.actuals(first_of_month(d), last_of_month(d));
        assert_eq!(a.get("Groceries").copied(), Some(70.0));
        assert_eq!(a.get("Household").copied(), Some(30.0));
        l.rename_category("Household", "Home");
        assert_eq!(l.transactions[0].splits[1].category, "Home");
        assert!(l.transactions[0].uses_category("Home"));
    }
}

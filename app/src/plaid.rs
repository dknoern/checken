//! Connecting bank accounts through Plaid and downloading their transactions.
//!
//! How it fits together (see MECHANICS.md, "Plaid"), following Plaid's
//! Quickstart advice that access tokens stay on the server:
//! - Checken talks only to its bank server (default
//!   https://api.checken.org; http://localhost:8000 when run locally). It never holds an access token or the Plaid keys;
//!   it knows each bank connection by its item id.
//! - Connecting: `POST /api/create_link_token` gives a link token, Plaid Link
//!   runs in the browser (a small page Checken serves on this computer only),
//!   and `POST /api/set_access_token` swaps Link's public token on the server,
//!   which keeps the access token and answers with the item id.
//! - Data: `GET /api/items`, `GET /api/items/{id}/accounts`,
//!   `POST /api/items/{id}/transactions/sync` (Checken keeps the cursor, so a
//!   refresh fetches only what changed) and `DELETE /api/items/{id}`.
//! - Checken versions before this kept access tokens in `plaid-tokens.json`;
//!   those are handed to the server once (`POST /api/items/import`) and the
//!   file is deleted.
//!
//! - Bank Sync is a paid subscription (see MECHANICS.md, "Bank Sync
//!   subscription"): each copy of Checken registers once with the server
//!   (`POST /api/billing/register`) and sends its private key with every
//!   request; the bank endpoints answer 402 SUBSCRIPTION_REQUIRED until the
//!   person has subscribed through Stripe Checkout in the browser. A server
//!   without billing (older, or without Stripe keys) works as before, free.
//!
//! Requests go through the system's own `curl`.

use crate::model::*;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::PathBuf;

/// Checken's bank server (Plaid and Bank Sync), on AWS behind CloudFront.
/// Developers running the server on their own computer set
/// http://localhost:8000 in Bank Connections (or CHECKEN_PLAID_SERVER).
pub const DEFAULT_SERVER: &str = "https://api.checken.org";

/// Checken's test server: the same server on Plaid's sandbox (made-up banks
/// and transactions), for trying Bank Sync without a real bank.
pub const TEST_SERVER: &str = "https://test.api.checken.org";

/// The same server's earlier, retired address; a copy of Checken that saved
/// it moves to the new one (same server and data, so its key still works).
const EARLIER_SERVER: &str = "https://checken.tipslap.com";

/// One bank connection (a Plaid "item").
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct PlaidItem {
    pub item_id: String,
    pub institution: String,
    /// Where the last sync left off ("" = from the start).
    #[serde(default)]
    pub cursor: String,
    #[serde(default)]
    pub last_sync: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
}

/// A Checken account fed by one Plaid account.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct PlaidLink {
    pub item_id: String,
    pub account_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mask: String,
}

/// Everything Plaid-related the ledger keeps. Bank access keys stay on the
/// server; `subscriber_key` is a secret and is left out of backups.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct PlaidData {
    #[serde(default)]
    pub items: Vec<PlaidItem>,
    /// Checken account id → the Plaid account that feeds it.
    #[serde(default)]
    pub links: BTreeMap<u32, PlaidLink>,
    /// Plaid transaction id → the Checken transaction made from it (or matched to it).
    #[serde(default)]
    pub txns: BTreeMap<String, u64>,
    /// Checken transactions Plaid created (as opposed to ones it was matched to,
    /// which a removal at the bank only unlinks, never deletes).
    #[serde(default)]
    pub created: std::collections::BTreeSet<u64>,
    /// The Plaid server (blank = DEFAULT_SERVER).
    #[serde(default)]
    pub server_url: String,
    /// This copy of Checken's private key with that server (for Bank Sync);
    /// blank until the server issues one.
    #[serde(default)]
    pub subscriber_key: String,
    /// The other servers this ledger has used (by address): their key and
    /// bank connections, put back when it switches back to one. The keys are
    /// secrets, kept out of backups like `subscriber_key`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parked: BTreeMap<String, ParkedServer>,
}

/// What a ledger had on a server it switched away from.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ParkedServer {
    #[serde(default)]
    pub subscriber_key: String,
    #[serde(default)]
    pub items: Vec<PlaidItem>,
    #[serde(default)]
    pub links: BTreeMap<u32, PlaidLink>,
}

/// A server address as Checken compares them: no trailing slash, blank (and
/// the retired address) meaning the default server.
pub fn canonical_server(url: &str) -> String {
    let s = url.trim().trim_end_matches('/');
    if s.is_empty() || s == EARLIER_SERVER { DEFAULT_SERVER.into() } else { s.to_string() }
}

impl PlaidData {
    pub fn server(&self) -> String {
        canonical_server(&self.server_url)
    }

    /// Moves this ledger to another server. What it had on the one it leaves
    /// (its key, bank connections and which accounts they feed) is set aside,
    /// and what it had on the new one, if it was there before, comes back; so
    /// trying the test server and returning loses nothing. Returns whether
    /// the server changed.
    pub fn switch_server(&mut self, url: &str) -> bool {
        let (from, to) = (self.server(), canonical_server(url));
        if from == to {
            return false;
        }
        let here = ParkedServer {
            subscriber_key: std::mem::take(&mut self.subscriber_key),
            items: std::mem::take(&mut self.items),
            links: std::mem::take(&mut self.links),
        };
        if !here.subscriber_key.is_empty() || !here.items.is_empty() || !here.links.is_empty() {
            self.parked.insert(from, here);
        }
        let back = self.parked.remove(&to).unwrap_or_default();
        self.subscriber_key = back.subscriber_key;
        self.items = back.items;
        self.links = back.links;
        self.server_url = if to == DEFAULT_SERVER { String::new() } else { to };
        true
    }

    /// The keys set aside for other servers, without their bank connections
    /// (those belong to the ledger they were made in): what stays with this
    /// computer when another ledger is opened.
    pub fn parked_keys(&self) -> BTreeMap<String, ParkedServer> {
        self.parked
            .iter()
            .filter(|(_, p)| !p.subscriber_key.is_empty())
            .map(|(s, p)| (s.clone(), ParkedServer { subscriber_key: p.subscriber_key.clone(), ..Default::default() }))
            .collect()
    }

    /// The server and this copy of Checken's key with it, for requests.
    pub fn endpoint(&self) -> Endpoint {
        Endpoint { url: self.server(), key: self.subscriber_key.clone() }
    }

    pub fn item(&self, item_id: &str) -> Option<&PlaidItem> {
        self.items.iter().find(|i| i.item_id == item_id)
    }
}

/// Where requests go, and the key that says which Checken is asking.
#[derive(Clone, Debug, Default)]
pub struct Endpoint {
    pub url: String,
    pub key: String,
}

impl std::fmt::Display for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.url)
    }
}

// ------------------------------------------------- old keys hand-over ---

/// Where Checken versions before the server kept tokens stored them.
fn legacy_tokens_path() -> PathBuf {
    data_path().with_file_name("plaid-tokens.json")
}

/// Access tokens an older Checken kept (item id → token), if any.
pub fn legacy_tokens() -> BTreeMap<String, String> {
    std::fs::read_to_string(legacy_tokens_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Practice runs (screenshots) change nothing on disk or on the server's store.
static PRACTICE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn practice_run() {
    PRACTICE.store(true, std::sync::atomic::Ordering::SeqCst);
}

fn practicing() -> bool {
    PRACTICE.load(std::sync::atomic::Ordering::SeqCst)
}

/// Hands each token an older Checken kept to the server, which stores it;
/// then deletes Checken's copy. Returns how many were handed over.
///
/// `in_use` are the connections Checken still uses. A key for any other
/// connection isn't needed and is dropped; so is a key Plaid no longer
/// accepts (the connection was removed or its access withdrawn). Only a key
/// the server couldn't take for another reason (say, it isn't running) is
/// kept to try again. A problem here never stops an update: it's reported,
/// and syncing carries on through the server.
pub fn hand_over_legacy_tokens(server: &Endpoint, in_use: &[String]) -> Result<usize, String> {
    let tokens = legacy_tokens();
    if tokens.is_empty() || practicing() {
        return Ok(0);
    }
    let mut kept: BTreeMap<String, String> = BTreeMap::new();
    let mut done = 0;
    let mut last_err = None;
    for (item, token) in tokens {
        if !in_use.contains(&item) {
            continue;
        }
        match request(server, "POST", "/api/items/import", Some(&json!({ "access_token": token }))) {
            Ok(_) => done += 1,
            Err(e) if gone(&e) => {}
            Err(e) => {
                last_err = Some(e);
                kept.insert(item, token);
            }
        }
    }
    let path = legacy_tokens_path();
    if kept.is_empty() {
        // Overwrite before removing, so the old token isn't left in the file's place.
        let _ = std::fs::write(&path, "{}");
        let _ = std::fs::remove_file(&path);
    } else if let Ok(text) = serde_json::to_string(&kept) {
        let _ = std::fs::write(&path, text);
    }
    match last_err {
        Some(e) => Err(e),
        None => Ok(done),
    }
}

/// Whether Plaid says a connection no longer exists or its key no longer works.
fn gone(err: &str) -> bool {
    ["ITEM_NOT_FOUND", "INVALID_ACCESS_TOKEN", "ACCESS_NOT_GRANTED", "USER_PERMISSION_REVOKED"].iter().any(|c| err.contains(c))
}

// ------------------------------------------------------------- talking ---

/// Text for a curl config file: a quoted value with its special characters escaped.
fn curl_quote(v: &str) -> String {
    let mut out = String::from("\"");
    for c in v.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Sends a request to the server through curl and returns the HTTP status
/// and the JSON answer. Everything, the key included, goes to curl as a
/// config file on its input, so no other program can read the key from its
/// command line.
fn send(ep: &Endpoint, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), String> {
    let mut cfg = String::new();
    cfg.push_str("silent\nshow-error\nmax-time = 120\n");
    cfg.push_str(&format!("request = {}\n", curl_quote(method)));
    cfg.push_str("write-out = \"\\n%{http_code}\"\n");
    if !ep.key.is_empty() {
        // Both: CloudFront (the server on AWS) passes X-Checken-Key on for
        // every request, but Authorization only for some.
        cfg.push_str(&format!("header = {}\n", curl_quote(&format!("X-Checken-Key: {}", ep.key))));
        cfg.push_str(&format!("header = {}\n", curl_quote(&format!("Authorization: Bearer {}", ep.key))));
    }
    if let Some(b) = body {
        cfg.push_str("header = \"Content-Type: application/json\"\n");
        cfg.push_str(&format!("data-binary = {}\n", curl_quote(&b.to_string())));
    }
    cfg.push_str(&format!("url = {}\n", curl_quote(&format!("{}{path}", ep.url))));
    // curl ships with macOS, Windows 10+ and most Linux systems.
    let curl = if cfg!(target_os = "macos") { "/usr/bin/curl" } else if cfg!(windows) { "curl.exe" } else { "curl" };
    let mut command = std::process::Command::new(curl);
    command.args(["-q", "-K", "-"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // no console window
    }
    let mut child = command.spawn().map_err(|e| format!("Couldn't start curl ({e})."))?;
    {
        let mut stdin = child.stdin.take().ok_or("curl has no input")?;
        stdin.write_all(cfg.as_bytes()).map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("Couldn't reach the Plaid server ({err}). Is it running?"));
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n').unwrap_or((&text, "0"));
    let code: u16 = code.trim().parse().unwrap_or(0);
    let v: Value = serde_json::from_str(body).unwrap_or(Value::String(body.chars().take(300).collect()));
    Ok((code, v))
}

/// Sends a request and returns the JSON answer, or the server's (or Plaid's)
/// message for people, with its error code in brackets.
fn request(ep: &Endpoint, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let (code, v) = send(ep, method, path, body)?;
    answer(code, v)
}

/// The JSON answer, or the error it carries as a message for people.
fn answer(code: u16, v: Value) -> Result<Value, String> {
    if !(200..300).contains(&code) {
        if code == 404 && v.is_string() {
            return Err("The Plaid server needs the update that keeps bank keys on the server; restart it after updating.".into());
        }
        // Plaid's errors carry a message meant for people (the server wraps them in "error").
        let e = v.get("error").filter(|e| e.is_object()).unwrap_or(&v);
        let msg = e
            .get("display_message")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| e.get("error_message").and_then(Value::as_str))
            .map(str::to_string)
            .unwrap_or_else(|| format!("The Plaid server answered {code}: {v}"));
        let code_name = e.get("error_code").and_then(Value::as_str).unwrap_or("");
        return Err(format!("{msg}{}", if code_name.is_empty() { String::new() } else { format!(" ({code_name})") }));
    }
    Ok(v)
}

/// A problem from the server, said plainly: whether it couldn't be reached
/// or answered with an error, plus what to do about the errors that are the
/// server's setup rather than the person's bank.
pub fn explain(server: &Endpoint, err: &str) -> String {
    if err.starts_with("Couldn't reach") || err.starts_with("Couldn't start curl") {
        return format!("Couldn't reach the bank server at {server}. {err}");
    }
    let hint = if err.contains("INVALID_API_KEYS") {
        " This is the server's setup, not your bank: its Plaid keys don't match its Plaid environment (sandbox or production)."
    } else if err.contains("INVALID_PRODUCT") || err.contains("PRODUCTS_NOT_SUPPORTED") {
        " This is the server's setup: check its PLAID_PRODUCTS."
    } else {
        ""
    };
    format!("The bank server at {server} reported a problem: {err}{hint}")
}

// ----------------------------------------------------------- Bank Sync ----

/// The person's Bank Sync subscription, as the server sees it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Billing {
    /// Whether this server charges for Bank Sync at all.
    pub enabled: bool,
    /// Whether bank work may go ahead now.
    pub active: bool,
    /// Stripe's word for it: none, active, trialing, past_due, canceled...
    pub status: String,
    /// When the paid month ends (Unix seconds).
    pub period_end: Option<i64>,
    /// Cancelled: it stops at `period_end`.
    pub cancel_at_period_end: bool,
    /// Stripe's customer portal is available (a subscription was set up).
    pub can_manage: bool,
    pub amount_cents: i64,
    pub currency: String,
    pub interval: String,
    /// Bank connections the server holds for this Checken (all of them,
    /// used here or not), when the server says.
    pub connections_used: Option<u32>,
    /// The most it allows (None: no limit, or a server that doesn't say).
    pub connections_max: Option<u32>,
    /// The verified email this Bank Sync account signs in with (None: not signed in).
    pub email: Option<String>,
}

impl Billing {
    /// No room for another bank connection.
    pub fn at_limit(&self) -> bool {
        matches!((self.connections_used, self.connections_max), (Some(u), Some(m)) if u >= m)
    }

    /// "3 of 5 bank connections used", or None when there's no limit.
    pub fn connections_text(&self) -> Option<String> {
        let max = self.connections_max?;
        let used = self.connections_used.unwrap_or(0);
        Some(format!("{used} of {max} bank connection{} used", if max == 1 { "" } else { "s" }))
    }

    /// "$2.00/month".
    pub fn price_text(&self) -> String {
        let amount = self.amount_cents as f64 / 100.0;
        let interval = if self.interval.is_empty() { "month" } else { &self.interval };
        if self.currency.is_empty() || self.currency.eq_ignore_ascii_case("usd") {
            format!("${amount:.2}/{interval}")
        } else {
            format!("{amount:.2} {}/{interval}", self.currency.to_uppercase())
        }
    }

    /// The end of the paid month, as a date.
    pub fn period_end_text(&self) -> Option<String> {
        let t = chrono::DateTime::from_timestamp(self.period_end?, 0)?;
        Some(t.with_timezone(&chrono::Local).format("%B %-d, %Y").to_string())
    }

    /// One line for the Bank Connections window.
    pub fn summary(&self) -> String {
        if !self.enabled {
            return "Free on this server: it doesn't charge for Bank Sync.".into();
        }
        let price = self.price_text();
        match (self.active, self.status.as_str()) {
            (true, "past_due") => format!("Active ({price}), but the last payment didn't go through: update your card with Manage Subscription."),
            (true, _) if self.cancel_at_period_end => match self.period_end_text() {
                Some(d) => format!("Cancelled: Bank Sync works until {d}."),
                None => "Cancelled: Bank Sync works until the end of the paid month.".into(),
            },
            (true, _) => match self.period_end_text() {
                Some(d) => format!("Active, {price}. Renews {d}."),
                None => format!("Active, {price}."),
            },
            (false, "none" | "") => format!("Not subscribed. Bank Sync is {price}."),
            (false, "incomplete" | "incomplete_expired") => format!("The first payment didn't finish. Bank Sync is {price}."),
            (false, _) => format!("Ended. Subscribe again to keep updating from your banks ({price})."),
        }
    }
}

fn parse_billing(v: &Value) -> Billing {
    let price = v.get("price");
    Billing {
        enabled: v.get("billing_enabled").and_then(Value::as_bool).unwrap_or(false),
        active: v.get("active").and_then(Value::as_bool).unwrap_or(false),
        status: v.get("status").and_then(Value::as_str).unwrap_or_default().to_string(),
        period_end: v.get("current_period_end").and_then(Value::as_i64),
        cancel_at_period_end: v.get("cancel_at_period_end").and_then(Value::as_bool).unwrap_or(false),
        can_manage: v.get("can_manage").and_then(Value::as_bool).unwrap_or(false),
        amount_cents: price.and_then(|p| p.get("amount")).and_then(Value::as_i64).unwrap_or(200),
        currency: price.and_then(|p| p.get("currency")).and_then(Value::as_str).unwrap_or("usd").to_string(),
        interval: price.and_then(|p| p.get("interval")).and_then(Value::as_str).unwrap_or("month").to_string(),
        connections_used: v.get("bank_connections").and_then(|c| c.get("used")).and_then(Value::as_u64).map(|n| n as u32),
        connections_max: v.get("bank_connections").and_then(|c| c.get("max")).and_then(Value::as_u64).map(|n| n as u32),
        email: v.get("email").and_then(Value::as_str).filter(|e| !e.is_empty()).map(str::to_string),
    }
}

/// Asks the server for a key for this copy of Checken. None: the server has
/// no billing (an older one), so none is needed.
fn register(ep: &Endpoint) -> Result<Option<String>, String> {
    let (code, v) = send(&Endpoint { url: ep.url.clone(), key: String::new() }, "POST", "/api/billing/register", Some(&json!({})))?;
    if code == 404 {
        return Ok(None);
    }
    match v.get("key").and_then(Value::as_str).filter(|k| !k.is_empty()) {
        Some(k) if (200..300).contains(&code) => Ok(Some(k.to_string())),
        _ => Err(format!("The Plaid server couldn't register Checken (it answered {code}).")),
    }
}

/// The subscription, or None for a server without billing.
pub fn billing_status(ep: &Endpoint) -> Result<Option<Billing>, String> {
    if ep.key.is_empty() {
        return Ok(None);
    }
    let (code, v) = send(ep, "GET", "/api/billing/status", None)?;
    // An older server without billing doesn't have the page at all.
    if code == 404 && v.is_string() {
        return Ok(None);
    }
    answer(code, v).map(|v| Some(parse_billing(&v)))
}

/// Whether bank work may go ahead.
#[derive(Clone, Debug)]
pub enum Access {
    Ready,
    /// The server charges for Bank Sync and this Checken isn't subscribed.
    NeedsSubscription(Billing),
}

/// Before any bank work: registers this copy of Checken with the server if
/// it has no key yet (or the server no longer knows it), then checks the
/// subscription. Returns a newly issued key, which the caller must keep.
pub fn check_access(ep: &mut Endpoint) -> Result<(Access, Option<String>), String> {
    if practicing() {
        return Ok((Access::Ready, None));
    }
    let mut issued = None;
    if ep.key.is_empty() {
        match register(ep)? {
            Some(k) => {
                ep.key = k.clone();
                issued = Some(k);
            }
            None => return Ok((Access::Ready, None)),
        }
    }
    let status = match billing_status(ep) {
        // Another server, or it lost its records: register again.
        Err(e) if e.contains("CHECKEN_KEY_UNKNOWN") && issued.is_none() => {
            ep.key.clear();
            let Some(k) = register(ep)? else { return Ok((Access::Ready, None)) };
            ep.key = k.clone();
            issued = Some(k);
            billing_status(ep)?
        }
        other => other?,
    };
    let access = match status {
        Some(b) if b.enabled && !b.active => Access::NeedsSubscription(b),
        _ => Access::Ready,
    };
    Ok((access, issued))
}

/// What people see when paying for Bank Sync goes wrong on the server's or
/// Stripe's side: no internals, just that it's temporary.
pub const PAYMENTS_DOWN: &str = "Bank Sync payments are having trouble right now. Please try again in a little while.";

/// A payment problem said plainly. Only the server's messages meant for
/// people (sign in first, nothing to manage yet...) are passed on, without
/// their code; Stripe's errors, server failures and anything unexpected
/// become [`PAYMENTS_DOWN`], and an unreachable server says to check the
/// connection.
pub fn payment_problem(err: &str) -> String {
    if err.starts_with("Couldn't reach") || err.starts_with("Couldn't start curl") {
        return "Couldn't reach Bank Sync. Check your internet connection and try again.".into();
    }
    const FOR_PEOPLE: [&str; 5] = ["EMAIL_REQUIRED", "NO_SUBSCRIPTION", "BILLING_OFF", "CHECKEN_KEY_REQUIRED", "ACCOUNT_CONFLICT"];
    for code in FOR_PEOPLE {
        if let Some(msg) = err.strip_suffix(&format!(" ({code})")) {
            return msg.to_string();
        }
    }
    PAYMENTS_DOWN.into()
}

/// A Stripe Checkout page for subscribing (None: already subscribed).
pub fn checkout_url(ep: &Endpoint) -> Result<Option<String>, String> {
    let v = request(ep, "POST", "/api/billing/checkout", Some(&json!({}))).map_err(|e| payment_problem(&e))?;
    if v.get("already_active").and_then(Value::as_bool) == Some(true) {
        return Ok(None);
    }
    v.get("url").and_then(Value::as_str).filter(|u| u.starts_with("https://")).map(|u| Some(u.to_string())).ok_or_else(|| PAYMENTS_DOWN.into())
}

/// Stripe's customer portal (change the card, invoices, cancel).
pub fn portal_url(ep: &Endpoint) -> Result<String, String> {
    let v = request(ep, "POST", "/api/billing/portal", Some(&json!({}))).map_err(|e| payment_problem(&e))?;
    v.get("url").and_then(Value::as_str).filter(|u| u.starts_with("https://")).map(str::to_string).ok_or_else(|| PAYMENTS_DOWN.into())
}

/// Opens a web page in the person's browser (payments happen there, with Stripe).
pub fn open_in_browser(url: &str) -> Result<(), String> {
    if practicing() {
        return Ok(());
    }
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Not a web address.".into());
    }
    let r = if cfg!(target_os = "macos") {
        std::process::Command::new("/usr/bin/open").arg(url).spawn()
    } else if cfg!(windows) {
        std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
    r.map(|_| ()).map_err(|e| format!("Couldn't open the browser ({e}). The page is {url}"))
}

/// A link token for Plaid Link, from the server.
pub fn create_link_token(server: &Endpoint) -> Result<String, String> {
    let v = request(server, "POST", "/api/create_link_token", Some(&json!({})))?;
    v.get("link_token").and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("The server didn't return a link token: {v}"))
}

/// Has the server swap Link's public token for an access token, which it
/// keeps; Checken gets the connection's item id.
pub fn exchange(server: &Endpoint, public_token: &str) -> Result<String, String> {
    let v = request(server, "POST", "/api/set_access_token", Some(&json!({ "public_token": public_token })))?;
    v.get("item_id").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).ok_or_else(|| "The server didn't return the connection's id.".into())
}

/// One bank connection the server holds for this account.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerItem {
    pub id: String,
    pub bank: String,
    /// Another computer on this account updated it lately.
    pub elsewhere: bool,
    /// It was made in the other Plaid environment ("production" while the
    /// server uses sandbox, say): it can't be used or removed from here.
    pub other_environment: Option<String>,
}

/// The server's bank connections for this account, with how each is used.
pub fn server_items_detailed(server: &Endpoint) -> Result<Vec<ServerItem>, String> {
    let v = request(server, "GET", "/api/items", None)?;
    let list = v.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    Ok(list
        .iter()
        .filter_map(|i| {
            Some(ServerItem {
                id: i.get("item_id").and_then(Value::as_str)?.to_string(),
                bank: i.get("institution_name").and_then(Value::as_str).unwrap_or_default().to_string(),
                elsewhere: i.get("used_elsewhere").and_then(Value::as_bool).unwrap_or(false),
                other_environment: i.get("other_environment").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
            })
        })
        .collect())
}

/// A server message without its trailing error code ("… (SIGNIN_CODE_INVALID)").
pub fn strip_code(err: &str) -> String {
    match err.rfind(" (") {
        Some(i) if err.ends_with(')') && err[i + 2..err.len() - 1].chars().all(|c| c.is_ascii_uppercase() || c == '_') => err[..i].to_string(),
        _ => err.to_string(),
    }
}

/// Emails a 6-digit sign-in code to `email` (valid 10 minutes).
pub fn signin_start(server: &Endpoint, email: &str) -> Result<(), String> {
    request(server, "POST", "/api/account/start", Some(&json!({ "email": email.trim() }))).map(|_| ())
}

/// Signs in with the emailed code. Some(key): this computer's new key to that
/// account (it already existed, say on another computer); None: this
/// Checken's own key now belongs to the email.
pub fn signin_verify(server: &Endpoint, email: &str, code: &str) -> Result<Option<String>, String> {
    let v = request(server, "POST", "/api/account/verify", Some(&json!({ "email": email.trim(), "code": code.trim() })))?;
    Ok(v.get("key").and_then(Value::as_str).filter(|k| !k.is_empty()).map(str::to_string))
}

/// Signs this computer out of Bank Sync: its key stops working. The account,
/// its subscription and its banks stay, for its other computers.
pub fn sign_out(server: &Endpoint) -> Result<(), String> {
    request(server, "POST", "/api/account/signout", Some(&json!({}))).map(|_| ())
}

/// Disconnects a bank at Plaid; the server forgets its key.
pub fn remove_item(server: &Endpoint, item_id: &str) -> Result<(), String> {
    if practicing() {
        return Ok(());
    }
    request(server, "DELETE", &format!("/api/items/{item_id}"), None).map(|_| ())
}

fn parse_accounts(v: &Value) -> Vec<BankAccount> {
    let list = v.get("accounts").and_then(Value::as_array).cloned().unwrap_or_default();
    let s = |a: &Value, k: &str| a.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    list.iter()
        .map(|a| BankAccount {
            account_id: s(a, "account_id"),
            name: s(a, "name"),
            official_name: s(a, "official_name"),
            mask: s(a, "mask"),
            kind: s(a, "type"),
            subtype: s(a, "subtype"),
            current: a.get("balances").and_then(|b| b.get("current")).and_then(Value::as_f64),
        })
        .collect()
}

/// The Checken account that already tracks bank account `b` of `institution`
/// (being connected as `item_id`), if any, besides ones in `used`:
/// - one at the same bank with the same last four digits (from an earlier
///   connection, a bank file, or digits in its name), even one an earlier
///   connection of the same bank feeds (connecting the bank twice), which
///   then moves to this connection;
/// - else an unlinked one with the same name (or the same bank's account with
///   the same name), unless its last four digits differ.
pub fn already_tracked(ledger: &crate::model::Ledger, item_id: &str, institution: &str, b: &BankAccount, used: &[u32]) -> Option<u32> {
    use crate::model::{Account, same_bank};
    // Open, not taken by another of this bank's accounts, and not fed by
    // another bank account on this connection.
    let open = |a: &Account| !a.closed && !used.contains(&a.id) && !ledger.plaid.links.get(&a.id).is_some_and(|l| l.item_id == item_id);
    let unlinked = |a: &Account| !ledger.plaid.links.contains_key(&a.id);
    // The same bank, known on both sides.
    let known_same_bank = |inst: &str| !inst.is_empty() && !institution.is_empty() && same_bank(inst, institution);
    let by_digits = ledger.accounts.iter().find(|a| {
        let (inst, mask) = ledger.bank_identity(a);
        open(a)
            && !b.mask.is_empty()
            && mask == b.mask
            && if unlinked(a) { same_bank(&inst, institution) && (known_same_bank(&inst) || a.kind == b.checken_kind()) } else { known_same_bank(&inst) }
    });
    let by_name = || {
        ledger.accounts.iter().find(|a| {
            let (inst, mask) = ledger.bank_identity(a);
            let named = a.name.eq_ignore_ascii_case(&b.name) || (!b.official_name.is_empty() && a.name.eq_ignore_ascii_case(&b.official_name));
            let other_account = !mask.is_empty() && !b.mask.is_empty() && mask != b.mask;
            open(a) && named && !other_account && (unlinked(a) || known_same_bank(&inst))
        })
    };
    by_digits.or_else(by_name).map(|a| a.id)
}

/// One account at the bank, as Plaid describes it.
#[derive(Clone, Debug, Default)]
pub struct BankAccount {
    pub account_id: String,
    pub name: String,
    pub official_name: String,
    pub mask: String,
    pub kind: String,
    pub subtype: String,
    /// The bank's current balance (for cards and loans, what's owed).
    pub current: Option<f64>,
}

impl BankAccount {
    pub fn label(&self) -> String {
        if self.mask.is_empty() { self.name.clone() } else { format!("{} ••{}", self.name, self.mask) }
    }

    /// The Checken kind for this Plaid type and subtype.
    pub fn checken_kind(&self) -> AccountKind {
        match (self.kind.as_str(), self.subtype.as_str()) {
            ("credit", _) => AccountKind::CreditCard,
            ("loan", _) => AccountKind::Loan,
            ("investment", _) | ("brokerage", _) => AccountKind::Investment,
            ("depository", "savings" | "money market" | "cd" | "hsa") => AccountKind::Savings,
            ("depository", _) => AccountKind::Checking,
            _ => AccountKind::Checking,
        }
    }

    /// The balance as Checken counts it: money owed is negative.
    pub fn signed_balance(&self) -> Option<f64> {
        let c = self.current?;
        Some(if matches!(self.kind.as_str(), "credit" | "loan") { -c } else { c })
    }
}

/// The accounts of a connection and the bank's name, from the server.
pub fn accounts(server: &Endpoint, item_id: &str) -> Result<(Vec<BankAccount>, String), String> {
    let v = request(server, "GET", &format!("/api/items/{item_id}/accounts"), None)?;
    let name = v.get("institution_name").and_then(Value::as_str).unwrap_or_default().to_string();
    Ok((parse_accounts(&v), name))
}

/// One downloaded transaction, in Checken's terms.
#[derive(Clone, Debug, Default)]
pub struct BankTxn {
    pub id: String,
    pub account_id: String,
    pub date: Option<NaiveDate>,
    pub payee: String,
    /// Checken's sign: money in is positive.
    pub amount: f64,
    pub pending: bool,
    pub category: String,
    pub number: String,
}

/// What one `/transactions/sync` run brought.
#[derive(Clone, Debug, Default)]
pub struct SyncResult {
    pub added: Vec<BankTxn>,
    pub modified: Vec<BankTxn>,
    pub removed: Vec<String>,
    pub cursor: String,
    pub balances: Vec<BankAccount>,
}

fn title_case(s: &str) -> String {
    s.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let w = w.to_lowercase();
            if w == "and" {
                return "&".to_string();
            }
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Plaid's category as a Checken category: "FOOD_AND_DRINK" /
/// "FOOD_AND_DRINK_GROCERIES" → "Food & Drink:Groceries". Money moving between
/// the person's accounts becomes "Transfer" (left out of spending and income).
pub fn plaid_category(primary: &str, detailed: &str) -> String {
    if primary.is_empty() {
        return String::new();
    }
    if matches!(primary, "TRANSFER_IN" | "TRANSFER_OUT" | "LOAN_PAYMENTS") {
        return "Transfer".into();
    }
    let top = title_case(primary);
    let sub = detailed.strip_prefix(primary).map(|s| s.trim_start_matches('_')).unwrap_or(detailed);
    if sub.is_empty() || sub.eq_ignore_ascii_case("other") { top } else { format!("{top}:{}", title_case(sub)) }
}

fn parse_txn(t: &Value) -> BankTxn {
    let s = |k: &str| t.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    let pfc = t.get("personal_finance_category");
    let primary = pfc.and_then(|p| p.get("primary")).and_then(Value::as_str).unwrap_or_default();
    let detailed = pfc.and_then(|p| p.get("detailed")).and_then(Value::as_str).unwrap_or_default();
    let payee = t.get("merchant_name").and_then(Value::as_str).filter(|m| !m.is_empty()).map(str::to_string).unwrap_or_else(|| s("name"));
    BankTxn {
        id: s("transaction_id"),
        account_id: s("account_id"),
        date: NaiveDate::parse_from_str(&s("date"), "%Y-%m-%d").ok(),
        payee,
        // Plaid: positive = money out of the account. Checken: money out is negative.
        amount: -(t.get("amount").and_then(Value::as_f64).unwrap_or(0.0) * 100.0).round() / 100.0,
        pending: t.get("pending").and_then(Value::as_bool).unwrap_or(false),
        category: plaid_category(primary, detailed),
        number: s("check_number"),
    }
}

/// Everything new for a connection since `cursor` (the server pages through
/// Plaid's `/transactions/sync` and waits for a new connection's history),
/// with current balances.
pub fn sync(server: &Endpoint, item_id: &str, cursor: &str) -> Result<SyncResult, String> {
    let v = request(server, "POST", &format!("/api/items/{item_id}/transactions/sync"), Some(&json!({ "cursor": cursor })))?;
    let list = |k: &str| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    Ok(SyncResult {
        added: list("added").iter().map(parse_txn).collect(),
        modified: list("modified").iter().map(parse_txn).collect(),
        removed: list("removed").iter().filter_map(|r| r.get("transaction_id").and_then(Value::as_str).map(str::to_string)).collect(),
        cursor: v.get("next_cursor").and_then(Value::as_str).unwrap_or(cursor).to_string(),
        balances: parse_accounts(&v),
    })
}

// ----------------------------------------------------------- applying ----

/// What a sync changed in the ledger.
#[derive(Debug, Default, Clone)]
pub struct Applied {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub matched: usize,
    pub pending_skipped: usize,
}

/// Puts a sync's results into the ledger: new posted transactions are added
/// to the linked accounts (unless the same one is already there, from an
/// import or typed in: same account, date and amount, then it's just matched),
/// changed ones are updated and removed ones deleted. Pending transactions
/// wait until they post. A payee seen before keeps its category, as Quicken
/// remembers payees; otherwise Plaid's category is used.
pub fn apply(ledger: &mut Ledger, item_id: &str, res: &SyncResult) -> Applied {
    let mut out = Applied::default();
    let account_for: BTreeMap<String, u32> =
        ledger.plaid.links.iter().filter(|(_, l)| l.item_id == item_id).map(|(a, l)| (l.account_id.clone(), *a)).collect();

    // Removed: delete what came from them.
    for rid in &res.removed {
        if let Some(tid) = ledger.plaid.txns.remove(rid) {
            if ledger.plaid.created.remove(&tid) {
                let before = ledger.transactions.len();
                ledger.transactions.retain(|t| t.id != tid);
                out.removed += before - ledger.transactions.len();
            }
        }
    }
    // Modified: update date, payee and amount (the category the person chose stays).
    for m in &res.modified {
        let Some(&tid) = ledger.plaid.txns.get(&m.id) else { continue };
        if let Some(t) = ledger.transactions.iter_mut().find(|t| t.id == tid) {
            if let Some(d) = m.date {
                t.date = d;
            }
            if t.splits.is_empty() {
                t.amount = m.amount;
            }
            out.updated += 1;
        }
    }
    // What's already in each linked account, by date and amount, to match rather than duplicate.
    let cents = |v: f64| (v * 100.0).round() as i64;
    let mut have: std::collections::HashMap<(u32, NaiveDate, i64), Vec<u64>> = std::collections::HashMap::new();
    let from_plaid: std::collections::HashSet<u64> = ledger.plaid.txns.values().copied().collect();
    for t in &ledger.transactions {
        if from_plaid.contains(&t.id) {
            continue;
        }
        have.entry((t.account, t.date, cents(t.amount))).or_default().push(t.id);
        if let Some(x) = t.transfer {
            have.entry((x, t.date, cents(-t.amount))).or_default().push(t.id);
        }
    }
    // Payees the person has categorised before (their own entries and imports,
    // not earlier downloads), newest first, with which way the money went.
    let mut remembered: std::collections::HashMap<String, (NaiveDate, u64, String, bool)> = std::collections::HashMap::new();
    for t in &ledger.transactions {
        if ledger.plaid.created.contains(&t.id) || t.transfer.is_some() || !t.splits.is_empty() || t.category.is_empty() || t.payee.is_empty() {
            continue;
        }
        let key = t.payee.to_lowercase();
        let newer = remembered.get(&key).is_none_or(|(d, id, _, _)| (t.date, t.id) > (*d, *id));
        if newer {
            remembered.insert(key, (t.date, t.id, t.category.clone(), t.amount >= 0.0));
        }
    }
    let mut new_cats: Vec<String> = Vec::new();
    for a in &res.added {
        if ledger.plaid.txns.contains_key(&a.id) {
            continue;
        }
        if a.pending {
            out.pending_skipped += 1;
            continue;
        }
        let (Some(&account), Some(date)) = (account_for.get(&a.account_id), a.date) else { continue };
        // Already there (imported from Quicken, or typed in)? Then just remember the match.
        if let Some(ids) = have.get_mut(&(account, date, cents(a.amount))) {
            if let Some(tid) = ids.pop() {
                ledger.plaid.txns.insert(a.id.clone(), tid);
                out.matched += 1;
                continue;
            }
        }
        // A remembered payee keeps its category when the money goes the same way
        // (a refund from a shop isn't spending); otherwise Plaid's category.
        let category = remembered
            .get(&a.payee.to_lowercase())
            .filter(|(_, _, _, inflow)| *inflow == (a.amount >= 0.0))
            .map(|(_, _, c, _)| c.clone())
            .unwrap_or_else(|| a.category.clone());
        if !category.is_empty() && ledger.category_kind(&category).is_none() && !new_cats.contains(&category) {
            new_cats.push(category.clone());
        }
        let id = ledger.new_id();
        ledger.transactions.push(Transaction {
            id,
            account,
            date,
            number: a.number.clone(),
            payee: a.payee.clone(),
            category,
            memo: String::new(),
            amount: a.amount,
            cleared: Cleared::Cleared,
            transfer: None,
            splits: Vec::new(),
        });
        ledger.plaid.txns.insert(a.id.clone(), id);
        ledger.plaid.created.insert(id);
        out.added += 1;
    }
    for name in new_cats {
        // Plaid's income categories start with "Income"; everything else is spending.
        let kind = if cat_top(&name).eq_ignore_ascii_case("income") { CatKind::Income } else { CatKind::Expense };
        ledger.categories.push(Category { name, kind });
    }
    ledger.normalize_categories();
    if let Some(item) = ledger.plaid.items.iter_mut().find(|i| i.item_id == item_id) {
        item.cursor = res.cursor.clone();
        item.last_sync = Some(chrono::Local::now().format("%Y-%m-%d %H:%M").to_string());
        item.last_error = None;
    }
    out
}

// --------------------------------------------------------- Plaid Link ----

/// What the Link page reported back.
#[derive(Debug, Clone)]
pub enum LinkOutcome {
    Connected { public_token: String, institution: String },
    Cancelled(String),
}

/// Serves a one-page Plaid Link on this computer only (127.0.0.1), has
/// `open` show it (Checken's own Link window), and waits up to 20 minutes for
/// the person to finish, or until `cancel` is set (they closed the window).
pub fn run_link(link_token: &str, open: &dyn Fn(&str), cancel: &std::sync::atomic::AtomicBool) -> Result<LinkOutcome, String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    // Tell the Link window when Plaid is in sandbox mode (its token says so),
    // so the window makes room for Plaid's sandbox banner.
    let sandbox = link_token.starts_with("link-sandbox-");
    let url = format!("http://127.0.0.1:{port}/{}", if sandbox { "?env=sandbox" } else { "" });
    open(&url);
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let page = LINK_PAGE.replace("__LINK_TOKEN__", &link_token.replace('"', ""));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20 * 60);
    loop {
        if std::time::Instant::now() > deadline {
            return Ok(LinkOutcome::Cancelled("The bank connection timed out.".into()));
        }
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(LinkOutcome::Cancelled("The bank connection window was closed.".into()));
        }
        let (mut stream, _) = match listener.accept() {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(150));
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
        let (method, path, body) = read_request(&mut stream);
        let path = path.split('?').next().unwrap_or_default().to_string();
        let reply = |stream: &mut std::net::TcpStream, ctype: &str, text: &str| {
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{text}", text.len());
        };
        match (method.as_str(), path.as_str()) {
            ("GET", "/") => reply(&mut stream, "text/html; charset=utf-8", &page),
            ("POST", "/done") => {
                reply(&mut stream, "application/json", "{}");
                let v: Value = serde_json::from_str(&body).unwrap_or_default();
                let public_token = v.get("public_token").and_then(Value::as_str).unwrap_or_default().to_string();
                let institution = v
                    .get("metadata")
                    .and_then(|m| m.get("institution"))
                    .and_then(|i| i.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if public_token.is_empty() {
                    return Ok(LinkOutcome::Cancelled("Plaid didn't hand back a connection.".into()));
                }
                return Ok(LinkOutcome::Connected { public_token, institution });
            }
            ("POST", "/exit") => {
                reply(&mut stream, "application/json", "{}");
                let v: Value = serde_json::from_str(&body).unwrap_or_default();
                let why = v
                    .get("err")
                    .and_then(|e| e.get("display_message").and_then(Value::as_str).or_else(|| e.get("error_message").and_then(Value::as_str)))
                    .unwrap_or("The bank connection was closed before it finished.")
                    .to_string();
                return Ok(LinkOutcome::Cancelled(why));
            }
            _ => {
                let _ = write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
        }
    }
}

fn read_request(stream: &mut std::net::TcpStream) -> (String, String, String) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut header_end = None;
    let mut content_len = 0usize;
    while let Ok(n) = stream.read(&mut chunk) {
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if header_end.is_none() {
            if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(p + 4);
                let head = String::from_utf8_lossy(&buf[..p]).to_lowercase();
                content_len = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0)))
                    .unwrap_or(0);
            }
        }
        if let Some(h) = header_end {
            if buf.len() >= h + content_len {
                break;
            }
        }
        if buf.len() > 1_000_000 {
            break;
        }
    }
    let h = header_end.unwrap_or(buf.len());
    let head = String::from_utf8_lossy(&buf[..h]).to_string();
    let mut first = head.lines().next().unwrap_or_default().split_whitespace();
    let method = first.next().unwrap_or_default().to_string();
    let path = first.next().unwrap_or_default().to_string();
    let body = String::from_utf8_lossy(&buf[h.min(buf.len())..]).to_string();
    (method, path, body)
}

const LINK_PAGE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Checken – Connect a bank</title>
<style>
body{font:16px -apple-system,BlinkMacSystemFont,sans-serif;color:#1d1d1f;background:#fff;display:flex;align-items:center;justify-content:center;height:100vh;margin:0}
.card{background:#fff;border-radius:12px;padding:32px 40px;box-shadow:0 8px 28px rgba(0,0,0,.12);max-width:460px;text-align:center}
h1{font-size:22px;margin:0 0 10px} p{color:#707074;margin:8px 0} button{margin-top:14px;background:#2b62c4;color:#fff;border:0;border-radius:6px;padding:9px 18px;font-size:15px}
</style></head>
<body><div class="card"><h1>Connect a bank to Checken</h1><p id="msg">Opening Plaid…</p><button id="again" style="display:none">Open Plaid again</button></div>
<script src="https://cdn.plaid.com/link/v2/stable/link-initialize.js"></script>
<script>
const msg = document.getElementById('msg'), again = document.getElementById('again');
const done = (text) => { msg.textContent = text; again.style.display = 'none'; };
const handler = Plaid.create({
  token: "__LINK_TOKEN__",
  onSuccess: (public_token, metadata) => {
    fetch('/done', {method: 'POST', body: JSON.stringify({public_token, metadata})})
      .then(() => done('Connected. Reading your accounts…'))
      .catch(() => done('Connected, but Checken stopped listening. Try again from Checken.'));
  },
  onExit: (err, metadata) => {
    msg.textContent = err ? (err.display_message || err.error_message || 'Plaid closed.') : 'Plaid was closed.';
    again.style.display = 'inline-block';
    again.onclick = () => { again.style.display = 'none'; handler.open(); };
    const cancel = document.createElement('button');
    cancel.textContent = 'Cancel'; cancel.style.marginLeft = '10px'; cancel.style.background = '#999';
    cancel.onclick = () => fetch('/exit', {method: 'POST', body: JSON.stringify({err, metadata})}).then(() => done('Cancelled.'));
    if (!document.getElementById('cancelbtn')) { cancel.id = 'cancelbtn'; again.after(cancel); }
  },
});
handler.open();
</script></body></html>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connecting_a_bank_again_finds_the_accounts_it_already_feeds() {
        use crate::model::{Account, AccountKind, Ledger};
        let d = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let acct = |id, name: &str, inst: &str, mask: &str| Account {
            id,
            name: name.into(),
            kind: AccountKind::Checking,
            opening_balance: 0.0,
            opening_date: d,
            closed: false,
            institution: inst.into(),
            mask: mask.into(),
        };
        let mut l = Ledger::default();
        // Fed by an earlier connection of the same bank, under another name.
        l.accounts.push(acct(1, "Household", "", ""));
        l.plaid.items.push(PlaidItem { item_id: "old".into(), institution: "Chase".into(), ..Default::default() });
        l.plaid.links.insert(1, PlaidLink { item_id: "old".into(), account_id: "x".into(), name: "Main Checking".into(), mask: "1111".into() });
        // From a bank file of the same bank.
        l.accounts.push(acct(2, "Business", "JPMorgan Chase Bank, N.A.", "2222"));
        // Same name but another account (other digits).
        l.accounts.push(acct(3, "Savings", "Chase", "9999"));
        // Another bank's account with the same digits, fed by its own connection.
        l.accounts.push(acct(4, "Other", "", ""));
        l.plaid.items.push(PlaidItem { item_id: "wf".into(), institution: "Wells Fargo".into(), ..Default::default() });
        l.plaid.links.insert(4, PlaidLink { item_id: "wf".into(), account_id: "y".into(), name: "Checking".into(), mask: "3333".into() });
        let bank = |name: &str, mask: &str| BankAccount { account_id: format!("new-{mask}"), name: name.into(), mask: mask.into(), kind: "depository".into(), subtype: "checking".into(), ..Default::default() };
        let found = |b: &BankAccount| already_tracked(&l, "new", "Chase", b, &[]);
        assert_eq!(found(&bank("Main Checking", "1111")), Some(1));
        assert_eq!(found(&bank("Pop Design Checking", "2222")), Some(2));
        assert_eq!(found(&bank("Savings", "4444")), None);
        assert_eq!(found(&bank("Checking", "3333")), None);
        assert_eq!(already_tracked(&l, "new", "Chase", &bank("Main Checking", "1111"), &[1]), None);
        assert!(crate::model::same_bank("Chase", "JPMorgan Chase Bank, N.A."));
        assert!(!crate::model::same_bank("Chase", "Wells Fargo"));
        assert_eq!(acct(9, "Visa (...4004)", "", "").mask_in_name().as_deref(), Some("4004"));
        assert_eq!(acct(9, "Checking ••1840", "", "").mask_in_name().as_deref(), Some("1840"));
        assert_eq!(acct(9, "Checking 2026", "", "").mask_in_name(), None);
    }

    #[test]
    fn payment_problems_never_show_stripe_internals() {
        let stripe = answer(502, json!({"error_message": "Stripe: Invalid line_items[0]: the product tax code is missing.", "error_code": "STRIPE_ERROR"})).unwrap_err();
        assert_eq!(payment_problem(&stripe), PAYMENTS_DOWN);
        assert_eq!(payment_problem("The Plaid server answered 500: \"oops\""), PAYMENTS_DOWN);
        let sign_in = answer(403, json!({"error_message": "Sign in with your email before subscribing.", "error_code": "EMAIL_REQUIRED"})).unwrap_err();
        assert_eq!(payment_problem(&sign_in), "Sign in with your email before subscribing.");
        assert!(payment_problem("Couldn't reach the Plaid server (timeout). Is it running?").starts_with("Couldn't reach Bank Sync"));
    }

    #[test]
    fn switching_to_the_test_server_and_back_keeps_everything() {
        let mut p = PlaidData { subscriber_key: "prod-key".into(), ..Default::default() };
        p.items.push(PlaidItem { item_id: "real-bank".into(), ..Default::default() });
        p.links.insert(7, PlaidLink { item_id: "real-bank".into(), ..Default::default() });
        assert!(p.switch_server(TEST_SERVER));
        assert_eq!(p.server(), TEST_SERVER);
        assert!(p.subscriber_key.is_empty() && p.items.is_empty() && p.links.is_empty());
        p.subscriber_key = "test-key".into();
        p.items.push(PlaidItem { item_id: "sandbox-bank".into(), ..Default::default() });
        assert!(p.switch_server(""));
        assert_eq!((p.server().as_str(), p.server_url.as_str(), p.subscriber_key.as_str()), (DEFAULT_SERVER, "", "prod-key"));
        assert_eq!(p.items[0].item_id, "real-bank");
        assert!(p.links.contains_key(&7));
        assert!(p.switch_server("https://test.api.checken.org/"));
        assert_eq!((p.subscriber_key.as_str(), p.items[0].item_id.as_str()), ("test-key", "sandbox-bank"));
        assert!(!p.switch_server(TEST_SERVER));
    }

    #[test]
    fn curl_config_values_are_escaped() {
        assert_eq!(curl_quote(r#"{"a":"b\c"}"#), r#""{\"a\":\"b\\c\"}""#);
        assert_eq!(curl_quote("x\ny"), "\"x\\ny\"");
    }

    /// Against a real server with billing on (CHECKEN_TEST_SERVER=http://127.0.0.1:8123):
    /// registers, sees no subscription, and is refused bank work with 402.
    #[test]
    #[ignore]
    fn billing_against_a_test_server() {
        let url = std::env::var("CHECKEN_TEST_SERVER").expect("CHECKEN_TEST_SERVER");
        let mut ep = Endpoint { url, key: String::new() };
        let (access, key) = check_access(&mut ep).unwrap();
        assert!(key.is_some() && !ep.key.is_empty());
        let Access::NeedsSubscription(b) = access else { panic!("expected a subscription to be needed") };
        assert_eq!(b.price_text(), "$2.00/month");
        let err = create_link_token(&ep).unwrap_err();
        assert!(err.contains("SUBSCRIPTION_REQUIRED"), "{err}");
        // A key the server doesn't know: Checken registers again.
        ep.key = "forgotten".into();
        let (_, again) = check_access(&mut ep).unwrap();
        assert!(again.is_some());
        // Signing in by email (CHECKEN_TEST_SERVER_LOG: the server's log, where a
        // server without an email sender prints the code): this copy links
        // the email; a second copy signing in with it gets the same account.
        if let Ok(log) = std::env::var("CHECKEN_TEST_SERVER_LOG") {
            let code_for = |email: &str| {
                std::thread::sleep(std::time::Duration::from_millis(400));
                let text = std::fs::read_to_string(&log).unwrap();
                let line = text.lines().rev().find(|l| l.contains(&format!("code for {email}:"))).unwrap().to_string();
                line.split(": ").nth(1).unwrap()[..6].to_string()
            };
            let email = format!("t{}@example.com", std::process::id());
            signin_start(&ep, &email).unwrap();
            assert_eq!(signin_verify(&ep, &email, &code_for(&email)).unwrap(), None, "this copy keeps its key");
            assert_eq!(billing_status(&ep).unwrap().unwrap().email.as_deref(), Some(email.as_str()));
            let mut other = Endpoint { url: ep.url.clone(), key: String::new() };
            check_access(&mut other).unwrap();
            std::thread::sleep(std::time::Duration::from_secs(31)); // codes are at most one per 30 s
            signin_start(&other, &email).unwrap();
            let new_key = signin_verify(&other, &email, &code_for(&email)).unwrap().expect("a key to the existing account");
            other.key = new_key;
            assert_eq!(billing_status(&other).unwrap().unwrap().email.as_deref(), Some(email.as_str()));
            assert!(signin_verify(&other, &email, "000000").unwrap_err().contains("SIGNIN_CODE_INVALID"));
            sign_out(&other).unwrap();
            assert!(billing_status(&other).unwrap_err().contains("CHECKEN_KEY_UNKNOWN"));
        }
        // Bodies with quotes and backslashes reach the server intact.
        let err = exchange(&ep, "a\"b\\c").unwrap_err();
        assert!(err.contains("SUBSCRIPTION_REQUIRED"), "{err}");
    }

    #[test]
    fn server_problems_are_explained() {
        let ep = Endpoint { url: "https://bank.example".into(), key: String::new() };
        let e = explain(&ep, "invalid client_id or secret provided (INVALID_API_KEYS)");
        assert!(e.starts_with("The bank server at https://bank.example reported a problem") && e.contains("sandbox or production"), "{e}");
        assert!(explain(&ep, "Couldn't reach the Plaid server (refused). Is it running?").starts_with("Couldn't reach the bank server"));
    }

    #[test]
    fn billing_lines_read_plainly() {
        let mut b = Billing { enabled: true, amount_cents: 200, currency: "usd".into(), interval: "month".into(), status: "none".into(), ..Default::default() };
        assert_eq!(b.price_text(), "$2.00/month");
        assert_eq!(b.summary(), "Not subscribed. Bank Sync is $2.00/month.");
        b.active = true;
        b.status = "active".into();
        assert_eq!(b.summary(), "Active, $2.00/month.");
        b.enabled = false;
        assert!(b.summary().starts_with("Free"));
    }

    #[test]
    fn plaid_categories_become_checken_subcategories() {
        assert_eq!(plaid_category("FOOD_AND_DRINK", "FOOD_AND_DRINK_GROCERIES"), "Food & Drink:Groceries");
        assert_eq!(plaid_category("TRANSFER_OUT", "TRANSFER_OUT_ACCOUNT_TRANSFER"), "Transfer");
        assert_eq!(plaid_category("INCOME", "INCOME_WAGES"), "Income:Wages");
        assert_eq!(plaid_category("", ""), "");
    }

    #[test]
    fn sync_adds_matches_updates_and_removes() {
        let mut l = Ledger::default();
        let d = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
        l.accounts.push(Account { id: 1, name: "Main".into(), kind: AccountKind::Checking, opening_balance: 0.0, opening_date: d, closed: false, institution: String::new(), mask: String::new() });
        l.plaid.items.push(PlaidItem { item_id: "item".into(), institution: "Bank".into(), ..Default::default() });
        l.plaid.links.insert(1, PlaidLink { item_id: "item".into(), account_id: "acc".into(), ..Default::default() });
        // Already imported from Quicken: matched, not duplicated.
        l.transactions.push(Transaction {
            id: 50, account: 1, date: d, number: String::new(), payee: "Coffee".into(), category: "Dining".into(),
            memo: String::new(), amount: -4.5, cleared: Cleared::Cleared, transfer: None, splits: Vec::new(),
        });
        l.next_id = 50;
        let t = |id: &str, amt: f64, pending: bool| BankTxn {
            id: id.into(), account_id: "acc".into(), date: Some(d), payee: "Shop".into(), amount: amt, pending, category: "Shops:Groceries".into(), number: String::new(),
        };
        let res = SyncResult {
            added: vec![t("a1", -4.5, false), t("a2", -20.0, false), t("a3", -7.0, true)],
            cursor: "c1".into(),
            ..Default::default()
        };
        let out = apply(&mut l, "item", &res);
        assert_eq!((out.added, out.matched, out.pending_skipped), (1, 1, 1));
        assert_eq!(l.transactions.len(), 2);
        assert_eq!(l.plaid.item("item").unwrap().cursor, "c1");
        assert!(l.category_kind("Shops").is_some() && l.category_kind("Shops:Groceries").is_some());
        // A payee the person categorised before keeps that category; a payee
        // only seen in downloads (or money going the other way) gets Plaid's.
        l.transactions.push(Transaction {
            id: 60, account: 1, date: d, number: String::new(), payee: "Corner Shop".into(), category: "Groceries".into(),
            memo: String::new(), amount: -12.0, cleared: Cleared::Cleared, transfer: None, splits: Vec::new(),
        });
        l.categories.push(Category { name: "Groceries".into(), kind: CatKind::Expense });
        let mk = |id: &str, payee: &str, amt: f64, cat: &str| BankTxn {
            id: id.into(), account_id: "acc".into(), date: Some(d), payee: payee.into(), amount: amt, pending: false, category: cat.into(), number: String::new(),
        };
        let res_p = SyncResult {
            added: vec![mk("p1", "Corner Shop", -9.0, "Shops"), mk("p2", "Corner Shop", 5.0, "Income:Refunds"), mk("p3", "Store", 900.0, "Income:Wages"), mk("p4", "Store", -30.0, "Shops")],
            cursor: "c1b".into(),
            ..Default::default()
        };
        apply(&mut l, "item", &res_p);
        let cat_of = |l: &Ledger, amt: f64| l.transactions.iter().find(|t| t.amount == amt).map(|t| t.category.clone()).unwrap();
        assert_eq!(cat_of(&l, -9.0), "Groceries");
        assert_eq!(cat_of(&l, 5.0), "Income:Refunds");
        assert_eq!(cat_of(&l, -30.0), "Shops");
        // The same sync again adds nothing.
        let again = apply(&mut l, "item", &res);
        assert_eq!(again.added, 0);
        // Modified and removed.
        let res2 = SyncResult { modified: vec![t("a2", -25.0, false)], removed: vec!["a1".into()], cursor: "c2".into(), ..Default::default() };
        let out2 = apply(&mut l, "item", &res2);
        assert_eq!((out2.updated, out2.removed), (1, 0));
        assert!(l.transactions.iter().any(|t| t.amount == -25.0));
        assert!(l.transactions.iter().any(|t| t.id == 50), "a matched line of the person's own is only unlinked");
        assert!(!l.plaid.txns.contains_key("a1"));
        // A line Plaid created goes when the bank removes it.
        let out3 = apply(&mut l, "item", &SyncResult { removed: vec!["a2".into()], cursor: "c3".into(), ..Default::default() });
        assert_eq!(out3.removed, 1);
        assert!(!l.transactions.iter().any(|t| t.amount == -25.0));
    }
}

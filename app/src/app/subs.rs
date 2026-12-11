//! The register's Subscriptions tab: recurring subscription charges (video
//! and music streaming, news, satellite radio, AI, cloud storage...) grouped
//! by service, totalled for a year and ranked by cost.

use super::*;
use chrono::{Datelike, Months};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// The column the services are ranked by.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SubsSort {
    Name,
    Total,
    Estimate,
}

/// The tab's own settings while Checken runs.
pub struct SubsState {
    /// The year shown; None is this year.
    pub year: Option<i32>,
    /// The column and whether it runs highest (or Z) first.
    pub sort: (SubsSort, bool),
    /// The service whose transactions show under the list.
    pub picked: Option<String>,
    /// A service being renamed, and the name typed so far.
    pub renaming: Option<(String, String)>,
    /// The picked service's transactions: column (0 Date, 1 Description, 2 Account,
    /// 3 Category, 4 Amount) and whether it runs newest / largest / Z first.
    pub line_sort: (usize, bool),
    /// The payees not counted: column (0 Payee, 1 Billed, 2 the year's total) and direction.
    pub payee_sort: (usize, bool),
    /// Scroll the picked service's panel into view (it was picked lower down).
    pub reveal: bool,
    /// For checks: open the picked service's newest transaction at start.
    pub open_first: bool,
    /// For checks: show the picked service in the Transactions tab at start.
    pub show_first: bool,
    /// How many of the other payees are listed (more on request: thousands
    /// of payees would make every frame slow).
    pub others_shown: usize,
    /// The services worked out last, kept until the transactions, accounts
    /// shown, the person's corrections, the year or the day change: (what they
    /// were worked out from, the services).
    cache: Option<(u64, Rc<Vec<Service>>)>,
    /// The years the accounts shown have transactions in, kept the same way.
    years_cache: Option<(u64, Rc<Vec<i32>>)>,
}

/// How many other payees are listed to start, and how many more each click shows.
const OTHERS_PAGE: usize = 100;

impl Default for SubsState {
    fn default() -> Self {
        SubsState {
            year: None,
            sort: (SubsSort::Total, true),
            picked: None,
            renaming: None,
            line_sort: (0, true),
            payee_sort: (2, true),
            reveal: false,
            open_first: false,
            show_first: false,
            others_shown: OTHERS_PAGE,
            cache: None,
            years_cache: None,
        }
    }
}

impl SubsState {
    /// For checks: CHECKEN_SUBS_YEAR=<YYYY>, CHECKEN_SUBS_SORT=<name|total|estimate>[-up|-down],
    /// CHECKEN_SUBS_PICK=<service name>.
    pub fn from_env() -> SubsState {
        let mut s = SubsState::default();
        s.year = std::env::var("CHECKEN_SUBS_YEAR").ok().and_then(|v| v.parse().ok());
        if let Ok(v) = std::env::var("CHECKEN_SUBS_SORT") {
            let (col, dir) = v.split_once('-').map_or((v.as_str(), None), |(a, b)| (a, Some(b)));
            let col = match col {
                "name" => SubsSort::Name,
                "estimate" => SubsSort::Estimate,
                _ => SubsSort::Total,
            };
            s.sort = (col, dir.map_or(col != SubsSort::Name, |d| d == "down"));
        }
        s.picked = std::env::var("CHECKEN_SUBS_PICK").ok().map(|v| squash(&v));
        // CHECKEN_SUBS_LINE_SORT / CHECKEN_SUBS_PAYEE_SORT=<column number>[-up|-down];
        // CHECKEN_SUBS_OPEN=1 opens the picked service's newest transaction.
        let col_sort = |name: &str| {
            std::env::var(name).ok().and_then(|v| {
                let (c, d) = v.split_once('-').map_or((v.as_str(), None), |(a, b)| (a, Some(b)));
                c.parse::<usize>().ok().map(|c| (c, d != Some("up")))
            })
        };
        if let Some(x) = col_sort("CHECKEN_SUBS_LINE_SORT") {
            s.line_sort = x;
        }
        if let Some(x) = col_sort("CHECKEN_SUBS_PAYEE_SORT") {
            s.payee_sort = x;
        }
        s.open_first = std::env::var("CHECKEN_SUBS_OPEN").as_deref() == Ok("1");
        // CHECKEN_SUBS_SHOW=1 shows the picked service's transactions in the Transactions tab.
        s.show_first = std::env::var("CHECKEN_SUBS_SHOW").as_deref() == Ok("1");
        s
    }
}

/// Services known by name, matched anywhere in a merchant description
/// (letters and digits only, lower case), most specific first.
const KNOWN: &[(&[&str], &str)] = &[
    (&["netflix"], "Netflix"),
    (&["spotify"], "Spotify"),
    (&["hulu"], "Hulu"),
    (&["disneyplus", "disney"], "Disney+"),
    (&["hbomax", "hbo", "maxcom"], "Max"),
    (&["paramount"], "Paramount+"),
    (&["peacock"], "Peacock"),
    (&["youtube"], "YouTube"),
    (&["primevideo", "amazonprime", "amznprime", "primemembership"], "Amazon Prime"),
    (&["audible"], "Audible"),
    (&["kindleunlimited"], "Kindle Unlimited"),
    (&["applemusic"], "Apple Music"),
    (&["appletv"], "Apple TV+"),
    (&["icloud"], "iCloud+"),
    (&["applecombill", "itunes"], "Apple Services"),
    (&["pandora"], "Pandora"),
    (&["tidal"], "Tidal"),
    (&["siriusxm", "sirius"], "SiriusXM"),
    (&["nytimes", "newyorktimes"], "New York Times"),
    (&["wsj", "wallstreetjournal", "dowjones"], "Wall Street Journal"),
    (&["washingtonpost", "washpost"], "Washington Post"),
    (&["substack"], "Substack"),
    (&["patreon"], "Patreon"),
    (&["openai", "chatgpt"], "ChatGPT"),
    (&["anthropic", "claudeai"], "Claude"),
    (&["perplexity"], "Perplexity"),
    (&["midjourney"], "Midjourney"),
    (&["githubcopilot"], "GitHub Copilot"),
    (&["backblaze"], "Backblaze"),
    (&["dropbox"], "Dropbox"),
    (&["idrive"], "IDrive"),
    (&["carbonite"], "Carbonite"),
    (&["googleone", "googlestorage"], "Google One"),
    (&["microsoft365", "office365", "msft365"], "Microsoft 365"),
    (&["onedrive"], "OneDrive"),
    (&["adobe"], "Adobe"),
    (&["crunchyroll"], "Crunchyroll"),
    (&["espnplus"], "ESPN+"),
    (&["slingtv"], "Sling TV"),
    (&["fubo"], "Fubo"),
    (&["xboxgamepass", "gamepass"], "Xbox Game Pass"),
    (&["playstationplus", "psplus"], "PlayStation Plus"),
    (&["duolingo"], "Duolingo"),
    (&["headspace"], "Headspace"),
    (&["1password", "onepassword"], "1Password"),
    (&["nordvpn"], "NordVPN"),
    (&["expressvpn"], "ExpressVPN"),
];

/// Words in merchant descriptions that don't tell services apart.
const NOISE: &[&str] = &[
    "com", "www", "inc", "llc", "ltd", "co", "corp", "the", "sub", "subs", "subscription", "subscriptions", "digital", "online", "payment", "pmt",
    "recurring", "monthly", "annual", "yearly", "bill", "billing", "membership", "member", "renewal", "autopay", "us", "usa", "net", "org", "paypal",
    "sq", "tst", "pos", "ach", "debit", "purchase", "checkcard", "card", "visa", "premium", "plan",
];

/// Categories that are bills, not subscriptions (matched in lower case).
const BILL_WORDS: &[&str] = &[
    "rent", "mortgage", "utilit", "insur", "loan", "phone", "wireless", "mobile", "internet", "tax", "salary", "payroll", "interest", "transfer",
    "child", "tuition", "grocer", "dining", "restaurant", "gas", "fuel", "auto", "health", "medical", "pharm",
];

/// Categories subscriptions are kept in (matched in lower case).
const SUBS_WORDS: &[&str] = &[
    "subscri", "stream", "entertain", "software", "news", "music", "media", "cloud", "member", "digital", "app", "video", "tv", "magazine", "book",
    "game",
];

/// Lower-case letters and digits only.
pub fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

/// A merchant description's service: a known service's key and name, or
/// its words without the ones that don't tell services apart.
fn auto_service(payee: &str) -> (String, Option<&'static str>) {
    let sq = squash(payee);
    // Long names anywhere ("NETFLIX.COM"); short ones only at the start of a
    // word, so "hbo" isn't found in "neighborhood".
    let tokens: Vec<String> = payee.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.to_ascii_lowercase()).collect();
    let has = |w: &str| if w.len() >= 6 { sq.contains(w) } else { tokens.iter().any(|t| t.starts_with(w)) };
    for (words, name) in KNOWN {
        if words.iter().any(|w| has(w)) {
            return (squash(name), Some(name));
        }
    }
    let words: Vec<String> = payee
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(|w| w.to_ascii_lowercase())
        .filter(|w| !w.is_empty() && !NOISE.contains(&w.as_str()) && !w.chars().all(|c| c.is_ascii_digit()))
        .collect();
    let key: String = words.concat().chars().filter(|c| c.is_ascii_alphabetic()).collect();
    (if key.is_empty() { sq } else { key }, None)
}

/// How often a service bills, from the days between its charges.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cadence {
    Once,
    Weekly,
    Monthly,
    Quarterly,
    TwiceYearly,
    Yearly,
    Every(i64),
}

impl Cadence {
    fn of(days: Option<i64>) -> Cadence {
        match days {
            None => Cadence::Once,
            Some(d) if (5..=9).contains(&d) => Cadence::Weekly,
            Some(d) if (25..=35).contains(&d) => Cadence::Monthly,
            Some(d) if (80..=100).contains(&d) => Cadence::Quarterly,
            Some(d) if (170..=200).contains(&d) => Cadence::TwiceYearly,
            Some(d) if (340..=390).contains(&d) => Cadence::Yearly,
            Some(d) => Cadence::Every(d.max(1)),
        }
    }

    pub fn label(self) -> String {
        match self {
            Cadence::Once => "Once so far".into(),
            Cadence::Weekly => "Weekly".into(),
            Cadence::Monthly => "Monthly".into(),
            Cadence::Quarterly => "Quarterly".into(),
            Cadence::TwiceYearly => "Twice a year".into(),
            Cadence::Yearly => "Yearly".into(),
            Cadence::Every(d) => format!("About every {d} days"),
        }
    }

    /// The next billing date after `d`, at this interval.
    fn after(self, d: NaiveDate) -> NaiveDate {
        match self {
            Cadence::Weekly => d + chrono::Days::new(7),
            Cadence::Monthly => d + Months::new(1),
            Cadence::Quarterly => d + Months::new(3),
            Cadence::TwiceYearly => d + Months::new(6),
            Cadence::Yearly | Cadence::Once => d + Months::new(12),
            Cadence::Every(n) => d + chrono::Days::new(n as u64),
        }
    }

    fn days(self) -> i64 {
        match self {
            Cadence::Weekly => 7,
            Cadence::Monthly => 30,
            Cadence::Quarterly => 91,
            Cadence::TwiceYearly => 182,
            Cadence::Yearly | Cadence::Once => 365,
            Cadence::Every(n) => n,
        }
    }
}

/// One service: its charges in the chosen accounts (all years) and what
/// they come to in the chosen year.
pub struct Service {
    pub key: String,
    pub name: String,
    /// (transaction index, account, signed amount), oldest first.
    pub lines: Vec<(usize, u32, f64)>,
    /// Merchant descriptions billed under it: squashed -> (as written, how many).
    pub variants: BTreeMap<String, (String, usize)>,
    pub found: bool,
    pub counted: bool,
    pub cadence: Cadence,
    pub last: Option<(NaiveDate, f64)>,
    /// Charges net of refunds in the year (to today for this year), as a positive cost.
    pub total: f64,
    pub charges: usize,
    pub refunds: usize,
    /// This year only: the charges still to come at the last amount, and the estimate.
    pub to_come: Vec<NaiveDate>,
    pub estimate: Option<f64>,
}

/// The year shown, its first day and its last day counted (today for this year).
pub fn year_span(year: i32) -> (NaiveDate, NaiveDate, bool) {
    let t = today();
    let first = NaiveDate::from_ymd_opt(year, 1, 1).unwrap();
    let last = NaiveDate::from_ymd_opt(year, 12, 31).unwrap();
    if year == t.year() { (first, t, true) } else { (first, last, false) }
}

impl App {
    /// The services in the register's chosen accounts for `year`, counted
    /// or not. Transfers between accounts are left out.
    pub(super) fn subscription_services(&self, year: i32) -> Vec<Service> {
        let prefs = &self.ledger.subscriptions;
        let (from, to, this_year) = year_span(year);
        let mut by_key: BTreeMap<String, Service> = BTreeMap::new();
        let mut known_name: BTreeMap<String, &'static str> = BTreeMap::new();
        let mut cats: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
        let rows = self.all_rows();
        let txns = &self.ledger.transactions;
        // Which service each description belongs to before the person's moves:
        // a key that starts another long enough one takes it in ("dailyledger" and "dailyledgernews").
        // Each description is worked out once, however many transactions share it.
        let mut auto: BTreeMap<String, String> = BTreeMap::new();
        let mut seen: HashMap<&str, ()> = HashMap::new();
        for r in &rows {
            let t = &txns[r.txn];
            if t.transfer.is_some() || t.parts().iter().all(|(c, _)| is_transfer_category(c)) {
                continue;
            }
            if seen.insert(t.payee.as_str(), ()).is_some() {
                continue;
            }
            let (k, n) = auto_service(&t.payee);
            if let Some(n) = n {
                known_name.insert(k.clone(), n);
            }
            auto.insert(squash(&t.payee), k);
        }
        let keys: BTreeSet<&str> = auto.values().map(String::as_str).collect();
        // The shortest other key (6 letters or more) a key starts with, found by
        // looking its own beginnings up rather than comparing with every key.
        let mut shorter: HashMap<&str, &str> = HashMap::new();
        for k in &keys {
            if let Some(len) = (6..k.len()).find(|&n| k.is_char_boundary(n) && keys.contains(&k[..n])) {
                shorter.insert(k, &k[..len]);
            }
        }
        for r in &rows {
            let t = &txns[r.txn];
            let sq = squash(&t.payee);
            let Some(k) = auto.get(&sq) else { continue };
            let k = prefs.moves.get(&sq).cloned().unwrap_or_else(|| shorter.get(k.as_str()).map_or_else(|| k.clone(), |s| s.to_string()));
            let s = by_key.entry(k.clone()).or_insert_with(|| Service {
                key: k.clone(),
                name: String::new(),
                lines: Vec::new(),
                variants: BTreeMap::new(),
                found: false,
                counted: false,
                cadence: Cadence::Once,
                last: None,
                total: 0.0,
                charges: 0,
                refunds: 0,
                to_come: Vec::new(),
                estimate: None,
            });
            s.lines.push((r.txn, r.account, r.amount));
            let v = s.variants.entry(sq).or_insert_with(|| (t.payee.clone(), 0));
            v.0 = t.payee.clone();
            v.1 += 1;
            let cat = if t.splits.is_empty() { t.category.clone() } else { t.splits.first().map(|p| p.category.clone()).unwrap_or_default() };
            *cats.entry(k).or_default().entry(cat_top(&cat).to_lowercase()).or_insert(0) += 1;
        }
        let t0 = today();
        let mut out: Vec<Service> = by_key.into_values().collect();
        for s in &mut out {
            s.lines.sort_by_key(|l| (txns[l.0].date, txns[l.0].id));
            // Its name: the one the person gave, a known service's, or its most used description.
            let known = known_name.get(&s.key).copied();
            s.name = prefs
                .names
                .get(&s.key)
                .cloned()
                .or(known.map(String::from))
                .or_else(|| s.variants.values().max_by_key(|v| v.1).map(|v| v.0.clone()))
                .unwrap_or_else(|| s.key.clone());
            let charges: Vec<(NaiveDate, f64)> = s.lines.iter().filter(|l| l.2 < 0.0).map(|l| (txns[l.0].date, -l.2)).collect();
            let mut days: Vec<NaiveDate> = charges.iter().map(|c| c.0).collect();
            days.dedup();
            let mut gaps: Vec<i64> = days.windows(2).map(|w| (w[1] - w[0]).num_days()).collect();
            gaps.sort();
            s.cadence = Cadence::of(gaps.get(gaps.len() / 2).copied());
            s.last = charges.last().copied();
            let months: BTreeSet<(i32, u32)> = days.iter().map(|d| (d.year(), d.month())).collect();
            // Subscriptions bill the same amount again and again: the share of
            // charges at the most common amount (to the cent).
            let mut same: BTreeMap<i64, usize> = BTreeMap::new();
            for c in &charges {
                *same.entry((c.1 * 100.0).round() as i64).or_insert(0) += 1;
            }
            let top = same.values().copied().max().unwrap_or(0);
            let repeats = |share: f64| top >= 2 && top as f64 >= share * charges.len() as f64;
            let net: f64 = s.lines.iter().map(|l| l.2).sum();
            let cat = cats.get(&s.key).and_then(|c| c.iter().max_by_key(|x| x.1)).map(|x| x.0.clone()).unwrap_or_default();
            let bill = BILL_WORDS.iter().any(|w| cat.contains(w));
            let subs_cat = SUBS_WORDS.iter().any(|w| cat.contains(w));
            let regular = matches!(s.cadence, Cadence::Weekly | Cadence::Monthly | Cadence::Quarterly | Cadence::TwiceYearly | Cadence::Yearly);
            s.found = net < 0.0
                && (known.is_some() || (!bill && subs_cat && months.len() >= 2 && repeats(0.5)) || (!bill && months.len() >= 3 && repeats(0.75) && regular));
            s.counted = (s.found || prefs.include.contains(&s.key)) && !prefs.exclude.contains(&s.key);
            for l in &s.lines {
                let d = txns[l.0].date;
                if d >= from && d <= to {
                    s.total -= l.2;
                    if l.2 < 0.0 {
                        s.charges += 1;
                    } else if l.2 > 0.0 {
                        s.refunds += 1;
                    }
                }
            }
            // This year: what's still to come at the last amount and the usual interval,
            // unless it seems to have stopped (no charge for two intervals).
            if this_year {
                if let Some((d, amt)) = s.last {
                    let stopped = (t0 - d).num_days() > 2 * s.cadence.days() + 7;
                    if !stopped {
                        let end = NaiveDate::from_ymd_opt(year, 12, 31).unwrap();
                        let mut next = s.cadence.after(d);
                        while next <= end {
                            if next > t0 {
                                s.to_come.push(next);
                            }
                            next = s.cadence.after(next);
                        }
                    }
                    s.estimate = Some(s.total + amt * s.to_come.len() as f64);
                } else {
                    s.estimate = Some(s.total);
                }
            }
        }
        out
    }

    /// The years the chosen accounts have transactions in, newest first,
    /// always with this year.
    fn subscription_years(&mut self) -> Rc<Vec<i32>> {
        let fp = self.subs_fingerprint();
        if let Some((k, ys)) = &self.subs.years_cache
            && *k == fp
        {
            return ys.clone();
        }
        let mut ys: BTreeSet<i32> = self.all_rows().iter().map(|r| self.ledger.transactions[r.txn].date.year()).collect();
        ys.insert(today().year());
        let ys = Rc::new(ys.into_iter().rev().collect::<Vec<i32>>());
        self.subs.years_cache = Some((fp, ys.clone()));
        ys
    }

    /// What the Subscriptions tab is worked out from, as one number: the
    /// transactions, the accounts shown, the person's corrections and today.
    /// Working it out reads each transaction once, far quicker than finding
    /// the services again.
    fn subs_fingerprint(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        today().hash(&mut h);
        self.acct_filter.hash(&mut h);
        format!("{:?}", self.scope).hash(&mut h);
        for a in &self.ledger.accounts {
            (a.id, a.closed, self.in_scope(a)).hash(&mut h);
        }
        let p = &self.ledger.subscriptions;
        (&p.include, &p.exclude, &p.names, &p.moves).hash(&mut h);
        self.ledger.transactions.len().hash(&mut h);
        for t in &self.ledger.transactions {
            (t.id, t.account, t.date, &t.payee, &t.category, t.amount.to_bits(), t.transfer).hash(&mut h);
            for sp in &t.splits {
                (&sp.category, sp.amount.to_bits()).hash(&mut h);
            }
        }
        h.finish()
    }

    /// The services for `year`, worked out again only when something they
    /// come from has changed.
    fn subscription_services_cached(&mut self, year: i32) -> Rc<Vec<Service>> {
        let fp = {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (self.subs_fingerprint(), year).hash(&mut h);
            h.finish()
        };
        if let Some((k, all)) = &self.subs.cache
            && *k == fp
        {
            return all.clone();
        }
        let all = Rc::new(self.subscription_services(year));
        self.subs.cache = Some((fp, all.clone()));
        all
    }

    /// The filter row's controls on the Subscriptions tab: the year, then the accounts.
    pub(super) fn subscription_filters(&mut self, ui: &mut egui::Ui) {
        let year = self.subs.year.unwrap_or(today().year());
        let years = self.subscription_years();
        let label = |y: i32| if y == today().year() { format!("{y} (this year)") } else { y.to_string() };
        egui::ComboBox::from_id_salt("subs_year").width(150.0).selected_text(label(year)).show_ui(ui, |ui| {
            for &y in years.iter() {
                if ui.selectable_label(y == year, label(y)).clicked() {
                    self.subs.year = (y != today().year()).then_some(y);
                }
            }
        });
        self.account_picker(ui, 220.0);
    }

    /// The Subscriptions tab under the filter band.
    pub(super) fn subscriptions_tab(&mut self, ui: &mut egui::Ui) {
        let year = self.subs.year.unwrap_or(today().year());
        let (from, to, this_year) = year_span(year);
        let all = self.subscription_services_cached(year);
        // A pick given by name (the CHECKEN_SUBS_PICK check hook) finds its service.
        if let Some(p) = self.subs.picked.clone()
            && !all.iter().any(|s| s.key == p)
            && let Some(s) = all.iter().find(|s| squash(&s.name) == p || s.variants.contains_key(&p))
        {
            self.subs.picked = Some(s.key.clone());
        }
        let needle = self.search.trim().to_lowercase();
        let mut shown: Vec<&Service> = all
            .iter()
            .filter(|s| s.counted && (s.total.abs() > 0.004 || s.estimate.is_some_and(|e| e.abs() > 0.004)))
            .filter(|s| needle.is_empty() || s.name.to_lowercase().contains(&needle) || s.variants.values().any(|v| v.0.to_lowercase().contains(&needle)))
            .collect();
        let (col, desc) = self.subs.sort;
        shown.sort_by(|a, b| {
            let o = match col {
                SubsSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SubsSort::Total => a.total.total_cmp(&b.total).then_with(|| b.name.cmp(&a.name)),
                SubsSort::Estimate => a.estimate.unwrap_or(a.total).total_cmp(&b.estimate.unwrap_or(b.total)),
            };
            if desc { o.reverse() } else { o }
        });
        let total: f64 = shown.iter().map(|s| s.total).sum();
        let est: f64 = shown.iter().map(|s| s.estimate.unwrap_or(s.total)).sum();
        let so_far = if this_year { format!("{year} so far") } else { format!("{year} total") };
        let mut act: Option<SubsAct> = None;
        if std::mem::take(&mut self.subs.open_first)
            && let Some(s) = self.subs.picked.as_ref().and_then(|k| all.iter().find(|s| &s.key == k))
            && let Some(l) = s.lines.last()
        {
            act = Some(SubsAct::OpenTxn(l.1, self.ledger.transactions[l.0].id));
        }
        if std::mem::take(&mut self.subs.show_first)
            && let Some(k) = self.subs.picked.clone()
        {
            act = Some(SubsAct::ShowInRegister(k));
        }

        egui::ScrollArea::vertical().id_salt("subs_scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(6.0);
            let what = if this_year {
                format!(
                    "Year to date: {} – {}. Est. {year} adds each service's charges still to come this year, at its latest amount and usual interval.",
                    fmt_date(from),
                    fmt_date(to)
                )
            } else {
                format!("Every charge from {} to {}, less refunds and credits.", fmt_date(from), fmt_date(to))
            };
            ui.label(RichText::new(what).size(13.0).color(MUTED));
            ui.add_space(6.0);

            // The list: one line a service, ranked by the column picked.
            let w = ui.available_width();
            let cols = SubsCols::new(w, this_year);
            let (head, _) = ui.allocate_exact_size(egui::vec2(w, 26.0), Sense::hover());
            for (c, label, right, x) in cols.headings(&so_far, year) {
                let p = ui.painter();
                let sorted = c.filter(|c| *c == col);
                let color = if sorted.is_some() { ACCENT } else { MUTED };
                let font = FontId::proportional(12.0);
                let pos = egui::pos2(head.left() + x, head.center().y);
                let r = p.text(pos, if right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER }, label.to_uppercase(), font, color);
                if let Some(c) = c {
                    if sorted.is_some() {
                        let cx = if right { r.left() - 9.0 } else { r.right() + 9.0 };
                        super::home::chevron(p, egui::pos2(cx, head.center().y), desc, ACCENT);
                    }
                    let resp = ui.interact(r.expand2(egui::vec2(14.0, 4.0)), ui.scope_id().with(("subs_head", label.clone())), Sense::click());
                    let tip = if sorted.is_some() { "Click to reverse the order".to_string() } else { format!("Rank by {}", label.to_lowercase()) };
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                        self.subs.sort = if col == c { (c, !desc) } else { (c, c != SubsSort::Name) };
                    }
                }
            }
            ui.painter().hline(head.x_range(), head.bottom(), Stroke::new(1.0, LINE));
            if shown.is_empty() {
                ui.add_space(10.0);
                let msg = if needle.is_empty() {
                    format!("No subscriptions found in {year} for these accounts. Add one from the payees below.")
                } else {
                    "No service matches the search.".to_string()
                };
                ui.label(RichText::new(msg).color(MUTED));
            }
            for (i, s) in shown.iter().enumerate() {
                let picked = self.subs.picked.as_deref() == Some(s.key.as_str());
                let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 34.0), Sense::click());
                let p = ui.painter();
                let bg = if picked {
                    Color32::from_rgb(0xe3, 0xed, 0xfb)
                } else if resp.hovered() {
                    Color32::from_rgb(0xf0, 0xf5, 0xfc)
                } else if i % 2 == 1 {
                    Color32::from_gray(248)
                } else {
                    Color32::WHITE
                };
                p.rect_filled(r, 0.0, bg);
                cols.row(p, r, s, picked);
                let resp = resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Click to show its transactions below; double-click to see them in the Transactions tab (right-click for more)");
                resp.context_menu(|ui| service_menu(ui, s, &all, &mut act));
                if resp.double_clicked() {
                    act = Some(SubsAct::ShowInRegister(s.key.clone()));
                } else if resp.clicked() {
                    act = Some(SubsAct::Pick(if picked { None } else { Some(s.key.clone()) }));
                }
            }
            // The total, which is the services above added up.
            let (r, _) = ui.allocate_exact_size(egui::vec2(w, 36.0), Sense::hover());
            let p = ui.painter();
            p.hline(r.x_range(), r.top(), Stroke::new(1.0, Color32::from_gray(200)));
            let n = shown.len();
            p.text(egui::pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, format!("Total ({n} service{})", if n == 1 { "" } else { "s" }), semibold_font(14.5), NAVY);
            p.text(egui::pos2(r.left() + cols.total, r.center().y), Align2::RIGHT_CENTER, money(total), semibold_font(14.5), NAVY);
            if this_year {
                p.text(egui::pos2(r.left() + cols.est, r.center().y), Align2::RIGHT_CENTER, money(est), semibold_font(14.5), Color32::from_gray(90));
            }

            // The picked service's transactions in this year and these accounts.
            if let Some(s) = self.subs.picked.as_ref().and_then(|k| all.iter().find(|s| &s.key == k)) {
                ui.add_space(14.0);
                let mut renaming = self.subs.renaming.take();
                let r = ui.scope(|ui| self.service_panel(ui, s, &all, year, &mut act, &mut renaming)).response.rect;
                self.subs.renaming = renaming;
                if std::mem::take(&mut self.subs.reveal) {
                    ui.scroll_to_rect(r, Some(Align::TOP));
                }
            }

            // Payees that aren't counted: left out by hand, then everything else spent on this year.
            ui.add_space(14.0);
            let left_out: Vec<&Service> = all.iter().filter(|s| self.ledger.subscriptions.exclude.contains(&s.key)).collect();
            let mut others: Vec<&Service> = all
                .iter()
                .filter(|s| !s.counted && !self.ledger.subscriptions.exclude.contains(&s.key) && s.total > 0.004)
                .collect();
            let (pc, pd) = self.subs.payee_sort;
            let order = |a: &&Service, b: &&Service| {
                let o = match pc {
                    0 => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    1 => a.cadence.days().cmp(&b.cadence.days()),
                    _ => a.total.total_cmp(&b.total),
                };
                if pd { o.reverse() } else { o }
            };
            others.sort_by(order);
            let mut left_out = left_out;
            left_out.sort_by(order);
            let picked = self.subs.picked.clone();
            if !left_out.is_empty() {
                egui::CollapsingHeader::new(RichText::new(format!("Left out by you ({})", left_out.len())).strong()).id_salt("subs_left_out").default_open(true).show(ui, |ui| {
                    payee_lines(ui, "subs_left_grid", &left_out, year, "Count this service again", (pc, pd), picked.as_deref(), &mut act);
                });
            }
            egui::CollapsingHeader::new(RichText::new(format!("Add a subscription from your other payees in {year} ({})", others.len())).strong())
                .id_salt("subs_others")
                .default_open(std::env::var("CHECKEN_SUBS_OTHERS").is_ok())
                .show(ui, |ui| {
                    ui.label(RichText::new("Anything Checken didn't recognise as a subscription. Count one to add it to the list.").size(12.5).color(MUTED));
                    // The first ones only: listing thousands of payees would slow every frame.
                    let n = others.len().min(self.subs.others_shown);
                    payee_lines(ui, "subs_other_grid", &others[..n], year, "Add this payee to the subscriptions", (pc, pd), picked.as_deref(), &mut act);
                    if n < others.len() {
                        ui.add_space(6.0);
                        let more = OTHERS_PAGE.min(others.len() - n);
                        let text = format!("Showing {n} of {}. Show {more} more", others.len());
                        if ui.button(text).on_hover_text("Search above to find a payee quickly").clicked() {
                            self.subs.others_shown += OTHERS_PAGE;
                        }
                    }
                });
            ui.add_space(20.0);
        });
        if let Some(a) = act {
            self.subs_act(a);
        }
    }

    /// The panel listing one service's transactions, with its corrections.
    fn service_panel(&self, ui: &mut egui::Ui, s: &Service, all: &[Service], year: i32, act: &mut Option<SubsAct>, renaming: &mut Option<(String, String)>) {
        let (from, to, this_year) = year_span(year);
        let txns = &self.ledger.transactions;
        let mut lines: Vec<&(usize, u32, f64)> = s.lines.iter().rev().filter(|l| txns[l.0].date >= from && txns[l.0].date <= to).collect();
        let cat_of = |t: &Transaction| if !t.splits.is_empty() { "Split".to_string() } else if t.category.is_empty() { "Uncategorized".into() } else { t.category.clone() };
        // Sorted by the heading picked; newest first to start, the order kept for ties.
        let (lc, ld) = self.subs.line_sort;
        lines.sort_by(|a, b| {
            let (ta, tb) = (&txns[a.0], &txns[b.0]);
            let o = match lc {
                1 => ta.payee.to_lowercase().cmp(&tb.payee.to_lowercase()),
                2 => self.ledger.account_name(a.1).to_lowercase().cmp(&self.ledger.account_name(b.1).to_lowercase()),
                3 => cat_of(ta).to_lowercase().cmp(&cat_of(tb).to_lowercase()),
                // The cost: charges largest first, refunds last.
                4 => (-a.2).total_cmp(&-b.2),
                _ => (ta.date, ta.id).cmp(&(tb.date, tb.id)),
            };
            if ld { o.reverse() } else { o }
        });
        let title = format!("{} · {}", s.name, if this_year { format!("{year} so far") } else { year.to_string() });
        panel(ui, &title, |ui| {
            ui.horizontal(|ui| {
                let mut parts = vec![format!("{} charge{}", s.charges, if s.charges == 1 { "" } else { "s" })];
                if s.refunds > 0 {
                    parts.push(format!("{} refund{} or credit{}", s.refunds, if s.refunds == 1 { "" } else { "s" }, if s.refunds == 1 { "" } else { "s" }));
                }
                parts.push(format!("net {}", money(s.total)));
                parts.push(s.cadence.label());
                ui.label(RichText::new(parts.join("  ·  ")).color(MUTED));
                right_or_after(ui, 500.0, |ui| {
                    if ui.button("Show in Transactions ›").on_hover_text("See these transactions in the Transactions tab").clicked() {
                        *act = Some(SubsAct::ShowInRegister(s.key.clone()));
                    }
                    if s.counted {
                        if ui.button("Don't count it").on_hover_text("Leave this service out of the summary").clicked() {
                            *act = Some(SubsAct::Exclude(s.key.clone()));
                        }
                    } else if ui.button("Count it").on_hover_text("Add it to the subscriptions").clicked() {
                        *act = Some(SubsAct::Include(s.key.clone()));
                    }
                    let others: Vec<&Service> = all.iter().filter(|o| o.counted && o.key != s.key).collect();
                    ui.add_enabled_ui(!others.is_empty(), |ui| {
                        ui.menu_button("Merge into ▾", |ui| {
                            ui.label(RichText::new("Bill these charges under:").size(12.5).color(MUTED));
                            for o in others {
                                if ui.button(&o.name).clicked() {
                                    *act = Some(SubsAct::Merge(s.key.clone(), o.key.clone()));
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .on_hover_text("These charges are the same service as another one");
                    });
                    if ui.button("Rename…").clicked() {
                        *act = Some(SubsAct::StartRename(s.key.clone(), s.name.clone()));
                    }
                });
            });
            // Renaming, in place.
            if let Some((k, text)) = renaming.as_mut().filter(|(k, _)| *k == s.key) {
                let k = k.clone();
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(240.0));
                    if ui.memory(|m| m.focused().is_none()) {
                        r.request_focus();
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button("Save").clicked() || enter {
                        *act = Some(SubsAct::Rename(k.clone(), text.trim().to_string()));
                    }
                    if ui.button("Cancel").clicked() {
                        *act = Some(SubsAct::CancelRename);
                    }
                });
            }
            if this_year {
                ui.label(RichText::new(estimate_note(s, year)).size(12.5).color(MUTED));
            }
            ui.add_space(6.0);
            if lines.is_empty() {
                ui.label(RichText::new(format!("No charges in {year} in these accounts.")).color(MUTED));
            } else {
                let hover_id = ui.make_persistent_id("subs_lines_hover");
                let hover: Option<usize> = ui.data(|d| d.get_temp(hover_id));
                let mut hover_now = None;
                egui::Grid::new("subs_lines").num_columns(5).spacing([28.0, 6.0]).striped(true).min_col_width(80.0).show(ui, |ui| {
                    for (c, h) in ["Date", "Description", "Account", "Category", "Amount"].into_iter().enumerate() {
                        if sort_heading(ui, h, c, (lc, ld)) {
                            *act = Some(SubsAct::LineSort(c));
                        }
                    }
                    ui.end_row();
                    for (i, (ti, acct, amt)) in lines.iter().enumerate() {
                        let t = &txns[*ti];
                        let lit = hover == Some(i);
                        let cells = [fmt_date(t.date), t.payee.clone(), self.ledger.account_name(*acct), cat_of(t)];
                        let mut clicked = false;
                        for (j, c) in cells.into_iter().enumerate() {
                            let mut text = RichText::new(c);
                            if lit && j == 1 {
                                text = text.color(ACCENT).underline();
                            }
                            let r = ui.add(egui::Label::new(text).selectable(false).sense(Sense::click()));
                            if r.hovered() {
                                hover_now = Some(i);
                            }
                            clicked |= r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open it in its account's register").clicked();
                        }
                        let text = RichText::new(signed_money(*amt));
                        let r = ui.add(egui::Label::new(if *amt < 0.0 { text.color(RED) } else { text.color(GREEN) }).selectable(false).sense(Sense::click()));
                        if r.hovered() {
                            hover_now = Some(i);
                        }
                        clicked |= r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                        if clicked {
                            *act = Some(SubsAct::OpenTxn(*acct, t.id));
                        }
                        ui.end_row();
                    }
                    ui.label(RichText::new("Total").strong());
                    ui.label("");
                    ui.label("");
                    ui.label("");
                    ui.label(RichText::new(signed_money(-s.total)).strong());
                    ui.end_row();
                });
                if hover_now != hover {
                    ui.data_mut(|d| match hover_now {
                        Some(i) => {
                            d.insert_temp(hover_id, i);
                        }
                        None => d.remove::<usize>(hover_id),
                    });
                    ui.ctx().request_repaint();
                }
                ui.label(RichText::new("Click a heading to sort; click a transaction to open it in its register.").size(12.0).color(MUTED));
            }
            // The descriptions billed under it: one can move out to a service of its own.
            if s.variants.len() > 1 {
                ui.add_space(8.0);
                ui.label(RichText::new("Billed as").strong().color(Color32::from_gray(70)));
                for (sq, (written, n)) in &s.variants {
                    ui.horizontal(|ui| {
                        ui.label(format!("{written}  ({n} transaction{})", if *n == 1 { "" } else { "s" }));
                        if ui.small_button("Move out").on_hover_text("This description is a different service").clicked() {
                            *act = Some(SubsAct::MoveOut(sq.clone()));
                        }
                    });
                }
            }
        });
    }

    fn subs_act(&mut self, a: SubsAct) {
        let prefs = &mut self.ledger.subscriptions;
        let before = prefs.clone();
        match a {
            SubsAct::Pick(k) => {
                self.subs.picked = k;
                self.subs.renaming = None;
            }
            SubsAct::Include(k) => {
                prefs.exclude.remove(&k);
                prefs.include.insert(k);
            }
            SubsAct::Exclude(k) => {
                prefs.include.remove(&k);
                prefs.exclude.insert(k.clone());
                if self.subs.picked.as_ref() == Some(&k) {
                    self.subs.picked = None;
                }
            }
            SubsAct::StartRename(k, name) => {
                self.subs.picked = Some(k.clone());
                self.subs.renaming = Some((k, name));
            }
            SubsAct::Rename(k, name) => {
                if name.is_empty() {
                    prefs.names.remove(&k);
                } else {
                    prefs.names.insert(k, name);
                }
                self.subs.renaming = None;
            }
            SubsAct::CancelRename => self.subs.renaming = None,
            SubsAct::Merge(from, into) => {
                let year = self.subs.year.unwrap_or(today().year());
                let variants: Vec<String> = self.subscription_services_cached(year).iter().find(|s| s.key == from).map(|s| s.variants.keys().cloned().collect()).unwrap_or_default();
                let prefs = &mut self.ledger.subscriptions;
                for v in variants {
                    prefs.moves.insert(v, into.clone());
                }
                // Anything moved earlier into the merged service goes along.
                for v in prefs.moves.values_mut() {
                    if *v == from {
                        *v = into.clone();
                    }
                }
                prefs.include.insert(into.clone());
                self.subs.picked = Some(into);
            }
            SubsAct::LineSort(c) => {
                let (lc, ld) = self.subs.line_sort;
                // Dates and amounts start newest / largest first, words A–Z.
                self.subs.line_sort = if lc == c { (c, !ld) } else { (c, c == 0 || c == 4) };
            }
            SubsAct::PayeeSort(c) => {
                let (pc, pd) = self.subs.payee_sort;
                self.subs.payee_sort = if pc == c { (c, !pd) } else { (c, c == 2) };
            }
            SubsAct::OpenTxn(account, id) => {
                let back = (self.acct_filter, self.scope);
                self.open_from_home(account, id);
                self.home.picked = None;
                self.back_subs = Some(back);
            }
            SubsAct::ShowInRegister(k) => {
                // The same accounts, the Transactions tab, the year shown here, and
                // only this service's charges and refunds.
                let year = self.subs.year.unwrap_or(today().year());
                let (from, to, _) = year_span(year);
                let found = self.subscription_services_cached(year).iter().find(|s| s.key == k).map(|s| (s.name.clone(), s.lines.iter().map(|l| self.ledger.transactions[l.0].id).collect::<BTreeSet<u64>>()));
                if let Some(f) = found {
                    self.svc_filter = Some(f);
                    self.subs.picked = Some(k);
                    self.reg_tab = super::register::RegTab::Transactions;
                    self.date_filter = super::register::DateFilter::Custom(from, to);
                    self.status_filter = super::register::StatusFilter::Any;
                    self.cat_filter = None;
                    self.search = String::new();
                    self.selected = None;
                    self.form = None;
                }
            }
            SubsAct::Reveal(k) => {
                let again = self.subs.picked.as_ref() == Some(&k);
                self.subs.picked = if again { None } else { Some(k) };
                self.subs.renaming = None;
                self.subs.reveal = !again;
            }
            SubsAct::MoveOut(sq) => {
                // Its own service, keyed by the description itself, counted.
                let key = format!("~{sq}");
                prefs.moves.insert(sq, key.clone());
                prefs.include.insert(key);
            }
        }
        if self.ledger.subscriptions != before {
            self.dirty = true;
        }
    }
}

/// What a click on the Subscriptions tab asks for.
enum SubsAct {
    Pick(Option<String>),
    Include(String),
    Exclude(String),
    StartRename(String, String),
    Rename(String, String),
    CancelRename,
    Merge(String, String),
    MoveOut(String),
    /// Sort the picked service's transactions by this column (again reverses).
    LineSort(usize),
    /// Sort the payees not counted by this column (again reverses).
    PayeeSort(usize),
    /// Open a transaction (account, id) in its register, with a way back.
    OpenTxn(u32, u64),
    /// Show a payee's transactions from the lists below (scrolled into view).
    Reveal(String),
    /// Show a service's transactions in the year shown on the Transactions tab.
    ShowInRegister(String),
}

/// A service's right-click menu.
fn service_menu(ui: &mut egui::Ui, s: &Service, all: &[Service], act: &mut Option<SubsAct>) {
    if ui.button("Show Transactions").clicked() {
        *act = Some(SubsAct::Pick(Some(s.key.clone())));
        ui.close();
    }
    if ui.button("Show in Transactions Tab").clicked() {
        *act = Some(SubsAct::ShowInRegister(s.key.clone()));
        ui.close();
    }
    if ui.button("Rename…").clicked() {
        *act = Some(SubsAct::StartRename(s.key.clone(), s.name.clone()));
        ui.close();
    }
    ui.menu_button("Merge Into", |ui| {
        for o in all.iter().filter(|o| o.counted && o.key != s.key) {
            if ui.button(&o.name).clicked() {
                *act = Some(SubsAct::Merge(s.key.clone(), o.key.clone()));
                ui.close();
            }
        }
    });
    ui.separator();
    if ui.button("Don't Count This Service").clicked() {
        *act = Some(SubsAct::Exclude(s.key.clone()));
        ui.close();
    }
}

/// A table heading that sorts: blue with an arrow when it's the column in
/// use. Returns whether it was clicked.
fn sort_heading(ui: &mut egui::Ui, label: &str, col: usize, sort: (usize, bool)) -> bool {
    let on = sort.0 == col;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let color = if on { ACCENT } else { Color32::from_gray(70) };
        let r = ui.add(egui::Label::new(RichText::new(label).strong().color(color)).selectable(false).sense(Sense::click()));
        if on {
            let (cr, _) = ui.allocate_exact_size(egui::vec2(10.0, 14.0), Sense::hover());
            super::home::chevron(ui.painter(), cr.center(), sort.1, ACCENT);
        }
        let tip = if on { format!("Sorted by {}. Click to reverse", label.to_lowercase()) } else { format!("Sort by {}", label.to_lowercase()) };
        r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
    })
    .inner
}

/// Payees that aren't counted, each with a button to count it. Headings
/// sort; a payee's name shows its transactions.
#[allow(clippy::too_many_arguments)]
fn payee_lines(ui: &mut egui::Ui, id: &str, list: &[&Service], year: i32, tip: &str, sort: (usize, bool), picked: Option<&str>, act: &mut Option<SubsAct>) {
    egui::Grid::new(id).num_columns(4).spacing([28.0, 6.0]).striped(true).min_col_width(60.0).show(ui, |ui| {
        for (c, h) in ["Payee", "Billed", &format!("{year}")].into_iter().enumerate() {
            if sort_heading(ui, h, c, sort) {
                *act = Some(SubsAct::PayeeSort(c));
            }
        }
        ui.label("");
        ui.end_row();
        for s in list {
            let on = picked == Some(s.key.as_str());
            let mut name = RichText::new(&s.name).color(ACCENT);
            if on {
                name = name.strong();
            }
            let r = ui.add(egui::Label::new(name).selectable(false).sense(Sense::click()));
            let hovered = r.hovered();
            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Show its transactions");
            if hovered {
                ui.painter().hline(r.rect.x_range(), r.rect.bottom() - 1.0, Stroke::new(1.0, ACCENT));
            }
            if r.clicked() {
                *act = Some(SubsAct::Reveal(s.key.clone()));
            }
            ui.label(RichText::new(s.cadence.label()).color(MUTED));
            ui.label(money(s.total));
            if ui.small_button("Count it").on_hover_text(tip).clicked() {
                *act = Some(SubsAct::Include(s.key.clone()));
            }
            ui.end_row();
        }
    });
}

/// How a service's estimate for this year was worked out, in words.
pub fn estimate_note(s: &Service, year: i32) -> String {
    let Some(est) = s.estimate else { return String::new() };
    match (s.last, s.to_come.len()) {
        (Some((_, amt)), n) if n > 0 => format!(
            "Est. {year}: {} so far + {n} more {} charge{} of {} (next about {}) = {}.",
            money(s.total),
            s.cadence.label().to_lowercase(),
            if n == 1 { "" } else { "s" },
            money(amt),
            fmt_date(s.to_come[0]),
            money(est)
        ),
        (Some((d, _)), _) if (today() - d).num_days() > 2 * s.cadence.days() + 7 => {
            format!("Est. {year}: {} — no charge since {}, so nothing more is expected.", money(est), fmt_date(d))
        }
        _ => format!("Est. {year}: {} — no more charges are due before the year ends.", money(est)),
    }
}

/// Where the list's columns sit.
struct SubsCols {
    billed: f32,
    charges: f32,
    last: f32,
    total: f32,
    est: f32,
    this_year: bool,
}

impl SubsCols {
    fn new(w: f32, this_year: bool) -> SubsCols {
        if this_year {
            SubsCols { billed: w * 0.30, charges: w * 0.50, last: w * 0.54, total: w * 0.82, est: w - 10.0, this_year }
        } else {
            SubsCols { billed: w * 0.34, charges: w * 0.58, last: w * 0.63, total: w - 10.0, est: w - 10.0, this_year }
        }
    }

    /// (column it sorts, heading, right-aligned, x).
    fn headings(&self, so_far: &str, year: i32) -> Vec<(Option<SubsSort>, String, bool, f32)> {
        let mut v = vec![
            (Some(SubsSort::Name), "Service".to_string(), false, 10.0),
            (None, "Billed".to_string(), false, self.billed),
            (None, "Charges".to_string(), true, self.charges),
            (None, "Latest charge".to_string(), false, self.last),
            (Some(SubsSort::Total), so_far.to_string(), true, self.total),
        ];
        if self.this_year {
            v.push((Some(SubsSort::Estimate), format!("Est. {year}"), true, self.est));
        }
        v
    }

    fn row(&self, p: &egui::Painter, r: egui::Rect, s: &Service, picked: bool) {
        let y = r.center().y;
        let ink = Color32::from_gray(30);
        let name_font = if picked { semibold_font(14.5) } else { FontId::proportional(14.5) };
        let room = self.billed - 24.0;
        let two = s.variants.len() > 1;
        super::home::truncated(p, egui::pos2(r.left() + 10.0, if two { y - 7.0 } else { y }), room, &s.name, name_font, if picked { ACCENT } else { ink }, false);
        if two {
            p.text(egui::pos2(r.left() + 10.0, y + 8.0), Align2::LEFT_CENTER, format!("{} descriptions", s.variants.len()), FontId::proportional(11.5), MUTED);
        }
        p.text(egui::pos2(r.left() + self.billed, y), Align2::LEFT_CENTER, s.cadence.label(), FontId::proportional(13.5), Color32::from_gray(70));
        // Refunds go on a small second line, so a long "Billed" never runs into them.
        let cy = if s.refunds > 0 { y - 7.0 } else { y };
        p.text(egui::pos2(r.left() + self.charges, cy), Align2::RIGHT_CENTER, s.charges.to_string(), FontId::proportional(13.5), Color32::from_gray(70));
        if s.refunds > 0 {
            let n = format!("+{} refund{}", s.refunds, if s.refunds == 1 { "" } else { "s" });
            p.text(egui::pos2(r.left() + self.charges, y + 8.0), Align2::RIGHT_CENTER, n, FontId::proportional(11.5), MUTED);
        }
        if let Some((d, amt)) = s.last {
            p.text(egui::pos2(r.left() + self.last, y), Align2::LEFT_CENTER, format!("{} on {}", money(amt), fmt_date(d)), FontId::proportional(13.5), Color32::from_gray(70));
        }
        p.text(egui::pos2(r.left() + self.total, y), Align2::RIGHT_CENTER, money(s.total), semibold_font(14.5), ink);
        if self.this_year {
            let e = s.estimate.unwrap_or(s.total);
            p.text(egui::pos2(r.left() + self.est, y), Align2::RIGHT_CENTER, money(e), FontId::proportional(14.0), Color32::from_gray(90));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions_of_one_service_share_a_key() {
        assert_eq!(auto_service("Daily Ledger Digital").0, auto_service("DAILYLEDGER.COM*SUB").0);
        assert_eq!(auto_service("NETFLIX.COM 866-579-7172").1, Some("Netflix"));
        assert_eq!(auto_service("Spotify USA").0, auto_service("SPOTIFY P1A2B3").0);
        assert_ne!(auto_service("TuneWave Music").0, auto_service("Streamly").0);
        // A short name only counts at the start of a word.
        assert_eq!(auto_service("Neighborhood Pharmacy").1, None);
        assert_eq!(auto_service("HBO Max").1, Some("Max"));
    }

    #[test]
    fn cadence_from_gaps() {
        assert_eq!(Cadence::of(Some(30)), Cadence::Monthly);
        assert_eq!(Cadence::of(Some(365)), Cadence::Yearly);
        assert_eq!(Cadence::of(None), Cadence::Once);
    }
}

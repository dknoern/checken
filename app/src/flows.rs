//! Transfer flow: how much money moved from one account to another over a
//! range of dates, for the Transfers tab's flow chart (see MECHANICS.md,
//! "Transfer flow").
//!
//! Where a transfer's two ends come from:
//! - A linked transfer (a transaction with `transfer` set) names both
//!   accounts: money leaves the account its amount is negative in.
//! - A transfer imported or downloaded from the bank often only has a
//!   transfer category ("Transfer", "Transfer:Credit Card Payment"...), one
//!   line in each account. Those are paired the way the importer pairs them:
//!   the same amount leaving one account and arriving in another, on the same
//!   day first, then within 3 days.
//! - What can't be paired (the other account isn't in Checken, or its line
//!   is missing) has "Unmatched" as its other end.

use crate::model::*;
use chrono::NaiveDate;
use std::collections::{BTreeMap, HashMap};

/// One end of a flow.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum End {
    Account(u32),
    /// The other account isn't known (an unpaired transfer line).
    Unmatched,
}

/// Money moved from one end to another, summed over the dates.
#[derive(Clone, Debug)]
pub struct Flow {
    pub from: End,
    pub to: End,
    /// Always positive.
    pub amount: f64,
    /// The transfers it's made of (each transfer counted once).
    pub count: usize,
    /// The Checken transactions behind it (both lines of a paired transfer).
    pub txns: Vec<u64>,
}

/// Paired lines within this many days of each other count as one transfer.
pub const PAIR_DAYS: i64 = 3;

fn cents(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

/// A transaction that only says "transfer" by its category.
fn unlinked_transfer(t: &Transaction) -> bool {
    t.transfer.is_none() && t.splits.is_empty() && is_transfer_category(&t.category) && cents(t.amount) != 0
}

/// Every flow between accounts among the transactions `keep` accepts (by
/// date), largest first.
pub fn transfer_flows(ledger: &Ledger, keep: impl Fn(NaiveDate) -> bool) -> Vec<Flow> {
    // (from, to) -> (amount, count, txns)
    let mut sums: BTreeMap<(End, End), (f64, usize, Vec<u64>)> = BTreeMap::new();
    let mut add = |from: End, to: End, amount: f64, ids: &[u64]| {
        let e = sums.entry((from, to)).or_insert((0.0, 0, Vec::new()));
        e.0 += amount;
        e.1 += 1;
        e.2.extend_from_slice(ids);
    };
    // Linked transfers.
    for t in ledger.transactions.iter().filter(|t| keep(t.date)) {
        let Some(x) = t.transfer else { continue };
        if x == t.account || cents(t.amount) == 0 {
            continue;
        }
        let (from, to) = if t.amount < 0.0 { (t.account, x) } else { (x, t.account) };
        add(End::Account(from), End::Account(to), t.amount.abs(), &[t.id]);
    }
    // Lines with only a transfer category: pair them up.
    let lines: Vec<&Transaction> = ledger.transactions.iter().filter(|t| keep(t.date) && unlinked_transfer(t)).collect();
    let mut paired: HashMap<u64, u64> = HashMap::new();
    for window in [0i64, PAIR_DAYS] {
        let mut ins: HashMap<i64, Vec<&Transaction>> = HashMap::new();
        for t in lines.iter().filter(|t| t.amount > 0.0 && !paired.contains_key(&t.id)) {
            ins.entry(cents(t.amount)).or_default().push(t);
        }
        // Oldest first, so a monthly transfer pairs with its own month's line.
        let mut outs: Vec<&&Transaction> = lines.iter().filter(|t| t.amount < 0.0).collect();
        outs.sort_by_key(|t| (t.date, t.id));
        for o in outs {
            if paired.contains_key(&o.id) {
                continue;
            }
            let Some(cands) = ins.get_mut(&cents(-o.amount)) else { continue };
            // The closest in date, among lines in another account.
            let best = cands
                .iter()
                .enumerate()
                .filter(|(_, i)| i.account != o.account && !paired.contains_key(&i.id) && (i.date - o.date).num_days().abs() <= window)
                .min_by_key(|(_, i)| ((i.date - o.date).num_days().abs(), i.id))
                .map(|(k, _)| k);
            if let Some(k) = best {
                let i = cands.remove(k);
                paired.insert(o.id, i.id);
                paired.insert(i.id, o.id);
                add(End::Account(o.account), End::Account(i.account), -o.amount, &[o.id, i.id]);
            }
        }
    }
    for t in lines.iter().filter(|t| !paired.contains_key(&t.id)) {
        if t.amount < 0.0 {
            add(End::Account(t.account), End::Unmatched, -t.amount, &[t.id]);
        } else {
            add(End::Unmatched, End::Account(t.account), t.amount, &[t.id]);
        }
    }
    let mut out: Vec<Flow> = sums
        .into_iter()
        .map(|((from, to), (amount, count, txns))| Flow { from, to, amount: (amount * 100.0).round() / 100.0, count, txns })
        .filter(|f| f.amount > 0.004)
        .collect();
    out.sort_by(|a, b| b.amount.total_cmp(&a.amount));
    out
}

/// Income received: (income category, account it went into, amount), from
/// the transactions `keep` accepts (by date) in accounts `in_view` accepts.
/// Each part of a split counts under its own category; transfers don't
/// count. A category's refunds or reversals come off its total; what nets to
/// nothing or less is left out. Largest first.
pub fn income_by_source(ledger: &Ledger, keep: impl Fn(NaiveDate) -> bool, in_view: impl Fn(u32) -> bool) -> Vec<(String, u32, f64)> {
    let mut sums: BTreeMap<(String, u32), f64> = BTreeMap::new();
    for t in ledger.transactions.iter().filter(|t| t.transfer.is_none() && keep(t.date) && in_view(t.account)) {
        for (cat, amount) in t.parts() {
            if cat.is_empty() || is_transfer_category(cat) || ledger.category_kind(cat) != Some(CatKind::Income) {
                continue;
            }
            *sums.entry((cat.to_string(), t.account)).or_default() += amount;
        }
    }
    let mut out: Vec<(String, u32, f64)> =
        sums.into_iter().map(|((c, a), v)| (c, a, (v * 100.0).round() / 100.0)).filter(|(_, _, v)| *v > 0.004).collect();
    out.sort_by(|a, b| b.2.total_cmp(&a.2));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn income_by_source_and_account() {
        let mut l = Ledger::default();
        l.categories = vec![
            Category { name: "Income".into(), kind: CatKind::Income },
            Category { name: "Income:Salary".into(), kind: CatKind::Income },
            Category { name: "Income:Dividends".into(), kind: CatKind::Income },
            Category { name: "Groceries".into(), kind: CatKind::Expense },
        ];
        l.transactions = vec![
            txn(1, 1, 1, 2000.0, "Income:Salary", None),
            txn(2, 1, 15, 2000.0, "Income:Salary", None),
            txn(3, 5, 10, 120.0, "Income:Dividends", None),
            txn(4, 1, 11, -50.0, "Groceries", None),
            // A transfer in isn't income, and an account out of view doesn't count.
            txn(5, 1, 12, 300.0, "", Some(2)),
            txn(6, 9, 12, 999.0, "Income:Salary", None),
        ];
        let got = income_by_source(&l, |_| true, |a| a != 9);
        assert_eq!(got, vec![("Income:Salary".into(), 1, 4000.0), ("Income:Dividends".into(), 5, 120.0)]);
    }

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, day).unwrap()
    }

    fn txn(id: u64, account: u32, day: u32, amount: f64, category: &str, transfer: Option<u32>) -> Transaction {
        Transaction {
            id,
            account,
            date: d(day),
            number: String::new(),
            payee: String::new(),
            category: category.into(),
            memo: String::new(),
            amount,
            cleared: Cleared::Cleared,
            transfer,
            splits: Vec::new(),
        }
    }

    #[test]
    fn linked_paired_and_unmatched_transfers() {
        let mut l = Ledger::default();
        l.transactions = vec![
            // Linked: 1 → 2, $500 (entered in account 1), and 2 → 1, $100 (entered in 1 as money in).
            txn(1, 1, 2, -500.0, "", Some(2)),
            txn(2, 1, 3, 100.0, "", Some(2)),
            // Imported card payment: out of checking (1) on the 5th, into the card (3) on the 7th.
            txn(3, 1, 5, -250.0, "Transfer:Credit Card Payment", None),
            txn(4, 3, 7, 250.0, "Transfer", None),
            // Same amount, same day in the same account: not a pair.
            txn(5, 1, 9, -40.0, "Transfer", None),
            txn(6, 1, 9, 40.0, "Transfer", None),
            // An ordinary expense isn't a transfer.
            txn(7, 1, 9, -12.0, "Groceries", None),
            // Outside the dates.
            txn(8, 1, 28, -999.0, "", Some(2)),
        ];
        let flows = transfer_flows(&l, |x| x < d(20));
        let get = |f: End, t: End| flows.iter().find(|x| x.from == f && x.to == t).map(|x| (x.amount, x.count));
        assert_eq!(get(End::Account(1), End::Account(2)), Some((500.0, 1)));
        assert_eq!(get(End::Account(2), End::Account(1)), Some((100.0, 1)));
        assert_eq!(get(End::Account(1), End::Account(3)), Some((250.0, 1)));
        assert_eq!(get(End::Account(1), End::Unmatched), Some((40.0, 1)));
        assert_eq!(get(End::Unmatched, End::Account(1)), Some((40.0, 1)));
        assert_eq!(flows.len(), 5);
        // Largest first, and both lines of the pair listed.
        assert_eq!(flows[0].amount, 500.0);
        assert_eq!(flows.iter().find(|f| f.to == End::Account(3)).unwrap().txns, vec![3, 4]);
    }

    #[test]
    fn pairs_the_closest_date_first() {
        let mut l = Ledger::default();
        l.transactions = vec![
            txn(1, 1, 1, -300.0, "Transfer", None),
            txn(2, 1, 4, -300.0, "Transfer", None),
            txn(3, 2, 4, 300.0, "Transfer", None),
            txn(4, 2, 2, 300.0, "Transfer", None),
        ];
        let flows = transfer_flows(&l, |_| true);
        assert_eq!(flows.len(), 1);
        assert_eq!((flows[0].amount, flows[0].count), (600.0, 2));
        let mut ids = flows[0].txns.clone();
        ids.sort();
        assert_eq!(ids, vec![1, 2, 3, 4]);
    }
}

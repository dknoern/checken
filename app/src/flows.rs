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

/// Spending by account and category: (account, category or "" for none,
/// amount, the transactions behind it), counted as `money_flow` counts
/// spending (each part by its category's type, refunds coming off, no
/// category and money out counting as spending, transfers left out); what
/// nets to nothing or less is left out. Largest first.
pub fn spending_by_account(ledger: &Ledger, keep: impl Fn(NaiveDate) -> bool, in_view: impl Fn(u32) -> bool) -> Vec<(u32, String, f64, Vec<u64>)> {
    let mut sums: BTreeMap<(u32, String), (f64, Vec<u64>)> = BTreeMap::new();
    for t in ledger.transactions.iter().filter(|t| t.transfer.is_none() && keep(t.date) && in_view(t.account)) {
        for (cat, amount) in t.parts() {
            if !cat.is_empty() && is_transfer_category(cat) {
                continue;
            }
            let spent = match ledger.category_kind(cat) {
                Some(CatKind::Expense) => true,
                Some(CatKind::Income) => false,
                None => amount < 0.0,
            };
            if !spent {
                continue;
            }
            let name = if ledger.category_kind(cat).is_some() { cat.to_string() } else { String::new() };
            let e = sums.entry((t.account, name)).or_insert((0.0, Vec::new()));
            e.0 -= amount;
            if e.1.last() != Some(&t.id) {
                e.1.push(t.id);
            }
        }
    }
    let mut out: Vec<(u32, String, f64, Vec<u64>)> =
        sums.into_iter().map(|((a, c), (v, ids))| (a, c, (v * 100.0).round() / 100.0, ids)).filter(|x| x.2 > 0.004).collect();
    out.sort_by(|a, b| b.2.total_cmp(&a.2));
    out
}

/// Nets the flows between each pair of ends into one, from the side that
/// sent more (A→B $500 and B→A $100 become A→B $400), keeping both sides'
/// transactions and counts; pairs that net to nothing are left out. The
/// second value of each is what went back the other way. Largest first.
pub fn net_flows(flows: &[Flow]) -> Vec<(Flow, f64)> {
    let mut pairs: BTreeMap<(End, End), (f64, f64, usize, Vec<u64>)> = BTreeMap::new();
    for f in flows {
        let (key, forward) = if f.from <= f.to { ((f.from, f.to), true) } else { ((f.to, f.from), false) };
        let e = pairs.entry(key).or_insert((0.0, 0.0, 0, Vec::new()));
        if forward {
            e.0 += f.amount;
        } else {
            e.1 += f.amount;
        }
        e.2 += f.count;
        e.3.extend_from_slice(&f.txns);
    }
    let mut out: Vec<(Flow, f64)> = pairs
        .into_iter()
        .filter_map(|((a, b), (ab, ba, count, txns))| {
            let net = ((ab - ba) * 100.0).round() / 100.0;
            if net.abs() < 0.005 {
                return None;
            }
            let (from, to, back) = if net > 0.0 { (a, b, ba) } else { (b, a, ab) };
            Some((Flow { from, to, amount: net.abs(), count, txns }, (back * 100.0).round() / 100.0))
        })
        .collect();
    out.sort_by(|a, b| b.0.amount.total_cmp(&a.0.amount));
    out
}

/// Columns for drawing a chain of flows left to right: each end goes in the
/// column after the furthest end that sends to it (A, B, C → D → E puts
/// A, B, C in column 0, D in 1, E in 2), so money can be followed through an
/// account. A flow that would close a loop (X→Y→Z→X) can't go left to right;
/// it's reported in the second list (by index) and left out of the layering.
/// Ends are visited in `order`, so the same data always gives the same picture.
pub fn flow_columns<K: Ord>(flows: &[Flow], order: impl Fn(End) -> K) -> (BTreeMap<End, usize>, Vec<usize>) {
    let mut ends: Vec<End> = flows.iter().flat_map(|f| [f.from, f.to]).collect();
    ends.sort_by_key(|e| (order(*e), *e));
    ends.dedup();
    // Loops: a depth-first walk in that order; a flow to an end still on the
    // walk's path closes a loop.
    let mut state: BTreeMap<End, u8> = BTreeMap::new(); // 1 on the path, 2 done
    let mut back: Vec<usize> = Vec::new();
    fn walk(e: End, flows: &[Flow], state: &mut BTreeMap<End, u8>, back: &mut Vec<usize>, ends: &[End]) {
        state.insert(e, 1);
        let mut outs: Vec<usize> = (0..flows.len()).filter(|&i| flows[i].from == e).collect();
        outs.sort_by_key(|&i| ends.iter().position(|x| *x == flows[i].to));
        for i in outs {
            match state.get(&flows[i].to) {
                Some(1) => back.push(i),
                Some(_) => {}
                None => walk(flows[i].to, flows, state, back, ends),
            }
        }
        state.insert(e, 2);
    }
    // Start from ends nothing flows into, then any left (inside a loop).
    let has_in = |e: End| flows.iter().any(|f| f.to == e);
    for e in ends.iter().filter(|e| !has_in(**e)).chain(ends.iter()) {
        if !state.contains_key(e) {
            walk(*e, flows, &mut state, &mut back, &ends);
        }
    }
    back.sort_unstable();
    // Longest path from a start, over the flows that don't loop back.
    let mut col: BTreeMap<End, usize> = ends.iter().map(|e| (*e, 0)).collect();
    for _ in 0..ends.len() {
        let mut changed = false;
        for (i, f) in flows.iter().enumerate() {
            if back.binary_search(&i).is_ok() {
                continue;
            }
            let want = col[&f.from] + 1;
            if col[&f.to] < want {
                col.insert(f.to, want);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    (col, back)
}

/// Which part of the money-flow chart an account's money belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pot {
    /// Checking, cash and credit cards: money spent from.
    Spending,
    /// Savings, investments and other assets: money put there is saved.
    Saving,
    /// Loans: money put there pays debt down.
    Debt,
}

pub fn pot(kind: AccountKind) -> Pot {
    match kind {
        AccountKind::Savings | AccountKind::Investment | AccountKind::Asset => Pot::Saving,
        AccountKind::Loan => Pot::Debt,
        _ => Pot::Spending,
    }
}

/// Where money came from and where it went, over some dates, for the
/// accounts in view (the money-flow chart). Each list is largest first, with
/// amounts positive and nothing at or under half a cent.
#[derive(Default, Debug, PartialEq)]
pub struct MoneyFlow {
    /// Income by category ("" for money in with no category).
    pub income: Vec<(String, f64)>,
    /// Spending by category ("" for money out with no category), refunds
    /// taken off.
    pub spending: Vec<(String, f64)>,
    /// Money kept in a savings-type account: income paid into it, plus
    /// transfers into it from spending accounts, less transfers back out.
    pub saved: Vec<(u32, f64)>,
    /// Transfers into a loan account.
    pub debt: Vec<(u32, f64)>,
    /// Transfers to a spending account outside the view.
    pub moved_out: Vec<(u32, f64)>,
    /// Money from outside the view, or taken back out of savings (more out
    /// of a savings account than went in), or borrowed from a loan account.
    pub drawn: Vec<(u32, f64)>,
}

/// Works out the money-flow chart's figures. Transfers count as in
/// `transfer_flows`; a pair whose accounts are both spending accounts in view
/// (a card payment, a cash withdrawal) moves nothing, since the spending
/// itself is counted where it happened. Unpaired transfer lines aren't
/// counted.
pub fn money_flow(ledger: &Ledger, keep: impl Fn(NaiveDate) -> bool, in_view: impl Fn(u32) -> bool) -> MoneyFlow {
    let pot_of = |id: u32| ledger.account(id).map_or(Pot::Spending, |a| pot(a.kind));
    let mut income: BTreeMap<String, f64> = BTreeMap::new();
    let mut spending: BTreeMap<String, f64> = BTreeMap::new();
    let mut saved: BTreeMap<u32, f64> = BTreeMap::new();
    let mut debt: BTreeMap<u32, f64> = BTreeMap::new();
    let mut moved_out: BTreeMap<u32, f64> = BTreeMap::new();
    let mut drawn: BTreeMap<u32, f64> = BTreeMap::new();
    for t in ledger.transactions.iter().filter(|t| t.transfer.is_none() && keep(t.date) && in_view(t.account)) {
        for (cat, amount) in t.parts() {
            if !cat.is_empty() && is_transfer_category(cat) {
                continue;
            }
            let as_income = match ledger.category_kind(cat) {
                Some(CatKind::Income) => true,
                Some(CatKind::Expense) => false,
                // No category (or one not in the list): by which way the money went.
                None => amount > 0.0,
            };
            let name = if ledger.category_kind(cat).is_some() { cat.to_string() } else { String::new() };
            if as_income {
                *income.entry(name).or_default() += amount;
                if pot_of(t.account) == Pot::Saving {
                    *saved.entry(t.account).or_default() += amount;
                }
            } else {
                *spending.entry(name).or_default() -= amount;
            }
        }
    }
    for f in transfer_flows(ledger, &keep) {
        let (End::Account(a), End::Account(b)) = (f.from, f.to) else { continue };
        let v = f.amount;
        match (in_view(a), in_view(b)) {
            (true, true) => match (pot_of(a), pot_of(b)) {
                (Pot::Spending, Pot::Saving) => *saved.entry(b).or_default() += v,
                (Pot::Saving, Pot::Spending) => *saved.entry(a).or_default() -= v,
                (Pot::Spending, Pot::Debt) => *debt.entry(b).or_default() += v,
                (Pot::Saving, Pot::Debt) => {
                    *saved.entry(a).or_default() -= v;
                    *debt.entry(b).or_default() += v;
                }
                (Pot::Debt, Pot::Spending) => *drawn.entry(a).or_default() += v,
                _ => {}
            },
            (true, false) => match pot_of(b) {
                Pot::Saving => *saved.entry(b).or_default() += v,
                Pot::Debt => *debt.entry(b).or_default() += v,
                Pot::Spending => *moved_out.entry(b).or_default() += v,
            },
            (false, true) => *drawn.entry(a).or_default() += v,
            (false, false) => {}
        }
    }
    // More taken out of savings than put in: that money came from savings.
    for (id, v) in saved.iter_mut() {
        if *v < 0.0 {
            *drawn.entry(*id).or_default() += -*v;
            *v = 0.0;
        }
    }
    fn listed<K: Ord>(m: BTreeMap<K, f64>) -> Vec<(K, f64)> {
        let mut v: Vec<(K, f64)> = m.into_iter().map(|(k, x)| (k, (x * 100.0).round() / 100.0)).filter(|(_, x)| *x > 0.004).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v
    }
    MoneyFlow {
        income: listed(income),
        spending: listed(spending),
        saved: listed(saved),
        debt: listed(debt),
        moved_out: listed(moved_out),
        drawn: listed(drawn),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow(a: u32, b: u32, amount: f64, id: u64) -> Flow {
        Flow { from: End::Account(a), to: End::Account(b), amount, count: 1, txns: vec![id] }
    }

    #[test]
    fn pairs_net_to_one_flow() {
        let net = net_flows(&[flow(1, 2, 500.0, 1), flow(2, 1, 100.0, 2), flow(3, 4, 50.0, 3), flow(4, 3, 50.0, 4)]);
        assert_eq!(net.len(), 1, "a pair that nets to nothing is left out");
        let (f, back) = &net[0];
        assert_eq!((f.from, f.to, f.amount, f.count, *back), (End::Account(1), End::Account(2), 400.0, 2, 100.0));
        assert_eq!(f.txns, vec![1, 2]);
        // The other way round when more went back.
        let net = net_flows(&[flow(1, 2, 100.0, 1), flow(2, 1, 300.0, 2)]);
        assert_eq!((net[0].0.from, net[0].0.to, net[0].0.amount), (End::Account(2), End::Account(1), 200.0));
    }

    #[test]
    fn chains_get_columns_and_loops_are_found() {
        // A, B, C → D → P, Q, E, and A straight to E as well.
        let (a, b, c, d, p, q, e) = (1, 2, 3, 4, 5, 6, 7);
        let flows = vec![flow(a, d, 10.0, 1), flow(b, d, 10.0, 2), flow(c, d, 10.0, 3), flow(d, p, 10.0, 4), flow(d, q, 10.0, 5), flow(d, e, 5.0, 6), flow(a, e, 5.0, 7)];
        let (col, back) = flow_columns(&flows, |x| x);
        assert!(back.is_empty());
        let at = |id: u32| col[&End::Account(id)];
        assert_eq!((at(a), at(b), at(c), at(d), at(p), at(q), at(e)), (0, 0, 0, 1, 2, 2, 2));
        // A loop X → Y → Z → X: one flow closes it; the others still layer.
        let flows = vec![flow(1, 2, 10.0, 1), flow(2, 3, 10.0, 2), flow(3, 1, 10.0, 3)];
        let (col, back) = flow_columns(&flows, |x| x);
        assert_eq!(back, vec![2]);
        assert_eq!((col[&End::Account(1)], col[&End::Account(2)], col[&End::Account(3)]), (0, 1, 2));
    }

    #[test]
    fn money_flow_counts_spending_saving_and_debt_once() {
        let mut l = Ledger::default();
        let acct = |id, kind| Account { id, name: format!("A{id}"), kind, opening_balance: 0.0, opening_date: d(1), closed: false, institution: String::new(), mask: String::new() };
        l.accounts = vec![
            acct(1, AccountKind::Checking),
            acct(2, AccountKind::Savings),
            acct(3, AccountKind::CreditCard),
            acct(4, AccountKind::Loan),
            acct(5, AccountKind::Checking),
        ];
        l.categories = vec![
            Category { name: "Income".into(), kind: CatKind::Income },
            Category { name: "Income:Salary".into(), kind: CatKind::Income },
            Category { name: "Income:Interest".into(), kind: CatKind::Income },
            Category { name: "Food".into(), kind: CatKind::Expense },
            Category { name: "Food:Groceries".into(), kind: CatKind::Expense },
        ];
        l.transactions = vec![
            txn(1, 1, 1, 3000.0, "Income:Salary", None),
            txn(2, 2, 2, 10.0, "Income:Interest", None),
            // Spent on the card, then the card paid from checking: counted once.
            txn(3, 3, 3, -200.0, "Food:Groceries", None),
            txn(4, 1, 4, -200.0, "", Some(3)),
            // A refund comes off.
            txn(5, 3, 5, 20.0, "Food:Groceries", None),
            txn(6, 1, 6, -500.0, "", Some(2)),
            txn(7, 2, 7, -100.0, "", Some(1)),
            txn(8, 1, 8, -300.0, "", Some(4)),
            // To a checking account outside the view.
            txn(9, 1, 9, -50.0, "", Some(5)),
            txn(10, 1, 10, -7.0, "", None),
        ];
        let got = money_flow(&l, |_| true, |a| a != 5);
        assert_eq!(got.income, vec![("Income:Salary".into(), 3000.0), ("Income:Interest".into(), 10.0)]);
        assert_eq!(got.spending, vec![("Food:Groceries".into(), 180.0), (String::new(), 7.0)]);
        assert_eq!(got.saved, vec![(2, 410.0)]);
        assert_eq!(got.debt, vec![(4, 300.0)]);
        assert_eq!(got.moved_out, vec![(5, 50.0)]);
        assert!(got.drawn.is_empty());
        // Only savings in view: the transfers in came from outside it.
        let only = money_flow(&l, |_| true, |a| a == 2);
        assert_eq!(only.drawn, vec![(1, 500.0)]);
        assert_eq!(only.moved_out, vec![(1, 100.0)]);
    }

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

    #[test]
    fn spending_by_account_adds_up_to_money_flow() {
        let l = Ledger::sample();
        let mf = money_flow(&l, |_| true, |_| true);
        let by_acct = spending_by_account(&l, |_| true, |_| true);
        let a: f64 = mf.spending.iter().map(|x| x.1).sum();
        let b: f64 = by_acct.iter().map(|x| x.2).sum();
        assert!((a - b).abs() < 0.02, "{a} vs {b}");
        // Dining out is paid with the card; the card's own row says so.
        assert!(by_acct.iter().any(|(acct, c, _, ids)| *acct == 3 && c == "Food & Dining:Dining Out" && !ids.is_empty()));
    }
}

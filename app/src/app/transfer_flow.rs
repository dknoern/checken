//! The Flow tab: a Sankey diagram filling the tab, over the register's dates
//! and accounts, in two views. Where Money Went: income and other money in →
//! Money In → major spending categories, savings and loan payments → their
//! subcategories and accounts. Between Accounts: accounts that sent money on
//! the left, accounts that received it on the right (both in sidebar order);
//! bands into a credit card (card payments) have their own color; with "Show
//! where the money came from", income sources → Gross Income → the accounts
//! it was paid into come first. Each band's width is its dollars. Hovering a
//! band tells its total; clicking it opens its transactions, with a link back.

use super::*;
use crate::flows::{self, End, Flow};
use egui::{Pos2, Rect};

/// Each kind of account's color in the chart.
fn kind_color(kind: Option<AccountKind>) -> Color32 {
    match kind {
        Some(AccountKind::Checking) => Color32::from_rgb(0x3d, 0x7f, 0xd9),
        Some(AccountKind::Savings) => Color32::from_rgb(0x2a, 0xa1, 0x9b),
        Some(AccountKind::Cash) => Color32::from_rgb(0x6b, 0x9e, 0xe8),
        Some(AccountKind::CreditCard) => CARD_PAYMENT,
        Some(AccountKind::Investment) => Color32::from_rgb(0x3a, 0x9e, 0x5a),
        Some(AccountKind::Asset) => Color32::from_rgb(0xc9, 0x9a, 0x2e),
        Some(AccountKind::Loan) => Color32::from_rgb(0xb0, 0x6a, 0x2c),
        None => Color32::from_gray(150),
    }
}

/// Credit card payments: bands into a card.
const CARD_PAYMENT: Color32 = Color32::from_rgb(0xd9, 0x48, 0x6a);

/// A band as drawn: sampled top and bottom edges, left to right. `flow`
/// is the link it draws.
struct Band {
    flow: usize,
    xs: Vec<f32>,
    tops: Vec<f32>,
    bots: Vec<f32>,
    color: Color32,
}

impl Band {
    fn contains(&self, p: Pos2) -> bool {
        let (Some(&x0), Some(&x1)) = (self.xs.first(), self.xs.last()) else { return false };
        if p.x < x0 || p.x > x1 {
            return false;
        }
        let i = self.xs.iter().position(|&x| x >= p.x).unwrap_or(self.xs.len() - 1).max(1);
        let f = ((p.x - self.xs[i - 1]) / (self.xs[i] - self.xs[i - 1]).max(0.001)).clamp(0.0, 1.0);
        let top = self.tops[i - 1] + (self.tops[i] - self.tops[i - 1]) * f;
        let bot = self.bots[i - 1] + (self.bots[i] - self.bots[i - 1]) * f;
        // Thin bands get a little extra room to point at.
        let pad = if bot - top < 4.0 { 2.0 } else { 0.0 };
        p.y >= top - pad && p.y <= bot + pad
    }

    fn mesh(&self, color: Color32) -> egui::Mesh {
        let mut m = egui::Mesh::default();
        for i in 0..self.xs.len() {
            m.colored_vertex(egui::pos2(self.xs[i], self.tops[i]), color);
            m.colored_vertex(egui::pos2(self.xs[i], self.bots[i]), color);
            if i > 0 {
                let b = (i as u32 - 1) * 2;
                m.add_triangle(b, b + 1, b + 2);
                m.add_triangle(b + 1, b + 3, b + 2);
            }
        }
        m
    }
}

impl App {
    /// The name shown for one end of a flow.
    pub(super) fn end_name(&self, e: End) -> String {
        match e {
            End::Account(id) => self.ledger.account_name(id),
            End::Unmatched => "Unmatched".into(),
        }
    }

    fn end_kind(&self, e: End) -> Option<AccountKind> {
        match e {
            End::Account(id) => self.ledger.account(id).map(|a| a.kind),
            End::Unmatched => None,
        }
    }

    /// Sidebar order: heading, then kind, then name; Unmatched last.
    fn end_order(&self, e: End) -> (usize, usize, String) {
        match e {
            End::Account(id) => match self.ledger.account(id) {
                Some(a) => (
                    LIST_GROUPS.iter().position(|g| *g == a.kind.list_group()).unwrap_or(9),
                    AccountKind::LIST_ORDER.iter().position(|k| *k == a.kind).unwrap_or(9),
                    a.name.to_lowercase(),
                ),
                None => (8, 0, String::new()),
            },
            End::Unmatched => (10, 0, String::new()),
        }
    }

    /// The transactions the chart counts under these categories (or their
    /// subcategories): not transfers, over the dates, in the accounts shown
    /// (or only `acct`).
    fn view_txns_in(&self, acct: Option<u32>, cats: &[String]) -> std::collections::BTreeSet<u64> {
        self.ledger
            .transactions
            .iter()
            .filter(|t| t.transfer.is_none() && self.date_filter.keeps(t.date) && acct.is_none_or(|a| a == t.account) && self.end_in_view(End::Account(t.account)))
            .filter(|t| t.parts().iter().any(|(p, _)| cats.iter().any(|c| cat_within(p, c))))
            .map(|t| t.id)
            .collect()
    }

    /// Whether one end is among the accounts the register shows.
    fn end_in_view(&self, e: End) -> bool {
        match e {
            End::Account(id) => match self.acct_filter {
                Some(a) => a == id,
                None => self.ledger.account(id).is_some_and(|a| self.in_scope(a)),
            },
            End::Unmatched => false,
        }
    }

    /// The flows the chart shows: those touching an account in view, over the
    /// register's dates: (matched, unmatched).
    pub(super) fn shown_flows(&self) -> (Vec<Flow>, Vec<Flow>) {
        let all = flows::transfer_flows(&self.ledger, |d| self.date_filter.keeps(d));
        let touching = all.into_iter().filter(|f| self.end_in_view(f.from) || self.end_in_view(f.to));
        touching.partition(|f| f.from != End::Unmatched && f.to != End::Unmatched)
    }


    /// Income sources for the chart: (label, full category name or "" for
    /// the grouped rest, account, amount), the largest 8 sources by name and
    /// the rest as "Other income"; and the categories grouped there.
    fn income_links(&self) -> (Vec<(String, String, u32, f64)>, Vec<String>) {
        let raw = flows::income_by_source(&self.ledger, |d| self.date_filter.keeps(d), |a| self.end_in_view(End::Account(a)));
        let mut by_cat: Vec<(String, f64)> = Vec::new();
        for (c, _, v) in &raw {
            match by_cat.iter_mut().find(|(x, _)| x == c) {
                Some(e) => e.1 += v,
                None => by_cat.push((c.clone(), *v)),
            }
        }
        by_cat.sort_by(|a, b| b.1.total_cmp(&a.1));
        let keep: Vec<String> = by_cat.iter().take(8).map(|(c, _)| c.clone()).collect();
        // Leaf names, unless two sources would share one.
        let leaf = |c: &str| {
            let l = cat_leaf(c);
            if keep.iter().filter(|k| cat_leaf(k) == l).count() > 1 { c.to_string() } else { l.to_string() }
        };
        let grouped: Vec<String> = by_cat.iter().skip(8).map(|(c, _)| c.clone()).collect();
        let mut out: Vec<(String, String, u32, f64)> = Vec::new();
        for (c, a, v) in raw {
            let (label, full) = if keep.contains(&c) { (leaf(&c), c.clone()) } else { ("Other income".to_string(), String::new()) };
            match out.iter_mut().find(|(l, f, acct, _)| *l == label && *f == full && *acct == a) {
                Some(e) => e.3 += v,
                None => out.push((label, full, a, v)),
            }
        }
        (out, grouped)
    }

    /// The chart, filling the height `ui` has; returns the band clicked. Three
    /// views: the whole picture (income → accounts → transfers → categories →
    /// subcategories), where the money went (sources → Money In → major
    /// categories → their subcategories, savings and loan payments), or the
    /// transfers between accounts.
    fn flow_chart(&mut self, ui: &mut egui::Ui) -> Option<FlowNav> {
        ui.add_space(6.0);
        let d = match self.flow_view {
            FlowView::Whole => self.whole_diagram(ui),
            FlowView::Money => self.money_diagram(ui),
            FlowView::Between => self.transfer_diagram(ui),
        }?;
        self.draw_sankey(ui, d)
    }

    /// The views' switch, at the start of the summary line.
    fn flow_view_switch(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        for (view, label, tip) in [
            (FlowView::Money, "Where Money Went", "Income and other money in, flowing into spending by category and subcategory, savings and loan payments"),
            (FlowView::Between, "Between Accounts", "Transfers from one account to another, with the income paid into each"),
            (FlowView::Whole, "Whole Picture", "Income into the accounts it was paid into, on through any transfers between accounts, into spending by category and subcategory"),
        ] {
            if ui.selectable_label(self.flow_view == view, label).on_hover_text(tip).clicked() {
                self.flow_view = view;
            }
        }
        ui.add_space(10.0);
    }

    /// The whole picture: income sources → the accounts they were
    /// paid into → (as deep as transfers go) the accounts they moved it to →
    /// what each account spent, by major category → subcategories. Money that
    /// stays in an account (saved, or still there) is what its bar takes in
    /// beyond what leaves it.
    fn whole_diagram(&mut self, ui: &mut egui::Ui) -> Option<Diagram> {
        let (matched, _) = self.shown_flows();
        let (income, grouped) = self.income_links();
        let spend = flows::spending_by_account(&self.ledger, |d| self.date_filter.keeps(d), |a| self.end_in_view(End::Account(a)));
        let gross: f64 = income.iter().map(|x| x.3).sum();
        let moved: f64 = matched.iter().map(|f| f.amount).sum();
        let spent: f64 = spend.iter().map(|x| x.2).sum();

        ui.horizontal_wrapped(|ui| {
            self.flow_view_switch(ui);
            ui.label(RichText::new(format!("Income {}", money(gross))).strong().color(NAVY));
            for (what, v) in [("Moved between accounts", moved), ("Spent", spent)] {
                ui.label(RichText::new("·").color(MUTED));
                ui.label(RichText::new(format!("{what} {}", money(v))).color(Color32::from_gray(60)));
            }
        });
        if gross + moved + spent < 0.005 {
            Self::flow_empty(ui, "No income, transfers or spending in these dates.");
            return None;
        }

        // Accounts: as in Between Accounts, each one bar in the column after
        // the furthest account that sends it money.
        let nets = flows::net_flows(&matched);
        let chain: Vec<Flow> = nets.iter().map(|(f, _)| f.clone()).collect();
        let (cols, back) = flows::flow_columns(&chain, |e| self.end_order(e));
        let off = if income.is_empty() { 0 } else { 1 };
        let col_of = |e: End| off + cols.get(&e).copied().unwrap_or(0);
        // (A "Back to" bar sits in the column after its sender, which may be
        // the categories'.)
        let last_acct = chain
            .iter()
            .enumerate()
            .filter(|(i, _)| back.binary_search(i).is_err())
            .map(|(_, f)| col_of(f.to))
            .chain(income.iter().map(|(_, _, a, _)| col_of(End::Account(*a))))
            .chain(spend.iter().map(|(a, ..)| col_of(End::Account(*a))))
            .max()
            .unwrap_or(off);
        let (major_col, minor_col) = (last_acct + 1, last_acct + 2);
        let mut heads: Vec<&'static str> = if income.is_empty() { Vec::new() } else { vec!["SOURCES"] };
        for c in off..=last_acct {
            heads.push(if c == off { "ACCOUNTS" } else { "THEN TO" });
        }
        heads.extend(["CATEGORY", "DETAIL"]);
        let mut d = Diagram::new(heads);
        let acct = |d: &mut Diagram, e: End| -> usize {
            let i = d.node(&format!("acct:{e:?}"), col_of(e), &self.end_name(e), kind_color(self.end_kind(e)));
            d.nodes[i].order = self.end_order(e);
            i
        };

        // Income: each source straight into the accounts it was paid into.
        let mut src_total: Vec<(String, String, f64)> = Vec::new();
        for (l, f, _, v) in &income {
            match src_total.iter_mut().find(|(x, y, _)| x == l && y == f) {
                Some(e) => e.2 += v,
                None => src_total.push((l.clone(), f.clone(), *v)),
            }
        }
        src_total.sort_by(|a, b| b.2.total_cmp(&a.2));
        for (l, f, _) in &src_total {
            d.node(&format!("src:{l}|{f}"), 0, l, INCOME);
        }
        for (l, f, a, v) in &income {
            let s = d.node(&format!("src:{l}|{f}"), 0, l, INCOME);
            let e = End::Account(*a);
            let n = acct(&mut d, e);
            let name = self.end_name(e);
            let cats = if f.is_empty() { grouped.clone() } else { vec![f.clone()] };
            let ids = self.view_txns_in(Some(*a), &cats);
            let tip = format!("{l} → {name}\n{} paid in\nClick to see these transactions", money(*v));
            d.link(s, n, *v, INCOME, Some(FlowNav::Txns(format!("{l} into {name}"), ids.into_iter().collect())), tip);
        }

        // Transfers between accounts.
        for (i, (f, back_amt)) in nets.iter().enumerate() {
            let (from, to) = (self.end_name(f.from), self.end_name(f.to));
            let a = acct(&mut d, f.from);
            let b = if back.binary_search(&i).is_ok() {
                let g = d.node(&format!("back:{:?}", f.to), col_of(f.from) + 1, &format!("Back to {to}"), kind_color(self.end_kind(f.to)));
                d.nodes[g].order = self.end_order(f.to);
                g
            } else {
                acct(&mut d, f.to)
            };
            let card = self.end_kind(f.to) == Some(AccountKind::CreditCard);
            let what = if card { "card payment" } else { "transfer" };
            let plural = if f.count == 1 { "" } else { "s" };
            let (tip, label) = if *back_amt > 0.004 {
                (
                    format!("{from} → {to}\n{} net ({} sent, {} sent back) in {} {what}{plural}", money(f.amount), money(f.amount + back_amt), money(*back_amt), f.count),
                    format!("transfers between {from} and {to}"),
                )
            } else {
                (format!("{from} → {to}\n{} in {} {what}{plural}", money(f.amount), f.count), format!("transfers {from} → {to}"))
            };
            let color = if card { CARD_PAYMENT } else { kind_color(self.end_kind(f.from)) };
            d.link(a, b, f.amount, color, Some(FlowNav::Txns(label, f.txns.clone())), format!("{tip}\nClick to see these transfers"));
        }

        // Spending: each account → the major categories it paid for (the 8
        // largest; past that, "Other spending") → their subcategories.
        let mut majors: Vec<(String, f64)> = Vec::new();
        for (_, c, v, _) in &spend {
            let top = cat_top(c).to_string();
            match majors.iter_mut().find(|m| m.0 == top) {
                Some(m) => m.1 += v,
                None => majors.push((top, *v)),
            }
        }
        majors.sort_by(|a, b| b.1.total_cmp(&a.1));
        let kept: Vec<String> = majors.iter().take(if majors.len() > 8 { 7 } else { 8 }).map(|m| m.0.clone()).collect();
        let named = |top: &str| if top.is_empty() { "Uncategorized".to_string() } else { cat_leaf(top).to_string() };
        const OTHER: &str = "\u{1}other";
        let mut major_node: Vec<(String, usize, Color32, String)> = Vec::new();
        for (i, top) in kept.iter().enumerate() {
            let color = MAJOR_COLORS[i % MAJOR_COLORS.len()];
            let n = d.node(&format!("major:{top}"), major_col, &named(top), color);
            major_node.push((top.clone(), n, color, named(top)));
        }
        if majors.len() > kept.len() {
            let n = d.node("major:\u{1}other", major_col, "Other spending", OTHER_GREY);
            major_node.push((OTHER.to_string(), n, OTHER_GREY, "Other spending".to_string()));
        }
        let major_of = |c: &str| {
            let top = cat_top(c);
            if kept.iter().any(|k| k == top) { top.to_string() } else { OTHER.to_string() }
        };
        // Account → major, with the transactions behind each.
        let mut paid: Vec<(u32, String, f64, Vec<u64>)> = Vec::new();
        for (a, c, v, ids) in &spend {
            let m = major_of(c);
            match paid.iter_mut().find(|p| p.0 == *a && p.1 == m) {
                Some(p) => {
                    p.2 += v;
                    p.3.extend_from_slice(ids);
                }
                None => paid.push((*a, m, *v, ids.clone())),
            }
        }
        for (a, m, v, ids) in paid {
            let Some((_, mn, color, label)) = major_node.iter().find(|x| x.0 == m).cloned() else { continue };
            let e = End::Account(a);
            let n = acct(&mut d, e);
            let name = self.end_name(e);
            let tip = format!("{name} → {label}\n{} spent\nClick to see these transactions", money(v));
            d.link(n, mn, v, color, Some(FlowNav::Txns(format!("{label} from {name}"), ids)), tip);
        }
        // Major → subcategories (a deeper one counts under its subcategory);
        // "Other spending" → the majors grouped there.
        for (top, mn, color, label) in &major_node {
            let mut minors: Vec<(String, f64)> = Vec::new();
            for (_, c, v, _) in spend.iter().filter(|s| major_of(&s.1) == *top) {
                let child = if top == OTHER { cat_top(c).to_string() } else { c.split(':').take(2).collect::<Vec<_>>().join(":") };
                match minors.iter_mut().find(|m| m.0 == child) {
                    Some(m) => m.1 += v,
                    None => minors.push((child, *v)),
                }
            }
            if top != OTHER && minors.len() == 1 && minors[0].0 == *top {
                continue;
            }
            minors.sort_by(|a, b| b.1.total_cmp(&a.1));
            let more: f64 = minors.iter().skip(6).map(|m| m.1).sum();
            minors.truncate(6);
            if more > 0.004 {
                minors.push((String::new(), more));
            }
            for (child, x) in minors {
                let (text, nav) = if child.is_empty() {
                    (format!("Other {label}"), (top != OTHER && !top.is_empty()).then(|| FlowNav::Category(top.clone())))
                } else if top == OTHER {
                    (named(&child), Some(FlowNav::Category(child.clone())))
                } else if child == *top {
                    (format!("{label} (general)"), (!top.is_empty()).then(|| FlowNav::Category(top.clone())))
                } else {
                    (cat_leaf(&child).to_string(), Some(FlowNav::Category(child.clone())))
                };
                let click = if nav.is_some() { "\nClick to see these transactions" } else { "" };
                let n = d.node(&format!("minor:{top}:{child}"), minor_col, &text, *color);
                d.link(*mn, n, x, *color, nav, format!("{label} › {text}\n{}{click}", money(x)));
            }
        }
        Some(d)
    }

    /// Where the money went: income (and money from outside the view or out
    /// of savings) → Money In → each major spending category, Savings, Loan
    /// payments, money moved to other accounts and what's left unspent → the
    /// subcategories and accounts under them.
    fn money_diagram(&mut self, ui: &mut egui::Ui) -> Option<Diagram> {
        let mf = flows::money_flow(&self.ledger, |d| self.date_filter.keeps(d), |a| self.end_in_view(End::Account(a)));
        let total = |v: &[(String, f64)]| v.iter().map(|x| x.1).sum::<f64>();
        let total_a = |v: &[(u32, f64)]| v.iter().map(|x| x.1).sum::<f64>();
        let (income, drawn) = (total(&mf.income), total_a(&mf.drawn));
        let (spent, saved, debt, moved) = (total(&mf.spending), total_a(&mf.saved), total_a(&mf.debt), total_a(&mf.moved_out));
        let left = income + drawn - (spent + saved + debt + moved);
        let (unspent, short) = if left > 0.005 { (left, 0.0) } else { (0.0, if left < -0.005 { -left } else { 0.0 }) };

        ui.horizontal_wrapped(|ui| {
            self.flow_view_switch(ui);
            ui.label(RichText::new(format!("Money in {}", money(income + drawn))).strong().color(NAVY));
            for (what, v) in [("Spent", spent), ("Saved", saved), ("Loan payments", debt), ("Moved out", moved), ("Unspent", unspent)] {
                if v > 0.004 {
                    ui.label(RichText::new("·").color(MUTED));
                    ui.label(RichText::new(format!("{what} {}", money(v))).color(Color32::from_gray(60)));
                }
            }
            if short > 0.004 {
                ui.label(RichText::new("·").color(MUTED));
                ui.label(RichText::new(format!("{} more went out than came in", money(short))).color(RED));
            }
        });
        if income + drawn + spent + saved + debt + moved < 0.005 {
            Self::flow_empty(ui, "No money in or out in these dates.");
            return None;
        }

        let mut d = Diagram::new(vec!["SOURCES", "MONEY IN", "WHERE IT WENT", "DETAIL"]);
        let only_income = mf.drawn.is_empty() && short < 0.005;
        let mid_label = if only_income { "Gross Income" } else { "Money In" };
        let mid = d.node("mid", 1, mid_label, INCOME);

        // Sources: the 8 largest income categories by leaf name, the rest as
        // "Other income"; then money from accounts; then any shortfall.
        let keep: Vec<&String> = mf.income.iter().take(8).map(|(c, _)| c).collect();
        let other_in: Vec<String> = mf.income.iter().skip(8).map(|(c, _)| c.clone()).filter(|c| !c.is_empty()).collect();
        let mut srcs: Vec<(String, Option<FlowNav>, f64)> = Vec::new();
        for (c, v) in &mf.income {
            let (label, nav) = if !keep.contains(&c) {
                ("Other income".to_string(), Some(FlowNav::Categories("Other income".into(), other_in.clone())))
            } else if c.is_empty() {
                ("Uncategorized".to_string(), None)
            } else {
                let clash = keep.iter().filter(|k| cat_leaf(k) == cat_leaf(c)).count() > 1;
                (if clash { c.clone() } else { cat_leaf(c).to_string() }, Some(FlowNav::Category(c.clone())))
            };
            match srcs.iter_mut().find(|s| s.0 == label) {
                Some(s) => s.2 += v,
                None => srcs.push((label, nav, *v)),
            }
        }
        for (label, nav, v) in srcs {
            let s = d.node(&format!("in:{label}"), 0, &label, INCOME);
            let click = if nav.is_some() { "\nClick to see these transactions" } else { "" };
            d.link(s, mid, v, INCOME, nav, format!("{label} → {mid_label}\n{}{click}", money(v)));
        }
        for (a, v) in &mf.drawn {
            let e = End::Account(*a);
            let label = format!("From {}", self.end_name(e));
            let s = d.node(&format!("drawn:{a}"), 0, &label, kind_color(self.end_kind(e)));
            let tip = format!("{label}\n{}: transferred in from outside the accounts shown, or taken back out of savings\nClick to see the account", money(*v));
            d.link(s, mid, *v, kind_color(self.end_kind(e)), Some(FlowNav::Register(*a)), tip);
        }
        if short > 0.004 {
            let s = d.node("short", 0, "From balances", OTHER_GREY);
            d.link(s, mid, short, OTHER_GREY, None, format!("From balances\n{}: more went out than came in, so it came out of the accounts' balances", money(short)));
        }

        // Spending by major category, largest first; past 8, the rest are
        // grouped as "Other spending" with each as one of its details.
        let mut majors: Vec<(String, f64, Vec<(String, f64)>)> = Vec::new();
        for (c, v) in &mf.spending {
            let top = cat_top(c).to_string();
            match majors.iter_mut().find(|m| m.0 == top) {
                Some(m) => {
                    m.1 += v;
                    m.2.push((c.clone(), *v));
                }
                None => majors.push((top, *v, vec![(c.clone(), *v)])),
            }
        }
        majors.sort_by(|a, b| b.1.total_cmp(&a.1));
        let named = |top: &str| if top.is_empty() { "Uncategorized".to_string() } else { cat_leaf(top).to_string() };
        let rest: Vec<(String, f64, Vec<(String, f64)>)> = if majors.len() > 8 { majors.split_off(7) } else { Vec::new() };
        for (i, (top, v, parts)) in majors.iter().enumerate() {
            let color = MAJOR_COLORS[i % MAJOR_COLORS.len()];
            let label = named(top);
            let m = d.node(&format!("major:{top}"), 2, &label, color);
            let nav = (!top.is_empty()).then(|| FlowNav::Category(top.clone()));
            let click = if nav.is_some() { "\nClick to see these transactions" } else { "" };
            d.link(mid, m, *v, color, nav, format!("{label}\n{} spent{click}", money(*v)));
            // Its subcategories (a deeper one counts under its subcategory).
            let mut minors: Vec<(String, f64)> = Vec::new();
            for (c, x) in parts {
                let child = c.split(':').take(2).collect::<Vec<_>>().join(":");
                match minors.iter_mut().find(|m| m.0 == child) {
                    Some(m) => m.1 += x,
                    None => minors.push((child, *x)),
                }
            }
            if minors.len() == 1 && minors[0].0 == *top {
                continue;
            }
            minors.sort_by(|a, b| b.1.total_cmp(&a.1));
            let more: f64 = minors.iter().skip(6).map(|m| m.1).sum();
            minors.truncate(6);
            if more > 0.004 {
                minors.push((String::new(), more));
            }
            for (child, x) in minors {
                let (label, nav) = if child.is_empty() {
                    (format!("Other {}", named(top)), FlowNav::Category(top.clone()))
                } else if child == *top {
                    (format!("{} (general)", named(top)), FlowNav::Category(top.clone()))
                } else {
                    (cat_leaf(&child).to_string(), FlowNav::Category(child.clone()))
                };
                let n = d.node(&format!("minor:{top}:{child}"), 3, &label, color);
                d.link(m, n, x, color, Some(nav), format!("{} › {label}\n{}\nClick to see these transactions", named(top), money(x)));
            }
        }
        if !rest.is_empty() {
            let v: f64 = rest.iter().map(|m| m.1).sum();
            let m = d.node("major:\u{1}other", 2, "Other spending", OTHER_GREY);
            let cats: Vec<String> = rest.iter().map(|m| m.0.clone()).filter(|c| !c.is_empty()).collect();
            let nav = FlowNav::Categories("Other spending".into(), cats);
            d.link(mid, m, v, OTHER_GREY, Some(nav), format!("Other spending\n{}\nClick to see these transactions", money(v)));
            for (top, x, _) in &rest {
                let label = named(top);
                let n = d.node(&format!("minor:\u{1}other:{top}"), 3, &label, OTHER_GREY);
                let nav = (!top.is_empty()).then(|| FlowNav::Category(top.clone()));
                d.link(m, n, *x, OTHER_GREY, nav, format!("{label}\n{}", money(*x)));
            }
        }

        // Savings, loan payments and money moved out, each by account.
        for (key, label, color, list, what) in [
            ("saved", "Savings", SAVINGS, &mf.saved, "kept in savings and investments"),
            ("debt", "Loan payments", LOAN, &mf.debt, "paid into loan accounts"),
            ("moved", "Moved to other accounts", MOVED, &mf.moved_out, "transferred to accounts not shown"),
        ] {
            if list.is_empty() {
                continue;
            }
            let v = total_a(list);
            let m = d.node(&format!("major:\u{1}{key}"), 2, label, color);
            let ids: Vec<u32> = list.iter().map(|(a, _)| *a).collect();
            let nav = FlowNav::Accounts(label.to_string(), ids);
            d.link(mid, m, v, color, Some(nav), format!("{label}\n{}: {what}\nClick to see these accounts' transactions", money(v)));
            for (a, x) in list {
                let name = self.end_name(End::Account(*a));
                let n = d.node(&format!("minor:\u{1}{key}:{a}"), 3, &name, color);
                d.link(m, n, *x, color, Some(FlowNav::Register(*a)), format!("{label} › {name}\n{}\nClick to see the account", money(*x)));
            }
        }
        if unspent > 0.004 {
            let m = d.node("major:\u{1}unspent", 2, "Unspent", UNSPENT);
            d.link(mid, m, unspent, UNSPENT, None, format!("Unspent\n{}: came in but wasn't spent, saved or moved, so it's still in the accounts", money(unspent)));
        }
        Some(d)
    }

    /// Between accounts: (with income) sources → Gross Income → the accounts
    /// it was paid into, which with the other senders → the accounts they
    /// transferred to.
    fn transfer_diagram(&mut self, ui: &mut egui::Ui) -> Option<Diagram> {
        let (matched, unmatched) = self.shown_flows();
        let mut flows: Vec<Flow> = matched;
        if self.flow_unmatched {
            flows.extend(unmatched.iter().cloned());
        }
        let moved: f64 = flows.iter().filter(|f| f.from != End::Unmatched && f.to != End::Unmatched).map(|f| f.amount).sum();
        let count: usize = flows.iter().filter(|f| f.from != End::Unmatched && f.to != End::Unmatched).map(|f| f.count).sum();
        let card: f64 = flows.iter().filter(|f| matches!(f.from, End::Account(_)) && self.end_kind(f.to) == Some(AccountKind::CreditCard)).map(|f| f.amount).sum();
        let (un_n, un_amt): (usize, f64) = (unmatched.iter().map(|f| f.count).sum(), unmatched.iter().map(|f| f.amount).sum());
        let (income, grouped) = if self.flow_income { self.income_links() } else { Default::default() };
        let gross: f64 = income.iter().map(|x| x.3).sum();

        ui.horizontal_wrapped(|ui| {
            self.flow_view_switch(ui);
            if self.flow_income && gross > 0.004 {
                ui.label(RichText::new(format!("Gross income {}", money(gross))).strong().color(NAVY));
                ui.label(RichText::new("·").color(MUTED));
            }
            ui.label(RichText::new(format!("{} moved between accounts in {} transfer{}", money(moved), count, if count == 1 { "" } else { "s" })).strong().color(NAVY));
            if card > 0.004 {
                ui.add_space(10.0);
                let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), Sense::hover());
                ui.painter().rect_filled(r, 2.0, CARD_PAYMENT);
                ui.label(RichText::new(format!("Credit card payments {}", money(card))).color(Color32::from_gray(60)));
            }
            ui.add_space(10.0);
            ui.checkbox(&mut self.flow_income, RichText::new("Show where the money came from").color(MUTED))
                .on_hover_text("Income sources (by income category) flowing into Gross Income, and from there into the accounts it was paid into");
            if un_n > 0 {
                ui.add_space(6.0);
                let tip = "Transfer lines whose other account couldn't be found: the other account isn't in Checken, or its matching line is missing or more than 3 days apart.";
                ui.checkbox(&mut self.flow_unmatched, RichText::new(format!("Show {un_n} unmatched ({})", money(un_amt))).color(MUTED)).on_hover_text(tip);
            }
        });
        if flows.is_empty() && income.is_empty() {
            let msg = if un_n > 0 {
                "No transfers between accounts here, only unmatched ones (tick Show unmatched to see them)."
            } else {
                "No income or transfers between accounts in these dates."
            };
            Self::flow_empty(ui, msg);
            return None;
        }

        let with_income = !income.is_empty();
        // Each pair of accounts nets to one band (A→B less B→A), and each
        // account is one bar, in the column after the furthest account that
        // sends it money, so money can be followed through a chain of
        // accounts (A → D → a card) as deep as it goes. A transfer that would
        // loop back to an account already on its path goes to a "Back to"
        // bar of its own instead.
        let nets = flows::net_flows(&flows);
        let chain: Vec<Flow> = nets.iter().map(|(f, _)| f.clone()).collect();
        let (cols, back) = flows::flow_columns(&chain, |e| self.end_order(e));
        let off = if with_income { 2 } else { 0 };
        let col_of = |e: End| off + cols.get(&e).copied().unwrap_or(0);
        let deepest = chain
            .iter()
            .enumerate()
            .map(|(i, f)| if back.binary_search(&i).is_ok() { col_of(f.from) + 1 } else { col_of(f.to) })
            .chain(income.iter().map(|(_, _, a, _)| col_of(End::Account(*a))))
            .max()
            .unwrap_or(off);
        let mut heads: Vec<&'static str> = if with_income { vec!["SOURCES", "INCOME"] } else { Vec::new() };
        for c in off..=deepest {
            heads.push(if c == off {
                "ACCOUNTS"
            } else if c == deepest {
                "TRANSFERRED TO"
            } else {
                "THEN TO"
            });
        }
        let mut d = Diagram::new(heads);
        // Accounts keep sidebar order in their columns.
        let acct = |d: &mut Diagram, e: End| -> usize {
            let i = d.node(&format!("acct:{e:?}"), col_of(e), &self.end_name(e), kind_color(self.end_kind(e)));
            d.nodes[i].order = self.end_order(e);
            i
        };
        if with_income {
            let g = d.node("gross", 1, "Gross Income", INCOME);
            let mut srcs: Vec<(String, String, f64)> = Vec::new();
            for (l, f, _, v) in &income {
                match srcs.iter_mut().find(|(a, b, _)| a == l && b == f) {
                    Some(e) => e.2 += v,
                    None => srcs.push((l.clone(), f.clone(), *v)),
                }
            }
            srcs.sort_by(|a, b| b.2.total_cmp(&a.2));
            for (l, f, v) in srcs {
                let s = d.node(&format!("src:{l}|{f}"), 0, &l, INCOME);
                let nav = if f.is_empty() { FlowNav::Categories(l.clone(), grouped.clone()) } else { FlowNav::Category(f.clone()) };
                d.link(s, g, v, INCOME, Some(nav), format!("{l} → Gross Income\n{}\nClick to see these transactions", money(v)));
            }
            let mut per_acct: Vec<(u32, f64)> = Vec::new();
            for (_, _, a, v) in &income {
                match per_acct.iter_mut().find(|(x, _)| x == a) {
                    Some(e) => e.1 += v,
                    None => per_acct.push((*a, *v)),
                }
            }
            for (a, v) in per_acct {
                let e = End::Account(a);
                let n = acct(&mut d, e);
                let tip = format!("Gross Income → {}\n{} paid in\nClick to see this income", self.end_name(e), money(v));
                d.link(g, n, v, INCOME, Some(FlowNav::Account(a)), tip);
            }
        }
        for (i, (f, back_amt)) in nets.iter().enumerate() {
            let (from, to) = (self.end_name(f.from), self.end_name(f.to));
            let a = acct(&mut d, f.from);
            let b = if back.binary_search(&i).is_ok() {
                let g = d.node(&format!("back:{:?}", f.to), col_of(f.from) + 1, &format!("Back to {to}"), kind_color(self.end_kind(f.to)));
                d.nodes[g].order = self.end_order(f.to);
                g
            } else {
                acct(&mut d, f.to)
            };
            let card = self.end_kind(f.to) == Some(AccountKind::CreditCard) && f.from != End::Unmatched;
            let what = if card { "card payment" } else { "transfer" };
            let plural = if f.count == 1 { "" } else { "s" };
            let mut tip = format!("{from} → {to}\n{} in {} {what}{plural}", money(f.amount), f.count);
            let label = if *back_amt > 0.004 {
                tip = format!("{from} → {to}\n{} net ({} sent, {} sent back) in {} {what}{plural}", money(f.amount), money(f.amount + back_amt), money(*back_amt), f.count);
                format!("transfers between {from} and {to}")
            } else {
                format!("transfers {from} → {to}")
            };
            tip.push_str("\nClick to see these transfers");
            let color = if card { CARD_PAYMENT } else { kind_color(self.end_kind(f.from)) };
            d.link(a, b, f.amount, color, Some(FlowNav::Txns(label, f.txns.clone())), tip);
        }
        Some(d)
    }

    /// The note shown instead of an empty chart.
    fn flow_empty(ui: &mut egui::Ui, msg: &str) {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(msg).color(MUTED));
        });
        ui.add_space(6.0);
    }

    /// Lays out and draws a diagram in the height `ui` has left; returns the
    /// band clicked.
    fn draw_sankey(&mut self, ui: &mut egui::Ui, d: Diagram) -> Option<FlowNav> {
        let Diagram { heads, mut nodes, links } = d;
        let ncols = heads.len().max(2);
        let mut cols: Vec<Vec<usize>> = vec![Vec::new(); ncols];
        for (i, n) in nodes.iter().enumerate() {
            cols[n.col.min(ncols - 1)].push(i);
        }
        for col in cols.iter_mut() {
            col.sort_by(|&a, &b| nodes[a].order.cmp(&nodes[b].order));
        }

        // Layout.
        let tallest = cols.iter().map(|c| c.len()).max().unwrap_or(1) as f32;
        // The chart fills the pane: what's left of it under the summary line.
        let height = (ui.available_height() - 30.0).max(90.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height + 26.0), Sense::hover());
        let label_w = (rect.width() * if ncols > 2 { 0.16 } else { 0.22 }).clamp(140.0, 260.0);
        let node_w = 14.0;
        let gap = 8.0;
        let area = Rect::from_min_max(egui::pos2(rect.left() + label_w, rect.top() + 22.0), egui::pos2(rect.right() - label_w, rect.bottom() - 4.0));
        let value = |n: &SNode| n.inflow.max(n.outflow);
        let mut k = cols
            .iter()
            .filter(|c| !c.is_empty())
            .map(|c| {
                let sum: f64 = c.iter().map(|&i| value(&nodes[i])).sum();
                (area.height() - gap * (c.len() as f32 - 1.0)) / sum.max(0.01) as f32
            })
            .fold(f32::INFINITY, f32::min);
        let col_x = |c: usize| area.left() + (area.width() - node_w) * c as f32 / (ncols as f32 - 1.0);
        // Small nodes are spread out so each keeps room for its label.
        // Where that would run past the bottom, the scale shrinks to fit (and
        // in a short pane, the room per label too).
        let label_room = (area.height() * 0.92 / tallest).clamp(2.0, 18.0);
        // In a short pane the gaps between bars shrink too.
        let gap = gap.min(area.height() * 0.25 / tallest).max(1.0);
        // Labels shrink with the room they have (and skip any that would overlap).
        let font_px = (label_room - 3.0).clamp(9.5, 13.0);
        let stack = |k: f32, col: &[usize]| -> (Vec<f32>, Vec<f32>, f32) {
            let hs: Vec<f32> = col.iter().map(|&i| (value(&nodes[i]) as f32 * k).max(2.0)).collect();
            let mut tops: Vec<f32> = Vec::with_capacity(hs.len());
            let mut y = 0.0f32;
            for j in 0..hs.len() {
                if j > 0 {
                    let prev_mid = tops[j - 1] + hs[j - 1] / 2.0;
                    y = y.max(prev_mid + label_room - hs[j] / 2.0);
                }
                tops.push(y);
                y += hs[j] + gap;
            }
            (hs, tops, (y - gap).max(0.0))
        };
        for _ in 0..12 {
            let used = cols.iter().map(|c| stack(k, c).2).fold(0.0f32, f32::max);
            if used <= area.height() + 0.5 {
                break;
            }
            k *= (area.height() / used).min(0.97);
        }
        let mut placed: Vec<(usize, Rect)> = Vec::new();
        for (c, col) in cols.iter().enumerate() {
            let (hs, tops, used) = stack(k, col);
            let y0 = area.top() + ((area.height() - used) / 2.0).max(0.0);
            for (j, &i) in col.iter().enumerate() {
                placed.push((i, Rect::from_min_size(egui::pos2(col_x(c), y0 + tops[j]), egui::vec2(node_w, hs[j]))));
            }
        }
        for (i, r) in placed {
            nodes[i].rect = r;
        }
        // Link ends: stacked down each node, in the other end's order.
        let mut out_off: Vec<f32> = nodes.iter().map(|n| n.rect.top()).collect();
        let mut in_off: Vec<f32> = nodes.iter().map(|n| n.rect.top()).collect();
        let mut starts = vec![0.0f32; links.len()];
        let mut ends = vec![0.0f32; links.len()];
        let mut by_from: Vec<usize> = (0..links.len()).collect();
        by_from.sort_by(|&a, &b| (links[a].from, nodes[links[a].to].rect.top()).partial_cmp(&(links[b].from, nodes[links[b].to].rect.top())).unwrap_or(std::cmp::Ordering::Equal));
        for &i in &by_from {
            starts[i] = out_off[links[i].from];
            out_off[links[i].from] += (links[i].amount as f32 * k).max(1.0);
        }
        let mut by_to: Vec<usize> = (0..links.len()).collect();
        by_to.sort_by(|&a, &b| (links[a].to, nodes[links[a].from].rect.top()).partial_cmp(&(links[b].to, nodes[links[b].from].rect.top())).unwrap_or(std::cmp::Ordering::Equal));
        for &i in &by_to {
            ends[i] = in_off[links[i].to];
            in_off[links[i].to] += (links[i].amount as f32 * k).max(1.0);
        }
        let steps = 28;
        let bands: Vec<Band> = (0..links.len())
            .map(|i| {
                let l = &links[i];
                let (x0, x1) = (nodes[l.from].rect.right(), nodes[l.to].rect.left());
                let xm = (x0 + x1) / 2.0;
                let h = (l.amount as f32 * k).max(1.0);
                let (y0, y1) = (starts[i], ends[i]);
                let (mut xs, mut tops, mut bots) = (Vec::new(), Vec::new(), Vec::new());
                for s in 0..=steps {
                    let t = s as f32 / steps as f32;
                    let u = 1.0 - t;
                    xs.push(u * u * u * x0 + 3.0 * u * u * t * xm + 3.0 * u * t * t * xm + t * t * t * x1);
                    let w = 3.0 * u * t * t + t * t * t;
                    let top = y0 + (y1 - y0) * w;
                    tops.push(top);
                    bots.push(top + h);
                }
                Band { flow: i, xs, tops, bots, color: l.color }
            })
            .collect();

        let pointer = ui.ctx().pointer_hover_pos().filter(|p| rect.contains(*p));
        // A bar under the pointer comes before the bands beside it.
        let on_node = pointer.and_then(|q| nodes.iter().position(|n| n.rect.expand2(egui::vec2(4.0, 1.0)).contains(q)));
        let hovered = if on_node.is_some() {
            None
        } else {
            pointer.and_then(|p| bands.iter().filter(|b| b.contains(p)).min_by(|a, b| links[a.flow].amount.total_cmp(&links[b.flow].amount)).map(|b| b.flow))
        };
        let p = ui.painter().clone();
        for (c, head) in heads.iter().enumerate() {
            let x = col_x(c);
            let (pos, align) = if c == 0 {
                (egui::pos2(x, rect.top() + 6.0), Align2::LEFT_TOP)
            } else if c + 1 == ncols {
                (egui::pos2(x + node_w, rect.top() + 6.0), Align2::RIGHT_TOP)
            } else {
                (egui::pos2(x + node_w / 2.0, rect.top() + 6.0), Align2::CENTER_TOP)
            };
            p.text(pos, align, *head, FontId::proportional(11.0), Color32::from_gray(110));
        }
        for b in &bands {
            let alpha = if hovered == Some(b.flow) {
                0.75
            } else if hovered.is_some() {
                0.18
            } else {
                0.42
            };
            p.add(b.mesh(b.color.gamma_multiply(alpha)));
        }

        // Nodes and labels: the first column's labels to its left, the last
        // column's to its right, middle columns' on a light chip to the right
        // (a label is left out where it would overlap the one above; its node
        // still tells on hover).
        let mut label_hits: Vec<(Rect, usize)> = Vec::new();
        for (c, col) in cols.iter().enumerate() {
            let mut last_y = f32::NEG_INFINITY;
            for &i in col {
                let nd = &nodes[i];
                p.rect_filled(nd.rect, 2.0, nd.color);
                let cy = nd.rect.center().y;
                let amount = value(nd);
                if cy - last_y >= font_px + 2.0 {
                    // Middle columns have the space up to the next column;
                    // where name and amount don't fit, the name alone (the
                    // amount still shows on hover).
                    let room = if c == 0 || c + 1 == ncols { label_w - 14.0 } else { (col_x(c + 1) - col_x(c)) * 0.8 };
                    let mut label = format!("{}  {}", nd.label, money_whole(amount));
                    let font = FontId::proportional(font_px);
                    if p.layout_no_wrap(label.clone(), font.clone(), Color32::BLACK).size().x > room {
                        label = nd.label.clone();
                    }
                    let mut job = egui::text::LayoutJob::simple_singleline(label, font, Color32::from_gray(30));
                    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                    let g = p.layout_job(job);
                    let pos = if c == 0 {
                        egui::pos2(nd.rect.left() - 8.0 - g.size().x, cy - g.size().y / 2.0)
                    } else {
                        egui::pos2(nd.rect.right() + 8.0, cy - g.size().y / 2.0)
                    };
                    let label_rect = Rect::from_min_size(pos, g.size());
                    if c != 0 && c + 1 != ncols {
                        p.rect_filled(label_rect.expand2(egui::vec2(4.0, 1.0)), 3.0, Color32::from_white_alpha(225));
                    }
                    p.galley(pos, g, Color32::from_gray(30));
                    label_hits.push((label_rect, i));
                    last_y = cy;
                }
            }
        }

        // Hover tells; a click on a bar or its label, or else on a band,
        // opens its transactions. A bar goes where its one band in goes (a
        // source, where its one band out goes).
        let on_node = on_node.or_else(|| pointer.and_then(|q| label_hits.iter().find(|(r, _)| r.contains(q)).map(|h| h.1)));
        let node_nav = |i: usize| -> Option<FlowNav> {
            let ins: Vec<&SLink> = links.iter().filter(|l| l.to == i).collect();
            let outs: Vec<&SLink> = links.iter().filter(|l| l.from == i).collect();
            match (ins.as_slice(), outs.as_slice()) {
                ([one], _) => one.nav.clone(),
                ([], [one]) => one.nav.clone(),
                _ => None,
            }
        };
        let resp = ui.interact(rect, ui.scope_id().with("flow_chart"), Sense::click());
        let (tip, nav) = if let Some(i) = on_node {
            let nd = &nodes[i];
            let (a, b) = (nd.inflow, nd.outflow);
            let mut tip = if a > 0.004 && b > 0.004 && (a - b).abs() > 0.005 {
                format!("{}: {} in, {} out", nd.label, money(a), money(b))
            } else {
                format!("{}: {}", nd.label, money(a.max(b)))
            };
            let nav = node_nav(i);
            if nav.is_some() {
                tip.push_str("\nClick to see these transactions");
            }
            (Some(tip), nav)
        } else if let Some(i) = hovered {
            (Some(links[i].tip.clone()), links[i].nav.clone())
        } else {
            (None, None)
        };
        let resp = if nav.is_some() { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
        let resp = match tip {
            Some(t) => resp.on_hover_text(t),
            None => resp,
        };
        let clicked = if resp.clicked() { nav } else { None };
        ui.add_space(4.0);
        clicked
    }

    /// The Flow tab: the chart alone, filling the rest of the screen (it
    /// scales to the window).
    pub(super) fn flow_tab(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size();
        let nav = ui
            .allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                ui.set_min_height(size.y);
                ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                self.flow_chart(ui)
            })
            .inner;
        if let Some(nav) = nav {
            self.flow_nav(nav);
        }
    }

    /// A band clicked: its transactions over the same dates, on the
    /// Transactions tab (exactly a transfer band's or a grouped band's
    /// transactions), or an account's register, with "Back to Flow". Every
    /// other filter is cleared first, so what the list shows is the band's
    /// transactions and nothing else, from the top.
    pub(super) fn flow_nav(&mut self, nav: FlowNav) {
        let back = (self.acct_filter, self.scope, self.date_filter);
        self.back_flow = Some(back);
        self.cat_filter = None;
        self.flow_ids = None;
        self.flow_accts = None;
        self.svc_filter = None;
        self.search.clear();
        self.status_filter = register::StatusFilter::Any;
        self.selected = None;
        self.reg_to_top = true;
        match nav {
            FlowNav::Txns(label, ids) => {
                self.reg_tab = register::RegTab::Transactions;
                self.flow_ids = Some((label, ids.into_iter().collect()));
            }
            FlowNav::Category(c) => {
                self.reg_tab = register::RegTab::Transactions;
                self.cat_filter = Some(c);
            }
            FlowNav::Categories(label, cats) => {
                let ids = self.view_txns_in(None, &cats);
                self.reg_tab = register::RegTab::Transactions;
                self.flow_ids = Some((label, ids));
            }
            // One account: its own register.
            FlowNav::Accounts(_, ids) if ids.len() == 1 => self.flow_nav(FlowNav::Register(ids[0])),
            FlowNav::Accounts(label, ids) => {
                // Accounts under one sidebar heading (a kind, else a group): that
                // heading, selected there, narrowed to these accounts if it holds
                // more. Otherwise each of them is highlighted in the sidebar.
                let accts: Vec<&Account> = ids.iter().filter_map(|i| self.ledger.account(*i)).collect();
                let same = |f: &dyn Fn(&Account) -> Scope| accts.first().map(|a| f(a)).filter(|s| accts.iter().all(|a| f(a) == *s));
                let scope = same(&|a| Scope::Kind(a.kind)).or_else(|| same(&|a| Scope::Group(a.kind.list_group())));
                if let Some(s) = scope {
                    let dates = self.date_filter;
                    self.open_scope(s);
                    self.date_filter = dates;
                    // (Opening the heading cleared it.)
                    self.back_flow = Some(back);
                    let under: Vec<u32> = self.ledger.accounts.iter().filter(|a| s.includes(a)).map(|a| a.id).collect();
                    if under.iter().any(|a| !ids.contains(a)) {
                        self.flow_accts = Some((label, ids));
                    }
                } else {
                    self.flow_accts = Some((label, ids));
                }
                self.reg_tab = register::RegTab::Transactions;
            }
            FlowNav::Account(id) | FlowNav::Register(id) => {
                let dates = self.date_filter;
                self.open_register(Some(id));
                self.date_filter = dates;
                self.reg_tab = if matches!(nav, FlowNav::Account(_)) { register::RegTab::Income } else { register::RegTab::Transactions };
                // (Opening the account's register cleared it.)
                self.back_flow = Some(back);
            }
        }
    }

    /// Under the filters, after a band was clicked: which transfers or
    /// accounts the list shows, and a way back to every transaction.
    pub(super) fn flow_pick_chip(&mut self, ui: &mut egui::Ui) {
        if let Some((label, ids)) = self.flow_accts.clone() {
            let names: Vec<String> = ids.iter().map(|a| self.ledger.account_name(*a)).collect();
            let mut clear = false;
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Only {label}: {}", names.join(", "))).strong().color(NAVY));
                if ui.small_button("Show All").on_hover_text("Show every account again (the dates stay)").clicked() {
                    clear = true;
                }
            });
            if clear {
                self.flow_accts = None;
            }
        }
        let Some((label, _)) = &self.flow_ids else { return };
        let what = format!("Only {label}");
        let mut clear = false;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(what).strong().color(NAVY));
            if ui.small_button("Show All").on_hover_text("Show every transaction again (the dates stay)").clicked() {
                clear = true;
            }
        });
        if clear {
            self.flow_ids = None;
        }
    }
}

/// The Flow tab's three views.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum FlowView {
    /// Income → accounts → transfers → categories → subcategories.
    Whole,
    /// Where the money went.
    Money,
    /// Transfers between accounts.
    Between,
}

/// Where a click on a band goes.
#[derive(Clone, Debug)]
pub(super) enum FlowNav {
    /// Exactly these transactions (what they are, their ids): a transfer band.
    Txns(String, Vec<u64>),
    /// One category's transactions (with its subcategories).
    Category(String),
    /// Several categories grouped as one band ("Other income", "Other
    /// spending"): the transactions in view under any of them (its name, the categories).
    Categories(String, Vec<String>),
    /// The income paid into an account: its register's Income tab.
    Account(u32),
    /// An account's register.
    Register(u32),
    /// Savings, Loan payments...: those accounts' transactions (its name, the accounts).
    Accounts(String, Vec<u32>),
}

/// A diagram ready to lay out: its column headings, nodes and links.
struct Diagram {
    heads: Vec<&'static str>,
    nodes: Vec<SNode>,
    links: Vec<SLink>,
}

/// A node: one bar in a column.
struct SNode {
    key: String,
    col: usize,
    label: String,
    color: Color32,
    /// Where it sits in its column (first added first, unless set).
    order: (usize, usize, String),
    inflow: f64,
    outflow: f64,
    rect: Rect,
}

/// A band from one node to another.
struct SLink {
    from: usize,
    to: usize,
    amount: f64,
    color: Color32,
    /// Where a click on it goes (nowhere for None).
    nav: Option<FlowNav>,
    tip: String,
}

impl Diagram {
    fn new(heads: Vec<&'static str>) -> Diagram {
        Diagram { heads, nodes: Vec::new(), links: Vec::new() }
    }

    /// The node with this key in this column, added if it isn't there yet.
    fn node(&mut self, key: &str, col: usize, label: &str, color: Color32) -> usize {
        if let Some(i) = self.nodes.iter().position(|n| n.key == key && n.col == col) {
            return i;
        }
        let order = (self.nodes.len(), 0, String::new());
        self.nodes.push(SNode { key: key.to_string(), col, label: label.to_string(), color, order, inflow: 0.0, outflow: 0.0, rect: Rect::NOTHING });
        self.nodes.len() - 1
    }

    fn link(&mut self, from: usize, to: usize, amount: f64, color: Color32, nav: Option<FlowNav>, tip: String) {
        self.nodes[from].outflow += amount;
        self.nodes[to].inflow += amount;
        self.links.push(SLink { from, to, amount, color, nav, tip });
    }
}

/// Income bands and nodes.
const INCOME: Color32 = Color32::from_rgb(0x2f, 0x9a, 0x5a);
/// Major spending categories, in turn (their subcategories share the color).
const MAJOR_COLORS: [Color32; 7] = [
    Color32::from_rgb(0xd9, 0x48, 0x6a),
    Color32::from_rgb(0xc9, 0x9a, 0x2e),
    Color32::from_rgb(0x3d, 0x7f, 0xd9),
    Color32::from_rgb(0x8a, 0x52, 0xe6),
    Color32::from_rgb(0xe0, 0x8a, 0x2c),
    Color32::from_rgb(0x2a, 0xa1, 0x9b),
    Color32::from_rgb(0x9c, 0x5b, 0x8e),
];
const SAVINGS: Color32 = Color32::from_rgb(0x23, 0x8b, 0x6e);
const LOAN: Color32 = Color32::from_rgb(0xb0, 0x6a, 0x2c);
const MOVED: Color32 = Color32::from_rgb(0x6b, 0x9e, 0xe8);
const UNSPENT: Color32 = Color32::from_gray(175);
const OTHER_GREY: Color32 = Color32::from_gray(140);

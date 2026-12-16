//! The Transfers tab's flow chart: a Sankey diagram of the money moved
//! between accounts over the register's dates, in a pane above the list whose
//! height the person drags (the chart scales to fit it). Accounts that sent
//! money are on the left, accounts that received it on the right (both in
//! sidebar order); each band's width is the dollars moved from one to the
//! other. Bands into a credit card (card payments) have their own color.
//! Hovering a band tells its total; clicking a transfer band lists only its
//! transactions below, clicking an income band opens its transactions.
//! With "Show where the money came from", two columns come first: income
//! sources (income categories) flowing into Gross Income, which flows into
//! the accounts the income was paid into, as in a classic income Sankey.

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

    /// The transactions of the band clicked (the list below shows only these).
    pub(super) fn flow_pick_txns(&self) -> Option<std::collections::HashSet<u64>> {
        let (from, to) = self.flow_pick?;
        let all = flows::transfer_flows(&self.ledger, |d| self.date_filter.keeps(d));
        Some(all.into_iter().find(|f| f.from == from && f.to == to).map(|f| f.txns.into_iter().collect()).unwrap_or_default())
    }


    /// Income sources for the chart: (label, full category name or "" for
    /// the grouped rest, account, amount), the largest 8 sources by name and
    /// the rest as "Other income".
    fn income_links(&self) -> Vec<(String, String, u32, f64)> {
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
        let mut out: Vec<(String, String, u32, f64)> = Vec::new();
        for (c, a, v) in raw {
            let (label, full) = if keep.contains(&c) { (leaf(&c), c.clone()) } else { ("Other income".to_string(), String::new()) };
            match out.iter_mut().find(|(l, f, acct, _)| *l == label && *f == full && *acct == a) {
                Some(e) => e.3 += v,
                None => out.push((label, full, a, v)),
            }
        }
        out
    }

    /// The chart, filling the height `ui` has; returns the band clicked.
    fn flow_chart(&mut self, ui: &mut egui::Ui) -> Option<FlowNav> {
        let (matched, unmatched) = self.shown_flows();
        let mut flows: Vec<Flow> = matched;
        if self.flow_unmatched {
            flows.extend(unmatched.iter().cloned());
        }
        let moved: f64 = flows.iter().filter(|f| f.from != End::Unmatched && f.to != End::Unmatched).map(|f| f.amount).sum();
        let count: usize = flows.iter().filter(|f| f.from != End::Unmatched && f.to != End::Unmatched).map(|f| f.count).sum();
        let card: f64 = flows.iter().filter(|f| matches!(f.from, End::Account(_)) && self.end_kind(f.to) == Some(AccountKind::CreditCard)).map(|f| f.amount).sum();
        let (un_n, un_amt): (usize, f64) = (unmatched.iter().map(|f| f.count).sum(), unmatched.iter().map(|f| f.amount).sum());
        let income = if self.flow_income { self.income_links() } else { Vec::new() };
        let gross: f64 = income.iter().map(|x| x.3).sum();

        // The summary line.
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(8.0);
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
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                let msg = if un_n > 0 {
                    "No transfers between accounts here, only unmatched ones (tick Show unmatched to see them)."
                } else {
                    "No income or transfers between accounts in these dates."
                };
                ui.label(RichText::new(msg).color(MUTED));
            });
            ui.add_space(6.0);
            return None;
        }

        // ---- The diagram as columns of nodes and links between them. ----
        // With income: [sources] → [Gross Income] → [accounts paid into, and
        // senders] → [receivers]. Without: [senders] → [receivers].
        #[derive(Clone, PartialEq)]
        enum Key {
            Source(String, String),
            Gross,
            Acct(End),
        }
        struct SNode {
            key: Key,
            col: usize,
            label: String,
            color: Color32,
            inflow: f64,
            outflow: f64,
            rect: Rect,
        }
        struct SLink {
            from: usize,
            to: usize,
            amount: f64,
            color: Color32,
            /// Where a click on it goes.
            nav: FlowNav,
            tip: String,
        }
        let with_income = !income.is_empty();
        let (acct_col, recv_col) = if with_income { (2, 3) } else { (0, 1) };
        let mut nodes: Vec<SNode> = Vec::new();
        let node = |nodes: &mut Vec<SNode>, key: Key, col: usize, label: String, color: Color32| -> usize {
            if let Some(i) = nodes.iter().position(|n| n.key == key && n.col == col) {
                return i;
            }
            nodes.push(SNode { key, col, label, color, inflow: 0.0, outflow: 0.0, rect: Rect::NOTHING });
            nodes.len() - 1
        };
        let mut links: Vec<SLink> = Vec::new();
        const INCOME: Color32 = Color32::from_rgb(0x2f, 0x9a, 0x5a);
        if with_income {
            let g = node(&mut nodes, Key::Gross, 1, "Gross Income".into(), INCOME);
            // Sources, largest first.
            let mut srcs: Vec<(String, String, f64)> = Vec::new();
            for (l, f, _, v) in &income {
                match srcs.iter_mut().find(|(a, b, _)| a == l && b == f) {
                    Some(e) => e.2 += v,
                    None => srcs.push((l.clone(), f.clone(), *v)),
                }
            }
            srcs.sort_by(|a, b| b.2.total_cmp(&a.2));
            for (l, f, v) in srcs {
                let s = node(&mut nodes, Key::Source(l.clone(), f.clone()), 0, l.clone(), INCOME);
                let tip = format!("{l} → Gross Income\n{}", money(v));
                let tip = format!("{tip}\nClick to see these transactions");
                let nav = if f.is_empty() { FlowNav::OtherIncome } else { FlowNav::Category(f.clone()) };
                links.push(SLink { from: s, to: g, amount: v, color: INCOME, nav, tip });
            }
            // Gross Income into each account, in sidebar order.
            let mut per_acct: Vec<(u32, f64)> = Vec::new();
            for (_, _, a, v) in &income {
                match per_acct.iter_mut().find(|(x, _)| x == a) {
                    Some(e) => e.1 += v,
                    None => per_acct.push((*a, *v)),
                }
            }
            per_acct.sort_by_key(|(a, _)| self.end_order(End::Account(*a)));
            for (a, v) in per_acct {
                let e = End::Account(a);
                let n = node(&mut nodes, Key::Acct(e), acct_col, self.end_name(e), kind_color(self.end_kind(e)));
                let tip = format!("Gross Income → {}\n{} paid in\nClick to see this income", self.end_name(e), money(v));
                links.push(SLink { from: g, to: n, amount: v, color: INCOME, nav: FlowNav::Account(a), tip });
            }
        }
        // Transfers: senders (in the accounts column) → receivers, sidebar order.
        let mut senders: Vec<End> = flows.iter().map(|f| f.from).collect();
        let mut receivers: Vec<End> = flows.iter().map(|f| f.to).collect();
        for v in [&mut senders, &mut receivers] {
            v.sort_by_key(|e| self.end_order(*e));
            v.dedup();
        }
        for e in &senders {
            node(&mut nodes, Key::Acct(*e), acct_col, self.end_name(*e), kind_color(self.end_kind(*e)));
        }
        for e in &receivers {
            node(&mut nodes, Key::Acct(*e), recv_col, self.end_name(*e), kind_color(self.end_kind(*e)));
        }
        for f in flows.iter() {
            let a = node(&mut nodes, Key::Acct(f.from), acct_col, self.end_name(f.from), kind_color(self.end_kind(f.from)));
            let b = node(&mut nodes, Key::Acct(f.to), recv_col, self.end_name(f.to), kind_color(self.end_kind(f.to)));
            let card = self.end_kind(f.to) == Some(AccountKind::CreditCard) && f.from != End::Unmatched;
            let what = if card { "card payment" } else { "transfer" };
            let tip = format!(
                "{} → {}\n{} in {} {what}{}\nClick to list them below",
                self.end_name(f.from),
                self.end_name(f.to),
                money(f.amount),
                f.count,
                if f.count == 1 { "" } else { "s" }
            );
            let color = if card { CARD_PAYMENT } else { kind_color(self.end_kind(f.from)) };
            links.push(SLink { from: a, to: b, amount: f.amount, color, nav: FlowNav::Transfer(f.from, f.to), tip });
        }
        // The accounts column keeps sidebar order: income-only accounts and
        // senders together.
        let order_of = |k: &Key| match k {
            Key::Acct(e) => self.end_order(*e),
            _ => (0, 0, String::new()),
        };
        for l in &links {
            nodes[l.from].outflow += l.amount;
            nodes[l.to].inflow += l.amount;
        }
        let ncols = if with_income { 4 } else { 2 };
        let mut cols: Vec<Vec<usize>> = vec![Vec::new(); ncols];
        for (i, n) in nodes.iter().enumerate() {
            cols[n.col].push(i);
        }
        for (c, col) in cols.iter_mut().enumerate() {
            if c == acct_col || c == recv_col {
                col.sort_by_key(|&i| order_of(&nodes[i].key));
            }
        }

        // Layout.
        let tallest = cols.iter().map(|c| c.len()).max().unwrap_or(1) as f32;
        // The chart fills the pane: what's left of it under the summary line.
        let height = (ui.available_height() - 30.0).max(90.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height + 26.0), Sense::hover());
        let label_w = (rect.width() * if with_income { 0.16 } else { 0.22 }).clamp(140.0, 260.0);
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
        let label_room = (area.height() / tallest).clamp(8.0, 18.0);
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
        for _ in 0..6 {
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

        let pointer = ui.ctx().pointer_hover_pos().filter(|p| area.expand(2.0).contains(*p));
        let hovered = pointer.and_then(|p| bands.iter().filter(|b| b.contains(p)).min_by(|a, b| links[a.flow].amount.total_cmp(&links[b.flow].amount)).map(|b| b.flow));
        let p = ui.painter().clone();
        let head = |c: usize| -> &'static str {
            match (with_income, c) {
                (true, 0) => "SOURCES",
                (true, 1) => "INCOME",
                (true, 2) | (false, 0) => "ACCOUNTS",
                _ => "TRANSFERRED TO",
            }
        };
        for c in 0..ncols {
            let x = col_x(c);
            let (pos, align) = if c == 0 {
                (egui::pos2(x, rect.top() + 6.0), Align2::LEFT_TOP)
            } else if c + 1 == ncols {
                (egui::pos2(x + node_w, rect.top() + 6.0), Align2::RIGHT_TOP)
            } else {
                (egui::pos2(x + node_w / 2.0, rect.top() + 6.0), Align2::CENTER_TOP)
            };
            p.text(pos, align, head(c), FontId::proportional(11.0), Color32::from_gray(110));
        }
        // The band whose transfers the list shows stands out.
        let picked = links.iter().position(|l| matches!(l.nav, FlowNav::Transfer(a, b) if self.flow_pick == Some((a, b))));
        for b in &bands {
            let focus = hovered == Some(b.flow) || picked == Some(b.flow);
            let alpha = if focus {
                0.75
            } else if hovered.is_some() || picked.is_some() {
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
        let mut node_tip: Option<String> = None;
        for (c, col) in cols.iter().enumerate() {
            let mut last_y = f32::NEG_INFINITY;
            for &i in col {
                let nd = &nodes[i];
                p.rect_filled(nd.rect, 2.0, nd.color);
                let cy = nd.rect.center().y;
                let amount = value(nd);
                if cy - last_y >= 17.0 {
                    let label = format!("{}  {}", nd.label, money_whole(amount));
                    let mut job = egui::text::LayoutJob::simple_singleline(label, FontId::proportional(13.0), Color32::from_gray(30));
                    // Middle columns have the space up to the next column.
                    let room = if c == 0 || c + 1 == ncols { label_w - 14.0 } else { (col_x(c + 1) - col_x(c)) * 0.8 };
                    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                    let g = p.layout_job(job);
                    let pos = if c == 0 {
                        egui::pos2(nd.rect.left() - 8.0 - g.size().x, cy - g.size().y / 2.0)
                    } else {
                        egui::pos2(nd.rect.right() + 8.0, cy - g.size().y / 2.0)
                    };
                    if c != 0 && c + 1 != ncols {
                        p.rect_filled(Rect::from_min_size(pos, g.size()).expand2(egui::vec2(4.0, 1.0)), 3.0, Color32::from_white_alpha(225));
                    }
                    p.galley(pos, g, Color32::from_gray(30));
                    last_y = cy;
                }
                if pointer.is_some_and(|q| nd.rect.expand2(egui::vec2(4.0, 1.0)).contains(q)) {
                    node_tip = Some(match &nd.key {
                        Key::Gross => format!("Gross income {}", money(nd.inflow)),
                        Key::Source(l, _) => format!("{l}: {} of income", money(nd.outflow)),
                        Key::Acct(_) if nd.inflow > 0.004 && nd.outflow > 0.004 => {
                            format!("{}: {} in, {} sent on", nd.label, money(nd.inflow), money(nd.outflow))
                        }
                        Key::Acct(_) if nd.inflow > 0.004 => format!("{} received {}", nd.label, money(nd.inflow)),
                        Key::Acct(_) => format!("{} sent {}", nd.label, money(nd.outflow)),
                    });
                }
            }
        }

        // Hover tells; a click on a band opens its transactions.
        let resp = ui.interact(area, ui.scope_id().with("flow_chart"), Sense::click());
        let mut clicked = None;
        if let Some(i) = hovered {
            let l = &links[i];
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(l.tip.clone());
            if resp.clicked() {
                clicked = Some(l.nav.clone());
            }
        } else if let Some(t) = node_tip {
            resp.on_hover_text(t);
        }
        ui.add_space(4.0);
        clicked
    }

    /// The Transfers tab's upper pane: the chart, sized to the pane, and a
    /// bar under it to drag the list up or down (double-click: back to the
    /// standard height).
    pub(super) fn transfers_pane(&mut self, ui: &mut egui::Ui) {
        const MIN_PANE: f32 = 140.0;
        // The list keeps at least this much room under the bar.
        const MIN_LIST: f32 = 150.0;
        let w = ui.available_width();
        let max_h = (ui.available_height() - MIN_LIST).max(MIN_PANE);
        let h = self.flow_pane_h.clamp(MIN_PANE, max_h);
        let nav = ui
            .allocate_ui_with_layout(egui::vec2(w, h), Layout::top_down(Align::Min), |ui| {
                ui.set_min_height(h);
                ui.set_max_height(h);
                ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                self.flow_chart(ui)
            })
            .inner;
        // The bar: a line with a grip in the middle.
        let (bar, resp) = ui.allocate_exact_size(egui::vec2(w, 12.0), Sense::click_and_drag());
        let active = resp.hovered() || resp.dragged();
        let p = ui.painter();
        p.hline(bar.x_range(), bar.center().y, Stroke::new(1.0, if active { ACCENT } else { LINE }));
        let grip = Rect::from_center_size(bar.center(), egui::vec2(44.0, 6.0));
        p.rect_filled(grip, 3.0, if active { ACCENT } else { Color32::from_gray(190) });
        let resp = resp.on_hover_cursor(egui::CursorIcon::ResizeVertical).on_hover_text("Drag to give the chart or the list more room; double-click for the standard size");
        if resp.dragged() {
            self.flow_pane_h = (h + resp.drag_delta().y).clamp(MIN_PANE, max_h);
        } else if resp.double_clicked() {
            self.flow_pane_h = FLOW_PANE_DEFAULT;
        } else {
            self.flow_pane_h = h;
        }
        if let Some(nav) = nav {
            self.flow_nav(nav);
        }
        self.flow_pick_chip(ui);
    }

    /// A band clicked: a transfer band lists only its transfers below (again:
    /// all of them); an income band opens its transactions over the same dates.
    pub(super) fn flow_nav(&mut self, nav: FlowNav) {
        // An income band leaves the Transfers tab: remember it for "Back to Transfers".
        let back = (self.acct_filter, self.scope, self.date_filter);
        if !matches!(nav, FlowNav::Transfer(..)) {
            self.back_flow = Some(back);
        }
        match nav {
            FlowNav::Transfer(a, b) => {
                self.flow_pick = if self.flow_pick == Some((a, b)) { None } else { Some((a, b)) };
            }
            FlowNav::Category(c) => {
                self.reg_tab = register::RegTab::Transactions;
                self.cat_filter = Some(c);
            }
            FlowNav::OtherIncome => self.reg_tab = register::RegTab::Income,
            FlowNav::Account(id) => {
                let dates = self.date_filter;
                self.open_register(Some(id));
                self.date_filter = dates;
                self.reg_tab = register::RegTab::Income;
                // (Opening the account's register cleared it.)
                self.back_flow = Some(back);
            }
        }
    }

    /// Under the bar, when a transfer band was clicked: which accounts the
    /// list shows, and a way to list every transfer.
    pub(super) fn flow_pick_chip(&mut self, ui: &mut egui::Ui) {
        let Some((a, b)) = self.flow_pick else { return };
        let mut clear = false;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(format!("Listing transfers {} → {} only", self.end_name(a), self.end_name(b))).color(ACCENT).strong());
            if ui.small_button("Show All Transfers").clicked() {
                clear = true;
            }
        });
        if clear {
            self.flow_pick = None;
        }
    }
}

/// Where a click on a band goes.
#[derive(Clone, Debug)]
pub(super) enum FlowNav {
    /// Transfers from one account to another.
    Transfer(End, End),
    /// One income category's transactions.
    Category(String),
    /// The income categories grouped as "Other income": the Income tab.
    OtherIncome,
    /// The income paid into an account: its register's Income tab.
    Account(u32),
}

/// The chart pane's standard height.
pub(super) const FLOW_PANE_DEFAULT: f32 = 380.0;

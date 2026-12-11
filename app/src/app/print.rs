//! Printing a report: the report is laid out as a print-ready page (title,
//! date range and the table) and opened, where the system's
//! Print window comes up straight away.

use super::*;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

impl App {
    /// Lays the report out for printing and opens it with the Print window.
    /// `folded`: the open report, printed with its categories folded as on screen.
    pub(super) fn print_report(&mut self, name: &str, description: &str, kind: ReportKind, opts: &ReportOpts, period: Period, folded: bool) {
        let (from, to) = super::qreports::report_range(period, &self.ledger);
        let table = self.report_table(kind, opts, from, to, folded);
        let mut rows_html = String::new();
        for (i, row) in table.rows.iter().enumerate() {
            let class = if table.bold.contains(&i) { " class=\"total\"" } else { "" };
            rows_html += &format!("<tr{class}>");
            for (j, cell) in row.iter().enumerate() {
                let num = if j > 0 { " class=\"num\"" } else { "" };
                // Subcategories keep their indent (six spaces a level).
                let depth = (cell.len() - cell.trim_start().len()) / 6;
                let style = match (j > 0 && cell.starts_with('-'), j == 0 && depth > 0) {
                    (true, _) => " style=\"color:#c0262b\"".to_string(),
                    (_, true) => format!(" style=\"padding-left:{}px\"", 8 + depth * 18),
                    _ => String::new(),
                };
                rows_html += &format!("<td{num}{style}>{}</td>", esc(cell.trim_start()));
            }
            rows_html += "</tr>";
        }
        let head_html: String = table
            .header
            .iter()
            .enumerate()
            .map(|(j, h)| format!("<th{}>{}</th>", if j > 0 { " class=\"num\"" } else { "" }, esc(h).replace('\n', "<br>")))
            .collect();
        let html = format!(
            r#"<!doctype html>
<html><head><meta charset="utf-8"><title>{title}</title>
<style>
  @page {{ margin: 0.6in; }}
  body {{ font-family: -apple-system, "Helvetica Neue", Helvetica, Arial, sans-serif; color: #1d1d1f; font-size: 11pt; margin: 24px; }}
  .top {{ display: flex; justify-content: space-between; align-items: baseline; border-bottom: 1px solid #ccc; padding-bottom: 8px; }}
  h1 {{ font-size: 20pt; font-weight: 500; margin: 0; }}
  .app {{ color: #888; font-size: 9pt; }}
  .sub {{ color: #555; margin: 6px 0 2px; }}
  .range {{ color: #555; font-size: 10pt; margin-bottom: 14px; }}
  table {{ border-collapse: collapse; width: 100%; font-size: 10pt; }}
  th {{ text-align: left; font-weight: 500; color: #666; text-transform: uppercase; letter-spacing: 0.06em; font-size: 8pt; border-bottom: 1px solid #c9cfa8; padding: 6px 8px; }}
  td {{ padding: 5px 8px; border-bottom: 1px solid #eee; }}
  tr:nth-child(even) td {{ background: #f6f6f6; }}
  .num {{ text-align: right; font-variant-numeric: tabular-nums; }}
  tr.total td {{ font-weight: 600; border-top: 1px solid #999; background: #fff; }}
  .foot {{ margin-top: 16px; color: #999; font-size: 8pt; }}
  tr {{ page-break-inside: avoid; }}
</style></head>
<body onload="window.print()">
  <div class="top"><h1>{title}</h1><span class="app">Checken</span></div>
  <div class="sub">{desc}</div>
  <div class="range">{range_label}: {from} – {to}</div>
  <table><thead><tr>{head}</tr></thead><tbody>{rows}</tbody></table>
  <div class="foot">Printed {printed}</div>
</body></html>"#,
            title = esc(name),
            desc = esc(description),
            range_label = esc(&period.label()),
            from = fmt_date(from),
            to = fmt_date(to),
            head = head_html,
            rows = rows_html,
            printed = chrono::Local::now().format("%B %-d, %Y at %-I:%M %p"),
        );
        // Printed reports go in a private folder inside Checken's own data
        // folder, never a shared one like /tmp: only the person can read them,
        // and nobody else can plant a link there to redirect the write.
        let dir = crate::model::data_path().with_file_name("Print");
        let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
        let path = dir.join(format!("{}.html", safe.trim()));
        // A screenshot run never writes files.
        if self.shot.is_some() {
            return;
        }
        let written = crate::model::private_dir(&dir)
            .map_err(std::io::Error::other)
            .and_then(|_| crate::model::write_private(&path, html.as_bytes()));
        if let Err(e) = written {
            self.status = format!("Couldn't prepare the report for printing: {e}");
            return;
        }
        self.status = match open_file(&path) {
            Ok(()) => format!("Opened “{name}” for printing. Choose your printer in the Print window."),
            Err(e) => format!("Couldn't open the report for printing: {e}"),
        };
    }

    /// File > Print Report: prints the open report, or the one selected in the list.
    pub(super) fn print_current(&mut self) {
        if self.view != View::Reports {
            self.status = "Open a report, then choose Print.".into();
            return;
        }
        if let Some(e) = self.report_open.and_then(|k| self.report_entry(k)) {
            let (kind, period, opts) = (self.report, self.period, self.report_opts.clone());
            self.print_report(&e.name, &e.description, kind, &opts, period, true);
        } else if let Some(e) = self.report_sel.and_then(|k| self.report_entry(k)) {
            self.print_report(&e.name, &e.description, e.kind, &e.opts, e.period, false);
        } else {
            self.status = "Select a report to print.".into();
        }
    }
}

/// Opens a file with the app the system uses for it.
fn open_file(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(path).spawn().map(|_| ())
}

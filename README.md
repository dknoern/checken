<p align="center">
  <img src="app/docs/images/splash.png" alt="Checken — Powering-Up Your Personal Finance" width="280">
</p>

<h1 align="center">Checken</h1>

<p align="center">
  A friendly desktop app for keeping track of your money: accounts, transactions, budgets and reports.<br>
  Runs on macOS, Windows and Linux. Your data stays on your computer.
</p>

<p align="center">
  <a href="https://dknoern.github.io/checken/"><b>Website &amp; downloads</b></a> ·
  <a href="https://github.com/dknoern/checken"><b>Source code on GitHub</b></a>
</p>

<p align="center">
  <img src="app/docs/images/register.png" alt="All Transactions register" width="820">
</p>

---

## What it does

- **Accounts in one place** — checking, savings, credit cards, cash, brokerage and loans, grouped
  in the sidebar under Banking, Investing and Property & Debt, with balances and a running total.
- **A transaction register** — enter, edit, split, copy and delete transactions; filter by date,
  account and status; search every column; mark items cleared and reconcile.
- **Categories and subcategories** — organise spending and income with a hierarchy such as
  `Auto:Fuel`; totals roll up to the parent.
- **Budgets** — plan each category for the month and see progress bars turn orange and red as
  you get close to (or over) the limit.
- **Reports** — saved reports plus standard ones (Budget, Summary, Comparison, Net Worth), with
  charts, details, printing and export.
- **Money Flow** — a Sankey chart of where your money came from and where it went: income into
  spending categories and subcategories, savings and loan payments.
- **Import** — Quicken CSV exports, Mint.com and Fidelity Full View CSV files, and bank or brokerage QFX/OFX downloads,
  with a preview and a duplicate check before anything is added.
- **Bank connections (optional)** — download new transactions straight from your bank through
  [Plaid](https://plaid.com), using a small server you run yourself.
- **Backups** — save a backup to any file and restore from it later.

## A quick tour

| Home | Budgets |
| --- | --- |
| <img src="app/docs/images/home.png" alt="Home dashboard: budget, income and expense, net worth, spending by category and recent transactions"> | <img src="app/docs/images/budget.png" alt="Budgets: monthly plan with progress bars"> |
| **Reports** | **Categories** |
| <img src="app/docs/images/report.png" alt="Monthly Spending report"> | <img src="app/docs/images/categories.png" alt="Categories with subcategories"> |

- **Home** is a dashboard of cards, like Quicken's:
  - this month's budget;
  - income and expenses for the last three months;
  - net worth over the last year;
  - spending by category;
  - recent transactions, which you can search, sort by any column and scroll through;
  - account balances, top spending payees, and uncategorized transactions.
- **Budgets** lets you type a plan for each category, copy last month's budget, or start from
  last month's actual spending.
- **Reports** opens a chart and a detail table for any date range; *Edit* changes what a report
  shows.
- **Categories** adds, renames and nests categories, and shows how often each one is used.

### Money Flow

<p align="center">
  <img src="app/docs/images/flow.png" alt="Flow tab: a Sankey chart of income flowing into spending categories, subcategories, savings and loan payments" width="820">
</p>

The **Flow** tab (on any register) shows where your money went as a Sankey chart: income sources
such as your salary, dividends and interest flow into *Money In*, then out to each major spending
category and on to its subcategories, with savings, loan payments and anything left unspent
alongside. Pick any date range and set of accounts; click a band to see the transactions behind
it. *Between Accounts* switches to the transfers from one account to another.

## Getting started

When you first open Checken it fills itself with **sample data** so you can look around. When
you're ready to use your own money:

1. Choose **File ▸ Purge All Data…** and pick **Empty** to start fresh (see below).
2. Add your accounts with the **+** button in the sidebar (or **File ▸ New Account…**, ⇧⌘A).
3. Enter transactions with **New** at the bottom of the register (⌘N), or bring them in with
   **File ▸ Import**.

### Handy shortcuts (macOS)

| Shortcut | Action |
| --- | --- |
| ⌘1 – ⌘5 | Home, All Transactions, Reports, Budgets, Categories |
| ⌘N | New transaction |
| ⇧⌘A | New account |
| ⇧⌘I | Import a Quicken CSV file |
| ⇧⌘B | Save a backup |
| ⌘R | Update all bank accounts |
| ⌃⌘S | Show or hide the sidebar |

On Windows and Linux the same commands are in the **⋯** menu at the top of the sidebar.

## Importing from Quicken, Mint or your bank

**File ▸ Import** offers:

- **Bank or Brokerage File (QFX, OFX)…** — the file your bank's website gives you for
  "Quicken" or "Money" downloads.
- **Quicken CSV File…** — a transaction export from Quicken for Mac.
- **Mint.com File (CSV)…** — Mint's transaction export.
- **Fidelity Full View File (CSV)…** — the "Spending Transactions" download from Fidelity Full View.

Checken shows a preview first: which accounts the transactions go into (new or existing), how
many are new, and which look like duplicates. Nothing changes until you confirm, and a safety
copy of your data is saved before the import. If something slipped through twice,
**File ▸ Remove Duplicate Imports…** finds and removes the repeats.

## Connecting a bank with Plaid (optional)

Checken can download transactions from your bank through Plaid, using the optional Bank Sync
subscription ($2/month, paid with Stripe). The Plaid keys and bank access tokens live **only on
Checken's bank server** at `https://api.checken.org` (based on Plaid's
[Quickstart](https://plaid.com/docs/quickstart/); its own README explains running it on AWS or
locally). Checken never sees them.

1. Checken uses `https://api.checken.org` unless you set another server. Developers running
   the server on their own computer set `http://localhost:8000` in **Bank Connections**.
2. In Checken choose **File ▸ Connect a Bank Account (Plaid)…** and sign in to your bank in the
   window that opens.
3. Pick which Checken account each bank account should fill (or let Checken create new ones).
4. Press **⟳** in the sidebar (⌘R) whenever you want the latest transactions.

**File ▸ Bank Connections (Plaid)…** lets you change the server address, see each connection,
and unlink a bank.

## Where your data is kept

| System | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/Checken/` |
| Windows and Linux | `~/.checken/` (in your home folder) |

Everything is in `ledger.json` in that folder, saved automatically as you work, along with
safety copies made before imports and restores. **Checken ▸ Settings…** (⌘,, or the ⋯ menu)
shows exactly where it is, whether it's encrypted and when it was last saved, with **Show in
Finder**. **Change…** moves the data file and its safety copies to a `Checken` folder inside any
folder you pick (another drive, a cloud folder); **Reset** moves them back. Settings also picks
the folder **Save a Backup…** opens in. Use **File ▸ Save a Backup…** to keep a copy somewhere else.

`ledger.json` and its safety copies are **encrypted** (AES-256-GCM). The key is kept in your
computer's password store (the macOS Keychain, Windows Credential Manager, or the Linux keyring),
so Checken opens them without a password, but a copied file can't be read anywhere else. After an
update, the Mac may ask once whether Checken may use the Keychain: choose **Always Allow**.

Backups can be **protected with a password** (tick the box in **Save a Backup…**). A protected
backup opens on any computer, but only with its password, and nobody can recover a forgotten one.
Without a password, a backup is plain, readable JSON.

### Purge All Data (for developers)

**File ▸ Purge All Data…** erases Checken's data folder and starts over, either empty or with
the sample data. You have to tick *"I understand this can't be undone"* before it will run.
Backups you saved elsewhere and banks connected on your Plaid server aren't touched. This is a
developer convenience and may be removed in a future release.

## Installing

The easiest way: download Checken from its website, **https://dknoern.github.io/checken/**,
which always offers the newest build for macOS, Windows and Linux. The site's source is in
`app/site/`, and the Build workflow publishes it to GitHub Pages on every push to `main`.


Ready-made installers are attached to each run of the GitHub **Build** workflow
(*Actions ▸ the latest run ▸ Artifacts*), and to each release when a version tag such as
`v0.2.0` is pushed:

| System | File | How to install |
| --- | --- | --- |
| macOS (Apple silicon and Intel) | `Checken-<version>.dmg` | Open it and drag Checken into Applications. |
| Windows | `Checken-Setup-<version>.exe` | Run the installer (adds Start menu and desktop shortcuts and an uninstaller). |
| Debian / Ubuntu | `checken_<version>_amd64.deb` | `sudo apt install ./checken_<version>_amd64.deb` |
| Other Linux | `Checken-<version>-linux-x86_64.tar.gz` | Unpack it and run `Checken`. |

The app isn't notarized by Apple or signed for Microsoft yet. On a Mac, a downloaded copy shows
"“Checken” can't be opened because Apple cannot check it for malicious software". Click **OK**, then
open **System Settings ▸ Privacy & Security**, scroll to "Checken was blocked…", click **Open Anyway**
and confirm (on macOS 14 and earlier, right-click Checken in Applications ▸ **Open** also works).
That's needed once per download. Windows SmartScreen may ask you to choose **More info ▸ Run anyway**.

To make the warning go away for everyone, the Mac build has to be signed with a Developer ID and
notarized by Apple, which needs an [Apple Developer Program](https://developer.apple.com/programs/)
membership. Once you have one, add these repository secrets (Settings ▸ Secrets and variables ▸
Actions) and the GitHub build signs, notarizes and staples every .dmg by itself:

| Secret | What it is |
| --- | --- |
| `MACOS_CERTIFICATE` | Your "Developer ID Application" certificate exported from Keychain Access as a .p12, base64-encoded (`base64 -i cert.p12 \| pbcopy`) |
| `MACOS_CERTIFICATE_PASSWORD` | The password you gave the .p12 |
| `MACOS_SIGNING_IDENTITY` | Its name, e.g. `Developer ID Application: Your Name (TEAMID)` |
| `APPLE_ID`, `APPLE_TEAM_ID` | Your Apple Account email and 10-character team ID |
| `APPLE_APP_PASSWORD` | An app-specific password from account.apple.com |

`app/scripts/make-dmg.sh` does the same on your own Mac when `MACOS_SIGNING_IDENTITY` and either
`NOTARY_PROFILE` (from `xcrun notarytool store-credentials`) or the three `APPLE_…` values are set.

## Building it yourself

Checken is written in Rust with [egui](https://github.com/emilk/egui). You'll need
[Rust](https://rustup.rs) installed.

```sh
cd app
cargo run --release          # build and open Checken
cargo test                   # run the tests
```

Making installers:

```sh
cd app
./scripts/make-dmg.sh                   # macOS: dist/Checken.dmg (UNIVERSAL=1 for Apple silicon + Intel)
./scripts/make-windows-linux.sh         # Windows .exe and Linux .deb/.tar.gz, built in Docker
```

The Windows/Linux script needs Docker running (for example `colima start` on a Mac). On a small
Docker machine it builds one piece at a time; set `CARGO_BUILD_JOBS=4` on a bigger one.

To take a picture of the window without changing any data (useful for docs and checks):

```sh
./target/release/Checken --screenshot shot.png
POCKET_LEDGER_VIEW=budget ./target/release/Checken --screenshot budget.png   # home, reports, categories…
```

### Command-line options

Run these with Checken closed. In an installed Mac app, the program is
`/Applications/Checken.app/Contents/MacOS/Checken`; in a build, it's `./target/release/Checken`.

```sh
Checken --decrypt ~/Desktop/ledger-readable.json                 # readable copy of your data file
Checken --decrypt out.json "Checken Backup 2026-12-05.json"      # …or of a backup / safety copy
Checken --encrypt ~/Desktop/ledger-readable.json                 # make an edited copy your data again
Checken --backup ~/Documents/checken-backup.json                 # save a plain backup
Checken --backup ~/Documents/checken-backup.json --password      # save a password-protected backup
```

- `--decrypt <out.json> [<in.json>]` writes a readable copy of the data file, or of the file you
  name (it asks for a protected backup's password). It won't overwrite an existing file. The copy
  **isn't encrypted**, so delete it when you're done.
- `--encrypt <in.json>` makes a readable ledger file (one `--decrypt` wrote) Checken's data file
  again, encrypted. Your current data is kept first as `ledger before --encrypt <time>.json`.
- `--backup <file.json> [--password]` saves a backup, optionally asking for a password (8+ characters,
  typed twice).
- For scripts and testing, these settings can be given as environment variables:
  - `CHECKEN_PASSWORD` supplies the password instead of asking.
  - `CHECKEN_DATA_DIR` uses another data folder instead of the real one.
  - `CHECKEN_KEYCHAIN_SERVICE` uses another Keychain entry instead of the real one.

### Project layout

| Path | What's there |
| --- | --- |
| `app/src/` | The app: `model.rs` (accounts, transactions, saving), `app/` (screens and menus), `import.rs` and `qfx.rs` (importers), `plaid.rs` (bank connections) |
| `app/assets/icon.png` | The app icon (replace it and rebuild to change the icon) |
| `app/scripts/` | Installer scripts for macOS, Windows and Linux |
| `app/MECHANICS.md` | Detailed notes on how imports, Plaid syncing and other features behave |
| `.github/workflows/build.yml` | Builds all three installers on every push |

## A note on the name

Checken is an independent personal-finance app inspired by classic desktop money managers. It
isn't affiliated with or endorsed by Quicken Inc. or Intuit; "Quicken" and "Mint" are named only
to describe the files Checken can import.

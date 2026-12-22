# Checken security review

**Date:** 2026-12-05
**Scope:** the desktop app in `app/` (at commit `c43e5e3`), the GitHub Actions workflow and the build scripts.

**Bottom line:** no finding lets a remote attacker take over the app or steal bank data. There are two medium issues, a confirmed crash bug, and some smaller fixes.

## What was reviewed

The code that faces the network or takes untrusted input:

- the bank-server client and the local Plaid Link server (`src/plaid.rs`)
- the Plaid Link window on the Mac (`src/app/link_window.rs`)
- the update checker (`src/update.rs`, `src/app/updates.rs`)
- the QFX/OFX and CSV importers (`src/qfx.rs`, `src/import.rs`, `src/app/importer.rs`)
- backup save and restore (`src/app/filemenu.rs`)
- printing (`src/app/print.rs`)
- data storage (`src/model.rs`)
- the workflow and build scripts (`.github/workflows/build.yml`, `app/scripts/`, `app/site/`)

## What's already done well

- Requests carry the key inside curl's input rather than on the command line, with values escaped.
- Bank access tokens stay on the server.
- Payment and portal links must start with `https://`.
- Printed reports escape their HTML.
- Changing the bank server clears the key.
- Only http/https links are ever opened.
- Nothing runs code that came from the network.

## Medium

### 1. Restoring a backup someone sends you can link your banks to their account

**Where:** `src/app/filemenu.rs:226`, `src/plaid.rs:91`

A backup is the whole ledger, including the bank server address (`server_url`) and the Bank Sync key (`subscriber_key`). If someone talks a user into restoring a "backup" that contains the attacker's own key, every bank the user connects afterwards is stored under the attacker's account. The attacker can then download those transactions.

The reverse also applies: every backup written to Documents (often synced to the cloud) carries the user's own key. The comment on `PlaidData` says "(no secrets)", but the key is a secret.

**Fix:** leave out `subscriber_key` and `server_url` when saving a backup (for example `#[serde(skip)]` on a backup-specific type). When restoring, keep the current values instead of the file's.

### 2. Other people on a shared Linux computer can read the data and printed reports

**Where:** `src/model.rs:321` (saving), `src/app/print.rs:146` (printing)

- `ledger.json` is written with default permissions (0644), so it's readable by everyone. On the Mac that's fine because `~/Library` is private. On Linux, `~/.checken` is readable by other users wherever home folders are 0755, which was Ubuntu's default before 21.04. The file holds the full financial history and the Bank Sync key.
- Printed reports go to `/tmp/Checken Print/` on Linux, a shared folder. Another user can read them, or can create that folder first with a link inside that makes the next print overwrite one of your files.

**Fix:** create the data folder as 0700 and files as 0600 on Unix. Print into a private folder made fresh each time, such as `tempfile::tempdir()` or one under the data folder.

## Low (confirmed bug)

### 3. A crafted QFX file crashes the app

**Where:** `src/qfx.rs:67`

`text.to_uppercase().find("<OFX>")` finds a position in the upper-cased text and then uses it to cut the original text. Upper-casing can change the length of some characters.

Reproduced: a file starting with `ﬀ` (U+FB00) followed by a lowercase `<ofx>` panics with:

```
start byte index 2 is not a char boundary; it is inside 'ﬀ' (bytes 0..3 of string)
```

Any unsaved changes would be lost.

**Fix:** use a case-insensitive search that returns positions in the original text, for example `text.char_indices()` with `eq_ignore_ascii_case` against `<OFX>`.

## Low / hardening

### 4. The local Plaid Link server doesn't check where requests come from

**Where:** `src/plaid.rs:877`

On Windows and Linux, Link opens in the normal browser, so any web page could guess the port and POST to `/done` or `/exit`. The worst outcomes are cancelling the connection or attaching a different bank connection.

**Fix:** add a random secret to the path (`/{nonce}/done`).

### 5. Server values are put into URLs and the Link page without checks

**Where:** `src/plaid.rs:581`, `639`, `721`, `885`

`item_id` goes into URL paths without encoding, and the link token only has `"` removed before it goes into the page. This is only a problem if the server, or a restored backup's `items`, is hostile.

**Fix:** check that ids and tokens contain only `[A-Za-z0-9_-]`.

### 6. The update check follows redirects to any protocol

**Where:** `src/update.rs:30`

curl follows redirects without `--proto =https`. The download link always points to checken.org, so the most an attacker could do is fake an "update available" message.

**Fix:** add `--proto =https` to the curl arguments.

### 7. Build and release chain

- `permissions: contents: write` is set for the whole workflow, so build jobs on every branch push run third-party actions with write access. Give write access only to the `release` job.
- Pin actions to commit SHAs rather than tags such as `@v4` or `@stable`, and pin the `rust:1-bookworm` image to a digest.
- The Mac build is now signed with a Developer ID and notarized (when the Apple secrets are set; otherwise it falls back to ad-hoc signing). The Windows installer still isn't signed, so Windows users can't tell a real installer from a fake one, and they learn to click past SmartScreen warnings. Authenticode signing (Windows) is worth it once there's a paying audience.

### 8. Dependency vulnerabilities weren't checked

`cargo-audit` wasn't installed, so the crates weren't checked for known advisories.

**Fix:** run `cargo install cargo-audit && cargo audit`, and consider adding it to CI.

## Not covered

The bank server (`api.checken.org`) isn't in this repo. Most of the real risk lives there: key handling, item ownership checks, the rate limit on email sign-in codes, and the Stripe webhook. That needs its own review.

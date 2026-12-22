# Checken mechanics sheet

## Import (File > Import > Quicken CSV File… / Mint.com File (CSV)…)

### Where the rules come from

The Quicken app's executable is a small launcher; the code lives in
`Quicken.app/Contents/Frameworks/QFramework.framework/QFramework` (a universal binary).
Ghidra's decompiler can't run on this Mac (its macOS download leaves out the decompiler
program), so functions were read with the built-in decompiler (arm64 addresses) and, because
that one shows Objective-C calls only as numbers, with the system disassembler on the Intel
copy of the same code, which names every selector and string (x86_64 addresses).

| Function | arm64 | x86_64 | What it tells us |
|---|---|---|---|
| `-[CSVParser initWithString:separator:hasHeader:fieldNames:]` | — | 0xe8179e | Separator may not be empty, `"` or a line break |
| `-[CSVParser parseRecord]` / `parseField` / `parseEscaped` / `parseTextData` / `parseLineSeparator` | — | 0xe81ebb / 0xe820df / 0xe82201 / 0xe824cd / 0xe82450 | Standard quoted CSV (below) |
| `-[CSVParser parseHeader]` | — | 0xe81dcc | First line holds the column names |
| `BaseImportController.defaultParseCSV(stringContents:)` | — | 0x18289e0 | Transaction import uses separator "," and hasHeader = YES |
| `CSVRowProcessor.Result.resultTrimmedAndCoalescedWhitespace()` | — | 0x1828c30 | Values trimmed, runs of whitespace made one space |
| `-[SecurityPriceHistoryCSVImportWindowController parseFileURL:withError:]` | 0x4f3fa0 (ev_6b583a99…) | 0x673d98 | Quicken's readable CSV import: header names compared ignoring case; date formats and their order; grouping separator removed before reading amounts; error messages |
| sample-CSV writer (Swift, name stripped) | — | 0x187efc0 | Transaction CSV columns: Date, Payee, FI Payee, Amount, Transaction Type, Category, Account, Tags, Notes |
| `-[FlexReportSnapshotRenderer_Transaction renderToCSVorClipboardUsingSeparator:]` | 0x6104d8 (ev_b6d07b3c…) | 0x7ec17e | Writes the register export the person uploaded |
| `-[CSVExporter_OLD writeFooter:]` etc. | 0x88d1d4 | 0xb299a6 | Export footer "Total Inflows:/Total Outflows:/Net Total:%@%10.2lf" |

Strings (`__cstring`, 0x17d7000 and nearby, ev_164b358e…): "MM/dd/yy (Required)", "Amount
(Required)", "\"debit\" or \"credit\". \"debit\" will negate the amount and \"credit\" will
leave the amount positive. Importer will use \"credit\" if left blank", "Tags (separate with
spaces)", "FI Payee … not imported", "Unable to interpret the Date format used: \"%@\" (Row
1).", "Edit the CSV file to use a format like 12/31/2021.", "Edit the CSV file to use a format
like 123.45.", "The provided CSV header was invalid.", "Edit the header strings in the CSV
file.", "No data rows were found in the provided file."

### Rules (Quicken's, as Checken implements them)

- **CSV reading** (CSVParser): fields are separated by ","; a field in double quotes may hold
  commas and line breaks, and `""` inside it is one quote; any run of line-break characters
  ends a record, so blank lines are skipped. A record with more fields than the header gets
  extra columns (`FIELD_%ld`), which are ignored.
- **Header**: column names are matched ignoring case (`caseInsensitiveCompare:`). Quicken's
  transaction importer wants the header on the first line. Quicken's own register export
  starts with a title and filter lines, so Checken searches for the first line holding both
  Date and Amount. *(Checken extension)* No such line → "The provided CSV header was invalid…
  Edit the header strings in the CSV file."
- **Columns**: Date, Payee, FI Payee (not imported), Amount, Transaction Type, Category,
  Account, Tags, Notes (0x187efc0). Checken also accepts Mint's Description/Account Name/Labels
  and an export's Scheduled, Split, Check #, Status, Memo. *(Checken extension)*
- **Fidelity Full View** (File > Import > Fidelity Full View File (CSV)…, or any CSV whose header
  has Subcategory, Type and Modifications): the "Spending Transactions" export. Dates like
  `Dec-03-2026` (`MMM-dd-yyyy`, tried after `d-MMM-yy`); Category + Subcategory become
  `Category:Subcategory`; Type TRANSFER or SAVING makes the category `Transfer` (so it stays out
  of spending/income and pairs with its other side); category "Unknown" is left blank; the
  glossary and notes below the rows are skipped. Account names keep Fidelity's text, and their
  last digits (`...1840`, `(***4004)`) are matched against existing accounts like a bank file's.
  Amounts are already signed (spending negative). *(Checken extension)*
- **Text**: every value is trimmed and runs of whitespace are made one space (0x1828c30).
- **Dates** (0x673d98): try `M/d/yy`, `M/d/yyyy`, `d-MMM-yy`, `yyyy-MM-dd`, `yyyy/MM/dd` in
  that order on the first data row, use the first that works for every row, in UTC. A row the
  chosen format can't read stops the import: "Unable to interpret the Date format used: "…"
  (line n). Edit the CSV file to use a format like 12/31/2021." A `yy` year of two digits lands
  in the 80 years before / 20 years after today (the date formatter's default; Quicken sets no
  `twoDigitStartDate`); four digits are read as written, so `M/d/yy` also reads 11/19/2026.
- **Amounts** (0x673d98): the grouping separator (`NSLocaleGroupingSeparator`, "," in the US)
  is removed and the rest read as a decimal number. An unreadable amount stops the import:
  "… Edit the CSV file to use a format like 123.45." Checken also allows a leading "$" and
  "(45.00)" for negatives. *(Checken extension)*
- **Transaction Type**: "debit" negates the amount, "credit" or blank leaves it (string above).
- **Lines with no date** (the export's "Total Inflows:", "Total Outflows:", "Net Total:" lines
  from 0x88d1d4/0xb299a6, and its title lines) are not transactions and are skipped.
- **No transactions** → "No data rows were found in the provided file."
- **Tags** go into the memo as "Tags: …" (Checken has no tags).

### Rules of Checken's own (Quicken's transaction-import code past the parser is stripped Swift; not recovered)

These were looked for and not found readable in the code, so they are Checken's choices:
- Lines marked Scheduled are left out (haven't happened). *estimated*
- Without a Status column, imported lines are Cleared. *estimated*
- Each file account goes into a same-named account or a new one; kind guessed from the name
  (visa, amex, card, line of credit, saving, checking, loan…), then, since Quicken's CSV has no
  account-type column, from its transactions: an account whose money in includes at least 2 card
  payments (category containing "Credit Card Payment", or payee "Payment Thank You" / "Autopay
  Payment") making up at least a quarter of its incoming lines is a Credit Card (so "Chase
  Freedom", "Chase Hyatt", "Chase United", "Quicksilver" import as cards); then the report title
  ("Checking Report" → Checking); otherwise Checking. *estimated*
- Edit Account offers every account type; switching between an owed kind (Credit Card, Loan) and
  any other flips the balance field's sign, so -177.00 in Checking shows as 177.00 owed and the
  balance stays the same.
- "Live Opening Balance"/"Adjustment" lines become a new account's starting balance. *from the sample*
- Transfer lines (Transfer, Transfer:…, Credit Card Payment, [Account]) pair across accounts on
  the same day, then within 3 days, into one linked transfer; they stay out of spending,
  income, budgets and reports. *estimated window*
- Repeats are skipped: same account, date and amount (payees aren't compared: an "All
  Transactions" export names the column "Payee/Security", now read as Payee). Each existing
  transaction stands in for one line, so true repeats inside a file still import. *estimated*
- Importing into a hidden (closed) account shows it again; hidden accounts are offered in the
  preview's "Import into" list.
- File > Import > Remove Duplicate Imports… removes copies with no payee that match a
  transaction with a payee on the same day, account, amount and category (or the same
  transfer), at most one per named copy, after a safety copy.
- New categories are Income when their lines add up to money in, else Expense. *estimated*
- A safety copy ("ledger before import <time>.json") is written first.

Check against the sample: after import the five accounts total about $19,408.79, the same as
the export's own "Net Total: 19408.79".

Unknown: how the export marks split and scheduled transactions (the sample has none).

## Plaid bank connections (File > Connect a Bank Account / Update All Bank Accounts ⌘R; sidebar ⟳)

Sources: the person's Plaid quickstart server (`~/workspace/quickstart/node/index.js`, upgraded
2026-11-22 so access tokens stay on the server, as Plaid's Quickstart advises) and Plaid's API
docs. Quicken's own bank download (its sidebar ⟳ button) is the model for the behaviour.

Server (quickstart node/index.js):
- Access tokens never leave the server. `set_access_token` stores the token in
  the DynamoDB table named by TABLE_NAME (`ITEM#<item_id>`) and answers `{item_id}` only; `/api/info` answers `{item_id, products}`. After a restart the newest stored item is the
  demo's current one.
- Item endpoints, for this computer only (loopback check): `GET /api/items` (ids and bank
  names), `GET /api/items/:id/accounts`, `POST /api/items/:id/transactions/sync {cursor}` (all
  pages of Plaid `/transactions/sync`, count 500; waits 2 s up to 15 times for a new item's
  history; starts over on TRANSACTIONS_SYNC_MUTATION_DURING_PAGINATION up to 3 times; answers
  added/modified/removed/next_cursor/accounts), `DELETE /api/items/:id` (Plaid `/item/remove`,
  token forgotten) and `POST /api/items/import {access_token}` (one-time hand-over).
- Listens on 127.0.0.1 only (APP_HOST to change); the demo reaches it through its proxy.

Checken:
- Knows each connection by item id only; never holds the Plaid keys or an access token.
  Keeps each connection's sync cursor, so an update fetches only what changed.
- Connecting: create_link_token → Plaid Link in the browser from a page Checken serves on
  127.0.0.1 → public token to `set_access_token` → item id → accounts. "Add a bank already
  connected on the Plaid server" offers an item the server holds that Checken doesn't use yet.
- Tokens an older Checken kept in `plaid-tokens.json` are handed to the server on the first
  update, after which Checken's copy is cleared away.
- Each bank account goes to a new Checken account (kind from Plaid type/subtype: credit →
  Credit Card, loan → Loan, investment → Brokerage, depository savings/money market/cd/hsa →
  Savings, other depository → Checking), an existing account, or nowhere. Default
  (`plaid::already_tracked`): the account already linked on this connection; else one at the
  same bank with the same last four digits (the account's own record, its link's, or digits in
  its name like "••1234"/"(...4004)"), even one fed by an earlier connection of the same bank,
  which then moves to this connection (its downloads count as the person's own, so nothing is
  added twice); else an unlinked account with the same name whose digits don't differ; else the
  account "Connect to Bank" was started from; else a new account. Bank names match loosely
  (`model::same_bank`: "Chase" = "JPMorgan Chase Bank, N.A."; filler words like Bank, N.A.,
  Credit Union ignored; a blank one is unknown).
- Accounts remember their bank and last four digits (`Account.institution`, `Account.mask`,
  saved only when known): set when a bank connection feeds them, and when a bank file
  (QFX/OFX, ORG + ACCTID) makes or fills them.
- Amounts: Plaid's positive = money out, so Checken amount = −Plaid amount.
- Pending transactions wait until they post. Posted ones are added as Cleared.
- Already there (same account, date and amount, not from Plaid) → matched, not added twice.
- `modified` updates date and amount (the person's category stays); `removed` deletes only
  transactions Plaid created; matched ones of the person's own are just unlinked.
- Category: the person's own most recent category for that payee when the money goes the same
  way; else Plaid's personal_finance_category as "Primary:Detailed" in title case
  ("FOOD_AND_DRINK_GROCERIES" → "Food & Drink:Groceries"); TRANSFER_IN/TRANSFER_OUT/
  LOAN_PAYMENTS → "Transfer". New categories under "Income" are income, the rest expense.
- New accounts start at the bank's current balance: opening = bank balance − downloaded total
  (cards and loans: balance owed is negative).
- Stop Updating from Bank keeps the account and its transactions; when none of a connection's
  accounts are linked any more, Checken asks the server to disconnect it at Plaid. Deleting an
  account does the same.

## QFX / OFX import (File > Import > Bank or Brokerage File (QFX, OFX)…)

Quicken lists "Bank or Brokerage File (OFX, QFX)…" first under File > Import (the person's
picture of Quicken's menu). Checken reads the OFX standard (1.x SGML and 2.x XML; QFX is OFX
with Quicken's Web Connect header):
- Account per statement: BANKACCTFROM (ACCTID, ACCTTYPE: SAVINGS/MONEYMRKT/CD → Savings,
  CREDITLINE → Credit Card, else Checking) or CCACCTFROM (Credit Card). Named
  "<FI ORG> <Checking|Savings|Card> ••<last 4 of ACCTID>".
- STMTTRN: DTPOSTED (first 8 digits, YYYYMMDD), TRNAMT (signed; money out negative, the same
  as Checken), NAME as payee (MEMO if no NAME), MEMO kept when different, CHECKNUM.
  Entities &amp; &lt; &gt; &apos; &quot; are decoded. Added as Cleared.
- LEDGERBAL/BALAMT: a new account's starting balance = bank balance − the file's total, dated
  at its first transaction; ignored for accounts already in Checken.
- Matching an existing account: same name, else the same last four digits (its own record, in
  its name, or on its Plaid connection) at the same bank (or a bank not known).
- No categories in the file: a payee the person categorised before gets that category when
  the money goes the same way; otherwise Uncategorized.
- Then the same preview, duplicate check (account, date, amount) and safety copy as CSV import.

### Quicken Transfer Files (QXF) and other unreadable files

- Quicken for Mac's File > Export > Quicken Transfer Format (QXF) writes an encrypted file (the
  person's export reads as random bytes from its first byte, about 8.0 bits of entropy per byte;
  no header, zip, XML or OFX inside), so only Quicken can open it. Checken can't import it.
- The Bank or Brokerage File and Quicken CSV File dialogs still list .qxf files (they were greyed
  out before), so picking one explains instead of silently refusing.
- Picking a .qxf (or any file that isn't text: more than 1% zero or control bytes in its first
  64 KB) opens "Quicken Transfer Files can't be imported" (or "This file can't be imported"),
  with the steps: in Quicken select All Transactions (or one account), File > Export > Register
  Transactions to CSV File…, then File > Import > Quicken CSV File… in Checken. Its "Import
  Quicken CSV File…" button opens that dialog; OK, Escape or Return closes it. Nothing is imported.
- Check hook: CHECKEN_IMPORT=<file> with CHECKEN_IMPORT_BANK=1 opens it as a bank file.

## Sample data and Purge All Data (developer tool; File > Purge All Data…, ⋯ menu)

- With no ledger.json in Checken's data folder, Checken starts with sample accounts and
  transactions, and saves them there at once, so ledger.json exists from the first launch
  (Mac: ~/Library/Application Support/Checken; elsewhere ~/.checken). A file that can't be
  read is renamed "ledger (couldn't be read) <date>.json" and the sample is shown.
- Settings › Data File › Show in Finder ("in Explorer" on Windows) saves the file if it's
  missing, shows it selected in Finder and puts its full path in the status line. (It replaced
  the File menu's Show Data File in Finder.) See "Settings" below.
- Purge All Data… asks first: the person must tick "I understand this can't be undone."
  before the red Purge button works; Cancel or Escape leaves everything as it was.
- Purging erases everything in Checken's data folder (ledger, safety copies, automatic backups; the folder itself stays, so an open Finder window keeps showing it), then
  starts again Empty (categories and reports only) or With sample data. Backups saved
  elsewhere and banks connected on the Plaid server aren't touched.
- Meant for developers clearing test data; expected to be removed in a later release.

## Bank Sync subscription (Stripe; first Connect a Bank Account, ⟳, Bank Connections)

Checken stays free offline (entering, budgets, reports, CSV/Quicken/Mint/QFX/OFX imports and
backups). Downloading from banks through Plaid costs the server owner, so on a server with Stripe
keys it's a subscription: $2.00/month by default. One server process (the quickstart's
node/index.js with node/billing.js) handles Plaid and Stripe.

- Registration: the first bank action asks the server for a key (`POST /api/billing/register`);
  the server keeps only its SHA-256 (`KEY#<sha256>` in its DynamoDB table). Checken keeps it in
  the ledger (`plaid.subscriber_key`) and sends it as `X-Checken-Key` and `Authorization: Bearer`
  (CloudFront, in front of the AWS server, passes X-Checken-Key on for every method), handed to curl
  as a config on its input (never on the command line). A server that doesn't know the key → register
  again. A different server URL in Bank Connections → a new key. Purge All Data and restoring any
  backup keep this computer's key and server (the subscription belongs to the person).
- Security: backups (File > Save a Backup, `--backup`) and safety copies leave out
  `subscriber_key` and `server_url`; restoring always keeps the current ones, so a backup from
  someone else can't tie your banks to their account. On Mac and Linux the data folder is 0700 and
  every file Checken writes (data, backups, safety copies, printed reports) is 0600, written as a
  new file so a planted link can't redirect it. Printed reports go to `Print/` in the data folder,
  not a shared temp folder. QFX/OFX files find `<OFX>` in any letter case without upper-casing the
  whole text (which could crash on letters like "ﬀ").
- Check: before connecting or updating, `GET /api/billing/status`. Not subscribed → the "Turn on
  Bank Sync" window (price, what's free, ✓ list, "You pay with Stripe in your web browser").
  "Subscribe for $2.00/month" → `POST /api/billing/checkout` → Stripe Checkout opens in the
  browser; Checken checks every 3 s (up to 30 min) and, once active, carries on with what the
  person was doing (connecting, or the update). Not Now/Cancel/Escape → nothing connected.
- Server gate: create_link_token, set_access_token and /api/items* need an active subscription
  (active, trialing or past_due) → otherwise 402 SUBSCRIPTION_REQUIRED. Each bank belongs to the
  Checken that connected it; banks from before subscriptions go to the first registered Checken
  that uses one. Without a key, only programs on the server's computer, and only with billing off
  or ALLOW_LOCAL_WITHOUT_SUBSCRIPTION=true. The Plaid demo's own endpoints answer this computer
  only and never see subscribers' banks.
- Confirmation: Stripe returns the browser to `/billing/done`, which checks the session with
  Stripe and records it; the webhook `/stripe/webhook` (signature checked, 5-minute tolerance)
  keeps it current; status re-reads the subscription from Stripe at most once a minute.
- Bank Connections shows "Active, $2.00/month. Renews <date>." (or cancelled/ended/payment
  problem) with Manage Subscription… (Stripe's customer portal in the browser) or Subscribe….
- No Stripe key on the server, or an older server: Bank Sync is free, as before.
- Payment problems are said plainly (`plaid::payment_problem`): any Stripe error, server failure
  or unexpected answer from Subscribe or Manage Subscription shows only "Bank Sync payments are
  having trouble right now. Please try again in a little while."; an unreachable server says
  "Couldn't reach Bank Sync. Check your internet connection and try again."; only the server's
  messages meant for people (EMAIL_REQUIRED, NO_SUBSCRIPTION, BILLING_OFF, CHECKEN_KEY_REQUIRED,
  ACCOUNT_CONFLICT) are passed on, without their code. The server logs Stripe's own message and
  answers 502 STRIPE_ERROR "Payments aren't available right now. Please try again later."
- Stale Stripe customer: before Checkout the server checks the subscriber's Stripe customer still
  exists; one that's deleted or missing (another Stripe account or test/live mode after a key
  change) is replaced by a new customer, and the old subscription id is dropped.
- Tester vouchers: Checkout shows Stripe's "Add promotion code" box (`allow_promotion_codes`);
  codes come from a coupon made in the Stripe dashboard (e.g. 100% off for 3 months). A card is
  still collected (not charged while free; "if_required" made Stripe's page fail with Managed
  Payments on); /billing/done only needs the session complete, so it records the subscription
  like a paid one.
- Stripe Tax: the built-in price's product carries tax code BANK_SYNC_TAX_CODE (default
  txcd_10103000, SaaS - personal use; empty sends none). With STRIPE_PRICE_ID, the product's tax
  code is set in the Stripe dashboard.

## Bank server on AWS (quickstart node/infra, AWS CDK)

Two stacks in us-west-2, both from one CDK app (node/infra, settings in cdk.json `stages`):

| Stack | Address | Plaid | SES identity checken.org |
| --- | --- | --- | --- |
| CheckenServer-Prod | https://api.checken.org (Checken's default) | production | created here (DKIM, DMARC) |
| CheckenServer-Test | https://test.api.checken.org | sandbox | shared (send permission only) |

Each stack's resources are named after it: `<stack>-Data` (table), `<stack>/Settings` and
`<stack>/OriginVerify` (secrets), `<stack>-Server` (function), `/aws/lambda/<stack>-Server` (logs),
`<stack>-PassHost` (CloudFront function), distribution comment "Checken bank server (<stack>)", tag
checken:stage; the function gets CHECKEN_STAGE. One ACM certificate in us-east-1 covering
api.checken.org and *.api.checken.org serves both. `npm run deploy:test` / `deploy:prod` (a bare
`cdk deploy` refuses with two stacks). Moving from the old single stack `CheckenServer`: delete it
first (it holds api.checken.org and the SES identity), then deploy prod and refill its secret;
the new table starts empty, so copies of Checken register again and banks are reconnected.
The earlier address, checken.tipslap.com, was retired (2026-12-02); a ledger that saved it is moved
to api.checken.org.

Switching servers in Checken: File › Bank Connections › Server is a pull-down: "Checken
(api.checken.org)", "Test: Plaid sandbox (test.api.checken.org)" (orange note: sandbox sign-in
user_good / pass_good, made-up accounts added to this file, your banks set aside), or "Other
address…" (a text field, e.g. http://localhost:8000). Save switches. The ledger's key, bank
connections and account links on the server it leaves are set aside (`plaid.parked`, by address)
and come back when it returns, so trying the test server and going back loses nothing; a server
used for the first time registers this Checken automatically. Status: "Now using the test server
(Plaid sandbox, test.api.checken.org)." Set-aside keys are secrets: left out of backups, and kept
(without their connections) when another data file is opened or restored. Check hook:
CHECKEN_PLAID=settings-test opens Bank Connections with Test picked (not saved).

The same server runs locally (`node index.js`) or on AWS:
CloudFront → Lambda function URL → Lambda (node/lambda.js → index.js through serverless-http).
- Storage: node/store.js. Always the DynamoDB table named by TABLE_NAME (required; no file
  storage): each stack sets its own, and the local server uses the test stack's
  (`TABLE_NAME=CheckenServer-Test-Data` in .env, with the AWS CLI's sign-in), so it shares the
  test server's subscribers and banks. One table (pk
  ITEM#/SUB#/KEY#; indexes byOwner, byStripeCustomer; the key lookup is written with the
  subscriber in one transaction and read consistently, so a new Checken can use its key at once).
- Secrets: Plaid/Stripe keys in a Secrets Manager JSON secret, read when a copy of the function
  starts; CloudFront sends a secret `x-origin-verify` header that the server requires, so the
  function URL can't be used directly.
- CloudFront: no caching, all methods, all viewer headers but Host; a viewer-request function
  copies Host to `x-checken-host`, so Stripe's return pages use the address the browser used
  (a custom domain too). Origin timeout 60 s, Lambda 60 s, first-sync wait 12 × 2 s.
- Custom domain: cdk context domainName + certificateArn (us-east-1), optional Route 53 zone.
- Logs: Plaid access tokens are blanked out before logging (CloudWatch, 1 month).

## Add Account: connect a bank directly

The Add Account window's first step starts with a full-width "Connect a Bank Account" tile (bank
icon with a download arrow, "Download accounts and transactions from your bank"), above "Or add an
account yourself" and the four kinds of account. The details step for Banking, Credit Card and
Investment also has "Rather download it from your bank? Connect a Bank Account…". Either closes
the window and starts the same flow as File › Connect a Bank Account: the Bank Sync subscription
check (and the Turn on Bank Sync window if needed), Plaid Link, then Connect accounts, where each
bank account becomes a new Checken account by default (or goes into a matching one already here),
and the first download sets its starting balance to the bank's.

## Bank connection limit (Bank Sync)

Plaid charges per connected bank (item), so the server caps how many one copy of Checken may hold:
MAX_BANK_CONNECTIONS (default 5; 0 = no limit; on AWS `maxBankConnections` in infra/cdk.json).
Every connection the server keeps for the subscriber counts, including ones Checken no longer uses.
- The server refuses `create_link_token` (so Plaid's window never opens), `set_access_token` and
  `items/import` with 403 BANK_CONNECTION_LIMIT once used ≥ max; reading and updating banks still work.
- `GET /api/billing/status` reports `bank_connections: {used, max}`.
- Checken: Bank Connections shows "3 of 5 bank connections used" (red at the limit, with what to do);
  connecting at the limit shows "Bank connection limit reached" with Open Bank Connections, where
  unused connections can be removed; the Turn on Bank Sync window says "Connect up to 5 banks".
- Plaid environments: the server tags each connection with the Plaid environment it was made in
  (`ITEM#….env`). A connection from the other environment (e.g. made in production while the server
  now uses sandbox) doesn't count toward the limit, and `GET /api/items` reports `other_environment`.
  Removing one needs that environment's secret (`PLAID_SECRET_PRODUCTION` / `_SANDBOX`); without it
  the server answers 409 ITEM_OTHER_ENVIRONMENT. Older connections get tagged the first time removal
  hits Plaid's "wrong Plaid environment" answer, or when reading its accounts or syncing it does
  (those answer 409 ITEM_OTHER_ENVIRONMENT too).
- "Add a bank already connected on the Plaid server" skips other-environment connections, tries
  banks used on another computer first, and moves on to the next bank if one turns out to be from
  the other environment; if none is left it says so, naming the skipped ones.
- Checken lists such connections under "Connections from another Plaid environment" (not offered
  for removal) and shows the outcome of Remove Unused Connections inside the Bank Connections window
  (red when one couldn't be removed). The window scrolls when it's taller than the screen.

## Bank Sync accounts: sign in with an emailed code

A Bank Sync account is a verified email; the subscription and banks belong to it, so they follow
the person to every computer they sign in on (replaces the earlier pairing codes).
- Turn on Bank Sync: first "Your email" → "Email Me a Code" → "Enter the 6-digit code sent to …"
  (digits only, signs in by itself at 6 digits; "send a new code", "use another email") → then the
  payment step, with Stripe Checkout using that email. Paying needs a signed-in email.
- An email that already has Bank Sync (another computer, or someone who paid before sign-in, found
  through Stripe's email once the code proves it) skips paying: this computer gets its own key to
  the account and carries on with what it was doing (connecting a bank).
- Bank Connections › Account: "Signed in as …" with Sign Out (retires only this computer's key), or
  "Not signed in" with Sign In… (the same steps, without paying).
- Server: codes 6 digits, stored as SHA-256, 10 minutes, 5 tries, once; at most 5 an hour and 30 s
  apart per email; same answer whether or not an account exists. Email from no-reply@checken.org via
  Amazon SES (DKIM-verified domain, DMARC p=none), set up by the CDK stack.
- Each computer keeps its own sync cursor; the server records which computer synced each bank and
  never offers a bank another computer used in the last 60 days for removal.

## Check for Updates (Help › Check for Updates…, ⋯ › Check for Updates…)

Checken compares its own version (Cargo.toml's, stamped 0.1.<build number> by the GitHub build) with
the newest build the website lists in https://checken.org/downloads.json (written by the same build).
- Newer: "A new version of Checken is available" (0.1.12 is out, you have 0.1.11) with Download (the
  .dmg on a Mac, the installer on Windows, checken.org's downloads on Linux, in the browser) and Later.
- Same or older: "You're up to date". No connection: "Couldn't check for updates" with Try Again.
- Versions compare number by number (0.1.12 > 0.1.9).
- A quiet check runs once at launch (never in screenshot runs; CHECKEN_NO_UPDATE_CHECK turns it off);
  it only mentions a newer version in the status line.
- Help › Checken Website opens checken.org.

## Category field in the editing row (type-ahead, as Quicken's)

- The editing row's Category is a text field with up/down arrows at its right end (no plain
  pull-down). Arriving in it (a click, Tab from the payee, or double-clicking a row in its Category
  column, which starts there instead of in the payee) selects what's in it, so typing replaces it.
- Typing searches: a list under the field reads "Categories containing “<typed>”" and shows every
  category (full "Parent:Sub" name, A–Z), Uncategorized and "Transfer: <account>" whose name holds
  the text, any case, the matched part in bold. The first is highlighted; ↑/↓ move it (the pointer
  too); Return or Tab picks it; a click picks any. Under them, when no name is exactly what's
  typed: Create new Category “<typed>” (adds it, as income when the amount is money in, otherwise
  expense; "Parent:Sub" also adds the parent, and picks it).
- Escape closes the list and puts back the category that was there (Escape again cancels the edit,
  as before). Clicking elsewhere settles what's typed: an exact name (any case) picks it, otherwise
  the highlighted match, otherwise it goes back; an empty field means Uncategorized.
- The arrows (or ↓ in the field) open the whole list: Recently Used Categories (the five used
  latest, by date), then All Categories (Uncategorized, Expense and Income categories as a tree,
  Transfers). The current category is highlighted; the list scrolls to it when it isn't among the
  recent ones. Clicking the arrows again closes it.
- With the list closed, Return in the field saves the transaction, as in the other fields.
- Check hook: POCKET_LEDGER_EDIT=edit with CHECKEN_CAT_TYPE=<text> (types it in the category field;
  empty opens the whole list).

## Clearing a search

- Every search box (the register's "Search All Visible Columns" / "Search Services", Home's Recent
  Transactions, Reports' "Search All Reports", a report's Customize lists) shows a small grey
  circled [x] at its far left, inside the box, once something is typed (the text moves right to
  make room). It darkens under the pointer, with a hand and the tip "Clear the search". A click
  empties the search only: the Category choice, dates, accounts and status stay as they were, so
  the register goes back to every transaction in the chosen category. The cursor stays in the box.
  Check hook: CHECKEN_SEARCH=<text> types it in the register's search box.

## Selecting and changing several transactions (Transaction Info)

- ⌘-click a line adds it to the selection (or takes it out); Shift-click selects every line from
  the selected one to the clicked one, in the order showing; ⌘A (with no field being typed in)
  selects every line showing. A plain click selects just that line again; Escape lets the group
  go. Selected lines are dark blue with white text (a transfer is highlighted on both its lines). Neighbouring selected
  lines join into one solid blue block, with no white gap between them.
- With two or more selected, the status line reads "<n> transactions selected (<total>). Edit
  changes them all; Delete removes them." Split is off.
- Right-click on a line: a menu with "Edit <n> Transactions…" and "Delete <n> Transactions…" (red)
  for the selected group, or "Edit Transaction" / "Delete Transaction…" for one line. A right-click
  on a line outside the group selects just that line first. Edit opens Transaction Info (a group)
  or the line's edit row (one line). Delete asks first in a window: "Delete <n> transactions?",
  "The <n> selected transactions (<total> in all) will be removed from their accounts.", "Account
  balances change to match.", Cancel / Delete (red); Escape cancels. The toolbar's Edit and
  two-click Delete still work as before. Check hooks: CHECKEN_ROW_MENU=1 with
  POCKET_LEDGER_EDIT=multi shows the menu open; POCKET_LEDGER_EDIT=multi_remove shows the window.
- Edit opens Transaction Info: "Changes the ticked fields on all <n> selected transactions." and
  "Split transaction detail lines will not be affected by these changes." Fields, each with a tick
  box (typing or choosing ticks it): Payee (with "Payees containing …" suggestions from the payees
  used before), Category (the same type-ahead field as the register's, without transfers),
  Transfer to (an account), Memo/Notes. A value every selected line shares starts in its field.
  Category and Transfer to exclude each other (ticking one unticks the other).
- OK changes only the ticked fields, on every selected transaction: payee and memo always; the
  category (and no transfer) or the transfer (and no category) only on transactions that aren't
  split; a transfer to the account a transaction is already in leaves that one as it was. The
  status says how many changed and how many split ones kept their categories. Nothing ticked:
  "Tick the fields to change."; Transfer to ticked with no account: "Choose the account to
  transfer to." Cancel changes nothing.
- Delete with a group selected: "Confirm" then deletes them all ("<n> transactions deleted.").
- Check hooks: POCKET_LEDGER_EDIT=multi (selects lines 5–8) or multi_edit (and opens Transaction
  Info).

## Category filter (register filter bar)

- The filter bar reads Date · Accounts · Category · Status · Clear Filters, on all three tabs
  (Transactions, Spending, Income), for one account or All Transactions.
- Category starts at "All Categories". Its list shows the categories as a tree (subcategories
  indented), then Uncategorized: every category on Transactions, spending categories on Spending,
  income categories on Income.
- Choosing a category shows only lines in it or its subcategories (a split counts when any of its
  lines does); the item count and total follow. Clicking a row of the Spending/Income chart sets the
  same filter, so the pull-down shows the chart's choice.
- The ring works the same way: clicking a slice shows only that category's transactions (clicking
  the chosen slice again shows every category). The chosen slice sits 6 px further out with the
  others faded to about a third; the slice under the pointer, or the slice of the table row under
  the pointer, sits 3 px out, and its row is shaded. Hovering a slice shows its name, value,
  percent and transaction count.
- Slices and table rows are top-level categories (transfers and Uncategorized keep their own
  labels). When every categorized line is under one top category that has subcategories — as
  income usually is, all under "Income" — they're its subcategories instead (Salary, Dividends,
  Other Income, Interest), shown by leaf name; a line on the top category itself is "<top>
  (general)". Clicking one filters to that subcategory (with any deeper ones).
- The table's headings CATEGORY, TRANSACTIONS, VALUE and PERCENT sort it; clicking the sorted
  heading reverses it. Category starts A–Z, the figures largest first; it opens by Value, largest
  first. Percent sorts with Value (it's the value's share). The sorted heading is blue and
  semibold with a chevron. Each category keeps its colour and its place in the ring whatever the
  table's order; ties keep the ring's order. The sort stays while switching tabs and accounts.
  Check hook: CHECKEN_CAT_SORT=<category|count|value|percent>[-up|-down].
- Switching tabs keeps the category when the new tab lists it, otherwise goes back to All
  Categories. Clear Filters resets it. Check hook: CHECKEN_CAT_FILTER=<category name>.
- A register opens with no filter on: All Dates, All Accounts, All Categories, Any Status.
- Clear Filters (green) shows only while a filter is on, as in Quicken: a date range, a status, a
  category, search text, or a group of accounts ("All Banking Accounts") in place of All Accounts.
  A single account's own register doesn't count. Clicking it puts every filter back (a group of
  accounts goes back to All Accounts) and the button disappears.

## Subscriptions summary (register, Subscriptions tab)

- A fourth tab after Transactions, Spending and Income. Its filter row has a Year pull-down
  (this year, labelled "(this year)", is the default, then each earlier year the chosen accounts
  have transactions in, newest first) and the same Accounts pull-down as the other tabs (All
  Accounts, a heading, a kind or one account). The search box ("Search Services") narrows the
  list to services whose name or any description holds the text. The date, category and status
  pull-downs aren't on this tab.
- Service: charges are grouped by merchant description. Known services are recognised by name
  anywhere in the description (letters and digits only: "NETFLIX.COM 866…" is Netflix);
  names under six letters only at the start of a word, so "hbo" isn't found in "Neighborhood".
  Other descriptions drop words that don't tell services apart (com, www, inc, sub,
  subscription, digital, online, payment, monthly, premium, paypal, sq…) and digits, so
  "Daily Ledger Digital" and "DAILYLEDGER.COM*SUB" are one service; a service whose letters
  begin another's (six letters or more) takes it in. Transfers are left out.
- Found as a subscription (spending overall, and one of):
  - a known service (streaming video and music, news, satellite radio, AI, cloud storage,
    software and apps, games, VPNs…; about 50 names);
  - a subscription-like category (entertainment, streaming, software, news, music, media, cloud,
    membership, digital, apps, video, TV, magazines, books, games), charged in 2+ months, with at
    least 2 charges and half of them at the very same amount;
  - any category except bills (rent, mortgage, utilities, insurance, loans, phone, wireless,
    internet, taxes, pay, interest, childcare, tuition, groceries, dining, gas/fuel, auto, health,
    pharmacy), charged in 3+ months at a regular interval, with three quarters at the same amount.
- Billed: from the middle gap between its charge dates (all years): Weekly (5–9 days), Monthly
  (25–35), Quarterly (80–100), Twice a year (170–200), Yearly (340–390), "About every N days", or
  "Once so far".
- Columns: Service (with "n descriptions" under it when billed under more than one), Billed,
  Charges in the year ("3 (+1 refund)" with refunds or credits), Latest charge (amount and date,
  any year), "<year> so far" (this year) or "<year> total" (earlier years), and for this year
  only "Est. <year>". Totals are charges less refunds and credits in the year (for this year,
  Jan 1 to today), in the chosen accounts.
- Ranking: by the year's total, highest first. Clicking "<year> so far" reverses it; Service sorts
  A–Z (again for Z–A); Est. sorts highest first. The heading in use is blue with an arrow.
- Total (n services): the services listed added up, for both money columns.
- Estimate (this year only): the year so far plus each charge still to come before Dec 31 at the
  service's latest amount and usual interval (a month, three months, a year… after the latest
  charge, counting only dates after today). A service with no charge for more than two intervals
  (plus a week) is taken to have stopped: nothing more is added. The note above the list says
  this; the picked service's panel spells out its own sum ("Est. 2026: $42.97 so far + 1 more
  monthly charge of $15.99 (next about 12/25/2026) = $58.96.").
- Clicking a service (or Show Transactions in its right-click menu) picks it: its line turns
  blue, and a panel under the list shows "<service> · <year> so far": charges, refunds, net,
  billing, the estimate note, then its transactions in that year and those accounts, newest first
  (Date, Description as written, Account, Category, Amount; charges red, refunds green) and a
  Total that matches its line. Clicking it again lets it go.
  - Its headings sort it (Date and Amount start newest / largest charge first, Description,
    Account and Category A–Z; again reverses; refunds sort after charges by amount). It opens
    sorted by Date, newest first; the heading in use is blue with an arrow.
  - Clicking any cell of a transaction (the description turns blue and underlined under the
    pointer) opens it selected in its account's register, with "‹ Back to Subscriptions" above
    the title. That link goes back to the Subscriptions tab with the accounts it showed (an
    account, a heading or All Accounts), the year, ranking and picked service as they were.
- Show in Transactions: double-clicking a service line, "Show in Transactions ›" in its panel, or
  "Show in Transactions Tab" in its right-click menu switches to the Transactions tab with the same
  accounts, Custom Dates set to the year shown (Jan 1 to today, or to Dec 31 for a past year) and
  only that service's charges and refunds (all its descriptions). A line under the filters reads
  "Only the <service> subscription" with Show All Payees (drops just that filter) and "‹ Back to
  Subscriptions" (drops it, sets All Dates, opens the Subscriptions tab as it was). Clear Filters
  drops it too, and so does opening another account or heading. Changing the dates keeps it, so
  All Dates shows the service's charges in every year.
- Corrections (kept in the data file, so they last):
  - Rename… (panel or right-click): a name field; Save or Enter keeps it, an empty name goes back to
    the found one, Cancel leaves it.
  - Merge into ▸ <service> (panel or right-click): every description of this service is billed
    under the other from now on (and it's counted).
  - Billed as: with more than one description, each is listed with how many transactions; Move
    out makes that description a service of its own, counted.
  - Don't count it (panel) / Don't Count This Service (right-click): leaves it out; it moves to
    "Left out by you (n)" under the list, open, with Count it to bring it back.
  - "Add a subscription from your other payees in <year> (n)" (closed to start): every other payee
    with spending in the year, largest first (Payee, Billed, the year's total), each with Count it.
    The first 100 are listed; "Showing n of N. Show 100 more" under them adds 100 more each click
    (Search Services above finds any payee at once).
  - Both payee lists sort by their headings (Payee A–Z, Billed shortest interval first, the year's
    total largest first; again reverses; the same order for both). Each payee's name is a blue
    link: clicking it shows its transactions in the panel above (with Count it in place of Don't
    count it) and scrolls the panel into view; clicking it again lets it go.
- Charges column: a service with refunds shows them on a small second line ("+38 refunds") under
  its count of charges.
- Speed: the services and the years are worked out once and kept; they're worked out again only
  when the transactions, the accounts shown, the corrections, the year or the day change (checked
  each frame from one quick pass over the transactions). Each description is matched to a service
  once, however many transactions share it, and a key's shorter key is found by looking up its own
  beginnings. With 30,000 transactions the first count takes about 0.1 s and each frame after a
  few milliseconds.
- Sample data has TuneWave Music ($10.99 monthly), Daily Ledger Digital ($4.00 monthly; one month
  billed as "DAILYLEDGER.COM*SUB"), Streamly ($15.99 monthly, with a $5.00 credit) and a yearly
  CloudVault Backup ($99, in Shopping, not found on its own).
- Check hooks: POCKET_LEDGER_VIEW=subscriptions; CHECKEN_SUBS_YEAR=<YYYY>;
  CHECKEN_SUBS_SORT=<name|total|estimate>[-up|-down]; CHECKEN_SUBS_PICK=<service name>;
  CHECKEN_SUBS_OTHERS=1 (opens the other payees); CHECKEN_SUBS_LINE_SORT=<0 Date..4 Amount>[-up|-down];
  CHECKEN_SUBS_PAYEE_SORT=<0 Payee|1 Billed|2 total>[-up|-down]; CHECKEN_SUBS_OPEN=1 (opens the
  picked service's newest transaction in its register); CHECKEN_SUBS_SHOW=1 (shows the picked
  service in the Transactions tab); CHECKEN_SAMPLE_GROW=<n> (screenshot runs
  only) adds n copies of the transactions, spread over the years, a third with payees of their own,
  to check a big ledger.

## Settings (Checken › Settings…, ⌘,; also in the ⋯ menu)

- One window, "Checken Settings", with two grey panels and Done (Escape closes it too). Changes
  happen at once; there's nothing to cancel.
- Data File: Location as folder chips (home › Library › Application Support › Checken ›
  ledger.json; the full path on hover), Change…, Reset (only when moved) and Show in Finder; a
  lock line (green "Encrypted (AES-256)… Keychain…", orange when saved without encryption, red
  when it couldn't be opened); size and "last saved <date> at <time>"; what's kept there.
- Change… picks a folder. A folder named Checken is used as it is; any other gets a Checken
  folder inside it. Checken writes the data file there (encrypted), reads it back and checks it
  matches, then remembers the folder, removes the old file and moves the safety copies
  ("ledger….json") and an older Checken's plaid-tokens.json along; an emptied Checken folder
  elsewhere is removed. Any failure leaves the data where it was. Reset moves it all back to
  Checken's own folder.
- A folder that already has a ledger.json is never overwritten: nothing moves, and the window
  offers Use That File (switch to the file there; the current one stays where it was) or Cancel.
- Where the data is lives in settings.json in Checken's own folder (Mac: ~/Library/Application
  Support/Checken; elsewhere ~/.checken), which never moves.
- If the chosen folder isn't there at launch (a drive not connected), Checken starts empty, saves
  nothing and says so; Settings then offers "Choose Folder With Your Data…" and Reset, which
  switch to a folder's data file without moving anything.
- Backups: "Save to" chips (Documents until changed), Backup Folder… and Reset. Save a Backup and
  Restore from Backup open there (Documents if that folder is gone).
- Check hooks: CHECKEN_SETTINGS=1 opens the window at start; the move is tested by
  `cargo test -- --ignored moves_the_data_folder` (with CHECKEN_DATA_DIR and
  CHECKEN_KEYCHAIN_SERVICE set to scratch values).

## Register speed (many transactions)

- The register's lines (with running balances, filters and sort) and every account's balance and
  cleared balance are worked out once and kept. They're worked out again only when the data
  changes (a saved change, or a different count, id, amount, date, account, transfer or status of
  any transaction or account, checked once per frame) or when the accounts shown, tab, category,
  dates, status, search, sort, subscription filter or day change. While a change waits to be
  saved, they're worked out fresh. With 30,000 transactions a frame spends about 0.1 ms on the
  lines (was about 9 ms) and 0.5 ms on the check; the sidebar's balances no longer add every
  transaction once per account.

## Sorting the register (click a column heading)

- Every register heading sorts: the status dot, Date, Check #, Payee, Category, Amount, Balance and
  (with all accounts) Account. Clicking the sorted heading reverses it.
- A new column starts ascending (A–Z, smallest amount first, uncleared before cleared before
  reconciled); Date starts descending (newest first), which is also how a register opens.
- Ties keep newest first. Blank check numbers, payees and Uncategorized sort after the others;
  check numbers compare as numbers.
- The sorted heading is blue with a 2-pixel blue rule above it and a chevron at the column's right
  edge (down = descending, up = ascending), as in Quicken. Balances are still the running balance
  in date order; sorting only changes the order lines are shown in.
- The heading row sits directly under the filter bar with no gap, between thin gray rules above
  and below, with short gray dividers between columns; the sorted heading is semibold.
- The sort stays while switching accounts and tabs (it isn't saved between launches).
  Check hooks: CHECKEN_SORT=<status|date|number|payee|category|amount|balance|account>[-up|-down];
  CHECKEN_SAMPLE=1 shows the sample data in a screenshot run.

## Sorting a report (Transaction reports)

- A Transaction report's headings sort it: first click names A–Z, dates oldest first, amounts
  largest first; second click reverses; a third goes back to the report's own order. The sorted
  heading is blue with a chevron (down = descending). Blanks ("—") always last; group headings and
  totals stay where they are and each group sorts on its own. Summary and Comparison reports keep
  Quicken's category order and don't sort.
- The sort belongs to the open report: Export and Print use it. Check hook:
  POCKET_LEDGER_REPORT=open CHECKEN_REPORT_SORT=<column number from 0>[-up|-down].
- Check hooks: POCKET_LEDGER_REPORT=open CHECKEN_REPORT_BUILTIN=<0..4>;
  CHECKEN_REPORT_DRILL=<category> (a category line as if clicked).

## Quicken report types: Transaction, Summary, Comparison (Reports > New)

- New opens **Create a Report** with Quicken's three types, each a button with its badge (T blue,
  S green, C purple) and Quicken's description: Transaction ("View transaction details by category,
  payee, account, or date."), Summary, Comparison. Tags are left out (Checken has none).
- Picking one shows **Create a <Type> Report**: Name (filled in as "<Row> <Type>", " 2", " 3"... when
  taken, until the person types one), Where (My Reports), and grey boxes of choices: Row (Transaction:
  Category, Payee, Account, Time; Summary and Comparison: Category, Payee); Summary also Column
  (Time, Account, Payee; Payee is off when the row is Payee) and Time Interval (None, Week, Two
  Weeks, Half Month, Month, Quarter, Half Year, Year; only with Column Time). Buttons: Cancel,
  Create New Report (adds it under My Reports, Year to Date, and opens it), Continue to Customize.
- **Customize** (Continue to Customize, or Edit on an open report): Date range pull-down with its
  dates, then segmented tabs Accounts / Categories / Payees (plus Advanced for a Comparison: compare
  with Prior Year Period or Prior Period). Each tab: All / Selected radios, search, and a checkbox
  list (Accounts grouped Banking/Investing/Property & Debt then by type; Categories as the tree plus
  Uncategorized and "Transfers between accounts"; Payees with their transaction counts). A heading's
  box stands for everything under it (a dash when partly ticked). Select All / Clear All; Cancel / OK.
  OK on a new report adds and opens it; on an open report it changes it.
- Only these three types exist. The earlier Budget vs. Actual, Spending, Income vs. Expense and Net
  Worth reports (and their eight standard reports) are gone; a report saved as one of them opens as
  a Summary report (rows by category) with its name and dates. The sample reports are Monthly
  Spending (Summary, This Month), This Month's Transactions (Transaction) and Year at a Glance
  (Summary by Month).
- A report's type is fixed once made: an open report has no Type pull-down, and Edit (in the library
  or on the report) opens the report with its Customize window, which changes dates, accounts,
  categories, payees and the comparison, not the type. Row, Column and Interval can still change.
- The open report: badge and name, on the right "<Range>: m/d/yyyy - m/d/yyyy" and "All Accounts,
  N Categories, All Payees". Toolbar: Save (a changed standard report saved under My Reports; the
  person's own reports save every change at once), Edit (Customize), Duplicate, Print, Export (copy
  as CSV), Date range on the right. Under it Row, Column (Summary), Interval (Summary by Time,
  Transaction by Time) and Compare with (Comparison) pull-downs change the report in place.
- "To date" ranges (Year to Date, This Month, This Year, Last 3/12 Months) stop today. Date range
  also offers This Year and Last Year.
- The grid: headings stay at the top and the first column at the left while it scrolls both ways;
  numbers right-aligned; group headings blue; a rule over each total's amounts; columns spread to
  fill the width; only rows in view are drawn. Interval headings are two lines ("2026 / JANUARY",
  "2026 / Q1", "2026 / 1/1–1/7").
  - **Transaction**: a blue heading per account (in the account list's order), category or payee
    (A–Z) or period (the interval; Month when None), its transactions oldest first (Date, then three
    of Payee/Account/Category/Memo, Amount) and "Total <group>", then Total. A linked transfer shows
    on both accounts' sides with "[Other account]" as its category; split parts are separate lines.
  - **Summary**: rows by category (Inflows: income categories; Outflows: spending; transfers and
    the rest by which way the money went; parents with their subcategories indented, "<Parent>
    (Other)" for its own amount and "Total <Parent>"), or by payee A–Z; columns per interval, account
    or payee, then Total when there is more than one. Transfers between two included accounts are
    left out (they only move money).
  - **Folding (Summary and Comparison by category)**: as Quicken, the Inflows and Outflows sections
    and every category with subcategories have a caret left of the name (right-pointing when folded,
    down when open; blue under the pointer). Folded, the line shows its total in each column (a
    section in bold blue with a rule over the amounts) and nothing under it; open, the line is a
    heading with its subcategories, "<Parent> (Other)" and "Total <Parent>" under it (sections:
    their categories and "Total Inflows/Outflows"). Sections start open, parent categories folded.
    Clicking the caret (or anywhere on a section's name) flips it; a category's name still opens
    its transactions. Folds last while the report stays open (opening a report starts over); Print
    of the open report prints it as folded on screen, Export and printing from the list show every
    line open. Check hook: CHECKEN_REPORT_FOLD=<category or Inflows/Outflows>,... flips those lines.
  - **Comparison**: the same rows with the earlier period ("2025 / 1/1–12/11"), the report's, the
    Difference (green up, red down) and the change as a percent of the earlier amount, one decimal
    ("—" when the earlier amount is 0).
  - Clicking a line opens its transactions in the register with "‹ Back to <report>": a group or
    category or payee line over the report's dates (an account line opens that account); a
    transaction line opens it selected in its account; a Summary cell opens just that interval; a
    Comparison's earlier column the earlier period. Transaction headings sort; Summary and
    Comparison keep Quicken's order.
- Standard Reports has Transaction, Summary and Comparison folders with five reports:
  Transactions by Account, Transactions by Category, Payee Summary by Month, Category Summary by
  Month, Cash Flow Comparison (CHECKEN_REPORT_BUILTIN=0..4). Printing prints the title, dates and
  the table (subcategories indented), no chart.
- Check hooks: POCKET_LEDGER_REPORT=new [CHECKEN_REPORT_NEW=transaction|summary|comparison] (the
  chooser, or that type's setup); POCKET_LEDGER_REPORT=customize [CHECKEN_REPORT_BUILTIN=<i>]
  [CHECKEN_CUSTOMIZE_TAB=0..3]; CHECKEN_REPORT_PERIOD=month|last-month|3|ytd|year|last-year|12|all|
  custom:YYYY-MM-DD:YYYY-MM-DD.

## Date range pull-downs (register Dates, report Date range, report editor, Home Recent Transactions)

- Every date pull-down offers its own ranges, then **All Dates**, a line, and **Custom Dates…**.
- All Dates runs from the first recorded transaction to the latest one (hover it to see both
  dates); with no transactions it is just today. Reports show those dates beside the pull-down.
- Custom Dates… starts from the range showing, then From and to boxes appear beside the
  pull-down; each opens a calendar (year, month and day pickers, arrows and a month grid; Save to use
  it) and shows the date as mm/dd/yyyy. From is kept on or before to: moving one past the other moves both.
- Custom ranges count both ends. A report's custom range is kept with the report when it is
  saved in the report editor and printed as "m/d/yy – m/d/yy".
- The register's other pull-downs get a little narrower while Custom Dates is on, so the whole
  filter row fits. A custom range is a filter: Clear Filters shows and puts back All Dates.
- Check hooks: CHECKEN_DATES=all|month|year|custom:YYYY-MM-DD:YYYY-MM-DD (register);
  POCKET_LEDGER_REPORT=open CHECKEN_REPORT_PERIOD=all|custom:YYYY-MM-DD:YYYY-MM-DD (reports).

## Home dashboard (Home tab)

- A light grey page of white cards, as Quicken's Dashboard (not configurable yet). Three columns
  when wide, two, then one as the window narrows. In order (the person's arrangement):
  Spending by Category (dates pull-down, This Month to start; top 7 + Other, ring chart with percent tags) · Income &
  Expense (dates pull-down, Last 3 Months to start; a pair of bars per month, income dark blue,
  expense light blue, with totals and net) · Net Worth (dates pull-down, Last 12 Months to start;
  each month's end and today: net worth line over grey, assets green, liabilities red) —
  then Account Balances (click to open the register; right-click for the account menu; sortable) · Recent Transactions (two columns wide) —
  then Budget (dates pull-down, This Month to start: budgeted income and expenses with the actual amount as a bar;
  Surplus/To go, Left/Over in red) · Top Spending Payees (dates pull-down, Quarter to Date to start; top 10) ·
  Uncategorized Transactions (dates pull-down, Last 90 Days to start; click to open it in the register).
  Each row is as tall as its tallest card (Spending and Recent 420, Budget and the charts 300,
  the rest 330); the shorter cards in a row stretch to match.
- Recent Transactions: period picker (Last 30 Days, Last 90 Days (default), This Year, Last 12
  Months, All Dates, Custom Dates…), a search box matching payee, category, account, memo, check number or
  amount, and headings Date, Payee, Category, Account, Amount that sort when clicked (again to
  reverse; Date starts newest first, the others A–Z / smallest first; blanks and Uncategorized
  last; ties newest first). The list scrolls through every match, drawing only the lines on
  screen. Clicking a line opens its account's register with it selected. Narrow cards drop the
  Category and Account columns.
  Check hooks: CHECKEN_HOME_SORT=<date|payee|category|account|amount>[-up|-down],
  CHECKEN_HOME_SEARCH=<text>, CHECKEN_HOME_PERIOD=<30|90|year|12|all>.
- Back to Home: a register opened by clicking a line on Home (Recent or Uncategorized) shows a blue
  "‹ Back to Home" link above its title. Opening it there also makes sure the line is visible (Dates
  or Status widened if they'd hide it, search cleared, Transactions tab) and scrolls the register so
  the line sits in the middle of the list, once: the register otherwise keeps where it was last
  scrolled, which left a picked line out of sight (a tester's "jumps to a random spot"; it worked
  after a restart only because a new register starts at the top, where recent lines are). The same
  happens for a line opened from Subscriptions and for one put back by Undelete. Check hook:
  CHECKEN_HOME_PICK=<payee> with CHECKEN_HOME_PICK_OLDEST=1. The link returns to Home
  with that line highlighted in the register's selection blue and scrolled into view (a third of
  the way down the list); the period, search and sort are as you left them. The highlight stays
  until another line is opened from Home. The link goes away once the register shows anything else
  (another account, a group, another screen). Check hook: CHECKEN_HOME_PICK=<payee> (newest line
  with that payee; with POCKET_LEDGER_VIEW=home it shows Home on the way back).
- Spending by Category's dates: a pull-down on its subtitle line (beside "Total: $…"), as Recent
  Transactions has: This Year, This Month (the default, each time Checken opens), Last Month, This
  Quarter, Last 30 Days, Last 90 Days, All Dates (first to latest transaction), then Custom Dates…,
  whose From/to calendars appear at the top of the card. The total, ring and list follow it.
  "Open Reports" moved up to the title line. Check hook: CHECKEN_HOME_SPEND=month|last-month|
  quarter|30|90|year|all|custom:YYYY-MM-DD:YYYY-MM-DD.
- Income & Expense and Net Worth dates: a pull-down on each card's subtitle line ("By month",
  "Month ends") with the report choices: This Month, Last Month, Last 3 Months (Income & Expense's
  default), Year to Date, Last 12 Months (Net Worth's default), All Dates (first to latest
  transaction), then Custom Dates…, whose From/to calendars sit at the top of the card. Defaults
  come back each time Checken opens.
  - Income & Expense: one pair of bars per calendar month in the dates; a first or last month cut by
    the dates counts only its days inside them. Totals and net follow the dates.
  - Net Worth: a point at each month's end in the dates, the last cut to the end of the dates and
    never past today (with one month, the day before it starts is added). The footer shows the
    last point ("Net Worth (Today)" only when that is today).
  - Month labels thin out to fit (about 36 points each), always keeping the last month; Net Worth
    shows every other month when it has more than six points.
  Check hooks: CHECKEN_HOME_IE / CHECKEN_HOME_NW=month|last-month|3|ytd|12|all|custom:YYYY-MM-DD:YYYY-MM-DD.
- Income & Expense bars: clicking a month's income bar opens All Transactions on the Income tab,
  its expenses bar on the Spending tab, with Dates = Custom Dates from that month's first to last
  day (cut to the card's dates), All Accounts, All Categories, Any Status. Each bar's half of its
  month column (label included) takes the click; under the pointer it gets a light band, a hand
  and a tip ("November 2026: $2,650.98 expenses"). The "‹ Back to Home" link returns to the
  dashboard. Check hook: CHECKEN_HOME_DRILL=month:<YYYY-MM>:income|expenses.
- Income & Expense figures: clicking Total Income, Total Expense or Net Income (its label, number or
  the space around them, which gets a light band and a tip under the pointer) opens a breakdown
  under it for the card's dates; a second click or a click outside closes it.
  - Total Income / Total Expense: each top-level category (sub-categories rolled up, blank as
    "Uncategorized"), largest first, with its share of the total (under 1% shows "<1%") and amount,
    then the Total, then "Show Income Transactions" / "Show Expense Transactions", which opens All
    Transactions on the Income / Spending tab with Custom Dates = the card's dates and "‹ Back to Home".
  - Net Income: a Month / Income / Expense / Net table, one row per month in the dates (net green
    when positive, red when negative), a Total row, a note that transfers between accounts aren't
    counted, and "Show Income" / "Show Expenses" buttons that open the register the same way.
  Check hook: CHECKEN_HOME_IE_DETAIL=income|expense|net (keeps that figure's breakdown open).
- Net Worth figures: clicking Net Worth, Assets or Liabilities (label, number or the space around
  them) opens a breakdown the same way, as of the card's last date (its end, never past today).
  - Assets / Liabilities: each account whose balance on that date is above zero (assets) or below
    zero (liabilities), largest first, with its type, share of the side's total (under 1% shows
    "<1%") and balance; then the Total and its change since the card's first date. Clicking an
    account's name opens its register with "‹ Back to Home".
  - Net Worth: Assets, Liabilities and Net Worth, the change since the first date, then a Month End
    / Assets / Liabilities / Net Worth table, newest first, one row per point on the chart.
  Check hook: CHECKEN_HOME_NW_DETAIL=networth|assets|liabilities (keeps that figure's breakdown open).
- Top Spending Payees' dates: a pull-down on its subtitle line (after "$shown of $total"), with the
  same choices as Spending by Category: This Year, This Month, Last Month, Quarter to Date (the
  default, each time Checken opens), Last 30 Days, Last 90 Days, All Dates, then Custom Dates…, whose
  From/to calendars sit at the top of the card. The top 10, their bars and the totals follow it.
  Check hook: CHECKEN_HOME_PAYEES=<as CHECKEN_HOME_SPEND>; CHECKEN_HOME_SCROLL=<points> scrolls
  the dashboard down to the lower cards for screenshots.
- Account Balances: clicking an account opens its register with the "‹ Back to Home" link over it.
  Right-clicking an account shows the sidebar's menu: Account Settings…, Rename…, Update from Bank /
  Stop Updating from Bank (or Connect to Bank (Plaid)…), Hide…, Delete…; the line stays lit while
  it is open. Headings ACCOUNT and BALANCE sort the list: Account starts A–Z, Balance largest first;
  a second click reverses, a third goes back to the sidebar's order (by type, then name). The sorted
  heading is blue with a chevron (down = descending). Check hooks: CHECKEN_HOME_DRILL=account:<name>;
  CHECKEN_HOME_BAL_SORT=<name|balance>[-up|-down].
- Budget's dates: a pull-down on its subtitle line (after the months shown, "Dec 2026" or
  "Oct – Dec 2026") with the report choices (This Month, the default; Last Month, Last 3 Months,
  Year to Date, Last 12 Months, All Dates, Custom Dates…), since budgets are by month: the
  budgeted amounts add up every month the dates touch, the actuals only the days inside them.
  "View Budget" moved up to the title line; it opens the Budget page at the last month shown (never
  past this month) with a "‹ Back to Home" link above its title. Check hooks:
  CHECKEN_HOME_BUDGET=<as CHECKEN_HOME_IE>; CHECKEN_HOME_DRILL=budget:now.
- Budget page, a category's name: a link (blue and underlined under the pointer, a hand, tip "Show
  this category's transactions for December 2026"). It opens All Transactions on the Transactions
  tab with Custom Dates = that month (first to last day), All Accounts, that category in the
  Category pull-down (a parent takes in its subcategories, as the Budget figures do) and Any
  Status, with "‹ Back to Budget" above the title. Back to Budget returns to the same month (and
  its "‹ Back to Home" link, if it had one); folded categories stay folded. A parent's fold arrow
  alone folds or unfolds it now. Check hook: CHECKEN_HOME_DRILL=budgetcat:<category> (this month).
- Categories page, right-click a category: the menu (Edit Category…, Delete Category, New
  Category…, New Subcategory…) ends with a separator and "Show Transactions" (tip: "The
  transactions filed under <name> itself, not its subcategories" for a parent, "Every transaction
  filed under <name>" otherwise). It opens All Transactions on the Transactions tab with All Dates,
  All Accounts, Any Status and only the lines filed directly under that category: a parent's
  subcategories are left out, so what could move into a subcategory is easy to see. The Category
  pull-down then reads "<name> only" for a parent. Picking anything in the pull-down (even the same
  category) takes in subcategories again, as before; Clear Filters drops it. "‹ Back to
  Categories" above the title returns to the Categories page as it was (the category stays
  selected). Check hook: CHECKEN_HOME_DRILL=categorytxns:<category>.
- Budget bars: the actual part of each bar (the green income fill, the blue, or red when over,
  expenses fill, plus its amount when that sits beside the fill) takes a click. Under the pointer the
  fill darkens (an amount beside it turns blue and underlined), with a hand and a tip ("Show the
  income for Dec 2026"). Income opens All Transactions on the Income tab, expenses on the Spending
  tab, with Custom Dates = the card's dates, All Accounts, All Categories, Any Status, and the
  "‹ Back to Home" link back to the dashboard.
- Uncategorized Transactions' dates: a pull-down on its subtitle line (after "n Transactions") with
  the Spending by Category choices; Last 90 Days (the last 90 days to today) to start. Check hook:
  CHECKEN_HOME_UNCAT=<as CHECKEN_DATES>.
- Drilling down: each line of Spending by Category, and each wedge of its ring chart, opens All Transactions (all accounts,
  Transactions tab, any status) with the card's dates and that category chosen in the Category
  pull-down (its subcategories included). "Other" opens the Spending tab for the card's dates with
  All Categories. Each line of Top Spending Payees opens All Transactions with the card's dates (Quarter
  to Date: from the first of the calendar quarter, also a choice in the register's Dates list) and
  the payee typed in the search box; "(No payee)" isn't clickable. Lines light up under the pointer; a wedge under the
  pointer moves out 3 px and its line lights up (and the other way round), with a tip giving its
  amount and percent. Both show Clear
  Filters and the "‹ Back to Home" link. Check hook: CHECKEN_HOME_DRILL=category:<name> | payee:<name>.
- The item count reads "1 item" / "n items".

## Encryption (data file, safety copies, password-protected backups)

- ledger.json and the safety copies beside it ("ledger before import ….json" and the like) are
  encrypted with AES-256-GCM. The 256-bit key is random and lives in the system's password store:
  macOS Keychain (Windows Credential Manager; Linux Secret Service), service "Checken", account
  "ledger-key". It's made on the first save and read back before use. Checken opens the file with
  no password; a copy elsewhere can't be read. The file is a JSON envelope:
  `{"checken_encrypted": 1, "cipher": "AES-256-GCM", "key": "keychain", "nonce", "data"}`.
- A plain ledger.json from an older Checken is read, then saved encrypted at once, and plain
  "ledger…json" copies in the data folder are encrypted too.
- If the password store can't be used when saving (none on this system, or access refused), the
  data is saved plain so nothing is lost, and the status line says so once.
- If an encrypted file can't be unlocked (key missing or refused), Checken leaves it untouched,
  starts empty, says so in the status line and saves nothing. Restore from Backup or Purge All
  Data first move it aside as "ledger (locked) <time>.json".
- On the Mac, a new build of Checken (ad-hoc signed) may ask once for Keychain access: choose
  Always Allow.
- File > Save a Backup opens a window: tick "Protect this backup with a password" (8+ characters,
  typed twice) or leave it plain. A protected backup uses AES-256-GCM with a key from Argon2id
  (64 MiB, 3 passes, random 16-byte salt) and opens on any computer with the password. Restore
  from Backup asks for the password of a protected backup; a wrong one says so and asks again.
  Backups never use the Keychain key, so they move between computers.
- Screenshot and check runs never touch the Keychain: an encrypted data file shows the sample.
- Command line (for developers):
  - `Checken --decrypt <out.json> [<in.json>]` writes a readable copy (0600) of the data file, or
    of a safety copy or protected backup (asks for its password), and warns that it's unprotected.
    It refuses to overwrite an existing file.
  - `Checken --encrypt <in.json>` makes a readable ledger file the data file again, encrypted,
    keeping the current data as "ledger before --encrypt <time>.json". Quit Checken first.
  - `Checken --backup <file.json> [--password]` saves a backup, optionally protected.
  - The password can come from CHECKEN_PASSWORD. CHECKEN_DATA_DIR and CHECKEN_KEYCHAIN_SERVICE
    point at another data folder and Keychain entry for testing.
  - Check hook: CHECKEN_BACKUP_DIALOG=1 opens the Save a Backup window.

## Account names are unique

Code: Ledger::account_named / unique_account_name / fix_duplicate_account_names (model.rs,
tested), accounts.rs.
- Two accounts can't share a name; names compare ignoring case and spaces at the ends.
- Add Account / Account Settings: a taken name shows "You already have an account called
  “X”." under the name as it's typed; Finish then refuses with the same note plus "Choose another
  name, or if they're the same account, use Merge Into… on its right-click menu." Renaming an
  account to its own name (or a different case of it) is fine. Left blank, the name is the kind
  ("Checking"), or "Checking 2", "Checking 3"... if that's taken.
- File import and bank connections making a new account take "Name 2", "Name 3"... when the
  name is taken.
- Data saved before this with repeated names: when it's opened (or restored from a backup), the
  first keeps its name and each later one gets the next free "Name 2"...
- Check hook: POCKET_LEDGER_ADD=banking|edit with CHECKEN_ACCOUNT_NAME=<name> types a name.

## Merge Into… (an account's right-click menu, sidebar or Home)

Not in Quicken as such; asked for by a user whose card was imported as two accounts.
Code: Ledger::merge_accounts / merge_preview (model.rs, tested), accounts.rs.
- The menu reads Account Settings…, Rename…, the bank items, Hide…, Merge Into…, Delete….
- Merge Into… opens a window: "Keep:" lists every other account in sidebar order (open ones
  first, each with its kind, hidden ones marked). Picking one says what will happen: how many
  transactions move, that the opening balance is added to the kept account's (so the total
  stays the same), how many transfers between the two are removed, and what happens to a bank
  connection. Merge stays greyed until an account is picked; Cancel or Escape closes it.
- Merging: a safety copy first ("ledger before merging accounts <date time>.json"); every
  transaction of the merged account moves to the kept one; transfers to it point at the kept
  one; a linked transfer between the two (now from an account to itself) is removed; the kept
  account's opening balance gains the other's (to the cent) and its opening date becomes the
  earlier of the two; the merged account is removed. Its bank connection moves to the kept
  account if that has none, otherwise it's dropped (and forgotten if nothing else uses it).
  Then the kept account's register opens, with "Merged X into Y: N transactions moved[, M
  transfers between them removed]." Transfer-category lines (not linked) stay as they are.
- Check hooks: CHECKEN_MERGE=<from name>[><into name>] opens the window (the second picked);
  with CHECKEN_MERGE_NOW=1 it merges at once.

## Money flow (transactions screen › Flow tab)

Not in Quicken; the person's design. A Sankey diagram over the register's date choice, for the
accounts in view (All Accounts, a sidebar heading or kind, or one account). Code: src/flows.rs
(tests), src/app/transfer_flow.rs. (It was briefly a chart-only "Money Flow" report; the person
moved it back here and Reports no longer has it. The tab was called Transfers until the chart
grew beyond transfers.)
- The Flow tab is the chart alone, filling the rest of the screen and scaling to the window:
  no transaction list, no search, no Category or Status pull-downs (they don't change the
  chart) and no item count — only Dates and Accounts, plus Clear Filters while a date range or
  a heading is picked. POCKET_LEDGER_VIEW=flow (or transfers) opens it.
- Three views, switched at the start of the summary line, in this order (the person's): "Where
  Money Went" (default), "Between Accounts" (the transfer chart described below) and "Whole
  Picture" (a trial the person may roll back). CHECKEN_FLOW_VIEW=between|whole starts on the
  others.
- Whole Picture (the person's idea: one chart following money in, through accounts, out to
  categories): SOURCES → ACCOUNTS → THEN TO (as many as transfers chain) → CATEGORY → DETAIL.
  - Income sources (as below: the 8 largest income categories, the rest "Other income") go
    straight into the accounts they were paid into (no Gross Income column); a click lists
    exactly that source's lines in that account ("Only Salary into Everyday Checking").
  - Accounts and transfers as Between Accounts lays them out (netted pairs, one bar per
    account in the column after its furthest sender, "Back to X" for a loop — here in the
    column after its sender, which may be the categories'). Unmatched transfers aren't shown.
  - Each account → the major categories it paid for (flows::spending_by_account, tested; counted
    as Where Money Went counts spending), the 8 largest majors (past that 7 and "Other
    spending"), each its own color; a click lists exactly those lines ("Only Food & Dining from
    Rewards Card"). Major → subcategories as in Where Money Went (6 largest + "Other <major>",
    "(general)"); Other spending → its majors; those clicks filter by category.
  - What an account keeps (saved, or still there) is its bar being taller than what leaves it.
  - Summary: Income · Moved between accounts · Spent.
- Where Money Went (flows::money_flow, tested): SOURCES → MONEY IN → WHERE IT WENT → DETAIL.
  - Accounts are spending (Checking, Cash, Credit Card), saving (Savings, Investment, Asset)
    or debt (Loan). Non-transfer lines in view and in the dates: each part by its category's
    type — income adds to its income category (and, paid into a saving account, to that
    account's savings); expense adds to its category's spending (refunds come off); no category:
    money in is "Uncategorized" income, money out "Uncategorized" spending.
  - Paired transfers (as below; unpaired ones aren't counted): both ends in view — spending →
    saving is saved, saving → spending comes off saved, → loan is a loan payment, loan →
    spending is money drawn from the loan, spending ↔ spending (card payments, cash) is nothing,
    since that spending is counted where it happened. Only the sender in view: to a saving
    account is saved, to a loan a payment, to a spending account "Moved to other accounts".
    Only the receiver in view: "From <account>" as a source. A saving account with more taken
    out than put in: the difference is a "From <account>" source.
  - Sources: the 8 largest income categories (leaf names), the rest "Other income", then the
    "From" accounts. Middle node "Gross Income" (only income) or "Money In". If more went out
    than came in, a grey "From balances" source makes up the difference; if less, a grey
    "Unspent" node takes the rest.
  - Where it went: major (top-level) spending categories largest first, each its own color (7
    colors in turn); past 8 the rest go into grey "Other spending". Then Savings, Loan
    payments, Moved to other accounts (each with its accounts as details), and Unspent.
  - Detail: each major's subcategories (second level; deeper ones count under theirs), the 6
    largest and "Other <major>"; spending on the major itself is "<major> (general)". A major
    with no subcategories has no detail.
  - Every click first clears the register's other filters (search, Status, Category, an earlier
    band's "Only …", Subscriptions' payee) and starts the list at its top, so the list is the
    band's transactions and nothing else, whatever was left from before (a tester found clicks
    landing on the wrong set; leftover hidden filters and the old scroll position were why).
  - Clicks (with "‹ Back to Flow"): an income source or a category band opens the
    Transactions tab filtered to that category (a major takes in its subcategories); Other
    income and Other spending → the Transactions tab with exactly the lines the band counts
    (non-transfer lines in view and in the dates, under any of the grouped categories; "Only
    Other income" under the filters); a savings/loan/moved account band or a
    "From" source → that account's register. A band into Savings, Loan payments or Moved to
    other accounts → the Transactions tab with only those accounts' lines ("Only Savings: Rainy
    Day Savings, Retirement Fund" under the filters; Show All or Clear Filters undoes it, another
    register drops it); with one account, its register. Accounts all of one sidebar heading (a
    kind, else a group) open that heading, selected in the sidebar (still narrowed to them if it
    holds more); otherwise each of the accounts is highlighted in the sidebar instead of All
    Transactions. Unspent only tells on hover.
  - A bar (or its label) clicks like its band: the one band coming into it, or for a source the
    one going out; Money In (many each way) only tells on hover. Bars and labels come before the
    bands under them. Check hooks: CHECKEN_FLOW_CLICK=savings|loan.
  - Summary: Money in · Spent · Saved · Loan payments · Moved out · Unspent (or "$X more went
    out than came in").
  - Sample data now has major categories with subcategories (Home: Rent, Utilities, Phone &
    Internet; Food & Dining: Groceries, Dining Out, Coffee; Auto & Transport; Entertainment;
    Shopping; Health & Fitness; Personal Care: Hair, plus a monthly haircut; Gifts; Travel).
- In a short window, the room per label (18 px down to 2 px), the label font (13 down to 9.5
  px) and the gaps between bars (8 px down to 1 px) shrink so every column fits.
- Linked transfer (transfer set): money leaves the account its amount is negative in.
- Lines with only a transfer category (Transfer, Transfer:*, Credit Card Payment, [Account]),
  no splits: an outflow pairs with an inflow of the same amount in another account, the same
  day first, then within 3 days (the closest date; oldest outflows first) — as the importer
  pairs them. Unpaired lines have "Unmatched" as their other end; they're counted in a note and
  charted only when "Show unmatched" is ticked.
- Each (from, to) pair sums its amounts; a paired transfer counts once. For the chart, the two
  directions between a pair net to one band from the side that sent more (flows::net_flows,
  tested); its tip gives both sides ("$400 net ($500 sent, $100 sent back)") and a click lists
  both sides' transfers ("Only transfers between A and B").
- Layout (as deep as the money goes, at the person's request: A → Payment A; B → D → Payment B;
  C → E): each account is one bar, in the column after the furthest account that sends it money
  (flows::flow_columns, tested), so money can be followed through a chain of accounts. Headings:
  ACCOUNTS, THEN TO (each middle column), TRANSFERRED TO. A transfer that would loop back to an
  account already on its path (X → Y → X after netting, or longer) goes to a "Back to X" bar in
  the next column instead. Columns are in sidebar order (heading, kind, name); node height ∝
  the larger of in and out, one scale for all columns; bands stacked in the other end's order,
  drawn as cubic ribbons (a band may cross a column, e.g. income straight into an account
  further right). A middle label that doesn't fit with its amount shows the name alone (the
  amount is on hover). The sample data (also what Purge All Data loads with sample data)
  exercises this: Everyday Checking → Rainy Day Savings → Retirement Fund ($500 IRA
  contribution) and → Car Loan ($600 extra payment), and Retirement Fund → Everyday Checking
  ($250 withdrawal), which loops back and shows as "Back to Everyday Checking".
- Colors by account kind; bands into a Credit Card account are card payments (pink-red) and
  their total is shown separately.
- Hover a band: its total and count. Click a transfer band: the Transactions tab lists only its
  transactions ("Only transfers A → B" under the filters; Show All or Clear Filters undoes it).
  Click an income band: source → Gross Income opens the Transactions tab filtered to that
  category ("Other income" lists exactly its lines); Gross Income → account opens that account's
  register on its Income tab. Dates are kept. Every click puts "‹ Back to Flow" above the
  title, which returns to the Flow tab with the accounts and dates it had (and no category or
  transfer filter); going anywhere else drops the link.
  Check hook: CHECKEN_FLOW_CLICK=category|other|account|transfer.
- "Show where the money came from" (on by default) adds two columns before the accounts:
  income sources → Gross Income → the accounts the income was paid into → transfer receivers.
  Sources are income categories (leaf name, e.g. Income:Salary → "Salary"; full name if two
  leaves clash), the 8 largest, the rest as "Other income". Income = non-transfer transactions
  in view and in the dates, each split part by its category, netted per category and account
  (refunds come off; nothing-or-less is left out). A node's size is the larger of what comes in
  and what goes out; one scale for all columns, shrunk so small nodes keep 18 px for a label.
  Income bands are green and only tell on hover; transfer bands stay clickable.
- Sample data: Income:Salary (payroll on the 1st and 15th), Income:Interest (savings, 28th),
  Income:Dividends (Retirement Fund, 26th), one Income:Other Income sale.

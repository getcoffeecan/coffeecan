# Coffee Can

A private net worth tracker. Your data lives in your own Google Sheet. No
server, no account with us, nothing we can see.

- **Your Google Sheet is the database.** The app creates one spreadsheet in
  your own Google Drive and reads and writes only that file (OAuth scope
  `drive.file`). It cannot see anything else in your Drive.
- **There is no Coffee Can server.** The app talks to Google and to nothing
  else. The developer has no way to see what you own, and there are no
  analytics that could.
- **No account connections.** The app never asks for bank or brokerage
  logins. You enter what you hold: stocks, funds, crypto, property, cash,
  debts.
- **Prices come from `GOOGLEFINANCE` formulas** in your sheet. Anything Google
  cannot price can be entered by hand or with your own formula.
- **The sheet stays yours.** Edit it directly, rename and reorder tabs and
  columns, share it, or stop using the app and keep the spreadsheet.

Private means private from us and from data brokers. Your data sits in your
Google account, so Google's own privacy terms apply to it.

Status: early development. Nothing here is usable as an app yet.

## Repository layout

| Path | What it is |
|---|---|
| `crates/coffeecan` | The core library (Rust): sheet layout, Google Sheets client, sync |
| `crates/coffeecan-cli` | Developer tool that runs the core against a real spreadsheet |

## Building

```
cargo test
cargo run -p coffeecan-cli -- --help
```

The repository contains no Google credentials. To run the CLI against Google
you need your own OAuth client:

1. Create a Google Cloud project and enable the Google Sheets API and the
   Google Drive API.
2. Configure the OAuth consent screen with the single scope `drive.file`, and
   add yourself as a test user.
3. Create an OAuth client of type "Desktop app", download its JSON, and save
   it as `~/.config/coffee-can/credentials.json`.
4. Run `cargo run -p coffeecan-cli -- auth`.

A spreadsheet is only visible to the OAuth client that created it, so a build
using your own client cannot open spreadsheets made by another build.

## License

GPL-3.0-only. See `LICENSE`.

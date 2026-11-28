# Coffee Can

A private portfolio and net worth tracker for people who check their
investments about once a month.

- **Your Google Sheet is the database.** The app creates one spreadsheet in
  your own Google Drive and reads and writes only that file (OAuth scope
  `drive.file`). There is no Coffee Can server, and the developer cannot see
  your holdings.
- **Prices come from `GOOGLEFINANCE` formulas** in that sheet. Anything Google
  cannot price can be entered by hand or with your own formula.
- **You can edit the sheet directly.** Tabs and columns are tracked with
  developer metadata, so renaming and reordering them is fine.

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

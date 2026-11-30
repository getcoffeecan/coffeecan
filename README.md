# Coffee Can

A private net worth tracker. Your data lives in your own Google Sheet. No
server, no account with us, nothing we can see.

- **Your Google Sheet is the database.** The app creates a spreadsheet in
  your own Google Drive and reads and writes only the files it created
  (OAuth scope `drive.file`). It cannot see anything else in your Drive.
- **A spreadsheet for each entity.** Keep one for the household, one for a
  company, one for a trust, one for a parent whose finances you look after.
  Each is its own file with its own history, and you switch between them in
  the app as profiles. Because they are separate files, each can be shared
  with different people.
- **There is no Coffee Can server.** The app talks to Google and to nothing
  else. The developer has no way to see what you own, and there are no
  analytics that could.
- **No account connections.** The app never asks for bank or brokerage
  logins. You enter what you hold: stocks, funds, crypto, property, cash,
  debts.
- **Prices come from `GOOGLEFINANCE` formulas** in your sheet. Anything Google
  cannot price can be entered by hand or with your own formula.
- **Accounts and owners.** Say where each purchase is held and who owns it,
  then see net worth by account, by owner or by how it is taxed.
- **The sheet stays yours.** Edit it directly, rename and reorder tabs and
  columns, share it, or stop using the app and keep the spreadsheet.

Private means private from us and from data brokers. Your data sits in your
Google account, so Google's own privacy terms apply to it.

Status: early development. Nothing here is usable as an app yet.

## Repository layout

| Path | What it is |
|---|---|
| `crates/coffeecan` | The core library (Rust): sheet layout, Google Sheets client, sync, valuation, history |
| `crates/coffeecan-cli` | Developer tool that runs the core against a real spreadsheet |
| `crates/uniffi-bindgen` | Generates the Swift (and later Kotlin) bindings for the core |
| `apple/CoffeeCanCore` | Swift package wrapping the core, with a headless check and a bare demo window |
| `scripts/build-apple.sh` | Builds the core for macOS and generates the Swift bindings |

The apps are native on each platform and share the Rust core. The core owns
everything about the spreadsheet; the apps own sign-in and the interface.

## Building

```
cargo test
cargo run -p coffeecan-cli -- --help
```

The repository contains no Google credentials. To run anything against Google
you need your own OAuth client:

1. Create a Google Cloud project and enable the Google Sheets API and the
   Google Drive API.
2. Configure the OAuth consent screen with the single scope `drive.file`, and
   add yourself as a test user.
3. Create an OAuth client of type "Desktop app", download its JSON, and save
   it as `~/.config/coffee-can/credentials.json`.
4. Run `cargo run -p coffeecan-cli -- auth`, then `create` to make a
   spreadsheet.

A spreadsheet is only visible to the OAuth client that created it, so a build
using your own client cannot open spreadsheets made by another build.

### Swift

Requires Xcode and the Rust target `aarch64-apple-darwin`.

```
./scripts/build-apple.sh
cd apple/CoffeeCanCore
swift run coffeecan-probe     # syncs the CLI's current spreadsheet and prints it
swift run CoffeeCanApp        # the same in a bare SwiftUI window
```

Both use the token and spreadsheet of the CLI above. The demo window is a
check that Swift can drive the core, not the app's interface.

## License

GPL-3.0-only. See `LICENSE`.

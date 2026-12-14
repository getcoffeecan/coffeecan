<div align="center">
  <a href="https://getcoffeecan.com">
    <img src="https://getcoffeecan.com/media/mark.png" alt="The Coffee Can logo: a coffee tin with a coin going into it" width="100">
  </a>

  <h1>Coffee Can</h1>

  <p>
    <strong>A private net worth tracker you can share.</strong>
    <br>
    Everything you own and owe, in your own Google Sheet. Nothing we can see.
    <br>
    Share it to edit or only to view. Prices update on their own, and history fills in whenever you open it.
  </p>

  <p>
    <a href="https://getcoffeecan.com">Website</a>
    ·
    <a href="https://getcoffeecan.com/pricing">Pricing</a>
    ·
    <a href="https://getcoffeecan.com/security">How it stays private</a>
    ·
    <a href="https://getcoffeecan.com/import">Importing a file</a>
    ·
    <a href="https://getcoffeecan.com/support">Support</a>
    ·
    <a href="https://coffeecan.userjot.com/">Feedback</a>
  </p>

  <p>
    <a href="https://apps.apple.com/app/id6841485268"><img src="https://getcoffeecan.com/media/app-store-badge.svg" alt="Download on the App Store" height="56"></a>
    &nbsp;
    <a href="https://play.google.com/store/apps/details?id=com.getcoffeecan.app"><img src="https://getcoffeecan.com/media/google-play-badge.svg" alt="Get it on Google Play" height="56"></a>
  </p>

  <p>
    Look around with sample data first, with no sign-in.
    <br>
    Free for 14 days, then a one-time $19.99.
    <br>
    For iPhone, iPad and Android. The Mac app: coming soon to the App Store.
  </p>
</div>

![The Coffee Can overview on a Mac: net worth, a chart of it over the years, and holdings grouped by asset type](https://getcoffeecan.com/media/mac-overview.webp)

Coffee Can is an open-source net worth tracker for iPhone, iPad and Android,
with a Mac app coming soon. It keeps everything you own and owe (stocks and
funds, property, private funds, bonds, cash and debts, in any currency) in a
Google Sheet in your own Drive. It connects to no bank and has no server of
its own, and it is a one-time purchase with no subscription.

## Private by design

Your data goes from your device to your own Google Sheet, and never to us.

- **One Google permission.** The app asks Google for one permission,
  `drive.file`: it can open only the spreadsheets it made or you picked for it.
  Nothing else in your Drive, no mail, no contacts.
- **There is no Coffee Can server.** No account with us, no analytics, nothing
  we could look at. [Every connection, listed](https://getcoffeecan.com/security).
- **No bank or brokerage logins.** You enter what you hold, or import a file
  you downloaded. Nobody signs in to your bank.

What you're still trusting: Google, which stores your spreadsheet and can read
it; your Google account, which should have 2-step verification; and us, for one
thing: that the store's app is built from the code in this repository.
[How it works, and how to check for yourself](https://getcoffeecan.com/security).

## The spreadsheet stays yours

The app keeps nothing of its own. What you see in it is what is in your sheet:
open it whenever you like, edit it directly, and stop using the app whenever
you like and keep it.
[How the app and the sheet work together](https://getcoffeecan.com/google-sheet).

<p align="center"><img src="https://getcoffeecan.com/media/part-sheet.webp" alt="The sample portfolio's spreadsheet open in Google Sheets: the Holdings tab with a row for each holding" width="620"></p>

## Share a portfolio, to edit or only to view

Share it from the app with their Google account; they open it in their own
Coffee Can. No accounts with us, no seats to pay for.

- **As an editor**, for a partner who keeps it up with you.
- **As a viewer**, for an adviser, an accountant or family: their app shows
  everything and can change nothing.

<p align="center"><img src="https://getcoffeecan.com/media/part-sharing.webp" alt="Sharing in the app's settings, on the sample portfolio: the owner, an editor, and a field to share with somebody else" width="760"></p>

## It keeps itself up to date

Enter what you hold once, or bring it in from a file. After that you type only
what changes.

- **Prices come from Google Finance.** Formulas in your own sheet fetch prices
  and exchange rates. They can be late, and what Google has no price for, you
  type.
- **History and income work themselves out.** Days you were away are estimated
  and filled in, and what each holding should pay is worked out month by month.
- **Start from a file.** [Import an account](https://getcoffeecan.com/import)
  from the CSV your bank or broker lets you download.

It does not connect to your bank. [Who that suits, and who it does not](#is-it-for-you).

## Features

### All of it, not only the brokerage account

- Stocks, funds, crypto, gold, bonds, deposits and cash
- Property, rentals, private funds, mortgages and other debts
- Any currency, converted at each day's rate

<p align="center"><img src="https://getcoffeecan.com/media/part-allocation.webp" alt="The allocation page: a portfolio as a treemap by asset type, with a table of value and share" width="860"></p>

### See how each thing has really done

- Money-weighted returns that count when you put money in
- By period, for one holding or any group of them
- Value against money in, with or without income

<p align="center"><img src="https://getcoffeecan.com/media/mac-holding-chart.webp" alt="A holding's page: its value over time against the money put in, and the same with the income it paid" width="860"></p>

### Set a plan, watch the drift, rebalance on paper first

- A target share for each group, and a band it may drift in
- A proposed rebalance that moves no more than the bands ask for
- The gain and an estimated tax on what you would sell
- All on paper: nothing is traded

<p align="center"><img src="https://getcoffeecan.com/media/part-rebalance.webp" alt="The targets page while rebalancing: stocks are over their band, a sale is chosen, and each group shows where it would stand" width="640"></p>

### Know what is coming in, month by month

- Dividends, interest, rent and coupons for the next twelve months
- What actually arrived, beside what was expected
- A US federal tax estimate from the same figures

<p align="center"><img src="https://getcoffeecan.com/media/part-income.webp" alt="The income page: what is expected over the next twelve months, a bar for each month, and the first holdings" width="560"></p>

<p align="center"><sub>Light bars: the past year, as received. Dark bars: the next twelve months, as expected.</sub></p>

### Look back on every sale

- Cost, proceeds, income while held and the return, sale by sale
- Each sale on a chart, by its date and its return
- By holding, year, asset type, account or owner

<p align="center"><img src="https://getcoffeecan.com/media/part-sold.webp" alt="The Sold page: the realised gain on eight sold lots, and each sale as a bubble by its date and return" width="760"></p>

### Yours, theirs and the trust's

- See what each person, a trust or a company holds
- A separate spreadsheet for each entity, switched like profiles
- A short review list of what needs a look

<p align="center"><img src="https://getcoffeecan.com/media/part-owners.webp" alt="The overview grouped by owner: what two people hold together and what each holds alone" width="860"></p>

### On the Mac, ask your own AI assistant about your portfolio

The Mac app is coming soon to the App Store.

- An assistant that runs on your Mac can read your portfolio (a local MCP server)
- Read-only, and off until you turn it on
- For each profile: nothing, percentages only, or everything
- No server of ours in between; what it reads goes to the company that runs
  the assistant
- [How it works, and which assistants](https://getcoffeecan.com/assistant)

<p align="center"><img src="https://getcoffeecan.com/media/part-assistant.webp" alt="The Mac app's settings: Connect an AI assistant turned on, with a level for the profile" width="760"></p>

### And the rest

- **Property under construction.** An off-plan purchase with its schedule of
  instalments; fees and taxes on top of the price are part of the return.
- **Private funds.** A commitment with its capital calls and distributions.
- **Bonds and deposits.** Maturity, coupon and the payments to come.
- **Physical gold.** Entered by weight and karat, valued at the gold price.
- **Export.** Positions, lots, transactions, income and performance as CSV,
  XLSX or PDF.
- **Kept to yourself on the device.** Lock the app with Touch ID, Face ID or
  your fingerprint, and hide balances with one tap.
- **Light, dark and four looks.**

## A desktop app and a phone app

A full app on the Mac, and the same app on iPhone, iPad and Android, on the
same spreadsheet. The apps are native on each platform (SwiftUI, Jetpack
Compose) and share one core written in Rust.

**On the Mac, a native desktop app.** A sidebar, sortable tables and every page
at full width. The Mac app is coming soon to the App Store; until then it can
be built from this repository (see below).

<p align="center"><img src="https://getcoffeecan.com/media/mac-performance.webp" alt="The performance page in the Mac app, with the sidebar, the return of the whole portfolio, and each holding's" width="860"></p>

**On iPhone and iPad, the same portfolio in your pocket.** The same pages,
folded for a small screen. A wide iPad gets the Mac's layout.

<p align="center">
  <img src="https://getcoffeecan.com/media/iphone-overview.webp" alt="The overview on an iPhone" width="200">
  <img src="https://getcoffeecan.com/media/iphone-performance.webp" alt="The performance page on an iPhone" width="200">
  <img src="https://getcoffeecan.com/media/iphone-rental.webp" alt="A rental property's page on an iPhone" width="200">
  <img src="https://getcoffeecan.com/media/iphone-review.webp" alt="The review page on an iPhone" width="200">
</p>

**The same app on Android.** For phones, tablets and foldables, from Google Play.

<p align="center">
  <img src="https://getcoffeecan.com/media/android-overview.webp" alt="The overview on an Android phone" width="200">
  <img src="https://getcoffeecan.com/media/android-holding.webp" alt="An index fund's page on an Android phone" width="200">
  <img src="https://getcoffeecan.com/media/android-income.webp" alt="The income page on an Android phone" width="200">
  <img src="https://getcoffeecan.com/media/android-allocation.webp" alt="The allocation page on an Android phone" width="200">
</p>

## Is it for you?

**A good fit if you**

- buy and hold, and trade a few times a year
- want one view across accounts, countries and currencies
- would rather not hand out bank logins
- like owning a spreadsheet you can open and edit

**Not a fit if you**

- want every transaction brought in automatically
- trade often
- need Windows or Linux
- won't keep financial data in Google
- want budgeting or spending tracking

## Free for 14 days. Then $19.99, once.

No subscription, no ads, no tracking. One purchase covers the Mac, iPhone and
iPad, and your Family Sharing group. Android is the same price on Google Play;
if you use both, you pay once: send us the receipt.
[Pricing in full](https://getcoffeecan.com/pricing), and how it compares with
[Kubera](https://getcoffeecan.com/vs-kubera) and
[Tiller](https://getcoffeecan.com/vs-tiller).

Look around with sample data first, with no sign-in.

A copy you build from this repository, for any platform, has no trial and asks
for no purchase; there are no built apps to download here.

## Repository layout

| Path | What it is |
|---|---|
| `crates/coffeecan` | The core library (Rust): sheet layout, Google Sheets client, sync, valuation, history |
| `crates/coffeecan-cli` | Developer tool that runs the core against a real spreadsheet |
| `crates/uniffi-bindgen` | Generates the Swift and Kotlin bindings for the core |
| `apple/CoffeeCanCore` | The Swift package: the core's bindings and the app for Mac, iPhone and iPad (`Sources/CoffeeCan`) |
| `apple/project.yml` | The iPhone app's Xcode project (xcodegen), built from the same Swift sources as the Mac app |
| `scripts/build-apple.sh` | Builds the core for macOS, iPhone and the iPhone simulator and generates the Swift bindings |
| `scripts/run-ios.sh` | Builds the iPhone app and runs it in the simulator |
| `scripts/install-mac.sh` | Builds the Mac app as a release and installs it in /Applications |
| `android` | The Android app (Kotlin, Jetpack Compose), on the same Rust core |
| `scripts/build-android.sh` | Builds the core for Android and generates the Kotlin bindings |
| `scripts/run-android.sh` | Builds the Android app and runs it in the emulator |
| `scripts/bundle-android.sh` | Builds the bundle for Google Play and tags the commit it was built from |
| `scripts/archive-apple.sh` | Archives the iPhone app and the sandboxed Mac app for the App Store |
| `scripts/make-brand.py` | Cuts the icons and the in-app mark from the logo masters, or draws a plain stand-in when they are absent |

The apps are native on each platform and share the Rust core. The core owns
everything about the spreadsheet; the apps own sign-in and the interface.

## Building from source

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
swift run CoffeeCan           # the app itself; it signs in with the Desktop client above
```

The first two use the token and spreadsheet of the CLI above.
`./scripts/install-mac.sh` builds the app as a release and puts it in
/Applications.

### iPhone

Requires [xcodegen](https://github.com/yonaskolb/XcodeGen) and the Rust targets
`aarch64-apple-ios` and `aarch64-apple-ios-sim`.

```
./scripts/build-apple.sh
./scripts/run-ios.sh          # runs in the simulator on the CLI's token and spreadsheet
```

To sign in on a phone, the app needs an OAuth client of type "iOS" for its
bundle id, in the same Google Cloud project as the Desktop one, so both can
open the same spreadsheets. Save it as `apple/iOS/credentials.json`
(`{"client_id": "..."}`); it is bundled at build time and never committed.
Then open `apple/CoffeeCan.xcodeproj` (generated by `xcodegen generate --spec
apple/project.yml`) and run the `CoffeeCanPhone` scheme on a device.

### Android

Requires the Android SDK and NDK, JDK 17, `cargo install cargo-ndk` and the Rust
targets `aarch64-linux-android` and `x86_64-linux-android`.

```
./scripts/build-android.sh
./scripts/run-android.sh      # runs in an emulator on the CLI's token and spreadsheet
```

To sign in on a device, add an OAuth client of type "Android" to the same Google
Cloud project, for the app's package name and the SHA-1 of the key your build is
signed with. No client id goes into the code: Google matches the package and
the key.

## License

GPL-3.0-only. See `LICENSE`. Contributions are taken under the agreement in
[CLA.md](CLA.md); [CONTRIBUTING.md](CONTRIBUTING.md) says what a pull request
needs and where bugs and requests go.

The name "Coffee Can" and the Coffee Can logo are not covered by that licence
and are not in this repository. You are welcome to build and change the code;
a version you distribute needs its own name and icon. A build from source
draws a plain stand-in icon.

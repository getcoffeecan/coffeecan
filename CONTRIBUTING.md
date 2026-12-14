# Contributing

Thank you for looking. Coffee Can is a small project with one maintainer, so a
few lines on what helps.

## Bugs and requests

- Bugs and feature requests: the feedback board at
  <https://coffeecan.userjot.com/>.
- Anything private, and security problems: <support@getcoffeecan.com>. Please
  do not open a public issue for a security problem.
- Never attach your own spreadsheet or a broker's download. If the import
  misreads a file, the app can make a scrubbed copy to send: "Not reading your
  file right?" on the import's screens.

## Code

Ask before writing anything large: open an issue that says what you would
change and why. The app is kept small on purpose, and a change that adds a
feature may be turned down however well it is made. Fixes and small
improvements are welcome as they are.

What a pull request needs:

- The checks pass, from the workspace root:
  `cargo fmt --all`, `cargo clippy --all-targets --features coffeecan/ffi`,
  `cargo test` and `cargo test -p coffeecan --features ffi`.
- Rules live in the Rust core (`crates/coffeecan`), with a test. The apps show
  what the core works out; a rule written twice, once in Swift and once in
  Kotlin, will be asked to move.
- A change to what the user sees is made on Apple and on Android alike, or
  says which one is left.
- Test data is made up: no real account, figure, security held by a real
  person, or provider's name. Import layouts go in
  `crates/coffeecan/tests/fixtures/import`, named for their shape.
- The app keeps its promises: no server, no analytics, no permission beyond
  `drive.file`, nothing sent anywhere but Google's own services.
- No artwork. The name "Coffee Can" and the logo are not in this repository
  and are not covered by its licence.

The README says how to build each app from source.

## Licence of contributions

The code is GPL-3.0-only. Because the app is also shipped through the app
stores, contributions are taken under the agreement in [CLA.md](CLA.md): you
keep your copyright and give Buildloop Foundry LLC the right to license your
contribution on other terms too. Your first pull request must carry the line
given at the end of that file.

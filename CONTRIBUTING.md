# Contributing to Stonewake

Bug reports, ideas and code are welcome. Please also read the
[code of conduct](CODE_OF_CONDUCT.md).

## Report a bug or suggest something

Open an [issue](https://github.com/axelwol/wizard-chess/issues). For a bug, please include:

- what you did, what you expected and what happened;
- whether it was the Windows or the browser version, and which browser;
- your graphics chip, if the picture is wrong or slow;
- the moves from the Chronicle, if it is about the rules or the computer's play.

## Set up

You need Rust 1.89 or newer and, on Windows, the Visual Studio C++ build tools. The browser build
also needs the WebAssembly target:

```powershell
rustup target add wasm32-unknown-unknown
```

`build-web.ps1` installs the matching version of `wasm-bindgen` if it is missing. The
[README](README.md#layout) explains where things are.

## Make a change

1. Fork the repository and create a branch from `develop`.
2. Keep each pull request to one subject.
3. Run the tests:

   ```powershell
   cargo test --release --workspace
   ```

4. Try the change in the game. If it affects the picture or input, check the browser version too,
   with WebGPU and with `?webgl`.
5. Open a pull request against `develop`. Say what changed and why, and add a screenshot if it is
   visible. `main` holds released work and is updated from `develop`.

For a larger change, open an issue first so that nobody works in vain.

## Publish a version

GitHub Actions tests and builds every pull request. When `develop` is merged into `main`, it also
updates the [web app](https://axelwol.github.io/wizard-chess/). To publish a new Windows download
as well, change `version` in `Cargo.toml` and add an entry with the same number to
[CHANGELOG.md](CHANGELOG.md) before merging. `package-windows.ps1` builds the same zip file locally.

## Guidelines

- `chess-core` has no dependencies. Please keep it that way, and add a test for any rule change.
- Statues, stone, metal and sound are generated in code. Prefer that to adding asset files.
- Update [MANUAL.md](MANUAL.md) when players will notice the change.
- Only contribute work that is your own or that you may share under this project's licence.
  Stonewake is an original world: please leave out names, characters, art and music from
  existing books, films and games.

Scripted scenes are handy for checking a fight or a screen without playing up to it:

```powershell
cargo run --release -p wizard-chess -- --scene fight:Q:R --at 1.5,3 --shots . --armour
```

This saves pictures 1.5 and 3 seconds into a queen's fight with a rook, in armour.

## Licence

Contributions are accepted under the [MIT licence](LICENSE.md).

# Stonewake

[![The Stonewake title screen, with both armies drawn up in the hall](docs/images/title.jpg)](https://youtu.be/C5RfwRaeBnM)

**[Play in the browser](https://axelwol.github.io/wizard-chess/)** ·
**[Download for Windows](https://github.com/AxelWol/wizard-chess/releases/latest)** ·
**[Watch the five-minute intro video on YouTube](https://youtu.be/C5RfwRaeBnM)**

Living chess, written in Rust. Two armies of stone statues fight over a board in a
drowned observatory: pieces march to their squares, and every capture is a duel that ends
with the loser cut apart and shattered.

Stonewake is an original game. The setting, names, statues, sounds and music were made for
it, and it is not connected to any book, film or series.

It runs on Windows and in the browser, with mouse, keyboard, touch or an Xbox controller.
The [manual](MANUAL.md) explains how to play.

## Screenshots

| Marble and basalt | Light and dark plate armour |
| --- | --- |
| ![A marble queen cutting into a basalt warhorse](docs/images/queen.jpg) | ![An armoured king bursting a queen's suit of plate](docs/images/armour-shatter.jpg) |

| Hints | Tutorial |
| --- | --- |
| ![The board with a suggested knight move ringed in green](docs/images/hint.jpg) | ![The knight lesson, with its explanation above the board](docs/images/lesson.jpg) |

## Play

| Mode | What it is |
| --- | --- |
| Learn to play | Twelve short lessons for newcomers: every piece, captures, check, checkmate, castling, en passant and promotion |
| Challenge the statues | One player against the computer, five strengths |
| Two players | Shared screen; the camera swings round each turn |
| Speed chess | Bullet 1+0, Blitz 3+2, Blitz 5+0, Rapid 10+5, against the computer or a friend |
| Tournament | Eight entrants, single elimination, one or two human players; draws are replayed with colours swapped |
| Exhibition | The computer plays both sides |

The clock stops while statues move and fight. Hints and takebacks are off in tournaments, and
takebacks are off whenever a clock is running.

New players, and lazy ones, can set **Hints** to *Every move* on the set-up screen or in the pause
menu. The best move then glows on the board each turn. Otherwise ask for one with H or Y.

**Pieces** switches between marble and basalt statues and light and dark plate armour, on the
set-up screen or in the pause menu. Armour fights its own way: the first two heavy blows
dent the plates, the victim strikes back, a third tears an arm away, and the last bursts the suit.

If the picture is not smooth, switch it to *Fast* in the pause menu.
That is already the default in a browser; choose *Rich* there if the graphics chip can take it.

| Action | Mouse and keyboard | Xbox controller |
| --- | --- | --- |
| Choose and move | Click or tap, or arrows + Enter | Left stick or D-pad, A |
| Cancel | Backspace | B |
| Next / previous movable piece | Tab | RB / LB |
| Orbit | Right-drag, or Q E R F | Right stick |
| Zoom | Wheel, or - and = | LT / RT |
| Hint / take back | H / U | Y / X |
| Skip a fight | Click or Enter | A |
| Guided camera on or off | C | View |
| Pause | Esc | Menu |
| Sound / full screen | M / F11 | Pause menu |

A controller can be connected at any time. On Windows it also rumbles on heavy blows.

## Build

Needs Rust 1.89 or newer and, on Windows, the Visual Studio C++ build tools. The browser version
also needs `rustup target add wasm32-unknown-unknown`.

```powershell
git clone https://github.com/axelwol/wizard-chess.git
cd wizard-chess
cargo run --release -p wizard-chess      # Windows
.\build-web.ps1                          # browser version, into .\dist
.\serve-web.ps1                          # then open http://localhost:8080
```

`dist` is a static site and can be hosted anywhere that serves `.wasm` as
`application/wasm`. The page uses WebGPU when the browser has it and otherwise falls back to
WebGL2, which drops ambient occlusion, volumetric light and depth of field and only
imitates reflections. Add `?webgl` to the address to force it.

## Layout

- `crates/chess-core`: rules, search, clocks and brackets. No dependencies.
- `crates/game/src/sculpt.rs`: the statues, modelled in code as solids and meshed at start-up.
  Torsos are also split into fragments here, so what breaks is the statue itself.
- `crates/game/src/sculpt/armour.rs`: the plate armour, including its dented versions.
- `crates/game/src/stone.wgsl`: procedural marble, basalt, steel and tarnished bronze.
- `crates/game/src/stage.rs`: movement and fight choreography.
- `crates/game/src/camera.rs`: seat, guided tours and fight cuts.
- `crates/game/src/hall.rs`, `fx.rs`, `sound.rs`: setting, effects and synthesised audio.
- `crates/game/src/lessons.rs`: the tutorial.
- `crates/game/src/play.rs`, `think.rs`, `ui.rs`: match flow, computer turns and menus.
- `crates/game/src/capture.rs`: scripted screenshots, for example
  `wizard-chess --scene fight:Q:R --at 1.5,3 --shots .`

```powershell
cargo test --release
```

The tests check move generation against published perft counts, draw rules, notation, clocks,
brackets, that the computer finds mates, and that a stronger level beats a weaker one. Every
lesson is checked to be solvable and to show what it claims.

## Contributing

Bug reports, ideas and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) and the
[code of conduct](CODE_OF_CONDUCT.md).

## Licence

Stonewake is released under the [MIT licence](LICENSE.md).

The interface font, Libertinus Serif, is not covered by it. The font is under the
[SIL Open Font License](crates/game/assets/fonts/OFL.txt).

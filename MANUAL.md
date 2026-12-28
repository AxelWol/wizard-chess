# Stonewake manual

How to play Stonewake. To build it, see the [README](README.md).

- [Start the game](#start-the-game)
- [Your first game](#your-first-game)
- [Controls](#controls)
- [Game modes](#game-modes)
- [Match settings](#match-settings)
- [During a match](#during-a-match)
- [How games end](#how-games-end)
- [Troubleshooting](#troubleshooting)

## Start the game

**Windows:** get the zip file from the
[latest release](https://github.com/AxelWol/wizard-chess/releases/latest), unpack it and start
`Stonewake.exe`. The program is not signed, so Windows may warn you the first time: choose
**More info**, then **Run anyway**. From the source code, use `cargo run --release -p wizard-chess`.

**Browser:** open <https://axelwol.github.io/wizard-chess/> and choose **Enter the hall**. On your own
computer that is http://localhost:8080 after running `build-web.ps1` and `serve-web.ps1`.

The game is best with headphones.

## Your first game

If chess is new to you, choose **Learn to play**. Twelve short lessons cover every piece,
captures, check, checkmate, castling, en passant and promotion. Each one asks for a single move.
A wrong move is never held against you: you get a pointer and can try again, and H (Y on a
controller) shows the answer.

For a gentle first real game, choose **Challenge the statues**, set the opponent to *Novice* and
**Hints** to *Every move*.

## Controls

| Action | Mouse and keyboard | Xbox controller |
| --- | --- | --- |
| Choose and move | Click or tap, or arrows + Enter | Left stick or D-pad, A |
| Cancel | Backspace | B |
| Next / previous movable piece | Tab | RB / LB |
| Orbit the camera | Right-drag, or Q E R F | Right stick |
| Zoom | Wheel, or - and = | LT / RT |
| Hint | H | Y |
| Take back a move | U | X |
| Skip a fight | Click or Enter | A |
| Guided camera on or off | C | View |
| Pause | Esc | Menu |
| Sound on or off | M | Pause menu |
| Full screen | F11 | Pause menu |

To move, choose a piece and then one of the marked squares. To castle, move the king two squares
toward the rook. When a pawn reaches the far row, a menu asks what it should become.

A controller can be connected at any time. Browsers usually notice one only after you press a
button on it.

## Game modes

| Mode | What it is |
| --- | --- |
| Learn to play | The twelve-lesson tutorial |
| Challenge the statues | You against the computer |
| Two players | Two people sharing one screen; the camera swings round each turn |
| Speed chess | A game on the clock, against the computer or a friend |
| Tournament | Eight entrants, single elimination, one or two of them human |
| Watch an exhibition | The computer plays both sides |

A drawn tournament game is replayed with colours swapped. Hints and takebacks are not available
in tournaments.

## Match settings

Each mode shows the settings that apply to it.

**Opponent.** Five strengths, from weakest to strongest:

| Level | What to expect |
| --- | --- |
| Novice | Looks one move ahead and often errs |
| Adept | Sees simple threats, still makes mistakes |
| Master | Plans a few moves ahead and seldom slips |
| Archon | Looks deeper and does not err on purpose |
| Hollow Regent | Thinks the longest and plays the best it can |

**Your army.** White, Black, or *Let fate decide*. White moves first.

**Hints.** *Only when asked*, or *Every move*, which lights up a good move at each of your turns.

**Clock.** The second number is the seconds added after each move.

| Clock | Time for each player |
| --- | --- |
| Untimed | No limit |
| Bullet 1+0 | 1 minute |
| Blitz 3+2 | 3 minutes, plus 2 seconds a move |
| Blitz 5+0 | 5 minutes |
| Rapid 10+5 | 10 minutes, plus 5 seconds a move |

The clock stops while statues move and fight, and while the game is paused.

**Pieces.** *Marble and basalt* statues, or *Light and dark plate armour*. The armour fights its
own way: the first two heavy blows dent it, a third tears an arm away, and the last one bursts
the suit. The first time you choose armour it takes a few seconds to appear.

**Fights.** *Full, with camera cuts*, *Brief*, or *Board view only*. Any fight can be skipped.

## During a match

- The **Chronicle** lists the moves in standard chess notation.
- The panel beside each name shows which pieces that player has taken.
- The **guided camera** flies to important pieces and moments. Turn it off to keep a steady view.
- **Taking back** a move against the computer also takes back its reply. It is only possible in
  games without a clock.
- The **pause menu** holds hints, takebacks, resigning, the style of the pieces, sound, picture
  quality and full screen. You can change the pieces in the middle of a match.

## How games end

You win by checkmate, when your opponent resigns, or when their time runs out.

A game is drawn by:

- **stalemate:** the player to move is not in check but has no legal move;
- **threefold repetition:** the same position occurs three times;
- **fifty quiet moves:** fifty moves by each side without a capture or a pawn move;
- **too few pieces:** checkmate is no longer possible.

## Troubleshooting

**The picture is not smooth.** Set **Picture** to *fast* in the pause menu, or make the window
smaller. Laptops with two graphics chips often run browsers on the slower one: in Windows, open
Settings > System > Display > Graphics and set your browser to *High performance*.

**The browser says a simpler picture is used.** The browser has no WebGPU, so the game falls back
to WebGL2 without some lighting effects. A current version of Chrome or Edge usually has WebGPU.

**No sound in the browser.** Browsers allow sound only after a click, so use **Enter the hall**.
Then press M in case the sound is off.

**The controller does nothing.** Press a button to wake it. In a browser, click the page first.

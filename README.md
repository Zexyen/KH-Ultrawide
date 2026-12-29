# KH2 Ultrawide

Ultrawide and 16:10 support for Kingdom Hearts Final Mix and Kingdom Hearts II Final Mix (PC, Steam), as a mod for
[Keyhole](https://github.com/Zexyen/Keyhole). It's meant for any screen that isn't 16:9, and 16:9 looks the same
as without it.

The games already draw the scene as big as the window but cover everything outside 16:9 with bars. This mod:

- removes the bars and keeps models outside the 16:9 view from disappearing
- makes fades, dimmed screens and the backgrounds of menus fill the screen
- moves the HUD, the title and the shop to the edges of ultrawide screens

Other menus stay in the middle. On screens taller than 16:9 the HUD and menus stay where they were too, so there's
a bit of extra room above and below them. Pre-rendered films stay 16:9, as they would be distorted.

It was tried on Linux at 21:9, 32:9, 16:10 and 4:3. Windows, a real Steam Deck and the game over screens are
untested. So are Kingdom Hearts II's Gummi missions, and the first game's boss fights, synthesis and Coliseum cups.

In the first game, the Gummi Garage's building screen has a frame drawn for 16:9, so there's black beside it on
ultrawide screens. Its Theater is a separate program that this mod doesn't change.

## Install

In Keyhole's mod manager, install `Zexyen/KH2-Ultrawide`, turn it on and restart the game. Since v0.1.4 each game has
its own list of mods, so install it in both lists if you want it in both games.

By hand, copy `mod.yml` and `ultrawide.dll` into `mods/ultrawide/` in the game folder for Kingdom Hearts II, and into
`mods/kh1/ultrawide/` for the first game.

Then set Game Settings > Display > Screen Mode to Borderless Fullscreen, which always uses the size of your screen.
Fullscreen only fills it if you pick your screen's own resolution, and Windowed only offers 16:9 sizes. Steam Cloud
shares this setting between your computers, so a resolution picked on one can be wrong on another. If Game Settings
still has bars right after you change it, close it and open it again.

[ReFined](https://codeberg.org/KH-ReFined/KH2-MAIN) has its own ultrawide support that changes the same code, so
use one or the other. The mod uses the same plugin functions as OpenKH's Panacea, but it hasn't been tried there.

If the mod doesn't recognise the game's code it changes nothing and says why in `ultrawide.log` in the game folder.

## Build and test

`ultrawide.dll` is in the repository because mods are installed straight from it, so copy it over after a build:

    cargo build --release --target x86_64-pc-windows-gnu
    cp target/x86_64-pc-windows-gnu/release/ultrawide.dll .
    cargo test
    KEYHOLE_GAME=<game folder> cargo test -- --ignored    # finds every place it changes in your copy of the games

`play.py` checks the mod in Kingdom Hearts II on Linux. It plays by itself
with the mods you have installed, takes pictures of the title, menus, shop, save point, world map and fades, and
reports any that don't fill the screen. The first game has to be tried by hand.

    ./play.py <game folder> --mod .                             this folder's build at 3440x1440, all three runs
    ./play.py <game folder> --mod . --size 1920x1200 garden     one run at another size
    ./play.py <game folder>                                     only the mods you have installed

The runs are `title`, `garden` and `world`. The last two need the randomizer's Garden of Assemblage mod. The
game runs hidden with a copy of its Proton prefix, so your saves aren't touched. Steam has to be running, and
you need gamescope, xdotool and ImageMagick.

If it says it gave up waiting for the station, a key press got lost at the title. Run it again.

## Credits

The places it changes in Kingdom Hearts II were found by studying
[ReFined](https://codeberg.org/KH-ReFined/KH2-MAIN). None of its code or files are used.

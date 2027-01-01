# KH Ultrawide

Arbitrary Aspect Ratio (21:9 / 32:9 / 16:10) support for Kingdom Hearts Final Mix, Re:Chain of Memories, Kingdom Hearts II Final Mix,
Birth by Sleep Final Mix and Dream Drop Distance HD (PC, Steam), as a mod for [Keyhole](https://github.com/Zexyen/Keyhole). It's meant for any screen that isn't 16:9,
and 16:9 looks the same as without it.

The games already draw the scene as big as the window but cover everything outside 16:9 with bars. This mod:

- removes the bars and keeps models outside the 16:9 view from disappearing
- makes fades, dimmed screens and the backgrounds of menus fill the screen
- moves the HUD, the title, Kingdom Hearts II's shop and Birth by Sleep's command deck panels to the edges of
  ultrawide screens

Other menus stay in the middle. On screens taller than 16:9 the HUD and menus stay where they were too, so there's
a bit of extra room above and below them. Pre-rendered films stay 16:9, as they would be distorted.

It was tried on Linux at 21:9, 32:9, 16:10 and 4:3.

In the first game, the Gummi Garage's building screen has a frame drawn for 16:9, so there's black beside it on
ultrawide screens. Its Theater is a separate program that this mod doesn't change.

Some of Birth by Sleep's cutscenes have a drawn picture for a background instead of a real room. There's nothing past
16:9 in those, so they keep their black bars. On ultrawide screens the scores and the map on the Command Board stay
where they are at 16:9.

Re:Chain of Memories was tried in Castle Oblivion, the first battle in Traverse Town, one save in Halloween Town and
the pause menu. Boss fights, the Moogle Shop, the minigames and Riku's story haven't been checked, so something there
may still be in the wrong place or end at 16:9.

Dream Drop Distance was only tried in its first hour or so: the Ursula fight, the first dive and Traverse Town up to
your first Spirit. Later worlds, the world map, Flick Rush and Riku's side haven't been checked, so something there may
still be in the wrong place or end at 16:9. Some versions of Proton show only a black screen in this game, with or
without mods. Proton 9.0 and GE-Proton11-9 worked.

## HUD position

You can keep the HUD in the middle instead. Open the pause menu, go to Config and set HUD Position to Full Screen or
Centered. It changes right away in the first game and Dream Drop Distance, and when you leave Config in the other two.
Centered puts the HUD where it is on a 16:9 screen, and everything else still fills the screen. In the first game,
what's on screen while you fly the Gummi Ship stays at the edges. The row is in English in every language. Dream Drop
Distance's Default settings button puts it back to Full Screen.

It's saved in `ultrawide.cfg` in the game folder and not in your saves, so each computer can have its own. Each game
has its own line in it. To change it without the menu, put any of these in that file before you start the game, with
`centered` or `full`:

    kh1_hud = centered
    recom_hud = centered
    kh2_hud = centered
    bbs_hud = centered
    kh3d_hud = centered

Re:Chain of Memories doesn't have the row in its menu, so the file is the only way to change it there.

If another mod changes the Config menu too, the row isn't added and `ultrawide.log` says why. The rest still works.

## Install

In Keyhole's mod manager, install `Zexyen/KH-Ultrawide`, turn it on and restart the game. Since v0.1.4 each game has
its own list of mods, so install it in the list of every game you want it in.

By hand, copy `mod.yml` and `ultrawide.dll` into `mods/ultrawide/` in the game folder for Kingdom Hearts II, into
`mods/kh1/ultrawide/` for the first game, into `mods/recom/ultrawide/` for Re:Chain of Memories, into
`mods/bbs/ultrawide/` for Birth by Sleep and into `mods/kh3d/ultrawide/` for Dream Drop Distance.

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

Dream Drop Distance is in the HD 2.8 folder, so run the last one again with that folder to check it.

`play.py` checks the mod in Kingdom Hearts II on Linux. It plays by itself with the mods you have installed,
takes pictures of the title, menus, shop, save point, world map and fades, and reports any that don't fill the
screen. It also changes HUD Position and checks that it gets saved. The other games have to be tried
by hand.

    ./play.py <game folder> --mod .                             this folder's build at 3440x1440, all four runs
    ./play.py <game folder> --mod . --size 1920x1200 garden     one run at another size
    ./play.py <game folder>                                     only the mods you have installed

The runs are `title`, `garden`, `world` and `hud`. All but `title` need the randomizer's Garden of Assemblage mod. The
game runs hidden with a copy of its Proton prefix, so your saves aren't touched. Steam has to be running, and
you need gamescope, xdotool and ImageMagick.

If it says it gave up waiting for the station, a key press got lost at the title. Run it again.

## Credits

The places it changes in Kingdom Hearts II were found by studying
[ReFined](https://codeberg.org/KH-ReFined/KH2-MAIN). None of its code or files are used.

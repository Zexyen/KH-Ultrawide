#!/usr/bin/env python3
"""Plays Kingdom Hearts II by itself, with your mods, and takes pictures of its full screen menus and effects.

    ./play.py <game folder> [--size 3440x1440] [--out <folder>] [--mod <folder> ...] [title garden world hud]

Each run starts the game anew. All but `title` need the randomizer's Garden of Assemblage, where a new game
has a shop and a save point within reach. Every picture is checked for a seam where 16:9 ends, and the exit code
is 1 if there is one.

The game runs in a hidden gamescope with a copy of its Proton prefix, so your saves and your screen are left
alone. Steam has to be running. Needs gamescope, xdotool and ImageMagick.
"""
import argparse, atexit, ctypes, os, shutil, signal, struct, subprocess, sys, time
from pathlib import Path

APP, EXE = "2552430", "KINGDOM HEARTS II FINAL MIX.exe"
HOME = Path.home() / ".cache/keyhole-run"
# In the Steam release's memory: world and room, if Sora can be moved (0), the reaction command on offer and
# where Sora is, relative to a pointer. The first three are from the GoA mod.
ROOM, CONTROL, REACTION, SORA, POSITION = 0x717008, 0x2A171E8, 0x2A11162, 0xABCFE8, 0x670
STATION, GARDEN, WORLD_MAP = (2, 0x20), (4, 0x1A), (15, 0)


class Game:
    def __init__(self, folder, size, out, mods):
        self.out, self.bad = out, []
        self.width, self.height = map(int, size.split("x"))
        out.mkdir(parents=True, exist_ok=True)
        data = folder.parents[1] / "compatdata" / APP
        # The Proton you last played with.
        proton = next(l for l in (data / "config_info").read_text().splitlines() if "/files/" in l).split("/files/")[0]
        self.wineserver = proton + "/files/bin/wineserver"
        shutil.rmtree(HOME, ignore_errors=True)
        game = HOME / "game"
        game.mkdir(parents=True)
        subprocess.run(["cp", "-a", "--reflink=auto", data, HOME / "prefix"], check=True)
        # Borderless Fullscreen, as the other modes use the resolution you picked instead of --size.
        for config in (HOME / "prefix/pfx/drive_c/users/steamuser/Documents/My Games").glob("*/Steam/*/config1525.dat"):
            with open(config, "r+b") as f:
                f.seek(0x18)
                f.write(b"\x01")
        # What the game, Keyhole or a script may write to is copied.
        for f in ["Image", "STEAM", "dependencies", EXE, "steam_api64.dll", "steam_appid.txt", "LuaBackend.dll"]:
            (game / f).symlink_to(folder / f)
        shutil.copy(folder / "dinput8.dll", game)
        shutil.copytree(folder / "mods", game / "mods")
        for mod in mods:
            # Mods that aren't in order.txt go by name and the last one wins, so this beats a copy you have installed.
            to = game / "mods" / f"zz-{mod.resolve().name}"
            shutil.copytree(mod, to, ignore=shutil.ignore_patterns(".git", "target"))
        if (folder / "LuaBackend.toml").exists():
            toml = (folder / "LuaBackend.toml").read_text()
            (game / "LuaBackend.toml").write_text(toml.replace(str(folder), str(game)))

        # Adopts Wine's orphans. Only a parent may read the game's memory.
        ctypes.CDLL(None).prctl(36, 1, 0, 0, 0)
        env = dict(os.environ, STEAM_COMPAT_DATA_PATH=str(HOME / "prefix"), SteamAppId=APP, SteamGameId=APP,
                   STEAM_COMPAT_CLIENT_INSTALL_PATH=str(Path.home() / ".local/share/Steam"),
                   WINEDLLOVERRIDES="version,dinput8=n,b")
        w, h = str(self.width), str(self.height)
        tell = 'echo "$DISPLAY $GAMESCOPE_WAYLAND_DISPLAY" > "$0"; exec "$@"'
        self.process = subprocess.Popen(
            ["gamescope", "--backend", "headless", "-W", w, "-H", h, "-w", w, "-h", h, "-r", "60", "--",
             "sh", "-c", tell, HOME / "display", proton + "/proton", "waitforexitandrun", "./" + EXE],
            cwd=game, env=env, stdin=subprocess.DEVNULL, stdout=open(HOME / "log", "w"), stderr=subprocess.STDOUT,
            start_new_session=True)
        atexit.register(self.stop)
        signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
        self.wait(lambda: (HOME / "display").exists() and (HOME / "display").read_text().strip(), 30, "gamescope")
        x, wayland = (HOME / "display").read_text().split()
        self.env = dict(os.environ, DISPLAY=x, GAMESCOPE_WAYLAND_DISPLAY=wayland)
        self.wait(self.attach, 90, "the game")
        # The logos and the drawings before the title. It goes back to them if nothing is pressed for a while.
        time.sleep(40)

    def attach(self):
        """Finds the game's process and where its code is loaded."""
        if self.process.poll() is not None:
            sys.exit(f"The game did not start, see {HOME / 'log'}")
        for maps in Path("/proc").glob("[0-9]*/maps"):
            try:
                line = next(l for l in maps.read_text().splitlines() if l.endswith(EXE))
                # Your own game may be running too.
                if os.readlink(maps.parent / "cwd") != str(HOME / "game"):
                    continue
                self.base, self.memory = int(line.split("-")[0], 16), open(maps.parent / "mem", "r+b", buffering=0)
                return True
            except (OSError, StopIteration):
                pass

    def stop(self):
        subprocess.run([self.wineserver, "-k"], env=dict(os.environ, WINEPREFIX=str(HOME / "prefix/pfx")))
        try:
            self.process.wait(5)
        except subprocess.TimeoutExpired:
            os.killpg(self.process.pid, signal.SIGKILL)

    def read(self, at, kind="B"):
        self.memory.seek(self.base + at)
        return struct.unpack("<" + kind, self.memory.read(struct.calcsize("<" + kind)))

    def write(self, at, kind, *values):
        self.memory.seek(self.base + at)
        self.memory.write(struct.pack("<" + kind, *values))

    def wait(self, until, seconds, what):
        end = time.time() + seconds
        while not until():
            if time.time() > end:
                sys.exit(f"Gave up waiting for {what}")
            time.sleep(0.1)

    def hold(self, key, seconds=0.12):
        subprocess.run(["xdotool", "keydown", key], env=self.env, check=True)
        time.sleep(seconds)
        subprocess.run(["xdotool", "keyup", key], env=self.env, check=True)

    def press(self, *keys, then=0.6):
        for key in keys:
            self.hold(key)
            time.sleep(then)

    def picture(self, name):
        file = self.out / f"{name}.png"
        file.unlink(missing_ok=True)
        asked = 0

        def done():
            nonlocal asked
            # gamescope drops the request if the game shows nothing new, like when it loads.
            if not file.exists() and time.time() - asked > 1:
                asked = time.time()
                subprocess.run(["gamescopectl", "screenshot", file], env=self.env, check=True, capture_output=True)
            # It is written in the background, and ends with this.
            return file.exists() and file.read_bytes()[-8:-4] == b"IEND"
        self.wait(done, 30, file.name)
        seams = self.seams(file)
        self.bad += [name] * bool(seams)
        print(f"{name}: " + (f"seam at {seams}" if seams else "ok"), flush=True)

    def pictures(self, name, count):
        for i in range(count):
            self.picture(f"{name}{i}")

    def seams(self, file):
        """Columns near the edges of 16:9 or the screen where the picture changes from top to bottom."""
        width, height, turn = self.width, self.height, []
        side = (width - height * 16 // 9) // 2
        if side <= 0:
            # Taller than 16:9, so turn the picture on its side and look for rows.
            width, height, turn = height, width, ["-transpose"]
            side = (width - height * 9 // 16) // 2
        if side <= 0:
            return []
        gray = subprocess.run(["magick", file, *turn, "-colorspace", "Gray", "-depth", "8", "gray:-"], check=True, capture_output=True).stdout
        rows = [gray[y * width:][:width] for y in range(0, height, 4)]
        reach = min(self.height // 18, side - 8)
        # Text boxes in the menus end just inside the top and bottom of 16:9.
        inside = 4 if turn else reach // 4

        def step(a, b):
            """Whether most rows get brighter from column a to b, or most get darker."""
            change = [row[b] - row[a] for row in rows]
            return max(sum(c > 4 for c in change), sum(c < -4 for c in change)) > len(rows) * 0.5
        near = [*range(side - reach, side + inside), *range(width - side - inside, width - side + reach)]
        # A line or a slope is not a seam, so it has to be even on both sides.
        found = [x for x in near if step(x - 2, x + 2) and not step(x - 8, x - 2) and not step(x + 2, x + 8)]
        # It shows in several columns then. The beams of light in the menus can do so in one.
        found = [x for x in found if x - 1 in found and x + 1 in found]
        return [x for x, y in ((0, 5), (width - 1, width - 6)) if step(x, y)] + found

    def room(self):
        return self.read(ROOM, "BB")

    def go(self, x, y, z, reaction, walk="dwas"):
        """Puts Sora somewhere and walks him a step in each direction until he can react to something."""
        for key in walk * 3:
            self.write(self.read(SORA, "Q")[0] - self.base + POSITION, "3f", x, y, z)
            time.sleep(0.4)
            self.hold(key, 0.1)
            time.sleep(0.5)
            if self.read(REACTION, "H")[0] in reaction:
                return self.press("f", then=3)
        sys.exit("Sora can't reach it")


def title(g):
    g.picture("title")
    g.press("Escape", then=1.5)
    g.picture("settings")
    g.press("BackSpace", then=1.5)
    g.press("s", "s", "Return", then=1.5)
    g.picture("theater")
    # The first two are films, which stay 16:9.
    g.press("Return", then=1.5)
    g.press("s", "s", then=0.4)
    g.press("Return", then=3)
    g.picture("cutscene")
    g.press("m", then=1)
    g.picture("cutscene-pause")
    g.press("s", "Return", then=0.2)
    g.pictures("cutscene-end", 6)
    # Keys do nothing until the fade is over, and how long that takes varies.
    time.sleep(4)
    g.press("BackSpace", "BackSpace", then=1.5)
    g.press("w", "Return", then=2)
    g.picture("load")
    g.press("BackSpace", then=1.5)
    g.press("w", "Return", then=1.5)
    g.picture("new-game")


def to_garden(g):
    # New Game, Critical.
    g.press("Return", then=1.5)
    g.press("s", "s")
    g.press("Return", "Return", then=1)
    g.hold("Return")
    g.pictures("new-game-fade", 6)
    g.wait(lambda: g.room() == STATION, 60, "the station")
    time.sleep(8)
    g.go(0, 0, -110, {558}, "wdas")
    g.press("Return", then=1)
    g.press("s", "Return", then=1)
    g.pictures("weapon-fade", 3)
    while g.room() == STATION:
        g.press("Return", then=1)
    g.pictures("garden-fade", 6)
    g.wait(lambda: g.room() == GARDEN, 40, "the Garden")
    time.sleep(8)


def garden(g):
    to_garden(g)
    g.picture("garden")
    g.press("m", then=1.5)
    g.picture("menu")
    for name in ["items", "abilities", "customize", "party", "status"]:
        g.press("Return", then=2)
        g.picture(name)
        g.press("BackSpace", then=1.2)
        g.press("s", then=0.5)
    g.press("s", "Return", then=2)
    g.picture("config")
    g.press("BackSpace", then=1.2)
    g.press("w", "Return", then=4)
    g.picture("journal")
    # A page with all worlds comes before the menu.
    g.press("BackSpace", then=2)
    g.picture("journal-worlds")
    g.press("BackSpace", "BackSpace", then=3)
    g.go(0, 460, 800, {203})
    g.picture("shop")
    for name in ["buy", "sell", "synthesis"]:
        g.press("Return", then=2)
        g.picture(name)
        g.press("BackSpace", then=2)
        g.press("s", then=0.5)
    g.press("BackSpace", then=2)
    g.go(0, 460, -900, {55})
    g.picture("save")
    g.press("Return", then=2.5)
    g.picture("save-files")
    g.press("BackSpace", then=2)
    g.press("s", "Return", then=1.5)
    g.picture("save-question")


def hud(g):
    """Centers the HUD in the Config menu, then looks if that was saved and puts it back."""
    to_garden(g)
    g.picture("full")
    for name, down, row in [("centered", "ssssss", "sssssss"), ("full", "", "")]:
        g.press("m", then=1.5)
        # The menu opens where you left it.
        g.press(*down, "Return", then=0.5)
        time.sleep(1.5)
        g.press(*row, then=0.4)
        g.picture(f"config-before-{name}")
        g.press("d", then=1)
        g.picture(f"config-{name}")
        g.press("BackSpace", then=1.5)
        g.press("BackSpace", then=3)
        g.picture(f"{name}-after")
        saved = (HOME / "game/ultrawide.cfg").read_text()
        if saved != f"kh2_hud = {name}\n":
            sys.exit(f"Not saved as {name}: {saved}")


def world(g):
    to_garden(g)
    # Walks out, then changes where the game is about to go. That has to be quick.
    subprocess.run(["xdotool", "keydown", "s"], env=g.env, check=True)
    end = time.time() + 20
    while g.room() == GARDEN and time.time() < end:
        pass
    g.write(ROOM, "BB4H", *WORLD_MAP, 0, 0, 0, 0)
    subprocess.run(["xdotool", "keyup", "s"], env=g.env, check=True)
    g.pictures("world-fade", 5)
    time.sleep(4)
    g.picture("world-map")
    g.press("m", then=1.5)
    g.picture("world-pause")
    g.press("Return", then=1.5)
    g.hold("w", 0.9)
    g.hold("d", 2.6)
    time.sleep(1)
    g.press("f", then=2.5)
    g.picture("world-menu")


RUNS = {"title": title, "garden": garden, "world": world, "hud": hud}


def main():
    args = argparse.ArgumentParser()
    args.add_argument("folder", type=Path)
    args.add_argument("run", nargs="*", help=" ".join(RUNS) + ", all of them if left out")
    args.add_argument("--size", default="3440x1440")
    args.add_argument("--out", type=Path, default=HOME.with_name("keyhole-pictures"))
    args.add_argument("--mod", type=Path, action="append", default=[], help="add a mod, it wins over yours")
    a = args.parse_args()
    if unknown := set(a.run) - set(RUNS):
        args.error(f"no such run: {' '.join(unknown)}")
    bad = []
    for run in a.run or RUNS:
        game = Game(a.folder.resolve(), a.size, a.out / run, a.mod)
        RUNS[run](game)
        game.stop()
        bad += [f"{run}/{name}" for name in game.bad]
    print(f"Pictures are in {a.out}. " + (f"Seams in {', '.join(bad)}" if bad else "No seams."))
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()

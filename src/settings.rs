//! The HUD Position row in the games' own Config menus: the file that remembers it, and Kingdom Hearts II's row. The
//! other games' are in `kh1`, `bbs` and `kh3d`.
use crate::{Hook, code, follow, free, one, patch};
use std::arch::naked_asm;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

/// If the HUD stays where it is at 16:9.
pub static CENTERED: AtomicBool = AtomicBool::new(false);

/// How many rows the game has, and the bytes each takes up: how many options, the title, then four options and
/// what the line of help says for each.
const ROWS: usize = 8;
const ROW: usize = 20;
/// The new row goes before the last one, Game Mode. The game treats the last one differently, and Vibration by its number.
const NEW: usize = ROWS - 1;

/// The game's own text ends well before these numbers.
const TEXT: u16 = 0x7e00;
static LINES: [&[u8]; 5] = [
    &encode(b"HUD Position\0", FONT),
    &encode(b"Full Screen\0", FONT),
    &encode(b"Centered\0", FONT),
    &encode(b"Move the HUD to the edges of wide screens.\0", FONT),
    &encode(b"Keep the HUD in the middle, where 16:9 ends.\0", FONT),
];

/// What the game has for `A`, `a`, `0`, a comma, a full stop and a colon.
const FONT: [u8; 6] = [0x2e, 0x9a, 0x90, 0x50, 0x4f, 0x52];

/// Turns text into the game's own characters. The 0 at the end stays.
pub const fn encode<const N: usize>(text: &[u8; N], font: [u8; 6]) -> [u8; N] {
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        out[i] = match text[i] {
            0 => 0,
            b' ' => 1,
            b'\n' => 2,
            c @ b'A'..=b'Z' => c - b'A' + font[0],
            c @ b'a'..=b'z' => c - b'a' + font[1],
            c @ b'0'..=b'9' => c - b'0' + font[2],
            b',' => font[3],
            b'.' => font[4],
            b':' => font[5],
            _ => panic!("no such character"),
        };
        i += 1;
    }
    out
}

/// Where the game keeps what each row is set to, one byte each. It's a pointer, 0 while the pause menu is closed.
static VALUES: AtomicUsize = AtomicUsize::new(0);
/// The game's function that makes the pictures of the Config menu.
static BUILD: AtomicUsize = AtomicUsize::new(0);

/// The start of the function that looks up a text by its number, which every text goes through.
#[unsafe(naked)]
extern "C" fn text() {
    naked_asm!(
        "lea eax, [rcx - {t}]", "cmp eax, {n}", "jb 2f", "mov [rsp + 0x10], rbx", "ret",
        // This skips the rest of the function.
        "2: add rsp, 8", "mov ecx, eax", "jmp {l}",
        t = const TEXT, n = const LINES.len(), l = sym line
    )
}

unsafe extern "win64" fn line(number: u32) -> *const u8 {
    LINES[number as usize].as_ptr()
}

/// Replaces the call that makes the pictures, right after the game filled in its rows.
#[unsafe(naked)]
extern "C" fn open() {
    naked_asm!("sub rsp, 0x28", "call {f}", "call [rip + {b}]", "add rsp, 0x28", "ret", f = sym fill, b = sym BUILD)
}

unsafe extern "win64" fn fill() {
    unsafe {
        let values = (VALUES.load(Relaxed) as *const *mut u8).read();
        // The game put Game Mode where the new row is now.
        values.add(NEW + 1).write(values.add(NEW).read());
        values.add(NEW).write(CENTERED.load(Relaxed) as u8);
    }
}

/// The start of the function that applies the rows when you leave the menu.
#[unsafe(naked)]
extern "C" fn close() {
    naked_asm!("mov [rsp + 0x10], rbx", "sub rsp, 0x20", "call {k}", "add rsp, 0x20", "ret", k = sym apply)
}

unsafe extern "win64" fn apply() {
    keep(unsafe { (VALUES.load(Relaxed) as *const *const u8).read().add(NEW).read() } == 1);
}

/// What the game's line in the file starts with.
static KEY: OnceLock<&str> = OnceLock::new();

/// Moves the HUD and saves that, if it changed.
pub fn keep(centered: bool) {
    if CENTERED.swap(centered, Relaxed) != centered
        && let (Some(file), Some(key)) = (file(), KEY.get())
        && let Err(e) = std::fs::write(&file, write(&std::fs::read_to_string(&file).unwrap_or_default(), key, centered))
    {
        crate::log(&format!("could not save {}: {e}", file.display()));
    }
}

/// It's next to the game and not in its saves, as those can be shared with a computer that has another screen.
fn file() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name("ultrawide.cfg"))
}

fn is(line: &str, key: &str) -> bool {
    line.split_once('=').is_some_and(|(k, _)| k.trim() == key)
}

/// The file's new text. The other games have their lines in it too.
fn write(old: &str, key: &str, centered: bool) -> String {
    let others: String = old.lines().filter(|l| !is(l, key)).map(|l| format!("{l}\n")).collect();
    others + &format!("{key} = {}\n", if centered { "centered" } else { "full" })
}

fn read(text: &str, key: &str) -> bool {
    text.lines().any(|l| is(l, key) && l.ends_with("centered"))
}

#[cfg(windows)]
pub fn load(key: &'static str) {
    _ = KEY.set(key);
    CENTERED.store(file().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|t| read(&t, key)), Relaxed);
}

const BUILD_CALL: &str = "83fb08 0f8c???????? |e8???????? b924000000 e8";
const HOOKS: [Hook; 3] = [
    ("|48895c2408 48896c2410 4889742418 57 4156 4157 4883ec50 4533f6 4863e9", 1, 5, text),
    (BUILD_CALL, 1, 5, open),
    ("|48895c2408 4889742410 57 4883ec20 33db 488d35???????? 33ff 660f1f440000 83fb06", 1, 5, close),
];

/// Numbers in the menu's code that depend on how many rows there are, and what they become.
const NUMBERS: [(&str, u8); 15] = [
    // How many rows: the titles, the options, the values, the two of the cursor, and the texts.
    ("ffc7 4881c320020000 83ff|08 0f8c", 9),
    ("41ffc6 49ffc5 4183fe|08 0f8c", 9),
    ("4883ec28 e8???????? b9|08000000 e8???????? 488905???????? 4883c428 c3 cc 4883ec28 e8???????? 83f824", 9),
    ("8bd0 e8???????? 488b0d???????? ba|08000000 e8???????? 488b0d???????? b201", 9),
    ("b201 e8???????? 488b0d???????? ba|08000000 e8???????? 488b0d???????? e8???????? 8b15", 9),
    ("4c8bf8 e8???????? 41bd|08000000 4c63f0", 9),
    // The number of the last one.
    ("4183fe|07 7507 b802010000", 8),
    ("8bcf 83fd|07 740d 488b0d", 8),
    ("8d0c3b 448d049d00000000 83f9|07 7411", 8),
    ("488b0d???????? 8bd8 e8???????? 83fb|07 7507 25fffff3ff eb05 0d00000c00 488b0d???????? 8bd0 e8", 8),
    ("488b0d???????? 8bd8 e8???????? 83fb|07 7507 25fffff3ff eb05 0d00000c00 488b0d???????? 8bd0 4883c420", 8),
    ("480fbe48|07 488d05", 8),
    ("418d0c2e 8bd7 83f9|07 740d 488b0d", 8),
    // Four options for each row.
    ("83c704 48ffc6 83ff|20 0f8c", 36),
    ("83c704 48ffc6 83ff|20 7c", 36),
];

/// Adds the row. Nothing is changed unless all of it is found.
pub fn add(image: &mut [u8], base: usize) -> Result<(), String> {
    let area = code(image);
    let old = follow(image, one(image, "488d3d|???????? 4c89742448 4d8be6 488d7f02")?);
    let end = old + ROWS * ROW;
    let mut rows = image.get(old..end).ok_or("the Config menu is not where it should be")?.to_vec();
    // Another mod that adds rows moves or changes these.
    if rows.chunks(ROW).any(|r| !(1..=4).contains(&r[0]) || r[1] != 0) {
        return Err("the Config menu is not the game's own".into());
    }
    // Every `lea` of the table, its first line of help or its last row's options.
    let places: Vec<_> = area
        .clone()
        .filter(|&at| matches!(image[at..], [0x48 | 0x4c, 0x8d, mode, ..] if mode & 0xc7 == 5))
        .map(|at| (at + 3, follow(image, at + 3).wrapping_sub(old)))
        .filter(|&(_, to)| to < ROWS * ROW)
        .collect();
    const LAST: usize = (ROWS - 1) * ROW + 4;
    if places.len() != 15 || places.iter().any(|(_, to)| ![0, 12, LAST].contains(to)) {
        return Err(format!("the Config menu is used in {} places, not 15", places.len()));
    }
    let numbers = NUMBERS.iter().map(|(p, to)| Ok((one(image, p)?, *to))).collect::<Result<Vec<_>, String>>()?;
    let values = follow(image, one(image, "b908000000 e8???????? 488905|???????? 4883c428 c3 cc 4883ec28 e8???????? 83f824")?);
    let build = follow(image, one(image, BUILD_CALL)? + 1);

    let new = [2, TEXT, TEXT + 1, TEXT + 2, 0, 0, TEXT + 3, TEXT + 4, 0, 0].map(u16::to_le_bytes);
    rows.splice(NEW * ROW..NEW * ROW, new.into_iter().flatten());
    // The table has to be near the code. There's room for it and the jumps behind it.
    free(image, rows.len() + 16 + HOOKS.len() * 16)?;
    VALUES.store(base + values, Relaxed);
    BUILD.store(base + build, Relaxed);
    patch(image, &HOOKS)?;
    let table = free(image, rows.len())?;
    image[table..table + rows.len()].copy_from_slice(&rows);
    for (at, to) in places {
        let to = table + to + if to == LAST { ROW } else { 0 };
        image[at..at + 4].copy_from_slice(&(to.wrapping_sub(at + 4) as u32).to_le_bytes());
    }
    for (at, to) in numbers {
        image[at] = to;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_the_hud() {
        let both = write(&write("# mine", "kh2_hud", true), "kh1_hud", false);
        assert!(read(&both, "kh2_hud") && !read(&both, "kh1_hud") && !read("", "kh2_hud"));
        assert_eq!(write(&both, "kh2_hud", false), "# mine\nkh1_hud = full\nkh2_hud = full\n");
        assert!(read("kh2_hud=centered\r\n", "kh2_hud"));
    }
}

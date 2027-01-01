//! Dream Drop Distance. It's built like Birth by Sleep, with the same kinds of layouts, but measures from the middle
//! of the screen and draws every quad by itself.
use crate::settings::{CENTERED, keep};
use crate::{Buffer, Hook, MARGIN, TALL, bbs, code, find, follow, free, int, one, patch, picture, widen_settings};
use std::arch::naked_asm;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering::Relaxed};

/// The screen it's laid out for. `MARGIN` is how far the real one reaches past the sides of it.
pub const SIZE: (f32, f32) = (960.0, 540.0);

pub const HOOKS: [Hook; 4] = [
    // The black bars around 16:9.
    ("f30f594120 488bc3 f30f594924 |f30f1103 f30f114b04", 1, 9, picture),
    // Drawing any single thing, from layouts to the scene.
    ("83f85a 7f3a |488b03 8bd5 488bcb ff5010 33c0 488d4b28", 1, 11, draw),
    // The area drawing is cut to, like the minimap.
    ("f3480f2ac0 f30f2cd6 |f30f5cf8 f30f2ccf e8", 1, 8, clip),
    // Everything drawn from memory, which all layouts are.
    ("|486bc858 4803f1 85ed 0f8e", 1, 7, quads),
];

/// Where the game's functions that draw a layout, a single part of one and a change of that area are.
static LAYOUT: AtomicUsize = AtomicUsize::new(0);
static PART: AtomicUsize = AtomicUsize::new(0);
static CLIP: AtomicUsize = AtomicUsize::new(0);
pub const DRAW: [(&AtomicUsize, &str); 3] = [
    (&LAYOUT, "|48895c2410 4889742418 48897c2420 55 4156 4157 488d6c24b9 4881ecc0000000 f681f300000010"),
    (&PART, "|48895c2408 57 4883ec30 f681f300000010 8bfa"),
    (&CLIP, "|48895c2408 48896c2410 4889742418 57 4883ec30 83795000 488bd9 742a"),
];

/// What is being drawn.
static NOW: AtomicI32 = AtomicI32::new(OTHER);
const OTHER: i32 = 0;
const HUD: i32 = 1;
const TITLE: i32 = 2;
const MENU: i32 = 3;
/// How far that moves to the right, 0 except for the HUD.
static SHIFT: AtomicI32 = AtomicI32::new(0);
/// Set while drawing is cut to the minimap. Its pieces have no file to tell them by.
static MAP: AtomicBool = AtomicBool::new(false);

#[unsafe(naked)]
extern "C" fn draw() {
    naked_asm!(
        "sub rsp, 0x28", "mov rcx, rbx", "call {k}", "mov rax, [rbx]", "mov edx, ebp", "mov rcx, rbx",
        "call [rax + 0x10]", "xor ecx, ecx", "mov [rip + {n}], ecx", "mov [rip + {s}], ecx", "add rsp, 0x28", "ret",
        k = sym know, n = sym NOW, s = sym SHIFT
    )
}

#[unsafe(naked)]
extern "C" fn clip() {
    naked_asm!("subss xmm7, xmm0", "cvttss2si ecx, xmm7", "add ecx, [rip + {s}]", "ret", s = sym SHIFT)
}

/// The files of what's on screen while you play, by how their names start.
const PLAY: [&str; 18] = [
    "bc01", "gage_", "nv_", "info_0", "itemget", "lvup", "link_", "linkp", "m_gage", "s_gage", "drop_", "num_", "de_kao",
    "worldarea", "l_cycle", "win_count", "ckpt", "load_",
];

unsafe extern "win64" fn know(task: *const u8) {
    unsafe fn at<T: Copy>(from: *const u8, offset: usize) -> T {
        unsafe { from.add(offset).cast::<T>().read_unaligned() }
    }
    let now = unsafe {
        let draw: usize = at(at(task, 0), 0x10);
        // A layout has a list of parts.
        let (parts, count): (*const u8, i16) = match draw {
            _ if draw == LAYOUT.load(Relaxed) => (at(task, 0x108), at(task, 0x13c)),
            _ if draw == PART.load(Relaxed) => (task, 1),
            _ if draw == CLIP.load(Relaxed) => {
                let [x, y, _, height]: [i32; 4] = at(task, 0x58);
                MAP.store(height > 0 && x >= 300 && y + height <= -80, Relaxed);
                return if MAP.load(Relaxed) { SHIFT.store(edge(), Relaxed) };
            }
            _ if MAP.load(Relaxed) => {
                SHIFT.store(edge(), Relaxed);
                return NOW.store(HUD, Relaxed);
            }
            _ => return,
        };
        if count < 1 || parts.is_null() {
            return;
        }
        let file: *const u8 = at(parts, 0xf8);
        if file.is_null() {
            return;
        }
        let name: [u16; 12] = at(file, 8);
        let is = |start: &str| start.bytes().zip(name).all(|(a, b)| a as u16 == b);
        if is("title") && !is("title_menu") {
            TITLE
        } else if is("ckpt") && count == 1 {
            // Dive Mode's target, which moves with whoever is diving.
            HUD
        } else if PLAY.iter().any(|p| is(p)) {
            // Where the parts are that show.
            let part = |i: usize| parts.add(i * 0x138);
            let xs = (0..count as usize).filter(|i| count == 1 || at::<u8>(part(*i), 0xf3) & 4 != 0).map(|i| at::<f32>(part(i), 0x84));
            let (from, to) = xs.fold((f32::MAX, f32::MIN), |(from, to), x| (from.min(x), to.max(x)));
            SHIFT.store(side((from + to) / 2.0) * edge(), Relaxed);
            HUD
        } else {
            MENU
        }
    };
    NOW.store(now, Relaxed);
}

/// How far the HUD moves to reach the edge, which it doesn't if it's set to stay in the middle.
fn edge() -> i32 {
    if CENTERED.load(Relaxed) { 0 } else { MARGIN.load(Relaxed) }
}

/// Which edge of the screen something on the HUD belongs to, -1 for the left and 1 for the right.
fn side(middle: f32) -> i32 {
    match middle {
        ..-160.0 => -1,
        140.0.. => 1,
        _ => 0,
    }
}

#[unsafe(naked)]
extern "C" fn quads() {
    naked_asm!(
        "imul rcx, rax, 0x58", "add rsi, rcx", "sub rsp, 0x28", "mov rcx, rsi", "mov edx, ebp", "mov r8d, ebx",
        "call {w}", "add rsp, 0x28", "ret",
        w = sym widen_buffer
    )
}

unsafe extern "win64" fn widen_buffer(buffer: &Buffer, count: i32, kind: u32) {
    let (margin, tall, now) = (MARGIN.load(Relaxed) as f32, TALL.load(Relaxed) as f32, NOW.load(Relaxed));
    // 6 is a strip.
    if margin <= 0.0 && tall <= 0.0 || buffer.vertices.is_null() || (kind, count) != (6, 4) {
        return;
    }
    let at = |i: usize, field| unsafe { buffer.vertices.add(i * buffer.stride as usize + field).cast::<f32>() };
    let read = |field| [0, 1, 2, 3].map(|i| unsafe { at(i, field).read_unaligned() });
    let write = |field, to: [f32; 4]| (0..4).for_each(|i| unsafe { at(i, field).write_unaligned(to[i]) });
    // 4 is how far down a corner has y, and 16 bytes further is the place in the texture.
    let (field, size, more) = if tall > 0.0 { (4, SIZE.1, tall) } else { (0, SIZE.0, margin) };
    let v = read(field);
    match now {
        HUD => {
            let shift = SHIFT.load(Relaxed) as f32;
            if shift != 0.0 {
                write(0, read(0).map(|x| x + shift));
            }
        }
        TITLE => {
            let (from, to) = range(read(field + 16));
            // Birth by Sleep's title has the same parts, and is measured from the edge.
            let v = v.map(|v| v + size / 2.0);
            write(field, bbs::title(v, range(v), to - from, size, more + 1.0, tall > 0.0).map(|v| v - size / 2.0));
        }
        // Only text and the pictures of buttons in it are at depth 0, and those stay as they are.
        MENU if read(8)[0] == 0.0 => {}
        MENU => {
            let (from, to) = range(read(field + 16));
            write(field, menu(v, range(read(4 - field)), to - from, size / 2.0, more + 1.0, tall > 0.0));
        }
        _ => {
            // Game Settings is measured in 960 by 540 as well.
            if range(read(8)) == (0.5, 0.5) {
                let settings = if tall > 0.0 { (2048.0, 2588.0) } else { (2048.0, 3008.0) };
                write(field, widen_settings(v, range(v), settings, more + 1.0));
            } else if let Some(half) = fade(v, size).filter(|_| buffer.stride == 20) {
                write(field, v.map(|v| v.signum() * half * (1.0 + 2.0 * (more + 1.0) / size)));
            }
        }
    }
}

fn range(of: [f32; 4]) -> (f32, f32) {
    of.iter().fold((f32::MAX, f32::MIN), |(from, to), v| (from.min(*v), to.max(*v)))
}

/// How far 16:9 goes from the middle in the units of something that covers it, for what has no texture. Films have one.
/// What dims or tints the screen is still measured in the 240 lines of the 3DS, and some of it goes a bit past the edge.
fn fade(v: [f32; 4], size: f32) -> Option<f32> {
    let (from, to) = range(v);
    [size / 2.0, size * 2.0 / 9.0].into_iter().find(|half| [-from, to].iter().all(|v| (half - 1.0..=half + 15.0).contains(v)))
}

/// A menu's quad. `across` is where it is in the other direction, `drawn` how much of the texture it has and `half`
/// how far 16:9 goes from the middle.
fn menu(v: [f32; 4], across: (f32, f32), drawn: f32, half: f32, more: f32, tall: bool) -> [f32; 4] {
    let (from, to) = range(v);
    let (first, last) = (from <= 6.0 - half, to >= half - 6.0);
    // The pattern behind the keyboard is made of these, so all of them have to get wider.
    if !tall && (to - from).round() == 46.0 && (across.1 - across.0).round() == 276.0 {
        return v.map(|v| v * (half + more) / half);
    }
    // The lights that sweep across go past the edges by themselves.
    if !first && !last || !tall && across == (-284.0, 276.0) {
        return v;
    }
    if !(first && last) {
        // What continues something past the edge goes along with it.
        if to <= 1.0 - half || from >= half - 1.0 {
            return v.map(|v| v + if first { -more } else { more });
        }
        // Apart from panels and patterns only bars go on, those are above and below the page. Buttons that slide in
        // from the side don't.
        let panel = across.1 - across.0 >= 85.0;
        if drawn > 4.0 && !panel || !tall && !panel && across.1 > -176.0 && across.0 < 150.0 {
            return v;
        }
    }
    v.map(|v| match v {
        _ if v == from && first => v.min(-half - more),
        _ if v == to && last => v.max(half + more),
        _ => v,
    })
}

/// The game's functions that the calls below replace: where the save has the settings, changing one, going back to the
/// defaults, and looking up a text.
static SAVED: AtomicUsize = AtomicUsize::new(0);
static SET: AtomicUsize = AtomicUsize::new(0);
static RESET: AtomicUsize = AtomicUsize::new(0);
static LOOKUP: AtomicUsize = AtomicUsize::new(0);

/// Config has 9 rows, each with the number of its setting and its title. It shows 7 at a time.
const ROWS: usize = 9;
const ROW: usize = 8;
const SETTINGS: [usize; ROWS] = [1, 2, 9, 3, 4, 5, 7, 8, 10];
/// The new row's setting, which the game has room for but doesn't use.
const SETTING: usize = 11;

/// The game's own text doesn't use these numbers.
const TEXT: u32 = 0x34197e00;
static LINES: [&[u16]; 5] = [
    &utf16(b"HUD Position\0"),
    &utf16(b"Full Screen\0"),
    &utf16(b"Centered\0"),
    &utf16(b"Move the HUD to the edges of wide screens.\0"),
    &utf16(b"Keep the HUD in the middle, where 16:9 ends.\0"),
];
/// An option of another row, for what the game keeps next to a text, like its font.
const LIKE: u32 = 0x34191500;

const fn utf16<const N: usize>(text: &[u8; N]) -> [u16; N] {
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        out[i] = text[i] as u16;
        i += 1;
    }
    out
}

/// In the function that reads a setting, which adds its number to where the save has them. Ours isn't in there.
#[unsafe(naked)]
extern "C" fn saved() {
    naked_asm!(
        "sub rsp, 0x28", "call [rip + {f}]", "add rsp, 0x28", "cmp ebx, {n}", "jne 2f", "lea rax, [rip + {c}]",
        "sub rax, {n}", "2: ret",
        f = sym SAVED, n = const SETTING, c = sym CENTERED
    )
}

unsafe extern "win64" fn set(setting: i32, to: u8) {
    if setting == SETTING as i32 {
        return keep(to == 1);
    }
    let set: unsafe extern "win64" fn(i32, u8) = unsafe { std::mem::transmute(SET.load(Relaxed)) };
    unsafe { set(setting, to) }
}

unsafe extern "win64" fn reset(saved: *mut u8) {
    keep(false);
    let reset: unsafe extern "win64" fn(*mut u8) = unsafe { std::mem::transmute(RESET.load(Relaxed)) };
    unsafe { reset(saved) }
}

unsafe extern "win64" fn text(language: u8, id: u32, to: *mut *const u16, style: *mut u64) -> i32 {
    let ours = LINES.get(id.wrapping_sub(TEXT) as usize);
    unsafe {
        let lookup: unsafe extern "win64" fn(u8, u32, *mut *const u16, *mut u64) -> i32 =
            std::mem::transmute(LOOKUP.load(Relaxed));
        let found = lookup(language, if ours.is_some() { LIKE } else { id }, to, style);
        if let Some(text) = ours {
            to.write(text.as_ptr());
        }
        found
    }
}

/// Once the game has the text of a row's option in ebx. The setting is in r14 and what it's set to in sil.
#[unsafe(naked)]
extern "C" fn option() {
    naked_asm!(
        "cmp r14d, {n}", "jne 2f", "movzx ebx, sil", "add ebx, {t}",
        "2: mov ecx, [rdi]", "xor r14d, r14d", "mov [rsp + 0x30], r14", "ret",
        n = const SETTING, t = const TEXT + 1
    )
}

/// The same for the line of help, with the setting in esi and what it's set to in dil.
#[unsafe(naked)]
extern "C" fn help() {
    naked_asm!(
        "cmp esi, {n}", "jne 2f", "movzx ebx, dil", "add ebx, {t}", "2: mov rdi, [rsp + 0x48]", "ret",
        n = const SETTING, t = const TEXT + 3
    )
}

const SAVED_CALL: &str = "4053 4883ec20 4863d9 |e8???????? 488bc8 83fb05";
const SET_CALL: &str = "0fbecb |e8???????? 0fb7d6 488bcf";
const RESET_CALL: &str = "e8???????? 488bc8 |e8???????? 488bcf e8???????? 0fb7d3 488bcf";
const LOOKUP_CALL: &str = "8bf1 418bd2 0fb6c8 |e8???????? 85c0 0f84???????? 4885db 7423";

/// Adds HUD Position to the Config page, as the last row. Nothing is changed unless all of it is found.
pub fn add(image: &mut [u8], base: usize) -> Result<(), String> {
    // Everything that reads the table, which is relative to the start of the game. The second wants a row's title.
    let mut places = vec![];
    for (pattern, count) in [
        ("410fb7b4c6|???????? 8bce e8", 1),
        ("448b8c33|???????? e8", 1),
        ("83bc33|???????? 05 7507 ba03000000", 1),
        ("440fb7b433|???????? 418bce e8", 1),
        ("0fb69cc1|???????? 80fb05", 2),
    ] {
        let area = code(image);
        places.extend(find(&image[area.clone()], pattern, count)?.into_iter().map(|at| area.start + at));
    }
    let old = int(image, places[0]);
    let mut rows = image.get(old..old + ROWS * ROW).ok_or("the Config menu is not where it should be")?.to_vec();
    // How many options each setting has, 255 for the unused ones.
    let counts = follow(image, one(image, "4863c1 488d0d|???????? 0fb60408 c3 cc 48c701")?);
    if (0..ROWS).any(|i| int(&rows, i * ROW) != SETTINGS[i])
        || places.iter().enumerate().any(|(i, at)| int(image, *at) != old + if i == 1 { 4 } else { 0 })
        || image.get(counts + SETTING) != Some(&0xff)
    {
        return Err("the Config menu is not the game's own".into());
    }
    let total = one(image, "c787a2000000|09000700")?;
    let last = one(image, "6683f9|09 7c05 b908000000")?;
    // The scroll bar: what it divides the row by, and how long it is.
    let steps = one(image, "f30f5e1d|???????? f30f591d???????? f30f58d8 f30f585b38")?;
    let length = one(image, "f30f1015|???????? ba5e000000 8b4b44 4533c9")?;
    for (to, call) in [(&SAVED, SAVED_CALL), (&SET, SET_CALL), (&RESET, RESET_CALL), (&LOOKUP, LOOKUP_CALL)] {
        to.store(base + follow(image, one(image, call)? + 1), Relaxed);
    }
    let hooks: [Hook; 6] = [
        (SAVED_CALL, 1, 5, saved),
        (SET_CALL, 1, 5, unsafe { std::mem::transmute(set as *const ()) }),
        (RESET_CALL, 1, 5, unsafe { std::mem::transmute(reset as *const ()) }),
        (LOOKUP_CALL, 1, 5, unsafe { std::mem::transmute(text as *const ()) }),
        ("|8b0f 4533f6 4c89742428 ba0b000000 448bcb", 1, 10, option),
        ("|488b7c2440 8bc3 488b5c2430 488b742438 4c8b742420", 1, 5, help),
    ];
    rows.extend([SETTING as u32, TEXT].iter().flat_map(|v| v.to_le_bytes()));
    let bar = rows.len();
    let count = ROWS as f32 + 1.0;
    rows.extend([count, 222.0 * 7.0 / count].iter().flat_map(|v| v.to_le_bytes()));
    free(image, rows.len() + 16 + hooks.len() * 16)?;
    patch(image, &hooks)?;

    let table = free(image, rows.len())?;
    image[table..table + rows.len()].copy_from_slice(&rows);
    for (i, at) in places.into_iter().enumerate() {
        let to = table + if i == 1 { 4 } else { 0 };
        image[at..at + 4].copy_from_slice(&(to as u32).to_le_bytes());
    }
    for (at, to) in [(steps, bar), (length, bar + 4)] {
        image[at..at + 4].copy_from_slice(&((table + to).wrapping_sub(at + 4) as u32).to_le_bytes());
    }
    image[total] = ROWS as u8 + 1;
    image[last] = ROWS as u8 + 1;
    image[last + 4] = ROWS as u8;
    image[counts + SETTING] = 2;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_menus() {
        let quad = |left: f32, right: f32| [left, right, left, right];
        let page = |left, right, across, drawn| menu(quad(left, right), across, drawn, 480.0, 166.0, false);
        // A line across, half of a pattern, a bar, what continues it and a light that sweeps by.
        assert_eq!(page(-482.0, 482.0, (-181.0, -169.0), 0.0), quad(-646.0, 646.0));
        assert_eq!(page(-490.0, 0.0, (-287.0, -177.0), 979.8), quad(-646.0, 0.0));
        assert_eq!(page(-480.0, -109.0, (-260.0, -216.0), 0.0), quad(-646.0, -109.0));
        assert_eq!(page(-484.0, -480.0, (-260.0, -216.0), 0.0), quad(-650.0, -646.0));
        assert_eq!(page(-604.0, -404.0, (-284.0, 276.0), 1.0), quad(-604.0, -404.0));
        // A tile of the keyboard's pattern.
        assert_eq!(page(240.0, 286.0, (-6.0, 270.0), 91.8), quad(323.0, 384.90833));
        // A button that slides in, the word on a bar and something in the middle.
        assert_eq!(page(-500.0, -300.0, (-173.0, -140.0), 0.0), quad(-500.0, -300.0));
        assert_eq!(page(-479.0, -259.0, (-256.0, -216.0), 439.8), quad(-479.0, -259.0));
        assert_eq!(page(-100.0, 100.0, (-100.0, 100.0), 1.0), quad(-100.0, 100.0));
        // Fades, and what dims the screen behind a menu.
        assert_eq!(fade(quad(-480.0, 480.0), 960.0), Some(480.0));
        assert!(fade(quad(-214.0, 214.0), 960.0).is_some() && fade(quad(-214.0, 228.0), 960.0).is_some());
        assert_eq!(fade(quad(-120.0, 120.0), 540.0), Some(120.0));
        assert_eq!(fade(quad(-300.0, 300.0), 960.0), None);
        assert_eq!([side(-400.0), side(0.0), side(401.0)], [-1, 0, 1]);
    }
}

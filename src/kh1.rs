//! Kingdom Hearts Final Mix. One function in it says how far the screen reaches past the 4:3 layout and the HUD and
//! menus follow that, so most of the work is giving it the right answer.
use crate::settings::{CENTERED, encode, keep};
use crate::{Buffer, Hook, MARGIN, TALL, follow, free, one, patch, picture, widen_settings};
use std::arch::naked_asm;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};

/// How far 16:9 reaches past each side of the 512 wide 4:3 layout. KH2 has 85, as its units are narrower.
pub const SIDE: i32 = 69;

pub const HOOKS: [Hook; 4] = [
    // The black bars around 16:9.
    ("f30f594120 488bc3 f30f594924 |f30f1103 f30f114b04", 1, 9, picture),
    // Where the screen ends, for the HUD, menus, fades and what's cut off at the sides.
    ("|4053 4883ec30 0f29742420 e8???????? 488bd8 e8", 1, 6, side),
    // The same for films, which are 16:9.
    ("|8b1d???????? 4533ff f30f1035???????? f30f103d", 1, 6, film),
    // Everything drawn from memory, for the few things that don't follow the above.
    ("|486bc858 4803f1 85ed 0f8e", 1, 7, quads),
];

/// `MARGIN` before rounding, an f32. The game rounds it up.
static EXACT: AtomicU32 = AtomicU32::new((208.0f32 / 3.0).to_bits());

/// Replaces the whole function, so it returns to what called that.
#[unsafe(naked)]
extern "C" fn side() {
    naked_asm!("add rsp, 8", "movss xmm0, [rip + {m}]", "ret", m = sym EXACT)
}

/// Set while a film plays, then when one was drawn this frame.
pub static FILM: AtomicBool = AtomicBool::new(false);
static DRAWN: AtomicBool = AtomicBool::new(false);

/// Every frame. `reach` is where the game keeps how far left and right it goes. It only works that out when it loads
/// a room, which is too late after the window changes.
pub unsafe fn frame(reach: *mut [i32; 2], margin: f32) {
    EXACT.store(margin.to_bits(), Relaxed);
    let right = (margin + 0.999) as i32;
    unsafe { reach.write([-right, right]) };
    let hud = HUD.load(Relaxed) as *mut [i32; 2];
    if !hud.is_null() {
        let right = if CENTERED.load(Relaxed) { SIDE + 1 } else { right };
        unsafe { hud.write([-right, right]) };
    }
    FILM.store(DRAWN.swap(false, Relaxed), Relaxed);
}

/// Replaces loading how far right to go, which is 70 at 16:9.
#[unsafe(naked)]
extern "C" fn film() {
    naked_asm!("mov byte ptr [rip + {d}], 1", "mov ebx, 70", "ret", d = sym DRAWN)
}

#[unsafe(naked)]
extern "C" fn quads() {
    naked_asm!(
        "imul rcx, rax, 0x58", "add rsi, rcx", "sub rsp, 0x28", "mov rcx, rsi", "mov edx, ebp", "mov r8d, ebx",
        "call {w}", "add rsp, 0x28", "ret",
        w = sym widen_buffer
    )
}

/// The biggest thing that fills the screen has this many corners. The scene has far bigger ones, and this memory
/// is slow to read.
const MOST: i32 = 32;

unsafe extern "win64" fn widen_buffer(buffer: &Buffer, count: i32, kind: u32) {
    let (margin, tall) = (MARGIN.load(Relaxed), TALL.load(Relaxed));
    // 6 is a strip.
    if margin <= SIDE && tall == 0 || buffer.vertices.is_null() || kind != 6 || !(4..=MOST).contains(&count) {
        return;
    }
    let at = |i: usize, field| unsafe { buffer.vertices.add(i * buffer.stride as usize + field).cast::<f32>() };
    let read = |field, from| (0..count as usize).map(|i| unsafe { at(i, field).read_unaligned() } - from).collect::<Vec<_>>();
    let write = |field, to: Vec<f32>| to.into_iter().enumerate().for_each(|(i, v)| unsafe { at(i, field).write_unaligned(v) });
    let range = |of: &[f32]| of.iter().fold((f32::MAX, f32::MIN), |(from, to), v| (from.min(*v), to.max(*v)));
    // How much bigger than 16:9 the screen is on each side.
    let more = if tall > 0 { tall } else { margin - SIDE } as f32;
    let depth = range(&read(8, 0.0));
    // Only Game Settings is drawn at this depth. It's measured in 960 by 540.
    if count == 4 && depth == (0.5, 0.5) {
        let (field, size, finer) = if tall > 0 { (4, (2048.0, 2588.0), 540.0 / 384.0) } else { (0, (2048.0, 3008.0), 960.0 / 650.0) };
        let at = read(field, 0.0);
        return write(field, widen_settings([at[0], at[1], at[2], at[3]], range(&at), size, more * finer + 1.0).into());
    }
    // Something in the scene, which can be anywhere.
    if depth.0 != depth.1 || !(0.0..=1.0).contains(&depth.0) {
        return;
    }
    let xs = read(0, LEFT);
    let all = range(&xs);
    let (field, from, edges) = if tall > 0 { (4, TOP, HIGH) } else { (0, LEFT, WIDE) };
    let to = if tall > 0 { read(4, TOP) } else { xs };
    // The game puts what's at one side in the right place, but knows nothing of a taller screen. There, what has no
    // texture can be any size, so it stretches from one edge too.
    if fills(all) || tall > 0 && buffer.stride == 20 && count == 4 && touches(range(&to)) {
        write(field, to.into_iter().map(|v| stretch(v, edges, more) + from).collect());
    }
}

/// Where the 4:3 layout starts, in the game's coordinates.
const LEFT: f32 = 1792.0;
const TOP: f32 = 1856.0;
/// 16:9's edges in it, a unit short at the sides as some things start there.
const WIDE: (f32, f32) = (-68.0, 580.0);
const HIGH: (f32, f32) = (0.0, 384.0);

/// If something ends just past both sides of the 16:9 screen, like the box around the questions for a new game, or
/// fades and backgrounds on a taller screen. Not further, as this sees the scene's models too.
fn fills(all: (f32, f32)) -> bool {
    (WIDE.0 - 36.0..=WIDE.0).contains(&all.0) && (WIDE.1..=WIDE.1 + 36.0).contains(&all.1)
}

/// If something on screen goes past the top or bottom, like half of the Journal's background.
fn touches(all: (f32, f32)) -> bool {
    (HIGH.0 - 70.0..=HIGH.0).contains(&all.0) && all.1 > HIGH.0 || (HIGH.1..=HIGH.1 + 70.0).contains(&all.1) && all.0 < HIGH.1
}

/// Moves what's at an edge of 16:9 out to the edge of the screen, and a bit past it for rounding.
fn stretch(at: f32, edges: (f32, f32), more: f32) -> f32 {
    match at {
        _ if at <= edges.0 => at.min(edges.0 - more - 3.0),
        _ if at >= edges.1 => at.max(edges.1 + more + 3.0),
        _ => at,
    }
}

/// Where the HUD reads how far left and right it goes, 0 if it shares that with everything else.
static HUD: AtomicUsize = AtomicUsize::new(0);

/// The game's own text ends well before these numbers.
const TEXT: u32 = 0x7e00;
const FONT: [u8; 6] = [0x2b, 0x45, 0x21, 0x69, 0x68, 0x6b];
static LINES: [&[u8]; 5] = [
    &encode(b"HUD Position\0", FONT),
    &encode(b"Full Screen\0", FONT),
    &encode(b"Centered\0", FONT),
    &encode(b"Move the HUD to the edges\nof wide screens.\0", FONT),
    &encode(b"Keep the HUD in the middle,\nwhere 16:9 ends.\0", FONT),
];

/// In the function that looks up a text by its number. It only changes the registers the game's own code does there.
#[unsafe(naked)]
extern "C" fn text() {
    naked_asm!(
        "sub ecx, {t}", "cmp ecx, {n}", "jb 2f", "add ecx, {t} - 1", "movzx eax, word ptr [rax + rcx * 2]", "ret",
        // This skips the rest of the function. A line is a pointer and its length.
        "2: shl ecx, 4", "lea rax, [rip + {l}]", "mov rax, [rax + rcx]", "add rsp, 8", "ret",
        t = const TEXT, n = const LINES.len(), l = sym LINES
    )
}

type List = *mut u8;

/// What the Config page is made of.
struct Menu {
    /// The game's functions that run the page and show its line of help.
    page: unsafe extern "win64" fn(List),
    help: unsafe extern "win64" fn(List),
    /// If the page takes input, then drawing a box with text, a line and the arrow on an option, and playing a sound.
    active: unsafe extern "win64" fn(List) -> u32,
    draw: unsafe extern "win64" fn(List, i32, i32, i32, i32, i32, i32, i32, u32),
    dash: unsafe extern "win64" fn(List, i32, i32, i32),
    arrow: unsafe extern "win64" fn(List, i32, i32, i32, i32, i32, i32, u32, u32, i32),
    sound: unsafe extern "win64" fn(i32),
    /// The row the cursor is on, how high rows are, and the gap between them.
    row: *const i32,
    height: *mut i32,
    gap: *mut i32,
    /// The buttons, and which of them confirm and go back.
    pad: *const *const u32,
    confirm: *const u32,
    back: *const u32,
    /// The arrow's picture.
    image: *const *const u8,
    /// The number of each row's help. What's behind the last one is always 1.
    helps: *mut u32,
}
unsafe impl Send for Menu {}
unsafe impl Sync for Menu {}
static MENU: OnceLock<Menu> = OnceLock::new();

/// The new row's number, after the game's 8.
const ROW: i32 = 8;
/// Where the first row is.
const TOP_ROW: i32 = 71;
const LEFT_OR_RIGHT: u32 = 0xa00000a0;

/// Runs instead of the Config page, and adds to it.
unsafe extern "win64" fn page(list: List) {
    let Some(menu) = MENU.get() else { return };
    unsafe {
        let pressed = (*menu.pad).add(2).read();
        let change = (menu.active)(list) != 0
            && *menu.row == ROW
            && pressed & (LEFT_OR_RIGHT | *menu.confirm) != 0
            && pressed & *menu.back == 0;
        // Rows are 26 high and 2 apart, and 8 of them fill the page.
        let before = (*menu.height, *menu.gap);
        (*menu.height, *menu.gap) = (24, 1);
        (menu.page)(list);
        if change {
            keep(!CENTERED.load(Relaxed));
            (menu.sound)(1);
        }
        let (centered, here) = (CENTERED.load(Relaxed), *menu.row == ROW);
        let (height, y) = (*menu.height, TOP_ROW + ROW * (*menu.height + *menu.gap));
        if here {
            for (x, width) in [(-64, 75), (153, 6), (321, 6), (489, 23)] {
                (menu.dash)(list, x, y + height / 2 - 1, width);
            }
        }
        // These are the game's styles for a row, and for what it's set to or not.
        let [on, off] = if here { [7, 6] } else { [9, 8] };
        let (full, middle) = if centered { (off, on) } else { (on, off) };
        (menu.draw)(list, if here { 11 } else { 0 }, 2, 0, 11, y, 142, 27, TEXT);
        (menu.draw)(list, full, 2, 2, 159, y, 162, 240, TEXT + 1);
        (menu.draw)(list, middle, 2, 2, 327, y, 162, 408, TEXT + 2);
        if here {
            let size = |at| (*menu.image).add(at).cast::<i16>().read() as i32 >> 4;
            let (x, picture) = if centered { (335, 15) } else { (313 - size(0x150), 16) };
            (menu.arrow)(list, x, y + (height - size(0x152)) / 2, 0, 0, picture, 0, 0x80808080, 0x80808080, 0);
        }
        (*menu.height, *menu.gap) = before;
    }
}

/// Runs instead of the page's line of help.
unsafe extern "win64" fn help(list: List) {
    let Some(menu) = MENU.get() else { return };
    unsafe {
        let next = menu.helps.add(ROW as usize);
        let before = next.read();
        next.write(TEXT + 3 + CENTERED.load(Relaxed) as u32);
        (menu.help)(list);
        next.write(before);
    }
}

/// Adds HUD Position to the Config page, as the last row, and lets the HUD go its own way. Nothing is changed unless all
/// of it is found.
pub fn add(image: &mut [u8], base: usize) -> Result<(), String> {
    let at = |image: &[u8], pattern| Ok::<_, String>(follow(image, one(image, pattern)?));
    // What the game makes the page and its line of help from. It starts with the function that runs it.
    let page_from = at(image, "4883ec20 488bd9 ba06000000 488d0d|???????? e8???????? 488bf8 4885c0 747b")?;
    let help_from = at(image, "488bcf e8???????? 0fb705???????? 488d0d|???????? 66c1e004 ba06000000 668987fe000000 e8???????? 488bf0 4885c0 741e")?;
    // How many rows there are, and how many of them show.
    let rows = page_from + 0x26;
    let helps = page_from + 0x30;
    if image.get(rows..rows + 4) != Some(&[8, 0, 8, 0]) || image.get(helps + 32..helps + 36) != Some(&[1, 0, 0, 0]) {
        return Err("the Config menu is not the game's own".into());
    }
    let pointer = |from: usize| usize::from_le_bytes(image[from..from + 8].try_into().unwrap());
    // Left and right do nothing on the last two rows, and now on the new one.
    let skip = one(image, "418d40fa 83f8|01 0f86???????? 4c8b0d")?;
    const DRAW: &str = "c74424200b000000 e8|???????? 8b0d???????? 488d05???????? 8b15???????? 41ffc7";
    let draw = one(image, DRAW)?;
    let start = one(image, "4883ec50 488bd9 e8|???????? 4533ed 4c8d25")?;
    let menu = unsafe {
        use std::mem::transmute;
        Menu {
            page: transmute::<usize, _>(pointer(page_from)),
            help: transmute::<usize, _>(pointer(help_from)),
            active: transmute::<usize, _>(base + follow(image, start)),
            draw: transmute::<usize, _>(base + follow(image, draw)),
            dash: transmute::<usize, _>(base + at(image, "bac0ffffff 03fd 448bc7 e8|")?),
            arrow: transmute::<usize, _>(base + at(image, "ba4f010000 4533c9 44896c2420 e8|")?),
            sound: transmute::<usize, _>(base + at(image, "b901000000 e8|???????? 448b05???????? 8b15???????? 4c8d35")?),
            row: (base + at(image, "4c63c0 448905|???????? 418d40fa")?) as _,
            height: (base + follow(image, draw + 19)) as _,
            gap: (base + follow(image, draw + 6)) as _,
            pad: (base + follow(image, skip + 10)) as _,
            confirm: (base + at(image, "850d|???????? 0f84???????? 4c6305???????? 4183f807")?) as _,
            back: (base + at(image, "8b4808 850d|???????? 7415 488b0d???????? e8???????? 418d4d03")?) as _,
            image: (base + at(image, "4c8b0d|???????? 440fafc1 410fbf9152010000")?) as _,
            helps: (base + helps) as _,
        }
    };
    // Everything that reads how far the screen reaches, in the part of the game that draws the HUD.
    let reach = at(image, "8905???????? f7d8 8905|???????? 4883c458 c3")?;
    let first = one(image, "0f1f4000 0f1f840000000000 448b05|???????? 488d15???????? 44034324")?;
    let last = one(image, "448b35|???????? 488d0d???????? f30f1035???????? 4183c610")?;
    let places: Vec<_> = (first..=last)
        .filter(|&p| matches!(image[p - 2], 0x8b | 0x03) && image[p - 1] & 0xc7 == 5)
        .map(|p| (p, follow(image, p).wrapping_sub(reach)))
        .filter(|&(_, to)| to == 0 || to == 4)
        .collect();
    if places.len() != 19 {
        return Err(format!("the HUD asks for its place {} times, not 19", places.len()));
    }
    free(image, 16 * 2)?;
    if MENU.set(menu).is_err() {
        return Err("it is there already".into());
    }
    patch(image, &[("488b05???????? |ffc9 0fb70448 480305???????? c3 cccccccccccccccccccccc 418d40ff", 1, 6, text)])?;
    let hud = free(image, 8)?;
    image[hud..hud + 4].copy_from_slice(&(-SIDE - 1).to_le_bytes());
    image[hud + 4..hud + 8].copy_from_slice(&(SIDE + 1).to_le_bytes());
    for (at, to) in places {
        image[at..at + 4].copy_from_slice(&((hud + to).wrapping_sub(at + 4) as u32).to_le_bytes());
    }
    HUD.store(base + hud, Relaxed);
    image[skip] = 2;
    image[rows] = ROW as u8 + 1;
    image[rows + 2] = ROW as u8 + 1;
    image[page_from..page_from + 8].copy_from_slice(&(page as *const () as usize).to_le_bytes());
    image[help_from..help_from + 8].copy_from_slice(&(help as *const () as usize).to_le_bytes());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `widen_buffer` does to a quad without a texture, from one corner to the other, at one screen size.
    fn quad((left, top): (f32, f32), (right, bottom): (f32, f32), z: f32) -> [f32; 4] {
        let corner = |x: f32, y: f32| [x + LEFT, y + TOP, z, 0.0, 0.0];
        let mut vertices = [corner(left, top), corner(right, top), corner(left, bottom), corner(right, bottom)];
        let buffer = Buffer { stride: 20, vertices: vertices.as_mut_ptr().cast(), ..unsafe { std::mem::zeroed() } };
        unsafe { widen_buffer(&buffer, 4, 6) };
        [vertices[0][0] - LEFT, vertices[0][1] - TOP, vertices[3][0] - LEFT, vertices[3][1] - TOP]
    }

    #[test]
    fn stretches_backgrounds() {
        // 21:9, with the box around the questions for a new game, a HUD part the game already moved and the scene.
        MARGIN.store(180, Relaxed);
        assert_eq!(quad((-70.0, 104.0), (582.0, 258.0), 0.9), [-182.0, 104.0, 694.0, 258.0]);
        assert_eq!(quad((-70.0, 104.0), (300.0, 258.0), 0.9), [-70.0, 104.0, 300.0, 258.0]);
        assert_eq!(quad((-70.0, 104.0), (582.0, 258.0), 300.0), [-70.0, 104.0, 582.0, 258.0]);
        // 16:9 stays as it is.
        MARGIN.store(SIDE, Relaxed);
        assert_eq!(quad((-70.0, 0.0), (582.0, 384.0), 0.9), [-70.0, 0.0, 582.0, 384.0]);
        // 16:10, with a fade, the bottom of a menu and something in the middle.
        TALL.store(21, Relaxed);
        assert_eq!(quad((-70.0, 0.0), (582.0, 384.0), 0.9), [-70.0, -24.0, 582.0, 408.0]);
        assert_eq!(quad((-70.0, 296.0), (300.0, 384.0), 0.9), [-70.0, 296.0, 300.0, 408.0]);
        assert_eq!(quad((100.0, 100.0), (300.0, 200.0), 0.9), [100.0, 100.0, 300.0, 200.0]);
        TALL.store(0, Relaxed);
    }
}

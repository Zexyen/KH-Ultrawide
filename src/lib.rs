//! Ultrawide and 16:10 support for Kingdom Hearts, Re:Chain of Memories, Kingdom Hearts II, Birth by Sleep and Dream
//! Drop Distance, as a plugin for Keyhole or Panacea.
//!
//! What only the first game needs is in `kh1`, Re:Chain of Memories' part is in `recom`, Birth by Sleep's in `bbs` and
//! Dream Drop Distance's in `kh3d`, the rest here is for the second game or all of them. They have the same engine but not much else in common.
//!
//! The game already draws the scene as big as the window, then paints bars over everything outside
//! 16:9. This removes the bars, stops the game from skipping models outside the 16:9 view and stretches
//! fades and the backgrounds of menus. On wider screens the HUD, the title and the shop move to the edges.
//! It finds the code by its bytes, so other releases should work too if that code didn't change.
#![cfg(any(windows, test))]
mod bbs;
mod kh1;
mod kh3d;
mod recom;
mod settings;

use std::arch::naked_asm;
use std::ops::Range;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering::Relaxed};

/// How far the screen reaches past each side of the 512 wide 4:3 layout. The game only knows 16:9's 85.
static MARGIN: AtomicI32 = AtomicI32::new(85);
/// The same for Kingdom Hearts II's HUD, which can also stay where 16:9 ends.
static EDGE: AtomicI32 = AtomicI32::new(85);
/// How far it reaches past the top and bottom of 16:9's 416 lines, on screens taller than that.
static TALL: AtomicI32 = AtomicI32::new(0);

/// Turns the 85 or -85 in eax that anchors something to the right or left into the real margin.
#[unsafe(naked)]
extern "C" fn anchor() {
    naked_asm!("test eax, eax", "jz 2f", "mov eax, [rip + {m}]", "jns 2f", "neg eax", "2: ret", m = sym EDGE)
}

/// Replaces an instruction that loads an anchor into a register.
macro_rules! load {
    ($name:ident, $to:literal, $from:literal) => {
        #[unsafe(naked)]
        extern "C" fn $name() {
            naked_asm!(
                "push rax", concat!("mov eax, ", $from), "call {a}", concat!("mov ", $to, ", eax"), "pop rax", "ret",
                a = sym anchor
            )
        }
    };
}
// HUD text: the command menu, what a chest or an enemy gave you, level ups.
load!(message, "edx", "[rsi + 0x218]");
// What cuts the gauges around the portraits round, for Sora, the party and friends.
load!(circle, "esi", "[rdi + 0x24c]");
// The same for the part of Sora's gauge that's a slice of a circle.
load!(sector, "edx", "[rbp + 0x148]");
// The minimap, then the four pieces around it.
load!(minimap, "edx", "[rbp + 0xbe0]");
load!(minimap_frame, "edi", "[rcx + 0xb7c]");

/// Any single picture on the HUD, like the portraits, the gauges and the reaction command.
#[unsafe(naked)]
extern "C" fn sprite() {
    naked_asm!("mov eax, [rbx + 0x1dc]", "jmp {a}", a = sym anchor)
}

/// One line of the command menu.
#[unsafe(naked)]
extern "C" fn command() {
    naked_asm!(
        "push rcx", "mov ecx, eax", "mov eax, [rdi + 0x3c4]", "call {a}", "add eax, ecx", "pop rcx", "ret",
        a = sym anchor
    )
}

/// Mission counters, gauges and timers can be on either side.
/// Replaces "if side == 0 { x -= 85 } else if side == 1 { x += 85 }".
macro_rules! side {
    ($name:ident, $side:literal) => {
        #[unsafe(naked)]
        extern "C" fn $name() {
            naked_asm!(
                concat!("cmp ", $side, ", 1"), "ja 3f", "jb 2f",
                "add eax, [rip + {m}]", "ret",
                "2: sub eax, [rip + {m}]", "3: ret",
                m = sym EDGE
            )
        }
    };
}
side!(side_ebp, "ebp");
side!(side_esi, "esi");
side!(side_r12, "r12d");

/// The digits of the experience you need for the next level, and of the munny you picked up.
#[unsafe(naked)]
extern "C" fn digits() {
    naked_asm!("inc esi", "mov eax, r14d", "sub eax, [rip + {m}]", "ret", m = sym EDGE)
}

/// The area the information window's text is cut to has no anchor, it starts at 0.
#[unsafe(naked)]
extern "C" fn information() {
    naked_asm!("movzx r9d, ax", "mov edx, 85", "sub edx, [rip + {m}]", "ret", m = sym EDGE)
}

/// Level up text on the right. Replaces "mov reg, 85".
macro_rules! right {
    ($name:ident, $to:literal) => {
        #[unsafe(naked)]
        extern "C" fn $name() {
            naked_asm!(concat!("mov ", $to, ", [rip + {m}]"), "ret", m = sym EDGE)
        }
    };
}
right!(ecx_right, "ecx");
right!(edx_right, "edx");

/// Level up text on the left. Replaces "mov reg, -85". The flags are in use there, which rules out `neg`.
macro_rules! left {
    ($name:ident, $to:literal, $plus_one:literal) => {
        #[unsafe(naked)]
        extern "C" fn $name() {
            naked_asm!(
                concat!("mov ", $to, ", [rip + {m}]"), concat!("not ", $to), concat!("lea ", $to, ", ", $plus_one), "ret",
                m = sym EDGE
            )
        }
    };
}
left!(eax_left, "eax", "[rax + 1]");
left!(edx_left, "edx", "[rdx + 1]");

/// The black bars around the game. They fill what this size leaves of the window, and it was just cut to
/// 16:9, so take the full one. KH1's films keep them, as the scene is still there behind them, and so do a few of
/// BBS's cutscenes. Setting the view's scale instead would stretch the HUD, which uses it too.
#[unsafe(naked)]
extern "C" fn picture() {
    naked_asm!(
        "cmp byte ptr [rip + {f}], 0", "jne 2f",
        "movss xmm0, [rbx]", "mulss xmm0, [rcx + 0x20]", "movss xmm1, [rbx + 4]", "mulss xmm1, [rcx + 0x24]",
        "2: movss [rbx], xmm0", "movss [rbx + 4], xmm1", "ret",
        f = sym kh1::FILM
    )
}

/// The game's function that draws an animated 2D picture, HUD and menus alike.
static DRAW: AtomicUsize = AtomicUsize::new(0);
/// Set while it draws the HUD, which is in place already.
static HUD: AtomicBool = AtomicBool::new(false);

/// Replaces the calls that draw the HUD.
#[unsafe(naked)]
extern "C" fn hud() {
    naked_asm!(
        "sub rsp, 0x28", "mov byte ptr [rip + {h}], 1", "call [rip + {d}]", "mov byte ptr [rip + {h}], 0",
        "add rsp, 0x28", "ret",
        h = sym HUD, d = sym DRAW
    )
}

/// Set while it draws the title.
static TITLE: AtomicBool = AtomicBool::new(false);
/// Set when what is drawn next is a picture's, and not the scene's.
static PART: AtomicBool = AtomicBool::new(false);

/// Set when the shop was drawn. It moves left as a whole, to stay as far from the edge as it was.
static SHOP: AtomicBool = AtomicBool::new(false);
/// How far that is, 0 without the shop. The game wants it as a fraction of the 512, as bits here.
static SHIFT: AtomicI32 = AtomicI32::new(0);
static SHIFT_PART: AtomicU32 = AtomicU32::new(0);
/// Set while the game goes through a list of things to draw in 2D, which is what gets shifted.
static LIST: AtomicBool = AtomicBool::new(false);

#[unsafe(naked)]
extern "C" fn list() {
    naked_asm!(
        "mov byte ptr [rip + {l}], 1", "movss [rax - 0x28], xmm0", "mov [rax - 0x24], rsi", "mov [rax - 0x1c], esi",
        "mov r8d, [rip + {s}]", "mov [rax - 0x20], r8d", "ret",
        l = sym LIST, s = sym SHIFT_PART
    )
}

#[unsafe(naked)]
extern "C" fn list_end() {
    naked_asm!("mov byte ptr [rip + {l}], 0", "lea rdx, [rsp + 0x38]", "lea rcx, [rsp + 0x28]", "ret", l = sym LIST)
}

/// Replaces the call that draws the parts of a layout, a screen made of pictures.
#[unsafe(naked)]
extern "C" fn layout() {
    naked_asm!(
        "sub rsp, 0x28", "mov rcx, rdi", "call {k}", "mov rcx, rbp", "call [rip + {d}]", "mov byte ptr [rip + {f}], 0",
        "add rsp, 0x28", "ret",
        k = sym know, d = sym DRAW, f = sym TITLE
    )
}

unsafe extern "win64" fn know(layout: *const u8) {
    let int = |at| unsafe { layout.add(at).cast::<i32>().read_unaligned() };
    // How many pictures, groups and textures it has: title.2ld, then Final Mix's titlejf.2ld. The numbers
    // are the logos and drawings before the title, which belong in the middle.
    let title = match [int(0x38), int(0x3c), int(0x40)] {
        [105, 20, 8] => ![8, 12, 13].contains(&int(0x78)),
        [94, 21, 9] => ![0, 1, 4, 5, 8].contains(&int(0x78)),
        // The shop and synthesis.
        [68, 18, 3] => {
            SHOP.store(true, Relaxed);
            false
        }
        _ => false,
    };
    TITLE.store(title, Relaxed);
}

/// Before and after the calls that draw one of a picture's textures.
#[unsafe(naked)]
extern "C" fn part() {
    naked_asm!("mov byte ptr [rip + {p}], 1", "mov ecx, [rbx + 0x18c]", "ret", p = sym PART)
}

#[unsafe(naked)]
extern "C" fn part_end() {
    naked_asm!("mov byte ptr [rip + {p}], 0", "dec r12d", "add rdi, 0x90", "ret", p = sym PART)
}

/// The game's buffer of what it is about to draw.
#[repr(C)]
struct Buffer {
    _0: u64,
    stride: u32,
    _1: [u32; 15],
    vertices: *mut u8,
}

/// Runs `widen` on everything the game draws from memory, 2D or not.
#[unsafe(naked)]
extern "C" fn quads() {
    naked_asm!(
        "imul rcx, rax, 0x58", "add rsi, rcx", "sub rsp, 0x28", "mov rcx, rsi", "mov edx, ebp", "mov r8d, ebx",
        "call {w}", "add rsp, 0x28", "ret",
        w = sym widen_buffer
    )
}

unsafe extern "win64" fn widen_buffer(buffer: &Buffer, count: i32, kind: u32) {
    let (margin, tall) = (MARGIN.load(Relaxed), TALL.load(Relaxed));
    let part = PART.load(Relaxed);
    // 8 is a list of quads, 6 a strip. This memory is very slow to read, and the Garden of Assemblage has enough
    // steam to take 13 ms a frame. Of what isn't a picture, only single strips ever fill the screen.
    if margin <= 85 && tall == 0 || count < 4 || buffer.vertices.is_null() || !(kind == 8 && part || kind == 6 && count == 4) {
        return;
    }
    let menu = part && !HUD.load(Relaxed);
    let title = menu && TITLE.load(Relaxed);
    let axis = if tall > 0 { &Y } else { &X };
    let at = |i: usize, field| unsafe { buffer.vertices.add(i * buffer.stride as usize + field).cast::<f32>() };
    let read = |field| (0..count as usize).map(|i| unsafe { at(i, field).read_unaligned() }).collect::<Vec<_>>();
    let range = |fields: &[f32]| fields.iter().fold((f32::MAX, f32::MIN), |(from, to), v| (from.min(*v), to.max(*v)));
    let xs: Vec<_> = read(axis.field).iter().map(|x| x - axis.origin).collect();
    let all = range(&xs);
    let us = if menu { read(axis.field + 0x10) } else { vec![] };
    let flat = |i| menu && { let (from, to) = range(&us[i..i + 4]); to - from <= 4.0 };
    let quads = (0..count as usize - 3).step_by(4);
    let picture = !menu || quads.clone().any(|i| !flat(i) && range(&xs[i..i + 4]).0 <= axis.start);
    let rule = match () {
        _ if title && tall == 0 => Rule::Title,
        _ if (picture || title) && fills(axis, all) => Rule::Picture,
        // The rest of the title is tall enough already.
        _ if title => return,
        _ if menu => Rule::Menu,
        // Only Game Settings is drawn at this depth.
        _ if kind == 6 && range(&read(8)) == (0.5, 0.5) => Rule::Settings,
        _ => return,
    };
    // A unit past the edges, for rounding. One more at the top and bottom, as Theater's picture has a soft border.
    let screen = if tall > 0 {
        ((-tall - 2) as f32, (418 + tall) as f32)
    } else {
        let shift = if LIST.load(Relaxed) { SHIFT.load(Relaxed) } else { 0 };
        ((-margin - 1 - shift) as f32, (513 + margin - shift) as f32)
    };
    for i in quads {
        let x = [0, 1, 2, 3].map(|k| xs[i + k]);
        for (k, x) in widen(axis, x, flat(i), all, rule, screen).into_iter().enumerate() {
            unsafe { at(i + k, axis.field).write_unaligned(x + axis.origin) }
        }
    }
}

/// The direction in which the screen is bigger than 16:9. The code calls it x, whichever it is.
struct Axis {
    /// Where a vertex has it. The place in the texture is 16 bytes further.
    field: usize,
    /// Where the 4:3 layout starts, in the game's coordinates.
    origin: f32,
    /// 16:9's edges in that layout, a unit short sideways for rounding.
    start: f32,
    end: f32,
    /// 16:9's far edge, exactly.
    edge: f32,
    /// Where Game Settings starts and ends, and how much finer it's measured: 960 by 540, not 683 by 416.
    settings: (f32, f32),
    finer: f32,
}
const X: Axis = Axis { field: 0, origin: 1792.0, start: -84.0, end: 596.0, edge: 597.0, settings: (256.0, 1216.0), finer: 1.40625 };
const Y: Axis = Axis { field: 4, origin: 1840.0, start: 0.0, end: 416.0, edge: 416.0, settings: (208.0, 748.0), finer: 540.0 / 416.0 };

#[derive(Clone, Copy)]
enum Rule {
    /// The title screen's logo, picture and entries.
    Title,
    /// Fades, dimmed screens and pictures as big as the screen, like Theater's.
    Picture,
    /// The backgrounds of the pause menu, Journal, shop, save, load and world map menus.
    Menu,
    /// Game Settings.
    Settings,
}

/// If something ends just past both sides of the 16:9 screen, like fades, dimmed screens and backgrounds.
/// Not further, as this sees the scene's models too, and what is wider already.
fn fills(axis: &Axis, (left, right): (f32, f32)) -> bool {
    (axis.start - 36.0..=axis.start).contains(&left) && (axis.end..=axis.end + 36.0).contains(&right)
}

/// The same for Game Settings, which starts and ends at `settings`. The screen is `side` bigger on both sides.
fn widen_settings(x: [f32; 4], all: (f32, f32), settings: (f32, f32), side: f32) -> [f32; 4] {
    match (all.0 - settings.0, all.1 - settings.1) {
        // The background and the lines, then what continues the lines, then the title and the drawing.
        (-2.0..=2.0, -2.0..=2.0) => x.map(|x| if x < (settings.0 + settings.1) / 2.0 { x - side } else { x + side }),
        (958.0.., _) => x.map(|x| x + side),
        (-30.0..=2.0, _) => x.map(|x| x - side),
        _ => x,
    }
}

/// Moves a quad's corners. `all` is how far everything drawn with it reaches and `screen` how far the screen does.
/// `flat` is a quad of one colour or a gradient, which can be any width.
fn widen(axis: &Axis, x: [f32; 4], flat: bool, all: (f32, f32), rule: Rule, screen: (f32, f32)) -> [f32; 4] {
    let Axis { start, end, edge, settings, finer, .. } = *axis;
    match rule {
        Rule::Settings => widen_settings(x, all, settings, (screen.1 - edge) * finer),
        Rule::Picture => x.map(|x| screen.0 + (x - all.0) * (screen.1 - screen.0) / (all.1 - all.0)),
        // The logo and entries go left and the picture goes right, as far from the edges as they were.
        Rule::Title => {
            // How much wider than 16:9 the screen is on each side.
            let more = screen.1 - 1.0 - edge;
            if !flat {
                return x.map(|x| x + more * (all.0 + all.1 - 512.0).signum());
            }
            x.map(|x| match x + more * ((x - 256.0) / 64.0).clamp(-1.0, 1.0) {
                to if x <= start => to.min(screen.0),
                to if x >= end => to.max(screen.1),
                to => to,
            })
        }
        // shortcut: other pictures stay as they are, so they don't get distorted. Add a rule if one leaves a gap.
        Rule::Menu if !flat || all.1 <= start || all.0 >= end => x,
        // Only the outermost: where something drawn with it goes further, that continues it.
        Rule::Menu => x.map(|x| match x {
            _ if x <= start.min(all.0 + 20.0) && all.0 > screen.0 => screen.0,
            _ if x >= end.max(all.1 - 20.0) && all.1 < screen.1 => screen.1,
            _ => x,
        }),
    }
}

const SPRITE: &str = "899190010000 |e8???????? 80bbf101000000";

/// Code to replace with a call: its bytes with `|` before the first one to replace, how often the game
/// has it, how many bytes to replace, and the call. The names in brackets are the game's own classes.
type Hook = (&'static str, usize, usize, extern "C" fn());
const HOOKS: [Hook; 29] = [
    // The black bars around 16:9.
    ("f30f594120 488bc3 f30f594924 |f30f1103 f30f114b04", 1, 9, picture),
    // Portraits, HP, MP and Drive gauges, the reaction command and other single HUD pictures (Sprite).
    ("|8b83dc010000 488d4b20 0383c8010000", 1, 6, sprite),
    // Text in the command menu, of what you got and of level ups (SpriteMessage).
    ("|8b9618020000 488d4c2440 03d7", 1, 6, message),
    // Each line of the command menu (COMMAND_ONE).
    ("|0387c4030000 488d4f20 01442430", 1, 6, command),
    // The round cut-out of the gauges around the portraits (CIRCLE_MASK).
    ("|0fb7b74c020000 488d4f20 66037424", 1, 7, circle),
    // The slice cut out of Sora's gauge (SECTOR_MASK).
    ("|0fb79548010000 488d4d20 66037424", 1, 7, sector),
    // The minimap (Radar), which reads it twice.
    ("|0fb795e00b0000", 2, 7, minimap),
    // The four pieces around the minimap (Radar).
    ("|0fb7b97c0b0000 b890010000", 1, 7, minimap_frame),
    // The mission counter, mission score and combo counter (COUNTER).
    ("|85ed740a 83fd017508 83c055eb03 83c0ab", 1, 17, side_ebp),
    // The mission gauge (MISSION_GAUGE).
    ("|85f6740a 83fe017508 83c055eb03 83c0ab", 1, 17, side_esi),
    // The mission timer and stopwatch (TIMER).
    ("|4585e4740b 4183fc017508 83c055eb03 83c0ab", 1, 19, side_r12),
    // The digits of the experience to the next level (NEXT_EXP) and of picked up munny (GET_MUNNY).
    ("|ffc6 418d46ab 4189843f8c0d0000", 2, 6, digits),
    // Where the information window's text gets cut off (INFORMATION_WINDOW).
    ("488d8b60020000 |440fb7c8 33d2 e8", 1, 6, information),
    // Level ups of Sora, forms and summons (LEVEL_UP, LEVEL_UP_FORM, LEVEL_UP_SUMMON), on the right or
    // left. First the number.
    ("|ba55000000 b8abffffff 0f4ed0", 1, 5, edx_right),
    ("ba55000000 |b8abffffff 0f4ed0", 1, 5, eax_left),
    // The second text, which summons don't have.
    ("448d4511 |ba55000000 4403c0", 1, 5, edx_right),
    ("81ffff000000 |b8abffffff 458bce 0f4ed0", 1, 5, eax_left),
    // The text in front of the number.
    ("|baabffffff b955000000 448bcd 0f4fd1", 1, 5, edx_left),
    ("baabffffff |b955000000 448bcd 0f4fd1", 1, 5, ecx_right),
    // The rest doesn't move the HUD. These mark what belongs to it, so it isn't widened like a menu: the
    // lines of the command menu (COMMAND_ONE), then any single picture (Sprite).
    ("44898190010000 |e8???????? 488b5c2440 4883c420", 1, 5, hud),
    (SPRITE, 1, 5, hud),
    // The experience an enemy gives (Exp).
    ("8947fc |e8???????? ffc6 4d8d7604", 1, 5, hud),
    // The experience to the next level (NEXT_EXP) and picked up munny (GET_MUNNY).
    ("488d8b70feffff 8913 |e8???????? ffc7", 2, 5, hud),
    // Before and after each texture of a picture, in menus and on the HUD.
    ("|8b8b8c010000 448b8390010000 03ce", 1, 6, part),
    ("|41ffcc 4881c790000000 4585e4", 1, 10, part_end),
    // Everything drawn from memory. This stretches fades, menu backgrounds, the title and Game Settings.
    ("|486bc858 4803f1 85ed 0f8e", 1, 7, quads),
    // Full screen menus. This spots the title, the shop and synthesis.
    ("899590010000 |e8???????? ffc6 4981c6a0010000", 1, 5, layout),
    // Before and after the 2D pass, to move the shop and synthesis with their text.
    ("|f30f1140d8 488970dc 8970e4 e8", 1, 12, list),
    ("|488d542430 488d4c2420 e8???????? 488b5c2450 48897720", 1, 10, list_end),
];

/// What the game measures its screen in, and where it keeps what changes while it runs.
#[derive(Clone, Copy)]
struct Game {
    /// The window's width and height, as floats.
    view: usize,
    /// Half the width and height of a 16:9 screen in the units of its 2D layout, 512 of which are 4:3.
    half: (f32, f32),
    own: Own,
}

/// What only one of the games has.
#[derive(Clone, Copy)]
enum Own {
    /// How far the screen reaches past the layout on the left, below 0, and on the right.
    Kh1 { reach: usize },
    /// World and room, and the sides of the view a model can be skipped for being outside of, one bit each.
    Kh2 { area: usize, sides: [usize; 2] },
    Bbs,
    Kh3d,
    Recom,
}

fn int(image: &[u8], at: usize) -> usize {
    image.get(at..at + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()) as usize)
}

/// Where the address stored at `at` leads, relative to the end of its instruction.
fn follow(image: &[u8], at: usize) -> usize {
    (at + 4).wrapping_add(int(image, at) as u32 as i32 as usize)
}

/// Where the `|` of `pattern` is in the code. There have to be `count` of them.
fn find(code: &[u8], pattern: &str, count: usize) -> Result<Vec<usize>, String> {
    let digits = pattern.replace([' ', '|'], "");
    let skip = pattern.split('|').next().unwrap().replace(' ', "").len() / 2;
    let bytes: Vec<_> = (0..digits.len()).step_by(2).map(|i| u8::from_str_radix(&digits[i..i + 2], 16).ok()).collect();
    let hit = |w: &[u8]| w.iter().zip(&bytes).all(|(a, b)| b.is_none_or(|b| *a == b));
    let found: Vec<_> = code.windows(bytes.len()).enumerate().filter(|(_, w)| hit(w)).map(|(i, _)| i + skip).collect();
    if found.len() == count { Ok(found) } else { Err(format!("{pattern} found {} times, not {count}", found.len())) }
}

/// Where the code is. It's the first section.
fn code(image: &[u8]) -> Range<usize> {
    let pe = int(image, 0x3c);
    let section = pe + 24 + (int(image, pe + 20) & 0xffff);
    let start = int(image, section + 12);
    start..start + int(image, section + 8)
}

/// Where the only match of `pattern` is.
fn one(image: &[u8], pattern: &str) -> Result<usize, String> {
    let code = code(image);
    Ok(code.start + find(&image[code], pattern, 1)?[0])
}

/// Where the game keeps the window's width and height.
fn view(image: &[u8]) -> Result<usize, String> {
    let getter = follow(image, one(image, "e8|???????? f30f1015???????? 488bc8 f30f1025???????? f30f5d5028")?);
    if image.get(getter + 0x32..getter + 0x35) != Some(&[0x48, 0x8d, 0x05]) {
        return Err("the view is not where it should be".into());
    }
    Ok(follow(image, getter + 0x35) + 0x10)
}

/// Where `len` bytes are free after the code. The rest of its last page is empty, which leaves room for jumps to this
/// DLL, too far away for the short calls that fit in the game's code.
fn free(image: &[u8], len: usize) -> Result<usize, String> {
    let end = code(image).end;
    let rest = image.get(end..end.next_multiple_of(4096)).ok_or("the code is cut short")?;
    let start = (end + rest.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1)).next_multiple_of(16);
    if start + len > end + rest.len() { Err("no room after the game's code".into()) } else { Ok(start) }
}

/// Replaces the code of all `hooks` with calls. Nothing is changed unless all of it is found.
fn patch(image: &mut [u8], hooks: &[Hook]) -> Result<(), String> {
    let Range { start, end } = code(image);
    let jumps = free(image, hooks.len() * 16)?;
    let sites: Vec<_> =
        hooks.iter().map(|(p, count, ..)| find(&image[start..end], p, *count)).collect::<Result<_, _>>()?;
    for (i, (sites, &(_, _, len, call))) in sites.iter().zip(hooks).enumerate() {
        let jump = jumps + i * 16;
        image[jump..jump + 6].copy_from_slice(&[0xff, 0x25, 0, 0, 0, 0]);
        image[jump + 6..jump + 14].copy_from_slice(&(call as usize as u64).to_le_bytes());
        for at in sites.iter().map(|s| start + s) {
            image[at..at + len].fill(0x90);
            image[at] = 0xe8;
            image[at + 1..at + 5].copy_from_slice(&((jump - at - 5) as u32).to_le_bytes());
        }
    }
    Ok(())
}

fn patch_kh2(image: &mut [u8], base: usize) -> Result<Game, String> {
    let game = Game {
        view: base + view(image)?,
        half: (1024.0 / 3.0, 208.0),
        own: Own::Kh2 {
            area: base + follow(image, one(image, "48895c2410 56 440fb611 4c8bc1 448815|????????")?),
            sides: [base + one(image, "418d76|3f 458d6601")?, base + one(image, "8d75|3f 448d6501")?],
        },
    };
    DRAW.store(base + follow(image, one(image, SPRITE)? + 1), Relaxed);
    patch(image, &HOOKS)?;
    Ok(game)
}

fn patch_kh1(image: &mut [u8], base: usize) -> Result<Game, String> {
    let game = Game {
        view: base + view(image)?,
        half: (976.0 / 3.0, 192.0),
        own: Own::Kh1 { reach: base + follow(image, one(image, "8905???????? f7d8 8905|???????? 4883c458 c3")?) },
    };
    patch(image, &kh1::HOOKS)?;
    Ok(game)
}

fn patch_bbs(image: &mut [u8], base: usize) -> Result<Game, String> {
    let game = Game { view: base + view(image)?, half: (bbs::SIZE.0 / 2.0, bbs::SIZE.1 / 2.0), own: Own::Bbs };
    bbs::LAYOUT.store(base + one(image, bbs::DRAW_LAYOUT)?, Relaxed);
    bbs::PART.store(base + one(image, bbs::DRAW_PART)?, Relaxed);
    patch(image, &bbs::HOOKS)?;
    Ok(game)
}

fn patch_kh3d(image: &mut [u8], base: usize) -> Result<Game, String> {
    let game = Game { view: base + view(image)?, half: (kh3d::SIZE.0 / 2.0, kh3d::SIZE.1 / 2.0), own: Own::Kh3d };
    for (to, pattern) in kh3d::DRAW {
        to.store(base + one(image, pattern)?, Relaxed);
    }
    patch(image, &kh3d::HOOKS)?;
    Ok(game)
}

fn patch_recom(image: &mut [u8], base: usize) -> Result<Game, String> {
    let game = Game { view: base + view(image)?, half: recom::HALF, own: Own::Recom };
    recom::LAYOUTS.store(base + follow(image, one(image, recom::LAYOUT_LIST)?), Relaxed);
    patch(image, &recom::HOOKS)?;
    Ok(game)
}

/// The margin beside the 4:3 layout. Up to 16:9 it stays as the game has it.
fn margin(width: f32, height: f32, half: f32) -> f32 {
    half * (width / height * 9.0 / 16.0).max(1.0) - 256.0
}

/// How far a taller screen reaches past the top and bottom of 16:9. 0 up to there.
fn tall(width: f32, height: f32, half: f32) -> i32 {
    (half * (height / width * 16.0 / 9.0 - 1.0)).max(0.0) as i32
}

const KH1: &str = "KINGDOM HEARTS FINAL MIX.exe";
const BBS: &str = "KINGDOM HEARTS Birth by Sleep FINAL MIX.exe";
const RECOM: &str = "KINGDOM HEARTS Re_Chain of Memories.exe";
const KH3D: &str = "KINGDOM HEARTS Dream Drop Distance.exe";
static GAME: OnceLock<Game> = OnceLock::new();

/// Leaves a note next to the game.
fn log(text: &str) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::write(exe.with_file_name("ultrawide.log"), format!("{text}\n"));
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
unsafe extern "C" fn OnInit(_mod: *const u16) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleA(name: *const u8) -> *mut u8;
    }
    // Keyhole and Panacea leave the game's code writable.
    let patched = unsafe {
        let base = GetModuleHandleA(std::ptr::null());
        let int = |o: usize| base.add(o).cast::<u32>().read_unaligned() as usize;
        let image = std::slice::from_raw_parts_mut(base, int(int(0x3c) + 80));
        let is = |name| std::env::current_exe().is_ok_and(|exe| exe.ends_with(name));
        let patch = match () {
            _ if is(KH1) => patch_kh1,
            _ if is(BBS) => patch_bbs,
            _ if is(KH3D) => patch_kh3d,
            _ if is(RECOM) => patch_recom,
            _ => patch_kh2,
        };
        let patched = patch(image, base as usize);
        if let Ok(game) = &patched {
            let (key, add): (_, fn(&mut [u8], usize) -> _) = match game.own {
                Own::Kh1 { .. } => ("kh1_hud", kh1::add),
                Own::Kh2 { .. } => ("kh2_hud", settings::add),
                Own::Bbs => ("bbs_hud", bbs::add),
                Own::Kh3d => ("kh3d_hud", kh3d::add),
                Own::Recom => ("recom_hud", |_, _| Ok(())),
            };
            settings::load(key);
            // The rest works without it.
            if let Err(e) = add(image, base as usize) {
                log(&format!("no HUD Position in the Config menu: {e}"));
            }
        }
        patched
    };
    match patched {
        Ok(game) => _ = GAME.set(game),
        Err(e) => log(&format!("not supported, left as it was: {e}")),
    }
}

#[unsafe(no_mangle)]
#[allow(non_snake_case)]
unsafe extern "C" fn OnFrame() {
    let Some(game) = GAME.get() else { return };
    unsafe {
        let [width, height] = (game.view as *const [f32; 2]).read();
        // The game sets these up with its window.
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let (exact, tall) = (margin(width, height, game.half.0), tall(width, height, game.half.1));
        let margin = exact as i32;
        MARGIN.store(margin, Relaxed);
        TALL.store(tall, Relaxed);
        let (area, sides) = match game.own {
            // It was made for 16:9, so that's where its margin starts.
            Own::Bbs => {
                let still = bbs::STILL.swap(false, Relaxed);
                kh1::FILM.store(still, Relaxed);
                bbs::DECKS.store(bbs::NO_DECKS, Relaxed);
                MARGIN.store(if still { 0 } else { (exact + 256.0 - game.half.0) as i32 }, Relaxed);
                return if still { TALL.store(0, Relaxed) };
            }
            Own::Recom => return recom::frame((exact + 256.0 - game.half.0) as i32),
            Own::Kh3d => return MARGIN.store((exact + 256.0 - game.half.0) as i32, Relaxed),
            Own::Kh1 { reach } => return kh1::frame(reach as *mut [i32; 2], exact),
            Own::Kh2 { area, sides } => (area, sides),
        };
        EDGE.store(if settings::CENTERED.load(Relaxed) { 85 } else { margin }, Relaxed);
        let shift = if SHOP.swap(false, Relaxed) { 85 - margin } else { 0 };
        SHIFT.store(shift, Relaxed);
        SHIFT_PART.store((shift as f32 / 512.0).to_bits(), Relaxed);
        // The lowest bits are left and right, then top and bottom. ReFined makes the same exception for this
        // one room, in The World That Never Was.
        let mask = match (area as *const [u8; 2]).read() {
            [0x12, 0x17] => 0x3f,
            _ if margin > 85 => 0x3c,
            _ if tall > 0 => 0x33,
            _ => 0x3f,
        };
        for at in sides.map(|s| s as *mut u8) {
            if *at != mask {
                *at = mask;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaches_the_edges() {
        let kh2 = |w, h| margin(w, h, 1024.0 / 3.0) as i32;
        assert_eq!([kh2(1920.0, 1080.0), kh2(1280.0, 800.0)], [85; 2]);
        assert_eq!([kh2(2560.0, 1080.0), kh2(3440.0, 1440.0), kh2(5120.0, 1440.0)], [199, 202, 426]);
        let kh1 = |w, h| (margin(w, h, 976.0 / 3.0) + 0.999) as i32;
        assert_eq!([kh1(1920.0, 1080.0), kh1(1280.0, 800.0), kh1(3440.0, 1440.0)], [70, 70, 182]);
        let tall = |w, h| tall(w, h, 208.0);
        assert_eq!([tall(3440.0, 1440.0), tall(1920.0, 1080.0), tall(1280.0, 720.0)], [0; 3]);
        assert_eq!([tall(1920.0, 1200.0), tall(1280.0, 800.0), tall(1600.0, 1200.0)], [23, 23, 69]);
    }

    #[test]
    fn widens_backgrounds() {
        let quad = |left: f32, right: f32| [left, right, left, right];
        let alone = |left, right, flat, rule| widen(&X, quad(left, right), flat, (left, right), rule, (-203.0, 715.0));
        // The dimmed screen, half of the journal and a pane that ends on screen.
        assert_eq!(alone(-93.0, 604.0, true, Rule::Menu), quad(-203.0, 715.0));
        assert_eq!(alone(256.0, 641.0, true, Rule::Menu), quad(256.0, 715.0));
        assert_eq!(alone(-101.0, 168.0, true, Rule::Menu), quad(-203.0, 168.0));
        // Already past the edge, off screen, and a pane on Load that another one continues.
        assert_eq!(alone(-412.0, 51.0, true, Rule::Menu), quad(-412.0, 51.0));
        assert_eq!(alone(-300.0, -100.0, true, Rule::Menu), quad(-300.0, -100.0));
        assert_eq!(widen(&X, quad(-93.0, 612.0), true, (-93.0, 1155.0), Rule::Menu, (-203.0, 715.0)), quad(-203.0, 612.0));
        // Two panes next to each other in the world map's menu.
        assert_eq!(widen(&X, quad(-101.0, 301.0), true, (-181.0, 301.0), Rule::Menu, (-203.0, 715.0)), quad(-101.0, 301.0));
        assert_eq!(widen(&X, quad(-181.0, -101.0), true, (-181.0, 301.0), Rule::Menu, (-203.0, 715.0)), quad(-203.0, -101.0));
        // Pictures only stretch if they fill the screen.
        assert_eq!(alone(561.0, 608.0, false, Rule::Menu), quad(561.0, 608.0));
        assert!(fills(&X, (-88.0, 600.0)) && fills(&X, (-86.0, 598.0)));
        assert!(!fills(&X, (0.0, 512.0)) && !fills(&X, (-203.0, 715.0)) && !fills(&X, (-70.0, 598.0)));
        assert_eq!(alone(-88.0, 600.0, false, Rule::Picture), quad(-203.0, 715.0));
        // The title's logo, its picture and the line of an entry.
        assert_eq!(alone(-77.0, 298.0, false, Rule::Title), quad(-194.0, 181.0));
        assert_eq!(alone(85.0, 596.0, false, Rule::Title), quad(202.0, 713.0));
        assert_eq!(alone(-47.0, 522.0, true, Rule::Title), quad(-164.0, 639.0));
        assert_eq!(alone(-85.0, 256.0, true, Rule::Title), quad(-203.0, 256.0));
        // The shop's dimmed screen, which gets drawn 117 to the left.
        assert_eq!(widen(&X, quad(-93.0, 604.0), true, (-93.0, 604.0), Rule::Menu, (-86.0, 832.0)), quad(-93.0, 832.0));
        // Game Settings' background, title and a button.
        let settings = |left, right| widen(&X, quad(left, right), false, (left, right), Rule::Settings, (-203.0, 715.0));
        assert_eq!(settings(256.0, 1216.0), quad(256.0 - 165.9375, 1216.0 + 165.9375));
        assert_eq!(settings(255.0, 648.0), quad(255.0 - 165.9375, 648.0 - 165.9375));
        assert_eq!(settings(302.0, 508.0), quad(302.0, 508.0));
    }

    #[test]
    fn heightens_backgrounds() {
        let quad = |top: f32, bottom: f32| [top, top, bottom, bottom];
        let y = |top, bottom, flat, all, rule| widen(&Y, quad(top, bottom), flat, all, rule, (-24.0, 440.0));
        // A fade, then a menu's dimmed screen, its panels, and the lines on them, which reach far enough.
        assert!(fills(&Y, (-1.0, 417.0)) && fills(&Y, (-16.0, 436.0)) && !fills(&Y, (0.0, 1200.0)));
        assert_eq!(y(-1.0, 417.0, false, (-1.0, 417.0), Rule::Picture), quad(-24.0, 440.0));
        assert_eq!(y(-16.0, 432.0, true, (-16.0, 432.0), Rule::Menu), quad(-24.0, 440.0));
        assert_eq!(y(-4.0, 55.0, true, (-4.0, 70.0), Rule::Menu), quad(-24.0, 55.0));
        assert_eq!(y(338.0, 420.0, true, (323.0, 420.0), Rule::Menu), quad(338.0, 440.0));
        assert_eq!(y(397.0, 461.0, false, (-51.0, 461.0), Rule::Menu), quad(397.0, 461.0));
        // Text, and Game Settings' background and a button.
        assert_eq!(y(387.0, 404.0, false, (387.0, 404.0), Rule::Menu), quad(387.0, 404.0));
        let side = 24.0 * 540.0 / 416.0;
        assert_eq!(y(208.0, 748.0, false, (208.0, 748.0), Rule::Settings), quad(208.0 - side, 748.0 + side));
        assert_eq!(y(331.0, 361.0, false, (331.0, 361.0), Rule::Settings), quad(331.0, 361.0));
    }

    /// KEYHOLE_GAME=<game folder> cargo test -- --ignored
    #[test]
    #[ignore]
    fn finds_everything_in_the_games() {
        let folder = std::path::PathBuf::from(std::env::var_os("KEYHOLE_GAME").expect("set KEYHOLE_GAME"));
        let games = [
            (KH1, patch_kh1 as fn(&mut [u8], usize) -> _),
            (BBS, patch_bbs),
            ("KINGDOM HEARTS II FINAL MIX.exe", patch_kh2),
            (RECOM, patch_recom),
            (KH3D, patch_kh3d),
        ];
        // Dream Drop Distance is sold apart from the others, so it has a folder of its own.
        let here: Vec<_> = games.into_iter().filter(|(exe, _)| folder.join(exe).is_file()).collect();
        assert!(here.len() == 4 || here.iter().any(|(exe, _)| *exe == KH3D), "games are missing from {}", folder.display());
        for (exe, patch) in here {
            let file = std::fs::read(folder.join(exe)).unwrap();
            let pe = int(&file, 0x3c);
            let mut image = vec![0; int(&file, pe + 80)];
            image[..0x400].copy_from_slice(&file[..0x400]);
            for s in (0..int(&file, pe + 4) >> 16).map(|i| pe + 24 + (int(&file, pe + 20) & 0xffff) + i * 40) {
                let (to, from, len) = (int(&file, s + 12), int(&file, s + 20), int(&file, s + 16));
                image[to..to + len].copy_from_slice(&file[from..from + len]);
            }
            let before = image.clone();
            let found: Game = patch(&mut image, 0).unwrap();
            if let Own::Kh2 { sides, .. } = found.own {
                assert_eq!(sides.map(|s| image[s]), [0x3f; 2]);
            }
            let add = match found.own {
                // It has no row in the Config menu.
                Own::Recom => |_: &mut [u8], _| Err(String::new()),
                Own::Kh1 { .. } => kh1::add,
                Own::Kh2 { .. } => settings::add,
                Own::Bbs => bbs::add,
                Own::Kh3d => kh3d::add,
            };
            if !matches!(found.own, Own::Recom) {
                add(&mut image, 0).unwrap();
            }
            assert!(add(&mut image, 0).is_err(), "added twice in {exe}");
            let changed = image.iter().zip(&before).filter(|(a, b)| a != b).count();
            assert!(changed > 30 && changed < 1000, "{changed} bytes changed in {exe}");
            assert!(patch(&mut image, 0).is_err(), "patched twice");
            if let Some(out) = std::env::var_os("ULTRAWIDE_DUMP") {
                std::fs::write(std::path::Path::new(&out).join(exe), &image).unwrap();
            }
        }
    }
}

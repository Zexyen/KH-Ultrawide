//! Birth by Sleep Final Mix. It was made for 16:9, so nothing in it knows of a wider screen. Everything 2D is a
//! layout from a file with a name, which tells the HUD from menus.
use crate::{Buffer, Hook, MARGIN, TALL, picture, widen_settings};
use std::arch::naked_asm;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering::Relaxed};

/// The screen it's laid out for. `MARGIN` is how far the real one reaches past the sides of it.
pub const SIZE: (f32, f32) = (480.0, 272.0);

pub const HOOKS: [Hook; 4] = [
    // The black bars around 16:9.
    ("f30f594120 488bc3 f30f594924 |f30f1103 f30f114b04", 1, 9, picture),
    // Drawing any single thing, from layouts to the scene.
    ("|410fb7d6 488bcb ff5010 8bcd e8", 1, 10, draw),
    // The area drawing is cut to, like the text in the information window.
    ("4053 4883ec20 488b1d???????? |890b 895304 44894308 44894b0c 4181f8e0010000", 1, 13, clip),
    // Everything drawn from memory, which all layouts are.
    ("|486bc858 4803f1 85ed 0f8e", 1, 7, quads),
];

/// Where the game's functions that draw a layout and a single part of one are.
pub static LAYOUT: AtomicUsize = AtomicUsize::new(0);
pub static PART: AtomicUsize = AtomicUsize::new(0);
pub const DRAW_LAYOUT: &str = "|4055 53 4156 488d6c24d0 4881ec30010000 f6818700000010";
pub const DRAW_PART: &str = "|4889742410 57 4883ec30 f6818700000010 0fb7f2 488bf9";

/// What is being drawn.
static NOW: AtomicI32 = AtomicI32::new(OTHER);
const OTHER: i32 = 0;
const HUD: i32 = 1;
const TITLE: i32 = 2;
const MENU: i32 = 3;
const PAUSE: i32 = 4;
/// Set when this frame has a drawn picture for a background. Some cutscenes do, and there's nothing beyond 16:9 but
/// plain red then, so the next frame gets its bars back.
pub static STILL: AtomicBool = AtomicBool::new(false);
/// Where the panels of the Command Decks page start in this frame, `NO_DECKS` without it. They fade out towards the
/// right, so they look best at the edge.
pub static DECKS: AtomicI32 = AtomicI32::new(NO_DECKS);
pub const NO_DECKS: i32 = i32::MAX;
/// How far that moves to the right, 0 except for the HUD and those panels.
static SHIFT: AtomicI32 = AtomicI32::new(0);

#[unsafe(naked)]
extern "C" fn draw() {
    naked_asm!(
        "sub rsp, 0x28", "mov rcx, rbx", "call {k}", "mov rax, [rbx]", "movzx edx, r14w", "mov rcx, rbx",
        "call [rax + 0x10]", "xor ecx, ecx", "mov [rip + {n}], ecx", "mov [rip + {s}], ecx", "add rsp, 0x28", "ret",
        k = sym know, n = sym NOW, s = sym SHIFT
    )
}

#[unsafe(naked)]
extern "C" fn clip() {
    naked_asm!(
        "add ecx, [rip + {s}]", "mov [rbx], ecx", "mov [rbx + 4], edx", "mov [rbx + 8], r8d", "mov [rbx + 12], r9d", "ret",
        s = sym SHIFT
    )
}

/// The files of what's on screen while you play, by how their names start.
const PLAY: [&str; 25] = [
    "bc01", "gauge", "num_", "info_", "itemget", "map_00", "world_map", "ride", "race_00", "rbatl", "m_gage", "m_hera",
    "mission_ls", "msn_", "tubo", "fb_", "comm_02", "comm_03", "comm_04", "dl_", "mini", "ospp", "s_gage", "shot_", "voltage",
];

unsafe extern "win64" fn know(task: *const u8) {
    unsafe fn at<T: Copy>(from: *const u8, offset: usize) -> T {
        unsafe { from.add(offset).cast::<T>().read_unaligned() }
    }
    let now = unsafe {
        let draw: usize = at(at(task, 0), 0x10);
        // A layout has a list of parts.
        let (parts, count): (*const u8, i16) = match draw {
            _ if draw == LAYOUT.load(Relaxed) => (at(task, 0x98), at(task, 0xa8)),
            _ if draw == PART.load(Relaxed) => (task, 1),
            _ => return,
        };
        if count < 1 || parts.is_null() {
            return;
        }
        let file: *const u8 = at(parts, 0x90);
        if file.is_null() {
            return;
        }
        let name: [u8; 16] = at(file, 8);
        let is = |start: &str| name.starts_with(start.as_bytes());
        let x = |i: usize| at::<f32>(parts.add(i * 0xb8), 0x44);
        // Where the parts are that show.
        let shown = || {
            let xs = (0..count as usize).filter(|i| count == 1 || at::<u8>(parts.add(i * 0xb8), 0x87) & 4 != 0).map(x);
            xs.fold((f32::MAX, f32::MIN), |(from, to), x| (from.min(x), to.max(x)))
        };
        if is("title") {
            TITLE
        } else if is("camp") {
            // The panel with the battle commands, a title and eight slots, gets drawn before the rest of them. The
            // whole page slides in and out, so only the distance between those is always the same.
            if count == 9 && (x(0) - x(1) - 61.0).abs() < 0.1 && (x(8) - x(1)).abs() < 0.1 {
                DECKS.store(x(1) as i32 - 9, Relaxed);
            }
            // The page's background is a single part in the very middle.
            if shown().0 > DECKS.load(Relaxed) as f32 && !(count == 1 && x(0) == SIZE.0 / 2.0) {
                SHIFT.store(MARGIN.load(Relaxed), Relaxed);
                HUD
            } else {
                PAUSE
            }
        } else if !PLAY.iter().any(|h| is(h)) {
            MENU
        } else if parts == task && !(is("bc01") && at::<u8>(task, 0x82) == 0) {
            // Cursors, and the marker on whoever you're facing. Only the command deck has a single part that moves.
            HUD
        } else {
            let (from, to) = shown();
            SHIFT.store(side((from + to) / 2.0) * MARGIN.load(Relaxed), Relaxed);
            HUD
        }
    };
    NOW.store(now, Relaxed);
}

/// Which edge of the screen something on the HUD belongs to, -1 for the left and 1 for the right.
fn side(middle: f32) -> i32 {
    match middle {
        ..160.0 => -1,
        310.0.. => 1,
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
    if buffer.vertices.is_null() || count < 4 {
        return;
    }
    let at = |i: usize, field| unsafe { buffer.vertices.add(i * buffer.stride as usize + field).cast::<f32>() };
    let read = |field| (0..count as usize).map(|i| unsafe { at(i, field).read_unaligned() }).collect::<Vec<_>>();
    let range = |of: &[f32]| of.iter().fold((f32::MAX, f32::MIN), |(from, to), v| (from.min(*v), to.max(*v)));
    let backdrop = [(0.0, SIZE.0), (0.0, SIZE.1), (1.0, 1.0)];
    if (kind, count, buffer.stride) == (6, 4, 28) && [0, 4, 8].map(|f| range(&read(f))) == backdrop {
        return STILL.store(true, Relaxed);
    }
    let (margin, tall, now) = (MARGIN.load(Relaxed) as f32, TALL.load(Relaxed) as f32, NOW.load(Relaxed));
    if margin <= 0.0 && tall <= 0.0 {
        return;
    }
    // 4 is how far down a corner has y, and 16 bytes further is the place in the texture.
    let (field, size, more) = if tall > 0.0 { (4, SIZE.1, tall) } else { (0, SIZE.0, margin) };
    let write = |i: usize, to: [f32; 4]| (0..4).for_each(|k| unsafe { at(i + k, field).write_unaligned(to[k]) });
    if now == HUD {
        let shift = SHIFT.load(Relaxed) as f32;
        if shift != 0.0 {
            read(0).into_iter().enumerate().for_each(|(i, x)| unsafe { at(i, 0).write_unaligned(x + shift) });
        }
        return;
    }
    if now == OTHER {
        match (kind, count, buffer.stride) {
            // Blurring takes two halves, one above the other. The picture they show is as big as the screen, so
            // continuing it is enough.
            (6, 6, 28) => {
                let (v, u, x) = (read(field), read(field + 16), range(&read(0)));
                let (all, shown) = (range(&v), range(&u));
                if (-20.0..=0.0).contains(&x.0) && (SIZE.0..=SIZE.0 + 20.0).contains(&x.1) {
                    let scale = (shown.1 - shown.0) / (all.1 - all.0);
                    for (i, v) in v.into_iter().enumerate() {
                        let to = if v <= 0.0 { v - more } else if v >= size { v + more } else { continue };
                        unsafe {
                            at(i, field).write_unaligned(to);
                            at(i, field + 16).write_unaligned(u[i] + (to - v) * scale);
                        }
                    }
                }
            }
            // Fades, dimmed screens and Game Settings, which is measured in 960 by 540.
            (6, 4, _) => {
                let v = read(field);
                let (v, all) = ([v[0], v[1], v[2], v[3]], range(&v));
                if range(&read(8)) == (0.5, 0.5) {
                    let settings = if tall > 0.0 { (2048.0, 2588.0) } else { (2048.0, 3008.0) };
                    write(0, widen_settings(v, all, settings, more * 960.0 / SIZE.0 + 1.0));
                } else if buffer.stride == 20 && all == (0.0, size) {
                    write(0, v.map(|v| if v > 0.0 { size + more + 1.0 } else { -more - 1.0 }));
                }
            }
            _ => {}
        }
        return;
    }
    if kind != 8 {
        return;
    }
    let (v, u) = (read(field), read(field + 16));
    let all = range(&v);
    // A strip of pieces from edge to edge, like the Command Board's lights, would show a gap if only its ends moved.
    let across = read(4 - field);
    let strip = |q: &[f32]| range(q) == range(&across);
    if now == MENU && count > 4 && all.0 <= 0.0 && all.1 >= size && across.chunks_exact(4).all(strip) {
        let scale = 1.0 + 2.0 * more / size;
        let spread = |v: f32| (v - size / 2.0) * scale + size / 2.0;
        v.iter().enumerate().for_each(|(i, v)| unsafe { at(i, field).write_unaligned(spread(*v)) });
        return;
    }
    for i in (0..count as usize - 3).step_by(4) {
        let quad = [v[i], v[i + 1], v[i + 2], v[i + 3]];
        let (from, to) = range(&u[i..i + 4]);
        let (drawn, more) = (to - from, more + 1.0);
        write(i, match now {
            TITLE => title(quad, all, drawn, size, more, tall > 0.0),
            _ => menu(quad, all, drawn, size, more, now == PAUSE),
        });
    }
}

/// A menu's quad. What reaches 16:9's edge goes on to the real one, if it's one colour or a gradient in that
/// direction. `drawn` is how much of the texture it has and `all` how far everything drawn with it reaches.
fn menu(v: [f32; 4], all: (f32, f32), drawn: f32, size: f32, more: f32, pause: bool) -> [f32; 4] {
    let (from, to) = (v.iter().copied().fold(f32::MAX, f32::min), v.iter().copied().fold(f32::MIN, f32::max));
    let whole = from <= 0.0 && to >= size;
    // The pause menu has lights that sweep across it, which use a single spot of the texture. Its panels go well
    // past the edge.
    let (least, past) = if pause { (0.5, 2.0) } else { (0.0, 0.0) };
    // Something drawn far larger than its texture is a plain panel too.
    let plain = (least..=10.0).contains(&drawn) || !pause && to - from > drawn * 5.0;
    if !whole && !plain {
        return v;
    }
    let (first, last) = (whole || from <= -past && from <= all.0 + 2.0, whole || to >= size + past && to >= all.1 - 2.0);
    v.map(|v| match v {
        _ if v == from && first => v.min(-more),
        _ if v == to && last => v.max(size + more),
        _ => v,
    })
}

/// The title's logo and entries go left and the artwork goes right.
pub fn title(v: [f32; 4], all: (f32, f32), drawn: f32, size: f32, more: f32, tall: bool) -> [f32; 4] {
    let (from, to) = (v.iter().copied().fold(f32::MAX, f32::min), v.iter().copied().fold(f32::MIN, f32::max));
    match () {
        _ if from <= 0.0 && to >= size => menu(v, all, drawn, size, more, false),
        // The artwork stands on the bottom.
        _ if tall => if to >= size { v.map(|v| v + more) } else { v },
        // The entries' bars and lines are made of pieces, and reach the right edge.
        _ if drawn <= 40.0 => v.map(|v| if v >= size { size + more } else { v - more }),
        _ => v.map(|v| if from + to < size { v - more } else { v + more }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_menus() {
        let quad = |left: f32, right: f32| [left, right, left, right];
        let page = |left, right, drawn| menu(quad(left, right), (left, right), drawn, 480.0, 83.0, false);
        // A panel, the Command Board's half of one, a picture at the edge and something in the middle.
        assert_eq!(page(-26.0, 519.0, 7.0), quad(-83.0, 563.0));
        assert_eq!(menu(quad(246.0, 517.0), (-25.0, 517.0), 35.0, 480.0, 83.0, false), quad(246.0, 563.0));
        assert_eq!(page(412.0, 514.0, 33.8), quad(412.0, 514.0));
        assert_eq!(page(100.0, 300.0, 1.0), quad(100.0, 300.0));
        // The pause menu's sweeping lights use a single spot of the texture.
        assert_eq!(menu(quad(-40.0, 60.0), (-40.0, 60.0), 0.0, 480.0, 83.0, true), quad(-40.0, 60.0));
        assert_eq!(menu(quad(-40.0, 60.0), (-40.0, 60.0), 1.0, 480.0, 83.0, true), quad(-83.0, 60.0));
        // The title's logo and artwork, then the artwork at 16:10, which stands on the bottom.
        assert_eq!(title(quad(8.0, 200.0), (8.0, 200.0), 300.0, 480.0, 83.0, false), quad(-75.0, 117.0));
        assert_eq!(title(quad(250.0, 480.0), (250.0, 480.0), 300.0, 480.0, 83.0, false), quad(333.0, 563.0));
        assert_eq!(title(quad(60.0, 272.0), (60.0, 272.0), 300.0, 272.0, 14.0, true), quad(74.0, 286.0));
        assert_eq!([side(60.0), side(240.0), side(424.0)], [-1, 0, 1]);
    }

    #[test]
    fn keeps_the_bars_around_still_backgrounds() {
        let draw = |depth: f32| {
            let corner = |x: f32, y: f32| [x, y, depth, 0.0, 0.0, 0.0, 0.0];
            let mut vertices = [corner(0.0, 0.0), corner(480.0, 0.0), corner(0.0, 272.0), corner(480.0, 272.0)];
            let buffer = Buffer { stride: 28, vertices: vertices.as_mut_ptr().cast(), ..unsafe { std::mem::zeroed() } };
            unsafe { widen_buffer(&buffer, 4, 6) };
            STILL.swap(false, Relaxed)
        };
        assert!(draw(1.0) && !draw(0.0));
    }
}

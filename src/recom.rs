//! Re:Chain of Memories. Everything 2D is a sprite that says which side of the screen it belongs to, so the HUD only needs
//! to be told where that is.
use crate::settings::CENTERED;
use crate::{Buffer, Hook, MARGIN, TALL, picture, widen_settings};
use std::arch::naked_asm;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

/// Half of 16:9's width and height, in the units of its 2D. 0 is the middle of the screen.
pub const HALF: (f32, f32) = (1024.0 / 3.0, 192.0);
/// How far the game moves the HUD to the left or right, as it was made for 4:3.
const SIDE: f32 = 85.0;

pub const HOOKS: [Hook; 5] = [
    // The black bars around 16:9.
    ("f30f594120 488bc3 f30f594924 |f30f1103 f30f114b04", 1, 9, picture),
    // Drawing a sprite.
    ("|488bb728010000 4885f6 0f85", 1, 10, sprite),
    // Placing a text.
    ("|f30f584354 f30f10942484000000", 2, 5, text),
    // The room on the minimap, which is a model.
    ("488b5758 |4863c6 4869c870010000 4d8b0416 4803ca 41ff5008", 1, 10, minimap),
    // Everything drawn from memory.
    ("|486bc858 4803f1 85ed 0f8e", 1, 7, quads),
];

#[unsafe(naked)]
extern "C" fn sprite() {
    naked_asm!(
        "sub rsp, 0x28", "mov rcx, rdi", "call {p}", "add rsp, 0x28", "mov rsi, [rdi + 0x128]", "test rsi, rsi", "ret",
        p = sym place
    )
}

/// One of the pictures a sprite is made of.
#[repr(C)]
struct Part {
    _0: u64,
    rect: *const Rect,
    _1: [u64; 6],
    /// Where its corners are, in sixteenths.
    corners: [[i32; 2]; 4],
    _2: [u64; 7],
}

/// Which part of the texture it shows.
#[repr(C)]
struct Rect {
    _0: u32,
    from: [u32; 2],
    to: [u32; 2],
}

/// The game only places a sprite again when it changes, so this can see its own answers and has to leave those alone.
unsafe extern "win64" fn place(sprite: *mut u8) {
    unsafe {
        let offset = sprite.add(0x13c).cast::<f32>();
        let parts = sprite.add(0x120).cast::<*mut Part>().read();
        let (margin, tall) = (MARGIN.load(Relaxed) as f32, TALL.load(Relaxed) as f32);
        // What's outside of this gets skipped.
        sprite.add(0x140).cast::<i16>().write((HALF.0 + margin) as i16 * 2);
        if parts.is_null() {
            return;
        }
        let parts = std::slice::from_raw_parts_mut(parts, sprite.add(0x142).read() as usize);
        let Some(first) = parts.first() else { return };
        let title = is_title(first.rect as usize);
        if !title && offset.read() != 0.0 {
            return offset.write(side(offset.read() / 16.0) * 16.0);
        }
        let (axis, edge, more) = if tall > 0.0 { (1, HALF.1, tall) } else { (0, HALF.0, margin) };
        let all = range(parts.iter().flat_map(|p| p.corners.map(|c| c[axis] as f32 / 16.0)));
        // This also puts it back after changing to 16:9.
        if title {
            offset.write(title_side(all) * margin * 16.0);
        }
        if margin <= 0.0 && tall <= 0.0 {
            return;
        }
        for part in parts {
            let drawn = (*part.rect).from[axis].abs_diff((*part.rect).to[axis]);
            let at = part.corners.map(|c| c[axis] as f32 / 16.0);
            let to = match title && !whole(all, edge) {
                true => title_part(at, all, axis, more),
                false => stretch(at, drawn <= FLAT, edge, more),
            };
            (0..4).for_each(|i| part.corners[i][axis] = (to[i] * 16.0) as i32);
        }
    }
}

/// How much of its texture something shows at most if it's one colour or a gradient.
const FLAT: u32 = 10;
/// Things that go to the edge of 16:9 can end this much before it.
const SHORT: f32 = 6.0;

fn range(of: impl IntoIterator<Item = f32>) -> (f32, f32) {
    of.into_iter().fold((f32::MAX, f32::MIN), |(from, to), v| (from.min(v), to.max(v)))
}

/// If something goes from one edge to the other.
fn whole((from, to): (f32, f32), edge: f32) -> bool {
    from <= SHORT - edge && to >= edge - SHORT
}

/// What reaches 16:9's edge goes on to the real one, if it fills the screen or can be any width.
fn stretch(at: [f32; 4], flat: bool, edge: f32, more: f32) -> [f32; 4] {
    let (from, to) = range(at);
    let near = edge - SHORT;
    // The lights that sweep across Load are narrow.
    if !whole((from, to), edge) && (!flat || to - from < 48.0) {
        return at;
    }
    at.map(|v| match v {
        _ if v == from && from <= -near && to > -near => v.min(-edge - more - 1.0),
        _ if v == to && to >= near && from < near => v.max(edge + more + 1.0),
        _ => v,
    })
}

/// Which way something on the title goes: the logo and the entries to the left, the artwork to the right. Cards float
/// across it, so there's no sudden step between the two.
fn title_side(all: (f32, f32)) -> f32 {
    if all.0 < -250.0 && all.1 > 250.0 { 0.0 } else { ((all.0 + all.1) / 128.0).clamp(-1.0, 1.0) }
}

/// The lines under the title's entries have to reach both of these, and the artwork stands on the bottom.
fn title_part(at: [f32; 4], all: (f32, f32), axis: usize, more: f32) -> [f32; 4] {
    let bottom = HALF.1;
    match axis {
        0 if title_side(all) == 0.0 && all.0 < -250.0 => at.map(|v| match v {
            _ if v.abs() > HALF.0 => v,
            _ if v == all.0 => v - more,
            _ if v == all.1 => v + more,
            _ => v,
        }),
        1 if (bottom - 1.0..bottom + 1.0).contains(&all.1) => at.map(|v| v + more),
        _ => at,
    }
}

/// Where the game keeps the first of its layouts, and where the pictures of the last one asked about are, if it's the
/// title's. Every frame starts over, as layouts come and go.
pub const LAYOUT_LIST: &str = "8bda 488bf9 745c 488b05|???????? 4533db 4c8b4808";
pub static LAYOUTS: AtomicUsize = AtomicUsize::new(0);
static KNOWN: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];

unsafe fn is_title(rect: usize) -> bool {
    let [from, to, title] = [0, 1, 2].map(|i| KNOWN[i].load(Relaxed));
    if (from..to).contains(&rect) {
        return title != 0;
    }
    unsafe {
        let at = |from: usize, offset: usize| ((from + offset) as *const usize).read_unaligned();
        let mut layout = at(at(LAYOUTS.load(Relaxed), 0), 8);
        while layout != 0 {
            let name = ((layout + 0x14) as *const [u8; 6]).read();
            let (from, to) = (at(layout, 0x30), at(layout, 0x38));
            if (from..to).contains(&rect) {
                let title = &name == b"title:";
                [from, to, title as usize].iter().zip(&KNOWN).for_each(|(v, k)| k.store(*v, Relaxed));
                return title;
            }
            layout = at(layout, 8);
        }
    }
    false
}

/// Where the HUD goes instead of 85 to the left or right. This sees its own answers again.
fn side(offset: f32) -> f32 {
    let margin = if CENTERED.load(Relaxed) { 0 } else { MARGIN.load(Relaxed) };
    if offset.abs() < SIDE { offset } else { (SIDE + margin as f32).copysign(offset) }
}

/// What the 85 of a text has to be multiplied with, an f32.
static SCALE: AtomicU32 = AtomicU32::new(1.0f32.to_bits());

#[unsafe(naked)]
extern "C" fn text() {
    naked_asm!("movss xmm2, [rbx + 0x54]", "mulss xmm2, [rip + {s}]", "addss xmm0, xmm2", "ret", s = sym SCALE)
}

/// How much further out the HUD is than the game has it, an f32.
static OUT: AtomicU32 = AtomicU32::new(0);

/// The game only works out where this goes when it loads a room, so do it again for every part that's drawn.
#[unsafe(naked)]
extern "C" fn minimap() {
    naked_asm!(
        "mov eax, [rdi + 0xd0]", "add eax, 2048", "cvtsi2ss xmm0, eax", "addss xmm0, [rip + {o}]",
        "movss [r14 + rdx + 0x158], xmm0", "movsxd rax, esi", "imul rcx, rax, 0x170", "ret",
        o = sym OUT
    )
}

/// Every frame. `margin` is how far the screen reaches past the sides of 16:9.
pub fn frame(margin: i32) {
    MARGIN.store(margin, Relaxed);
    KNOWN.iter().for_each(|k| k.store(0, Relaxed));
    SCALE.store((side(SIDE) / SIDE).to_bits(), Relaxed);
    OUT.store((side(SIDE) - SIDE).to_bits(), Relaxed);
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
    let (margin, tall) = (MARGIN.load(Relaxed) as f32, TALL.load(Relaxed) as f32);
    // 6 is a strip.
    if margin <= 0.0 && tall <= 0.0 || (kind, count) != (6, 4) || buffer.vertices.is_null() {
        return;
    }
    let at = |i: usize, field| unsafe { buffer.vertices.add(i * buffer.stride as usize + field).cast::<f32>() };
    let read = |field| [0, 1, 2, 3].map(|i| unsafe { at(i, field).read_unaligned() });
    let write = |field, to: [f32; 4]| (0..4).for_each(|i| unsafe { at(i, field).write_unaligned(to[i]) });
    let depth = range(read(8));
    let (field, edge, more) = if tall > 0.0 { (4, HALF.1, tall) } else { (0, HALF.0, margin) };
    // Only Game Settings is drawn at this depth. It's measured in 960 by 540.
    if depth == (0.5, 0.5) {
        let size = if tall > 0.0 { (MIDDLE, MIDDLE + 540.0) } else { (MIDDLE, MIDDLE + 960.0) };
        return write(field, widen_settings(read(field), range(read(field)), size, more * 540.0 / 384.0 + 1.0));
    }
    // Fades have no texture. Films are as big but have one, and would get distorted.
    let across = range(read(0).map(|x| x - MIDDLE));
    if buffer.stride == 20 && depth.0 == depth.1 && whole(across, HALF.0) && across.1 - across.0 < 2.0 * HALF.0 + 40.0 {
        write(field, stretch(read(field).map(|v| v - MIDDLE), true, edge, more).map(|v| v + MIDDLE));
    }
}

/// Where the middle of the screen is for everything drawn from memory.
const MIDDLE: f32 = 2048.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// What `stretch` and `title_part` do to something from one side to the other.
    fn quad(left: f32, right: f32) -> [f32; 4] {
        [left, right, left, right]
    }

    #[test]
    fn stretches_backgrounds() {
        let wide = |left, right, flat| stretch(quad(left, right), flat, HALF.0, 117.0);
        let edge = HALF.0 + 118.0;
        // The title's background, half of a menu's panel, and a picture that fills the screen.
        assert_eq!(wide(-344.5, 344.5, true), quad(-edge, edge));
        assert_eq!(wide(-200.5, 354.5, true), quad(-200.5, edge));
        assert_eq!(wide(-344.5, 344.5, false), quad(-edge, edge));
        // A light that sweeps across Load, a picture at the edge, a panel in the middle, and one still sliding in.
        for (left, right, flat) in [(-367.5, -335.5, true), (258.5, 352.5, false), (-121.0, 200.0, true), (-900.0, -400.0, true)] {
            assert_eq!(wide(left, right, flat), quad(left, right));
        }
        // The game doesn't always place things again before it draws them.
        assert_eq!(stretch(wide(-200.5, 354.5, true), true, HALF.0, 117.0), quad(-200.5, edge));
    }

    #[test]
    fn spreads_the_title() {
        // The logo, the artwork and the line under an entry.
        assert_eq!([(-323.5, -24.5), (52.5, 342.5), (-301.5, 299.5)].map(title_side), [-1.0, 1.0, 0.0]);
        let line = title_part(quad(-301.5, 44.5), (-301.5, 299.5), 0, 117.0);
        assert_eq!(line, quad(-418.5, 44.5));
        assert_eq!(title_part(line, (-418.5, 299.5), 0, 117.0), line);
        // On a taller screen the artwork stays on the bottom, and only moves once.
        let art = title_part(quad(-191.5, 192.5), (-191.5, 192.5), 1, 21.0);
        assert_eq!(art, quad(-170.5, 213.5));
        assert_eq!(title_part(art, (-170.5, 213.5), 1, 21.0), art);
    }

    #[test]
    fn moves_the_hud_to_the_edges() {
        frame(117);
        let out = [85.0, -85.0, 0.0].map(side);
        assert_eq!(out, [202.0, -202.0, 0.0]);
        assert_eq!(out.map(side), out);
        CENTERED.store(true, Relaxed);
        assert_eq!(out.map(side), [85.0, -85.0, 0.0]);
        CENTERED.store(false, Relaxed);
        frame(0);
        assert_eq!(out.map(side), [85.0, -85.0, 0.0]);
    }
}

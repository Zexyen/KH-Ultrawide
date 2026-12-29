//! Kingdom Hearts Final Mix. One function in it says how far the screen reaches past the 4:3 layout and the HUD and
//! menus follow that, so most of the work is giving it the right answer.
use crate::{Buffer, Hook, MARGIN, TALL, picture, widen_settings};
use std::arch::naked_asm;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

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

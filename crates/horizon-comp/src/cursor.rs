//! The mouse pointer: a built-in arrow, or the image the program under the
//! pointer asks for (a text cursor, a hand over a link).

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::utils::Transform;

/// The arrow, drawn as a mask: `X` is the dark outline, `.` the white fill.
const ARROW: [&str; 19] = [
    "X           ",
    "XX          ",
    "X.X         ",
    "X..X        ",
    "X...X       ",
    "X....X      ",
    "X.....X     ",
    "X......X    ",
    "X.......X   ",
    "X........X  ",
    "X.........X ",
    "X......XXXXX",
    "X...X..X    ",
    "X..XX..X    ",
    "X.X  X..X   ",
    "XX   X..X   ",
    "X     X..X  ",
    "      X..X  ",
    "       XX   ",
];

/// The arrow as RGBA pixels, twice the mask's size so it is easy to see.
pub fn arrow_pixels() -> (Vec<u8>, i32, i32) {
    const SCALE: usize = 2;
    let width = ARROW[0].len() * SCALE;
    let height = ARROW.len() * SCALE;
    let mut pixels = vec![0u8; width * height * 4];
    for (y, row) in ARROW.iter().enumerate() {
        for (x, cell) in row.bytes().enumerate() {
            let rgba = match cell {
                b'X' => [0x14, 0x17, 0x1F, 0xFF],
                b'.' => [0xFF, 0xFF, 0xFF, 0xFF],
                _ => continue,
            };
            for dy in 0..SCALE {
                for dx in 0..SCALE {
                    let i = ((y * SCALE + dy) * width + x * SCALE + dx) * 4;
                    pixels[i..i + 4].copy_from_slice(&rgba);
                }
            }
        }
    }
    (pixels, width as i32, height as i32)
}

pub fn arrow() -> MemoryRenderBuffer {
    let (pixels, width, height) = arrow_pixels();
    // Abgr8888 is R, G, B, A in memory order.
    MemoryRenderBuffer::from_slice(
        &pixels,
        Fourcc::Abgr8888,
        (width, height),
        1,
        Transform::Normal,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_mask_is_rectangular_and_has_its_tip_at_the_top_left() {
        assert!(ARROW.iter().all(|row| row.len() == ARROW[0].len()));
        let (pixels, width, height) = arrow_pixels();
        assert_eq!(pixels.len(), (width * height * 4) as usize);
        // The tip (the hotspot) is the first pixel: opaque.
        assert_eq!(pixels[3], 0xFF);
        // The top-right corner is see-through.
        assert_eq!(pixels[(width as usize - 1) * 4 + 3], 0);
    }
}

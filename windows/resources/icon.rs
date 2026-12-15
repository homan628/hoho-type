//! One TSF icon group at index 0. Draw the same blue tile as the welcome
//! screen with a geometric 中, so cross-builds need neither fonts nor images.

const SIZES: &[u16] = &[16, 20, 24, 32, 40, 48, 64];
const BLUE: [u8; 3] = [0x19, 0x6d, 0xb6];

fn pixel(x: u16, y: u16, size: u16) -> [u8; 4] {
    // Four samples along each axis for smooth corners and small strokes.
    let mut tile = 0u16;
    let mut ink = 0u16;
    for i in 0..4 {
        for j in 0..4 {
            let coordinate = |p: u16| ((p as f32 + 0.5) * 4.0 / size as f32 - 8.0).abs();
            let x = coordinate(x * 4 + i);
            let y = coordinate(y * 4 + j);
            let dx = (x - 4.5).max(0.0);
            let dy = (y - 4.5).max(0.0);
            if dx * dx + dy * dy <= 3.5 * 3.5 {
                tile += 1;
                if (x < 0.875 && y < 6.0) || (x < 5.25 && y < 3.5 && (x >= 3.5 || y >= 1.875)) {
                    ink += 1;
                }
            }
        }
    }
    if tile == 0 {
        return [0; 4];
    }
    let [r, g, b] = BLUE.map(|c| ((c as u16 * (tile - ink) + 255 * ink) / tile) as u8);
    [b, g, r, ((tile * 255 + 8) / 16) as u8]
}

/// A multi-size ICO using bottom-up BGRA DIBs and DWORD-aligned AND masks.
pub(super) fn draw() -> Vec<u8> {
    let mut icon = vec![0, 0, 1, 0, SIZES.len() as u8, 0];
    icon.resize(6 + 16 * SIZES.len(), 0);
    for (index, &size) in SIZES.iter().enumerate() {
        let offset = icon.len();
        let n = size as u32;
        let mask_stride = n.div_ceil(32) * 4;
        let bytes = 4 * n * n + mask_stride * n;
        let at = 6 + index * 16;
        icon[at..at + 8].copy_from_slice(&[size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        icon[at + 8..at + 12].copy_from_slice(&(40 + bytes).to_le_bytes());
        icon[at + 12..at + 16].copy_from_slice(&(offset as u32).to_le_bytes());
        // BITMAPINFOHEADER, height includes the monochrome mask.
        for value in [40, n, n * 2, (32 << 16) | 1, 0, 4 * n * n, 0, 0, 0, 0] {
            icon.extend(value.to_le_bytes());
        }
        let mut mask = vec![0u8; (mask_stride * n) as usize];
        for y in 0..size {
            for x in 0..size {
                let color = pixel(x, size - 1 - y, size);
                icon.extend(color);
                if color[3] == 0 {
                    mask[(y as u32 * mask_stride) as usize + x as usize / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        icon.extend(mask);
    }
    icon
}

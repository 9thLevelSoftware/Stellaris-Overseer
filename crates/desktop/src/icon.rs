//! The program's icon, drawn here in any size: a star on the State Wire's red.

const RED: [f32; 3] = [158.0, 22.0, 22.0];
const PAPER: [f32; 3] = [239.0, 230.0, 214.0];
/// Samples per pixel and direction, for smooth edges.
const FINE: usize = 6;

/// A four-pointed star around the middle; coordinates from -1 to 1.
fn in_star(x: f32, y: f32, size: f32) -> bool {
    ((x.abs() / size).powf(0.62) + (y.abs() / size).powf(0.62)) <= 1.0
}

/// A square with slightly rounded corners.
fn in_tile(x: f32, y: f32) -> bool {
    const HALF: f32 = 0.96;
    const ROUND: f32 = 0.24;
    let (dx, dy) = (x.abs() - (HALF - ROUND), y.abs() - (HALF - ROUND));
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) <= ROUND
}

/// How much of a pixel is inside `shape`, from 0 to 1.
fn cover(size: usize, px: usize, py: usize, shape: impl Fn(f32, f32) -> bool) -> f32 {
    let at =
        |p: usize, s: usize| (p as f32 + (s as f32 + 0.5) / FINE as f32) / size as f32 * 2.0 - 1.0;
    let hits = (0..FINE * FINE)
        .filter(|i| shape(at(px, i % FINE), at(py, i / FINE)))
        .count();
    hits as f32 / (FINE * FINE) as f32
}

/// The colour icon as RGBA, row by row from the top.
pub fn rgba(size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let tile = cover(size, x, y, in_tile);
            let star = cover(size, x, y, |a, b| in_star(a, b, 0.86));
            for (red, paper) in RED.iter().zip(PAPER) {
                out.push((red + (paper - red) * star).round() as u8);
            }
            out.push((tile * 255.0).round() as u8);
        }
    }
    out
}

/// Only the shape, black on nothing: macOS colours menu bar icons itself.
pub fn template(size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let ink = cover(size, x, y, |a, b| in_tile(a, b) && !in_star(a, b, 0.86));
            out.extend([0, 0, 0, (ink * 255.0).round() as u8]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_every_size() {
        for size in [16, 20, 24, 32, 48, 64] {
            let i = rgba(size);
            assert_eq!(i.len(), size * size * 4);
            let at = |x: usize, y: usize| &i[(y * size + x) * 4..][..4];
            assert!(at(0, 0)[3] < 160, "the corner is rounded: {}", at(0, 0)[3]);
            assert_eq!(at(size / 2, size / 2), [239, 230, 214, 255], "the star");
            assert_eq!(at(size / 5, size / 5), [158, 22, 22, 255], "the tile");
            assert_eq!(template(size).len(), i.len());
        }
    }
}

//! Who is in a box, from the ones already named: facesig.py. The box shrinks to 8 x 8, the
//! brightness is divided out, and the nearest stored fingerprint gives the name.

use image::RgbImage;
use std::collections::HashMap;

const GRID: usize = 8;
const SCALE: f64 = 64.0;
/// The runner-up has to be this much further away before a name is offered as THE one.
const MARGIN: f64 = 1.20;

pub fn signature(img: &RgbImage, [x, y, w, h]: [f64; 4]) -> Option<Vec<u8>> {
    let (iw, ih) = (img.width() as i64, img.height() as i64);
    let (x0, y0) = ((x * iw as f64) as i64, (y * ih as f64) as i64);
    let (x1, y1) = (x0 + ((w * iw as f64) as i64).max(4), y0 + ((h * ih as f64) as i64).max(4));
    let (x0, y0, x1, y1) = (x0.max(0), y0.max(0), x1.min(iw), y1.min(ih));
    if x1 - x0 < 4 || y1 - y0 < 4 {
        return None;
    }
    // the mean colour of each cell, pixels on a border shared between the two sides
    let share = |from: i64, to: i64, cell: usize| {
        let step = (to - from) as f64 / GRID as f64;
        let (a, b) = (from as f64 + step * cell as f64, from as f64 + step * (cell + 1) as f64);
        (a.floor() as i64..(b.ceil() as i64).min(to)).map(move |p| (p as u32, (b.min((p + 1) as f64) - a.max(p as f64)).max(0.0)))
    };
    let mut raw = [0.0f64; GRID * GRID * 3];
    for row in 0..GRID {
        for col in 0..GRID {
            let (mut sum, mut weight) = ([0.0; 3], 0.0);
            for (py, wy) in share(y0, y1, row) {
                for (px, wx) in share(x0, x1, col) {
                    let c = img.get_pixel(px, py).0;
                    for k in 0..3 {
                        sum[k] += f64::from(c[k]) * wx * wy;
                    }
                    weight += wx * wy;
                }
            }
            for k in 0..3 {
                raw[(row * GRID + col) * 3 + k] = (sum[k] / weight).floor();
            }
        }
    }
    let mean = raw.iter().sum::<f64>() / raw.len() as f64;
    // a box of pure black says nothing
    (mean >= 1.0).then(|| raw.iter().map(|v| (v / mean * SCALE).min(255.0) as u8).collect())
}

pub fn distance(a: &[u8], b: &[u8]) -> u32 {
    a.iter().zip(b).map(|(p, q)| u32::from(p.abs_diff(*q))).sum()
}

/// The likeliest of `known`, and whether it is clear enough to offer first.
pub fn suggest<'a>(sig: &[u8], known: impl Iterator<Item = (&'a str, &'a Vec<Vec<u8>>)>) -> Option<(&'a str, bool)> {
    let mut best: HashMap<&str, u32> = HashMap::new();
    for (name, sigs) in known {
        for s in sigs.iter().filter(|s| s.len() == sig.len()) {
            let d = distance(sig, s);
            best.entry(name).and_modify(|b| *b = d.min(*b)).or_insert(d);
        }
    }
    let mut order: Vec<_> = best.into_iter().collect();
    order.sort_by_key(|&(n, d)| (d, n));
    let (name, d) = *order.first()?;
    let sure = match order.get(1) {
        None => true,
        Some(&(_, r)) if d == 0 => r > 0,
        Some(&(_, r)) => f64::from(r) / f64::from(d) >= MARGIN,
    };
    Some((name, sure))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_colours_in_another_light_are_the_same_person() {
        let paint = |a: [u8; 3], b: [u8; 3]| RgbImage::from_fn(200, 100, |x, _| image::Rgb(if x < 100 { a } else { b }));
        let all = [0.0, 0.0, 1.0, 1.0];
        let fox = signature(&paint([200, 100, 0], [0, 0, 200]), all).unwrap();
        let cat = signature(&paint([20, 20, 20], [30, 200, 30]), all).unwrap();
        let dim_fox = signature(&paint([100, 50, 0], [0, 0, 100]), all).unwrap();
        assert_eq!(fox.len(), 192);
        let known: HashMap<String, Vec<Vec<u8>>> = [("Fox".into(), vec![fox]), ("Cat".into(), vec![cat])].into();
        assert_eq!(suggest(&dim_fox, known.iter().map(|(n, s)| (n.as_str(), s))), Some(("Fox", true)));
        assert!(signature(&paint([0; 3], [0; 3]), all).is_none());
        assert!(signature(&paint([9; 3], [9; 3]), [0.99, 0.99, 0.0, 0.0]).is_none());
    }
}

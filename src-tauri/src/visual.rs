// Last resort for custom-drawn controls without accessibility metadata.
// The input is a local, in-memory sample, never an image to send as-is.
#[cfg(target_os = "linux")]
use gdk_pixbuf::Pixbuf;

type Bounds = (i32, i32, i32, i32);

/// Expects up to 560 × 280 logical pixels around the click. The input and
/// output coordinates are both physical pixels relative to the sample.
#[cfg(target_os = "linux")]
pub fn detect(pix: &Pixbuf, x: i32, y: i32) -> Option<Bounds> {
    detect_bytes(
        &pix.read_pixel_bytes(),
        (pix.width(), pix.height()),
        pix.n_channels() as usize,
        pix.rowstride() as usize,
        x,
        y,
    )
}
pub fn detect_bytes(
    bytes: &[u8],
    (w, h): (i32, i32),
    step: usize,
    stride: usize,
    x: i32,
    y: i32,
) -> Option<Bounds> {
    if !(0..w).contains(&x) || !(0..h).contains(&y) {
        return None;
    }
    // Small tiles join nearby letters but keep separate rows apart. Leave a
    // blank cell around the grid so edge traversal never wraps across rows.
    let scale = ((w.max(h * 2) + 280) / 560).max(1);
    let (tw, th) = (4 * scale, 2 * scale);
    let cols = ((w - 1) / tw + 3) as usize;
    let rows = ((h - 1) / th + 3) as usize;
    let mut ink = vec![false; cols * rows];
    for j in 1..h {
        let row = (1 + j / th) as usize * cols;
        for i in 1..w {
            let n = j as usize * stride + i as usize * step;
            if (n..n + 3).any(|k| {
                bytes[k].abs_diff(bytes[k - step]) >= 18
                    || bytes[k].abs_diff(bytes[k - stride]) >= 18
            }) {
                ink[row + (1 + i / tw) as usize] = true;
            }
        }
    }

    let mut best = None;
    let mut group = Vec::new();
    for seed in 0..ink.len() {
        if !ink[seed] {
            continue;
        }
        group.clear();
        group.push(seed);
        ink[seed] = false;
        let (mut l, mut r, mut t, mut b) = (w, 0, h, 0);
        let mut index = 0;
        while index < group.len() {
            let n = group[index];
            index += 1;
            let (i, j) = ((n % cols) as i32 - 1, (n / cols) as i32 - 1);
            l = l.min(i);
            r = r.max(i);
            t = t.min(j);
            b = b.max(j);
            for row in [n - cols, n, n + cols] {
                for k in [row - 1, row, row + 1] {
                    if ink[k] {
                        ink[k] = false;
                        group.push(k);
                    }
                }
            }
        }

        let (left, top) = (l * tw, t * th);
        let (width, height) = ((r - l + 1) * tw, (b - t + 1) * th);
        // Ignore clipped contours, dividers, bulky containers and regions
        // that would include text from elsewhere on the desktop.
        if left < 1
            || top < 1
            || left + width >= w
            || top + height >= h
            || !(left..left + width).contains(&x)
            || !(top..top + height).contains(&y)
            || width < 8 * scale
            || height < 8 * scale
            || width > 360 * scale
            || height > 84 * scale
            || width > 14 * height
            || height > 4 * width
            // Dense texture is more likely to be a photo than a control.
            || (width > 48 * scale && height > 32 * scale
                && group.len() * 10 > ((r - l + 1) * (b - t + 1)) as usize * 9)
        {
            continue;
        }
        let mut sides = [0; 4];
        let mut near = false;
        for &n in &group {
            let (i, j) = ((n % cols) as i32 - 1, (n / cols) as i32 - 1);
            for (count, edge) in sides.iter_mut().zip([i == l, i == r, j == t, j == b]) {
                *count += i32::from(edge);
            }
            near |= (i - x / tw).abs() <= 1 && (j - y / th).abs() <= 2;
        }
        // Prefer a button outline around the clicked glyph. Without a
        // supporting contour accept only compact marks near the click.
        let button = height >= 18 * scale
            && width >= 20 * scale
            && sides[0].min(sides[1]) * 3 > b - t
            && sides[2].min(sides[3]) * 3 > r - l;
        if !button && (!near || height > 50 * scale || group.len() < 5) {
            continue;
        }
        let rect = (left - 1, top - 1, width + 2, height + 2);
        let rank = (!button, width * height);
        if best.is_none_or(|(score, _)| rank < score) {
            best = Some((rank, rect));
        }
    }
    best.map(|(_, rect)| rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detect(bytes: &[u8], x: i32, y: i32) -> Option<Bounds> {
        detect_bytes(bytes, (160, 100), 3, 484, x, y)
    }
    fn sample(rects: &[Bounds]) -> Vec<u8> {
        // Padded RGB rows exercise nontrivial rowstrides.
        let mut data = vec![255; 484 * 100];
        for &(x, y, w, h) in rects {
            for j in y..y + h {
                let a = (j * 484 + x * 3) as usize;
                data[a..a + (w * 3) as usize].fill(20);
            }
        }
        data
    }

    #[test]
    fn button_includes_its_label_but_not_a_neighbor() {
        let p = sample(&[
            (12, 18, 72, 1),
            (12, 47, 72, 1),
            (12, 18, 1, 30),
            (83, 18, 1, 30),
            (40, 27, 7, 12),
            (50, 27, 7, 12),
            (102, 18, 40, 30),
        ]);
        let (x, y, w, h) = detect(&p, 42, 33).unwrap();
        assert!((8..=12).contains(&x) && (15..=18).contains(&y));
        assert!((84..=90).contains(&(x + w)) && (48..=52).contains(&(y + h)));
        assert!(detect(&p, 111, 27).unwrap().0 >= 98);
    }

    #[test]
    fn nearby_glyphs_form_one_label() {
        let p = sample(&[
            (44, 30, 6, 12),
            (53, 30, 6, 12),
            (62, 30, 6, 12),
            (92, 30, 7, 12),
        ]);
        let (x, _, w, _) = detect(&p, 54, 36).unwrap();
        assert!(x <= 44 && (68..80).contains(&(x + w)));
    }

    #[test]
    fn never_guesses_on_blank_clipped_or_unrelated_surfaces() {
        assert_eq!(detect(&sample(&[]), 60, 40), None);
        let p = sample(&[(0, 20, 70, 25), (95, 40, 20, 20), (1, 70, 157, 1)]);
        for (x, y) in [(20, 30), (80, 50), (80, 70), (-1, 0)] {
            assert_eq!(detect(&p, x, y), None);
        }
    }
}

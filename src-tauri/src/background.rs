use std::collections::VecDeque;

use image::RgbaImage;

/// Clear pixels connected to the perimeter that match its dominant colour.
pub(crate) fn remove(image: &RgbaImage, tolerance: u8) -> Option<RgbaImage> {
    let (width, height) = image.dimensions();
    let (width, height) = (width as usize, height as usize);
    if width < 2 || height < 2 {
        return None;
    }
    // Follow the visible silhouette through transparent margins and rounded corners.
    let pixels = image.as_raw();
    let visible = |i: &usize| pixels[*i * 4 + 3] > 0;
    let mut perimeter = Vec::with_capacity(2 * (width + height));
    for row in 0..height {
        let scan = row * width..(row + 1) * width;
        perimeter.extend(scan.clone().find(visible));
        perimeter.extend(scan.rev().find(visible));
    }
    for col in 0..width {
        let scan = (col..width * height).step_by(width);
        perimeter.extend(scan.clone().find(visible));
        perimeter.extend(scan.rev().find(visible));
    }
    perimeter.sort_unstable();
    perimeter.dedup();
    let edge_count = perimeter.len();
    if edge_count == 0 {
        return None;
    }
    let samples = &perimeter;

    let color = [0, 1, 2].map(|channel| {
        let mut values: Vec<_> = samples.iter().map(|&i| pixels[i * 4 + channel]).collect();
        let middle = values.len() / 2;
        *values.select_nth_unstable(middle).1
    });
    // Fit a smooth backdrop only when the perimeter agrees with the corner model.
    let corners = [0, width - 1, (height - 1) * width, width * height - 1];
    let gradient = |i: usize| -> [u8; 3] {
        let x = (i % width) as f32 / (width - 1) as f32;
        let y = (i / width) as f32 / (height - 1) as f32;
        [0, 1, 2].map(|c| {
            let [tl, tr, bl, br] = corners.map(|k| pixels[4 * k + c] as f32);
            let top = tl + x * (tr - tl);
            let bottom = bl + x * (br - bl);
            (top + y * (bottom - top)).round() as u8
        })
    };
    let near = |i: usize, expected: [u8; 3], limit: u8| {
        (0..3).all(|c| pixels[i * 4 + c].abs_diff(expected[c]) <= limit)
    };
    let solid_support = samples
        .iter()
        .filter(|&&i| near(i, color, tolerance))
        .count();
    let use_gradient = corners.iter().all(|&i| pixels[4 * i + 3] >= 250)
        && solid_support < samples.len()
        && samples
            .iter()
            .filter(|&&i| near(i, gradient(i), tolerance.min(10)))
            .count()
            >= (edge_count * 9).div_ceil(10);
    if !use_gradient && solid_support * 2 <= edge_count {
        return None;
    }
    let matches = |i: usize| {
        let expected = if use_gradient { gradient(i) } else { color };
        pixels[4 * i + 3] > 0 && near(i, expected, tolerance)
    };

    let mut removed = vec![false; width * height];
    let mut pending = VecDeque::new();
    let mut visit = |i: usize, pending: &mut VecDeque<usize>| {
        if !removed[i] && matches(i) {
            removed[i] = true;
            pending.push_back(i);
        }
    };
    for i in perimeter {
        visit(i, &mut pending);
    }
    while let Some(i) = pending.pop_front() {
        let x = i % width;
        if x > 0 {
            visit(i - 1, &mut pending);
        }
        if x + 1 < width {
            visit(i + 1, &mut pending);
        }
        if i >= width {
            visit(i - width, &mut pending);
        }
        if i + width < width * height {
            visit(i + width, &mut pending);
        }
    }

    // Preserve the source if the selection would erase all visible artwork.
    if !removed
        .iter()
        .enumerate()
        .any(|(i, &clear)| !clear && pixels[i * 4 + 3] > 0)
    {
        return None;
    }
    let mut output = image.clone();
    for (pixel, clear) in output.as_mut().chunks_exact_mut(4).zip(removed) {
        if clear {
            pixel.fill(0);
        }
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn clears_a_tile_inside_a_transparent_margin() {
        let source = RgbaImage::from_fn(64, 64, |x, y| {
            if !(4..60).contains(&x) || !(4..60).contains(&y) {
                Rgba([0, 0, 0, 0])
            } else if (12..52).contains(&x) && (x == y || x + y == 63) {
                Rgba([180, 180, 180, 255])
            } else {
                Rgba([0, 0, 0, 255])
            }
        });
        let result = remove(&source, 89).unwrap();
        assert_eq!(result.get_pixel(10, 32)[3], 0);
        assert_eq!(result.get_pixel(32, 32), source.get_pixel(32, 32));
    }

    #[test]
    fn removes_a_gradient_and_preserves_enclosed_matching_pixels() {
        let source = RgbaImage::from_fn(101, 25, |x, y| {
            if (30..70).contains(&x) && (6..18).contains(&y) && x != 50 {
                Rgba([0, 0, 180, 255])
            } else if x == 50 && (y == 6 || y == 17) {
                Rgba([0, 0, 180, 255])
            } else {
                Rgba([50 + x as u8, 200, 180, 255])
            }
        });
        let result = remove(&source, 2).unwrap();
        assert_eq!(result.get_pixel(80, 12)[3], 0);
        assert_eq!(result.get_pixel(40, 12), source.get_pixel(40, 12));
        assert_eq!(result.get_pixel(50, 12), source.get_pixel(50, 12));
    }
}

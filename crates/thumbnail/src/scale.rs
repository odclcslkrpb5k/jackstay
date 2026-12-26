//! A raster scaled down to a thumbnail's RGBA: each pixel the exact average of the area it covers,
//! colours weighted by their alpha, so what a transparent pixel hides never shows.
//!
//! In integers. No sum overflows: a pixel's is at most 255 × 255 times the raster's area, which
//! the decode limits hold to 2^28 at most.

use paranoid_pixels::Raster;

/// The part of a line of `from` pixels that one of `to` covers, in units of 1/`to` pixel: the
/// first pixel and its weight, how many whole ones follow (each weighing `to`), and the last's.
#[derive(Clone, Copy)]
struct Span {
    first: usize,
    first_weight: u64,
    whole: usize,
    last_weight: u64,
}

fn spans(from: u32, to: u16) -> Vec<Span> {
    let (from, to) = (u64::from(from), u64::from(to.max(1)));
    let at = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
    (0..to)
        .map(|i| {
            let start = i.saturating_mul(from);
            let end = start.saturating_add(from);
            let first = start.checked_div(to).unwrap_or(0);
            let first_end = first.saturating_add(1).saturating_mul(to);
            let first_weight = first_end.min(end).saturating_sub(start);
            let left = end.saturating_sub(first_end);
            Span {
                first: at(first),
                first_weight,
                whole: at(left.checked_div(to).unwrap_or(0)),
                last_weight: left.checked_rem(to).unwrap_or(0),
            }
        })
        .collect()
}

/// Sums of red, green and blue, each times alpha, and of alpha.
type Sum = [u64; 4];

fn add(sum: &mut Sum, more: Sum, weight: u64) {
    for (s, m) in sum.iter_mut().zip(more) {
        *s = s.saturating_add(m.saturating_mul(weight));
    }
}

fn weighted([r, g, b, a]: [u8; 4]) -> Sum {
    let a = u64::from(a);
    let by = |c: u8| u64::from(c).wrapping_mul(a);
    [by(r), by(g), by(b), a]
}

/// Adds a row to `sums`, one a column, weighing `weight`.
fn add_row<const N: usize>(
    row: &[u8],
    rgba: impl Fn(&[u8; N]) -> [u8; 4],
    columns: &[Span],
    unit: u64,
    weight: u64,
    sums: &mut [Sum],
) {
    let pixels = row.as_chunks::<N>().0;
    for (span, sum) in columns.iter().zip(sums) {
        let mut covered = pixels.get(span.first..).unwrap_or_default().iter();
        let mut here = [0; 4];
        if let Some(p) = covered.next() {
            add(&mut here, weighted(rgba(p)), span.first_weight);
        }
        let mut whole = [0u64; 4];
        for p in covered.by_ref().take(span.whole) {
            for (s, m) in whole.iter_mut().zip(weighted(rgba(p))) {
                *s = s.wrapping_add(m);
            }
        }
        add(&mut here, whole, unit);
        if span.last_weight > 0
            && let Some(p) = covered.next()
        {
            add(&mut here, weighted(rgba(p)), span.last_weight);
        }
        add(sum, here, weight);
    }
}

fn pixel([r, g, b, a]: Sum, area: u64) -> [u8; 4] {
    // To the nearest; a transparent pixel, all of whose sums are 0, is black.
    let part = |sum: u64, of: u64| {
        let half = of.checked_div(2).unwrap_or(0);
        u8::try_from(sum.saturating_add(half).checked_div(of).unwrap_or(0)).unwrap_or(u8::MAX)
    };
    [part(r, a), part(g, a), part(b, a), part(a, area)]
}

/// `raster` as `width` by `height` pixels of straight RGBA, neither side more than the raster's
/// own. `inks`: its four channels are a JPEG's CMYK, not RGBA.
pub(crate) fn shrink(raster: &Raster, inks: bool, width: u16, height: u16) -> Vec<u8> {
    let size = raster.size();
    let (columns, rows) = (spans(size.width(), width), spans(size.height(), height));
    let unit = u64::from(width);
    let mut out = Vec::new();
    for row in rows {
        let mut sums = vec![[0u64; 4]; columns.len()];
        let whole = u64::try_from(row.whole).unwrap_or(0);
        let last = usize::from(row.last_weight > 0);
        for i in 0..row.whole.saturating_add(1).saturating_add(last) {
            let weight = match u64::try_from(i).unwrap_or(u64::MAX) {
                0 => row.first_weight,
                n if n <= whole => u64::from(height),
                _ => row.last_weight,
            };
            let y = u32::try_from(row.first.saturating_add(i)).unwrap_or(u32::MAX);
            let line = raster.row(y).unwrap_or_default();
            let (c, s) = (columns.as_slice(), sums.as_mut_slice());
            match (raster.channels().count(), inks) {
                (1, _) => add_row(line, |&[g]| [g, g, g, 255], c, unit, weight, s),
                (2, _) if raster.channels().alpha() => {
                    add_row(line, |&[g, a]| [g, g, g, a], c, unit, weight, s);
                }
                // A JPEG of two components, which mean nothing in particular: the first, as grey.
                (2, _) => add_row(line, |&[g, _]| [g, g, g, 255], c, unit, weight, s),
                (3, _) => add_row(line, |&[r, g, b]| [r, g, b, 255], c, unit, weight, s),
                (_, false) => add_row(line, |&p: &[u8; 4]| p, c, unit, weight, s),
                (_, true) => add_row(line, |&p| from_inks(p), c, unit, weight, s),
            }
        }
        let area = u64::from(size.width()).saturating_mul(u64::from(size.height()));
        out.extend(sums.into_iter().flat_map(|sum| pixel(sum, area)));
    }
    out
}

/// Cyan, magenta, yellow and black as Adobe's JPEGs store them, 255 for none, to an approximate colour.
fn from_inks([cyan, magenta, yellow, black]: [u8; 4]) -> [u8; 4] {
    let light = |ink: u8| {
        u8::try_from(u32::from(ink).wrapping_mul(u32::from(black)) / 255).unwrap_or(u8::MAX)
    };
    [light(cyan), light(magenta), light(yellow), 255]
}

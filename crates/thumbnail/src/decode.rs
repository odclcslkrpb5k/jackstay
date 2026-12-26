//! A clipboard image decoded by paranoid-codecs, whatever its format, within the helper's limits.

use paranoid_pixels::{Channels, Raster, Size};

use crate::{Error, MAX_DECODE_ALLOC, fit};

/// The work one decode may do, in the codecs' units of about a nanosecond: as much as
/// [`crate::MAX_CPU_SECONDS`] allows the whole helper, so most hostile images are an error, and the
/// few that reach that limit first a killed helper.
const MAX_WORK: u64 = 5_000_000_000;

/// How much larger than the thumbnail, a side, a JPEG is decoded. The codec's own scaling is cheap
/// but its pixels then fall across the thumbnail's; at 4 the result is nearer a full decode's than
/// `image`'s scaler was, at the cost of 1 (docs/family.md, slice 4).
const JPEG_DETAIL: u32 = 4;

pub(crate) struct Decoded {
    pub(crate) raster: Raster,
    /// The image's own size: a JPEG's raster is smaller.
    pub(crate) size: (u32, u32),
    /// Its four channels are cyan, magenta, yellow and black, as a JPEG stores them: 255 for none.
    pub(crate) inks: bool,
    /// Nothing was missing or damaged.
    pub(crate) complete: bool,
}

impl Decoded {
    fn new(raster: Raster, complete: bool) -> Self {
        let size = (raster.size().width(), raster.size().height());
        Self { raster, size, inks: false, complete }
    }
}

/// Decodes `bytes`, in the format its first bytes say.
pub(crate) fn decode(bytes: &[u8]) -> Result<Decoded, Error> {
    let decoded = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(bytes)
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        jpeg(bytes)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        gif(bytes)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        webp(bytes)
    } else if bytes.starts_with(b"BM") {
        bmp(bytes)
    } else {
        return Err(Error::NotAnImage);
    };
    decoded.ok_or(Error::Undecodable)
}

/// The pixels an image of `channels` bytes a pixel may have: [`MAX_DECODE_ALLOC`] of them.
fn max_pixels(channels: usize) -> u64 {
    let channels = u64::try_from(channels).unwrap_or(u64::MAX);
    MAX_DECODE_ALLOC.checked_div(channels).unwrap_or(0)
}

/// RGB, or RGBA.
fn colour(alpha: bool) -> usize {
    if alpha { 4 } else { 3 }
}

/// An animated PNG's default image.
fn png(bytes: &[u8]) -> Option<Decoded> {
    use paranoid_png::{Limits, decode, probe};
    let limits = |channels| Limits {
        max_side: u32::MAX,
        max_pixels: max_pixels(channels),
        max_work: MAX_WORK,
    };
    let info = probe(bytes, limits(1)).ok()?;
    let image = decode(bytes, limits(info.channels().count())).ok()?;
    Some(Decoded::new(image.raster, image.complete))
}

/// An animated WebP's first frame, on its canvas: RGBA, whatever the file says of alpha.
fn webp(bytes: &[u8]) -> Option<Decoded> {
    use paranoid_webp::{Limits, decode, probe};
    let limits = |channels| Limits {
        max_side: u32::MAX,
        max_pixels: max_pixels(channels),
        max_work: MAX_WORK,
    };
    let info = probe(bytes, limits(3)).ok()?;
    let channels = colour(info.alpha || info.animation.is_some());
    let image = decode(bytes, limits(channels)).ok()?;
    Some(Decoded::new(image.raster, image.complete))
}

fn bmp(bytes: &[u8]) -> Option<Decoded> {
    use paranoid_bmp::{Limits, decode, probe};
    let limits = |channels| Limits {
        max_side: u32::MAX,
        max_pixels: max_pixels(channels),
        max_work: MAX_WORK,
    };
    let info = probe(bytes, limits(3)).ok()?;
    let image = decode(bytes, limits(colour(info.alpha))).ok()?;
    Some(Decoded::new(image.raster, image.complete))
}

fn jpeg(bytes: &[u8]) -> Option<Decoded> {
    use paranoid_jpeg::{ColorSpace, Limits, Scale, Transform, decode, probe};
    let limits = |channels| Limits {
        max_side: u32::MAX,
        max_pixels: max_pixels(channels),
        max_work: MAX_WORK,
    };
    let info = probe(bytes, limits(1)).ok()?;
    let size = (info.width, info.height);
    let (width, height) = fit(size.0, size.1);
    let detail = |side: u16| u32::from(side).saturating_mul(JPEG_DETAIL);
    let scale = Scale::covering(size, detail(width), detail(height));
    let limits = limits(info.components.len());
    let image = decode(bytes, scale, Transform::Auto, false, limits).ok()?;
    let inks = matches!(image.color_space, ColorSpace::Cmyk | ColorSpace::Ycck);
    Some(Decoded { raster: image.raster, size, inks, complete: image.complete })
}

/// A GIF's first frame, where it lies on the screen the file declares, transparent around it. A
/// frame that reaches past the screen makes it larger, as browsers and Cartouche do.
fn gif(bytes: &[u8]) -> Option<Decoded> {
    use paranoid_gif::{Frames, Limits};
    let limits = Limits { max_side: u32::MAX, max_pixels: max_pixels(4), max_work: MAX_WORK };
    let mut frames = Frames::new(bytes, limits).ok()?;
    let screen = (frames.info().width, frames.info().height);
    let frame = frames.next_frame().ok()??;
    let rect = frame.rect;
    let reach = |screen: u16, start: u16, len: u16| {
        u32::from(screen).max(u32::from(start).saturating_add(u32::from(len)))
    };
    let size =
        Size::new(reach(screen.0, rect.left, rect.width), reach(screen.1, rect.top, rect.height))?;
    let image = frame.rgba().ok()?;
    if image.size() == size {
        return Some(Decoded::new(image, frame.complete()));
    }
    if u64::from(size.width()).saturating_mul(u64::from(size.height())) > limits.max_pixels {
        return None;
    }
    let line = usize::try_from(size.width()).ok()?.checked_mul(4)?;
    let mut canvas = vec![0; line.checked_mul(usize::try_from(size.height()).ok()?)?];
    let left = usize::from(rect.left).checked_mul(4)?;
    let len = usize::try_from(image.size().width()).ok()?.checked_mul(4)?;
    let below = canvas.chunks_exact_mut(line).skip(usize::from(rect.top));
    for (to, from) in below.zip(image.samples().chunks_exact(len)) {
        to.get_mut(left..)?.get_mut(..len)?.copy_from_slice(from);
    }
    Some(Decoded::new(Raster::new(size, Channels::RGBA, canvas).ok()?, frame.complete()))
}

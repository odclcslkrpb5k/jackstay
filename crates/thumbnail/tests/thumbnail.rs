//! Thumbnails from every format decoded, and refusals of what is not one (docs/ui.md,
//! "Thumbnails"). The helper process and its confinement are tested through `jackstayd
//! --thumbnail` (crates/jackstayd/tests/thumbnail.rs).

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, LumaA, Rgba, RgbaImage};
use jackstay_proto::control::{MAX_THUMBNAIL_HEIGHT, MAX_THUMBNAIL_WIDTH, Thumbnail};
use jackstay_thumbnail::{Error, MAX_DECODE_ALLOC, fit, thumbnail};
use proptest::prelude::*;

#[track_caller]
fn ok<T, E: std::fmt::Debug>(r: Result<T, E>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("expected Ok, got Err({e:?})"),
    }
}

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

/// `width` by `height`, red on the left half and blue on the right.
fn halves(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgba8(RgbaImage::from_fn(width, height, |x, _| {
        Rgba(if x < width / 2 { RED } else { BLUE })
    }))
}

fn encoded(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let image = if format == ImageFormat::Jpeg {
        DynamicImage::ImageRgb8(image.to_rgb8())
    } else {
        image.clone()
    };
    let mut out = Cursor::new(Vec::new());
    ok(image.write_to(&mut out, format));
    out.into_inner()
}

fn pixel(t: &Thumbnail, x: u16, y: u16) -> [u8; 4] {
    let at = (usize::from(y) * usize::from(t.width()) + usize::from(x)) * 4;
    let p = &t.rgba()[at..at + 4];
    [p[0], p[1], p[2], p[3]]
}

fn near(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) <= 24)
}

#[test]
fn every_format_decoded_scales_down_to_fit() {
    for format in
        [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP, ImageFormat::Gif, ImageFormat::Bmp]
    {
        let t = ok(thumbnail(&encoded(&halves(300, 100), format)));
        assert_eq!((t.width(), t.height()), (128, 42), "{format:?}");
        assert_eq!((t.image_width(), t.image_height()), (300, 100), "{format:?}");
        assert!(near(pixel(&t, 10, 20), RED), "{format:?}: {:?}", pixel(&t, 10, 20));
        assert!(near(pixel(&t, 117, 20), BLUE), "{format:?}: {:?}", pixel(&t, 117, 20));
    }
}

#[test]
fn a_small_image_is_kept_as_it_is_with_its_alpha() {
    let image = DynamicImage::ImageRgba8(RgbaImage::from_fn(3, 2, |x, y| {
        Rgba([u8::try_from(x * 80).unwrap_or(0), u8::try_from(y * 100).unwrap_or(0), 7, 128])
    }));
    let t = ok(thumbnail(&encoded(&image, ImageFormat::Png)));
    assert_eq!((t.width(), t.height(), t.image_width(), t.image_height()), (3, 2, 3, 2));
    assert_eq!(t.rgba(), image.to_rgba8().as_raw().as_slice(), "straight alpha, unchanged");
}

#[test]
fn a_tall_or_wide_image_keeps_its_aspect_and_a_side_of_at_least_one() {
    let t = ok(thumbnail(&encoded(&halves(10, 1000), ImageFormat::Png)));
    assert_eq!((t.width(), t.height()), (1, 64));
    let t = ok(thumbnail(&encoded(&halves(4000, 3), ImageFormat::Png)));
    assert_eq!((t.width(), t.height()), (128, 1));
    let t = ok(thumbnail(&encoded(&halves(64, 64), ImageFormat::Png)));
    assert_eq!((t.width(), t.height()), (64, 64), "square: the height decides");
}

#[test]
fn each_error_says_what_is_wrong() {
    let said = [Error::NotAnImage, Error::Undecodable].map(|e| e.to_string());
    assert!(said.iter().all(|s| !s.is_empty()) && said[0] != said[1], "{said:?}");
}

#[test]
fn what_is_not_an_image_is_refused() {
    assert_eq!(thumbnail(b""), Err(Error::NotAnImage));
    assert_eq!(thumbnail(b"hello, world"), Err(Error::NotAnImage));
    // A format that exists but is not decoded here.
    assert_eq!(thumbnail(b"II*\0\x08\0\0\0"), Err(Error::NotAnImage), "TIFF");
    assert_eq!(thumbnail(b"RIFF\x24\0\0\0WAVEfmt "), Err(Error::NotAnImage), "WAV");
    assert_eq!(thumbnail(b"GIF89a\xff\xff"), Err(Error::Undecodable));
}

/// Every pixel different from its neighbours, so a file of it is as long as its image.
fn busy(width: u32, height: u32) -> DynamicImage {
    let byte = |n: u32| u8::try_from(n % 251).unwrap_or(0);
    DynamicImage::ImageRgba8(RgbaImage::from_fn(width, height, |x, y| {
        Rgba([byte(x * x * 7 + y * 31), byte(x * 13 + y * y * 5), byte(x * y), 255])
    }))
}

#[test]
fn an_image_cut_short_shows_what_there_is() {
    for format in
        [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP, ImageFormat::Gif, ImageFormat::Bmp]
    {
        let image = busy(120, 60);
        let whole = encoded(&image, format);
        let full = ok(thumbnail(&whole));
        // A BMP's rows go from the bottom up: the rest of the formats keep the top.
        let kept = if format == ImageFormat::Bmp { 58 } else { 1 };
        let cut = ok(thumbnail(&whole[..whole.len() * 3 / 4]));
        assert_eq!((cut.image_width(), cut.image_height()), (120, 60), "{format:?}");
        for x in 0..120 {
            assert_eq!(pixel(&cut, x, kept), pixel(&full, x, kept), "{format:?} at {x}");
        }
        assert_ne!(cut, full, "{format:?}");
    }
}

#[test]
fn a_damaged_image_of_one_colour_is_refused_and_a_whole_one_is_not() {
    // Its header and no pixels.
    let png = encoded(&halves(300, 100), ImageFormat::Png);
    assert_eq!(thumbnail(&png[..45]), Err(Error::Undecodable));
    let plain = DynamicImage::ImageRgba8(RgbaImage::from_pixel(300, 100, Rgba(RED)));
    let t = ok(thumbnail(&encoded(&plain, ImageFormat::Png)));
    assert!(t.rgba().as_chunks::<4>().0.iter().all(|&p| p == RED));
}

#[test]
fn grey_and_deep_images_keep_their_colours() {
    let image = busy(50, 40);
    let grey = image.to_luma8();
    let faint = image::ImageBuffer::from_fn(50, 40, |x, y| {
        LumaA([grey.get_pixel(x, y).0[0], u8::try_from(x * 5).unwrap_or(0)])
    });
    for (image, most) in [
        (DynamicImage::ImageLuma8(grey), 0),
        (DynamicImage::ImageLumaA8(faint), 0),
        (DynamicImage::ImageRgb8(image.to_rgb8()), 0),
        (DynamicImage::ImageLuma16(image.to_luma16()), 1),
        (DynamicImage::ImageRgba16(image.to_rgba16()), 1),
    ] {
        let t = ok(thumbnail(&encoded(&image, ImageFormat::Png)));
        let want = image.to_rgba8();
        for (got, want) in t.rgba().as_chunks::<4>().0.iter().zip(want.pixels()) {
            // What a wholly transparent pixel hides is not kept.
            let want = if want.0[3] == 0 { [0; 4] } else { want.0 };
            assert!(
                got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= most),
                "{:?}: {got:?} for {want:?}",
                image.color()
            );
        }
    }
}

/// 16 by 8 CMYK, as Pillow writes it: the left half all cyan, the right all yellow and half black.
const CMYK: &str = "ffd8ffee000e41646f626500640000000000ffdb00430003020203020203030303040303040508\
    05050404050a070706080c0a0c0c0b0a0b0b0d0e12100d0e110e0b0b1016101113141515150c0f1718161418121415\
    14ffc000140800080010044311004d11005911004b1100ffc400160001010100000000000000000000000000090a00\
    ffc40014100100000000000000000000000000000000ffda000e0443004d0059004b00003f002a8a99532a6aa864ab\
    8a97ffd9";

#[test]
fn a_cmyk_jpeg_is_shown_in_its_colours() {
    let bytes: Vec<u8> = CMYK
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[a, b]| ok(u8::from_str_radix(&format!("{}{}", char::from(a), char::from(b)), 16)))
        .collect();
    let t = ok(thumbnail(&bytes));
    assert_eq!((t.width(), t.height()), (16, 8));
    let close = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) <= 3);
    assert!(close(pixel(&t, 2, 4), [0, 255, 255, 255]), "{:?}", pixel(&t, 2, 4));
    assert!(close(pixel(&t, 13, 4), [127, 127, 0, 255]), "{:?}", pixel(&t, 13, 4));
}

#[test]
fn a_large_jpeg_reports_its_own_size() {
    // Decoded at a fraction of it.
    let t = ok(thumbnail(&encoded(&halves(3000, 1500), ImageFormat::Jpeg)));
    assert_eq!((t.width(), t.height(), t.image_width(), t.image_height()), (128, 64, 3000, 1500));
    assert!(near(pixel(&t, 10, 20), RED) && near(pixel(&t, 117, 20), BLUE));
}

/// A GIF of a red frame, 10 by 6, at `at` on a screen of `screen`.
fn placed(at: (u16, u16), screen: (u16, u16)) -> Vec<u8> {
    let plain = DynamicImage::ImageRgba8(RgbaImage::from_pixel(10, 6, Rgba(RED)));
    let mut gif = encoded(&plain, ImageFormat::Gif);
    gif[6..8].copy_from_slice(&screen.0.to_le_bytes());
    gif[8..10].copy_from_slice(&screen.1.to_le_bytes());
    let frame = gif.windows(9).position(|w| w == [0x2c, 0, 0, 0, 0, 10, 0, 6, 0]);
    let Some(frame) = frame else { panic!("no frame") };
    gif[frame + 1..frame + 3].copy_from_slice(&at.0.to_le_bytes());
    gif[frame + 3..frame + 5].copy_from_slice(&at.1.to_le_bytes());
    gif
}

#[test]
fn a_gif_frame_lies_where_it_says_on_its_screen() {
    for (at, screen, size) in [
        ((3, 2), (20, 12), (20, 12)),
        ((0, 0), (20, 6), (20, 6)),
        // Past its screen, which grows.
        ((3, 2), (8, 5), (13, 8)),
        ((0, 0), (4, 4), (10, 6)),
    ] {
        let t = ok(thumbnail(&placed(at, screen)));
        assert_eq!((t.width(), t.height()), size, "{at:?} on {screen:?}");
        for y in 0..t.height() {
            for x in 0..t.width() {
                let inside = (at.0..at.0 + 10).contains(&x) && (at.1..at.1 + 6).contains(&y);
                let want = if inside { RED } else { [0; 4] };
                assert_eq!(pixel(&t, x, y), want, "{x}, {y}: {at:?} on {screen:?}");
            }
        }
    }
    // A screen past the limit: 60000 x 60000 at 4 bytes.
    assert_eq!(thumbnail(&placed((0, 0), (60_000, 60_000))), Err(Error::Undecodable));
}

/// A BMP header: `width` by `height` at 32 bits, `info_len` bytes of info header, the pixels at
/// `offset`, with `pixels` bytes of them.
fn bmp(
    width: i32,
    height: i32,
    info_len: u32,
    compression: u32,
    offset: u32,
    pixels: usize,
) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"BM");
    let file_len = u32::try_from(usize::try_from(offset).unwrap_or(0) + pixels).unwrap_or(u32::MAX);
    b.extend_from_slice(&file_len.to_le_bytes());
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(&offset.to_le_bytes());
    b.extend_from_slice(&info_len.to_le_bytes());
    b.extend_from_slice(&width.to_le_bytes());
    b.extend_from_slice(&height.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(&compression.to_le_bytes());
    b.extend_from_slice(&u32::try_from(pixels).unwrap_or(0).to_le_bytes());
    b.extend_from_slice(&[0; 16]);
    b.resize(usize::try_from(offset).unwrap_or(0), 0);
    b.extend(std::iter::repeat_n(0x80, pixels));
    b
}

#[test]
fn a_bomb_is_refused_before_it_is_allocated() {
    // 40000 x 40000 at 4 bytes: 6 GB, from a 54-byte file.
    let bomb = bmp(40_000, 40_000, 40, 0, 54, 0);
    let started = std::time::Instant::now();
    assert_eq!(thumbnail(&bomb), Err(Error::Undecodable));
    assert!(started.elapsed().as_secs() < 2, "refused from its header");
}

/// An animated WebP of `width` by `height` that says it has no alpha: `first` at (`x`, `y`), both
/// even, then a frame of blue.
fn animated_webp(width: u32, height: u32, first: &RgbaImage, x: u32, y: u32) -> Vec<u8> {
    fn chunk(name: [u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = name.to_vec();
        out.extend(ok(u32::try_from(body.len())).to_le_bytes());
        out.extend(body);
        out.resize(out.len().next_multiple_of(2), 0);
        out
    }
    let three = |n: u32| n.to_le_bytes().into_iter().take(3);
    let blue = RgbaImage::from_pixel(first.width(), first.height(), Rgba(BLUE));
    let mut body = b"WEBP".to_vec();
    let head: Vec<u8> =
        [2, 0, 0, 0].into_iter().chain(three(width - 1)).chain(three(height - 1)).collect();
    body.extend(chunk(*b"VP8X", &head));
    body.extend(chunk(*b"ANIM", &[0; 6]));
    for frame in [first, &blue] {
        let still = encoded(&DynamicImage::ImageRgba8(frame.clone()), ImageFormat::WebP);
        let mut anmf: Vec<u8> = [x / 2, y / 2, frame.width() - 1, frame.height() - 1, 100]
            .into_iter()
            .flat_map(three)
            .collect();
        anmf.push(0);
        anmf.extend(&still[12..]);
        body.extend(chunk(*b"ANMF", &anmf));
    }
    chunk(*b"RIFF", &body)
}

#[test]
fn an_animations_first_frame_is_shown_where_it_lies() {
    let red = RgbaImage::from_pixel(32, 32, Rgba(RED));
    let t = ok(thumbnail(&animated_webp(128, 64, &red, 64, 32)));
    assert_eq!((t.width(), t.height()), (128, 64));
    assert!(near(pixel(&t, 80, 48), RED), "{:?}", pixel(&t, 80, 48));
    for (x, y) in [(60, 48), (100, 48), (80, 28)] {
        assert_eq!(pixel(&t, x, y)[3], 0, "at {x}, {y}");
    }

    let mut gif = Vec::new();
    let mut encoder = image::codecs::gif::GifEncoder::new(&mut gif);
    let blue = RgbaImage::from_pixel(32, 32, Rgba(BLUE));
    ok(encoder.encode_frames([red, blue].map(image::Frame::new)));
    drop(encoder);
    assert!(near(pixel(&ok(thumbnail(&gif)), 16, 16), RED));
}

/// The most pixels of 4 bytes and of 3 that the limit on a decoded image allows.
const MOST: [(u64, u32); 2] = [(MAX_DECODE_ALLOC / 4, 8192), (MAX_DECODE_ALLOC / 3, 9000)];

#[test]
fn each_format_is_decoded_up_to_the_limit_and_not_past_it() {
    // Small files that claim to be large. Each would be shown in part, or whole, but for the limit.
    let [(_, side), (most_rgb, wide)] = MOST;
    let high = ok(u32::try_from(most_rgb / u64::from(wide)));
    let red = RgbaImage::from_pixel(64, 64, Rgba(RED));
    let webp = |height| animated_webp(side, height, &red, 0, 0);
    let mut files = vec![("animated WebP", webp(side), webp(side + 1), side)];

    let side16 = ok(u16::try_from(side));
    let gif = |height| placed((0, 0), (side16, height));
    files.push(("GIF", gif(side16), gif(side16 + 1), side));

    // The height a file states, at `at`, changed: what is missing below is not shown.
    let taller = |file: &[u8], at: usize, height: &[u8]| {
        let mut file = file.to_vec();
        file[at..at + height.len()].copy_from_slice(height);
        file
    };
    let png = encoded(&halves(side, 64), ImageFormat::Png);
    let png = |height: u32| taller(&png, 20, &height.to_be_bytes());
    files.push(("PNG", png(side), png(side + 1), side));
    let rgb = DynamicImage::ImageRgb8(halves(wide, 64).to_rgb8());
    let bmp = encoded(&rgb, ImageFormat::Bmp);
    let bmp = |height: u32| taller(&bmp, 22, &height.to_le_bytes());
    files.push(("BMP", bmp(high), bmp(high + 1), high));
    let jpeg = encoded(&rgb, ImageFormat::Jpeg);
    let sof = jpeg.windows(2).position(|w| w == [0xff, 0xc0]).unwrap_or_default();
    let jpeg = |height: u32| taller(&jpeg, sof + 5, &ok(u16::try_from(height)).to_be_bytes());
    files.push(("JPEG", jpeg(high), jpeg(high + 1), high));

    for (format, within, past, height) in files {
        match thumbnail(&within) {
            Ok(t) => assert_eq!(t.image_height(), height, "{format}"),
            Err(e) => panic!("{format} within the limit: {e:?}"),
        }
        assert_eq!(thumbnail(&past), Err(Error::Undecodable), "{format} past the limit");
    }
}

#[test]
fn a_jpeg_of_two_components_is_opaque_grey() {
    // A colour JPEG with its third component taken out of the frame's and the scan's headers.
    let mut jpeg = encoded(&halves(64, 64), ImageFormat::Jpeg);
    for (marker, count, entry) in [([0xff, 0xc0], 9, 3), ([0xff, 0xda], 4, 2)] {
        let at = jpeg.windows(2).position(|w| w == marker).unwrap_or_default();
        assert_eq!(jpeg[at + count], 3);
        jpeg[at + count] = 2;
        jpeg[at + 3] -= entry;
        let third = at + count + 1 + 2 * usize::from(entry);
        jpeg.drain(third..third + usize::from(entry));
    }
    let t = ok(thumbnail(&jpeg));
    for p in t.rgba().chunks(4) {
        assert!(p[0] == p[1] && p[1] == p[2] && p[3] == 255, "{p:?}");
    }
}

#[test]
fn synergys_malformed_bitmap_is_shown_in_whatever_colours_it_gives() {
    // As Synergy 1.14 makes it (dogfood, 2026-10-27): a 108-byte header with BI_BITFIELDS, but the
    // pixels at 54, so where its masks should be are pixels. paranoid-bmp reads them as masks;
    // `image` and glycin refuse it (docs/family.md, slice 4). Only Synergy makes it.
    let synergy = bmp(16, 16, 108, 3, 54, 16 * 16 * 4);
    let t = ok(thumbnail(&synergy));
    assert_eq!((t.width(), t.height()), (16, 16));
}

/// What [`thumbnail`] should make of `image`: each pixel the average of the source's, by the part
/// of each it covers, in units of a thumbnail pixel's fraction, and by its alpha.
fn averaged(image: &RgbaImage) -> Vec<u8> {
    let (width, height) = image.dimensions();
    let (nw, nh) = fit(width, height);
    let (nw, nh) = (u32::from(nw), u32::from(nh));
    // How much of source pixel `s` thumbnail pixel `t` covers, with `from` scaled to `to`.
    let part = |s: u32, t: u32, from: u32, to: u32| {
        u64::from(((s + 1) * to).min((t + 1) * from).saturating_sub((s * to).max(t * from)))
    };
    let covered = |t: u32, from: u32, to: u32| t * from / to..((t + 1) * from).div_ceil(to);
    let mut out = Vec::new();
    for ty in 0..nh {
        for tx in 0..nw {
            let mut sums = [0u64; 4];
            let rows = covered(ty, height, nh);
            for (x, y) in rows.flat_map(|y| covered(tx, width, nw).map(move |x| (x, y))) {
                let &Rgba([r, g, b, a]) = image.get_pixel(x, y);
                let weight = part(x, tx, width, nw) * part(y, ty, height, nh);
                for (sum, colour) in sums.iter_mut().zip([r, g, b]) {
                    *sum += u64::from(colour) * u64::from(a) * weight;
                }
                sums[3] += u64::from(a) * weight;
            }
            let nearest = |sum: u64, of: u64| (sum + of / 2).checked_div(of).unwrap_or(0);
            let alpha = nearest(sums[3], u64::from(width) * u64::from(height));
            for colour in &sums[..3] {
                out.push(ok(u8::try_from(nearest(*colour, sums[3]))));
            }
            out.push(ok(u8::try_from(alpha)));
        }
    }
    out
}

proptest! {
    #[test]
    fn a_thumbnail_is_the_average_of_what_each_pixel_covers(
        (width, height) in prop_oneof![(1u32..300, 1u32..12), (1u32..6, 1u32..200), (100u32..170, 50u32..80)],
        seed in any::<u32>(),
    ) {
        let mut state = seed | 1;
        let image = RgbaImage::from_fn(width, height, |_, _| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let [r, g, b, a] = state.to_le_bytes();
            // Many wholly transparent or opaque, as in real images.
            Rgba([r, g, b, match a { 0..60 => 0, 60..160 => 255, a => a }])
        });
        let t = ok(thumbnail(&encoded(&DynamicImage::ImageRgba8(image.clone()), ImageFormat::Png)));
        prop_assert_eq!(t.rgba().to_vec(), averaged(&image));
    }
}

proptest! {
    #[test]
    fn a_fit_is_within_the_limits_and_never_larger(w in 1u32.., h in 1u32..) {
        let (nw, nh) = fit(w, h);
        prop_assert!((1..=MAX_THUMBNAIL_WIDTH).contains(&nw));
        prop_assert!((1..=MAX_THUMBNAIL_HEIGHT).contains(&nh));
        prop_assert!(u32::from(nw) <= w && u32::from(nh) <= h);
        // One side reaches its limit or the image's own size.
        prop_assert!(nw == MAX_THUMBNAIL_WIDTH || nh == MAX_THUMBNAIL_HEIGHT || (u32::from(nw), u32::from(nh)) == (w, h));
    }

    #[test]
    fn any_bytes_after_a_real_header_do_not_panic(
        format in prop::sample::select(vec![ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP, ImageFormat::Gif, ImageFormat::Bmp]),
        flips in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8),
    ) {
        let mut bytes = encoded(&halves(20, 10), format);
        for (at, value) in flips {
            let i = at.index(bytes.len());
            bytes[i] = value;
        }
        if let Ok(t) = thumbnail(&bytes) {
            prop_assert!(t.width() <= MAX_THUMBNAIL_WIDTH && t.height() <= MAX_THUMBNAIL_HEIGHT);
        }
    }
}

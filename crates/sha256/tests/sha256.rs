//! Our SHA-256 against the standard's published vectors and against `sha2`.

use jackstay_sha256::Sha256;
use proptest::prelude::*;
use sha2::Digest as _;

fn hex(bytes: [u8; 32]) -> String {
    bytes.iter().fold(String::new(), |hex, b| hex + &format!("{b:02x}"))
}

fn theirs(bytes: &[u8]) -> [u8; 32] {
    sha2::Sha256::digest(bytes).into()
}

/// Bytes with no pattern a whole block or word long.
fn bytes(len: usize) -> Vec<u8> {
    (0u32..).map(|i| (i.wrapping_mul(2_654_435_761) >> 13).to_le_bytes()[0]).take(len).collect()
}

/// NIST's examples for FIPS 180-4, and the empty message.
#[test]
fn the_standards_vectors() {
    for (message, expected) in [
        ("", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
        (
            "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
        ),
        (
            "abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu",
            "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1",
        ),
    ] {
        assert_eq!(hex(Sha256::digest(message.as_bytes())), expected, "{message:?}");
    }
}

#[test]
fn a_million_letters_given_in_uneven_pieces() {
    let mut hash = Sha256::new();
    let mut left = 1_000_000;
    for piece in (1..=997).cycle() {
        let piece = piece.min(left);
        hash.update(&vec![b'a'; piece]);
        left -= piece;
        if left == 0 {
            break;
        }
    }
    assert_eq!(
        hex(hash.finish()),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

/// Every place the padding can fall, over more than four blocks.
#[test]
fn every_length_up_to_300() {
    let bytes = bytes(300);
    for len in 0..=bytes.len() {
        assert_eq!(Sha256::digest(&bytes[..len]), theirs(&bytes[..len]), "{len} bytes");
    }
}

/// Past 512 MiB the length in bits no longer fits in 32.
#[test]
fn a_message_of_more_than_2_to_the_32_bits() {
    let piece = bytes(1 << 20);
    let (mut ours, mut other) = (Sha256::new(), sha2::Sha256::new());
    for _ in 0..513 {
        ours.update(&piece);
        other.update(&piece);
    }
    let other: [u8; 32] = other.finalize().into();
    assert_eq!(ours.finish(), other);
}

#[test]
fn debug_output_holds_neither_contents_nor_state() {
    let mut hash = Sha256::default();
    hash.update(b"hunter2");
    assert_eq!(format!("{hash:?}"), "Sha256(7 bytes so far)");
}

proptest! {
    #[test]
    fn any_bytes_however_split_hash_as_sha2_does(
        pieces in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..200), 0..12)
    ) {
        let mut hash = Sha256::new();
        for piece in &pieces {
            hash.update(piece);
        }
        let whole = pieces.concat();
        prop_assert_eq!(hash.finish(), theirs(&whole));
        prop_assert_eq!(Sha256::digest(&whole), theirs(&whole));
    }
}

//! Compact text encoding of integer vectors and rounded copies.
//!
//! An encoded list of unsigned 32-bit integers is the standard base64, with
//! padding, of:
//!
//! 1. one byte with the width `w`, the number of bits in the largest integer
//!    (0 to 32);
//! 2. every integer in order as `w` bits, least significant bit first, filling
//!    each byte from its least significant bit. Unused bits of the last byte are
//!    zero.
//!
//! The list does not state its length, which the reader must know: for a
//! certificate it is the model dimension in the authenticated pack header. Each
//! list has one encoding, and the decoders refuse any other.
//!
//! A vector is encoded as `0, -1, 1, -2, 2, ...` mapped to `0, 1, 2, 3, 4, ...`.
//!
//! A code of a rounded copy has no width. Its numbers, `-15, -13, ..., 15`, are
//! mapped to `0, 1, ..., 15` and take four bits each, in the same order.

use crate::index::CODE_MAX;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};

fn pack(values: &[u32]) -> String {
    let width = values.iter().map(|v| 32 - v.leading_zeros()).max();
    let width = width.unwrap_or(0);
    let mut bytes = vec![width as u8];
    let (mut pending, mut bits) = (0u64, 0);
    for value in values {
        pending |= u64::from(*value) << bits;
        bits += width;
        while bits >= 8 {
            bytes.push(pending as u8);
            pending >>= 8;
            bits -= 8;
        }
    }
    if bits > 0 {
        bytes.push(pending as u8);
    }
    BASE64.encode(bytes)
}

fn unpack(text: &str, length: usize) -> Result<Vec<u32>, String> {
    let bytes = BASE64
        .decode(text)
        .map_err(|_| "packed integers are not valid base64".to_string())?;
    let (width, data) = match bytes.split_first() {
        Some((width, data)) if *width <= 32 => (u32::from(*width), data),
        _ => return Err("packed integers have no valid width".into()),
    };
    let expected = length
        .checked_mul(width as usize)
        .map(|bits| bits.div_ceil(8));
    if expected != Some(data.len()) {
        return Err(format!("packed integers are not {length} values"));
    }
    let mask = (1u64 << width) - 1;
    let mut values = Vec::with_capacity(length);
    let (mut pending, mut bits) = (0u64, 0);
    let mut rest = data.iter();
    for _ in 0..length {
        while bits < width {
            pending |= u64::from(*rest.next().expect("length was checked")) << bits;
            bits += 8;
        }
        values.push((pending & mask) as u32);
        pending >>= width;
        bits -= width;
    }
    let widest = values.iter().map(|v| 32 - v.leading_zeros()).max();
    if pending != 0 || widest.unwrap_or(0) != width {
        return Err("packed integers are not in their shortest form".into());
    }
    Ok(values)
}

/// Encode a vector.
pub fn pack_vector(vector: &[i32]) -> String {
    let values: Vec<u32> = vector
        .iter()
        .map(|v| ((v << 1) ^ (v >> 31)) as u32)
        .collect();
    pack(&values)
}

/// Decode a vector of `dimension` integers.
pub fn unpack_vector(text: &str, dimension: usize) -> Result<Vec<i32>, String> {
    Ok(unpack(text, dimension)?
        .into_iter()
        .map(|v| (v >> 1) as i32 ^ -((v & 1) as i32))
        .collect())
}

/// The bytes of a code, which the index commits to.
pub(crate) fn code_bytes(code: &[i8]) -> Vec<u8> {
    let bits = |c: &i8| ((c + CODE_MAX) / 2) as u8;
    let pairs = code.chunks(2);
    pairs
        .map(|pair| bits(&pair[0]) | pair.get(1).map_or(0, bits) << 4)
        .collect()
}

/// Encode the code of a rounded copy, odd numbers from -15 to 15.
pub fn pack_code(code: &[i8]) -> String {
    BASE64.encode(code_bytes(code))
}

/// Decode a code of `dimension` numbers.
pub fn unpack_code(text: &str, dimension: usize) -> Result<Vec<i8>, String> {
    let bytes = BASE64
        .decode(text)
        .map_err(|_| "code is not valid base64".to_string())?;
    if bytes.len() != dimension.div_ceil(2) {
        return Err(format!("code is not {dimension} numbers"));
    }
    if dimension % 2 == 1 && bytes.last().is_some_and(|byte| byte >> 4 != 0) {
        return Err("code has a number too many".into());
    }
    let both = bytes.iter().flat_map(|byte| [byte & 15, byte >> 4]);
    Ok(both
        .take(dimension)
        .map(|bits| 2 * bits as i8 - CODE_MAX)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_encoding_is_fixed() {
        // 0, -1, 1 and -2 become 0, 1, 2 and 3: width 2, bits 11 10 01 00.
        assert_eq!(pack_vector(&[0, -1, 1, -2]), BASE64.encode([2, 0xe4]));
        assert_eq!(pack_vector(&[0, 0, 0]), BASE64.encode([0]));
        assert_eq!(
            pack_vector(&[i32::MIN]),
            BASE64.encode([32, 255, 255, 255, 255])
        );
    }

    #[test]
    fn vectors_round_trip_at_every_width() {
        let mut state = 1u64;
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 32) as i32
        };
        for shift in 0..32 {
            for length in [1, 2, 3, 7, 8, 9, 1024] {
                let a: Vec<i32> = (0..length).map(|_| next() >> shift).collect();
                assert_eq!(unpack_vector(&pack_vector(&a), length).unwrap(), a);
            }
        }
        let extremes = vec![i32::MIN, i32::MAX];
        assert_eq!(unpack_vector(&pack_vector(&extremes), 2).unwrap(), extremes);
    }

    #[test]
    fn other_encodings_are_refused() {
        let good = pack_vector(&[1, 2, 3]);
        assert!(unpack_vector(&good, 3).is_ok());
        for length in [0, 1, 2, 6, usize::MAX] {
            assert!(unpack_vector(&good, length).is_err(), "{length}");
        }
        for bytes in [
            &[][..],
            &[33, 0, 0, 0, 0, 0],
            &[0, 0],                 // trailing byte
            &[3, 0b0001_0001],       // three values need two bytes
            &[3, 0b0010_0010, 0b10], // bit set after the last value
            &[4, 0x22, 0x02],        // wider than needed
        ] {
            assert!(unpack(&BASE64.encode(bytes), 3).is_err(), "{bytes:?}");
        }
        assert!(unpack_vector("not base64", 3).is_err());
        assert!(unpack_vector("AgI=", 1).is_ok());
        assert!(unpack_vector("AgI", 1).is_err());
    }

    #[test]
    fn a_code_has_one_form() {
        // -15, -13, 15 and 1 become 0, 1, 15 and 8.
        let code = [-15, -13, 15, 1];
        assert_eq!(pack_code(&code), BASE64.encode([0x10, 0x8f]));
        for length in 0..=4 {
            let code = &code[..length];
            assert_eq!(unpack_code(&pack_code(code), length).unwrap(), code);
        }
        let all: Vec<i8> = (-15..=15).step_by(2).collect();
        assert_eq!(unpack_code(&pack_code(&all), 16).unwrap(), all);
        for (bytes, dimension) in [
            (&[0x10, 0x8f][..], 2),
            (&[0x10, 0x8f], 5),
            (&[0x10, 0x8f], usize::MAX),
            (&[0x10, 0x8f], 3), // a fourth number
            (&[], 1),
        ] {
            let text = BASE64.encode(bytes);
            assert!(unpack_code(&text, dimension).is_err(), "{dimension}");
        }
        for text in ["EI8", "EI9=", "EI8= ", "no"] {
            assert!(unpack_code(text, 4).is_err(), "{text}");
        }
    }
}

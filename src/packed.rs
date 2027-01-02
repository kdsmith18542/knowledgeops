//! Compact text encoding of integer vectors and bounding boxes.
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
//! A box is its minimum as a vector and its span, `max - min`, as a list.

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

/// Encode a box as its minimum and span.
///
/// # Panics
///
/// Panics if the lengths differ or a minimum exceeds its maximum.
pub fn pack_box(min: &[i32], max: &[i32]) -> (String, String) {
    assert_eq!(min.len(), max.len());
    let span: Vec<u32> = min
        .iter()
        .zip(max)
        .map(|(low, high)| {
            assert!(low <= high, "box minimum exceeds its maximum");
            high.abs_diff(*low)
        })
        .collect();
    (pack_vector(min), pack(&span))
}

/// Decode a box of `dimension` coordinates to its minimum and maximum.
pub fn unpack_box(min: &str, span: &str, dimension: usize) -> Result<(Vec<i32>, Vec<i32>), String> {
    let min = unpack_vector(min, dimension)?;
    let max = min
        .iter()
        .zip(unpack(span, dimension)?)
        .map(|(low, span)| low.checked_add_unsigned(span))
        .collect::<Option<Vec<i32>>>()
        .ok_or_else(|| "box maximum is out of range".to_string())?;
    Ok((min, max))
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
    fn vectors_and_boxes_round_trip_at_every_width() {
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
                let b: Vec<i32> = (0..length).map(|_| next() >> shift).collect();
                assert_eq!(unpack_vector(&pack_vector(&a), length).unwrap(), a);
                let low: Vec<i32> = a.iter().zip(&b).map(|(a, b)| *a.min(b)).collect();
                let high: Vec<i32> = a.iter().zip(&b).map(|(a, b)| *a.max(b)).collect();
                let (min, span) = pack_box(&low, &high);
                assert_eq!(unpack_box(&min, &span, length).unwrap(), (low, high));
            }
        }
        let extremes = (vec![i32::MIN, i32::MIN], vec![i32::MAX, i32::MIN]);
        let (min, span) = pack_box(&extremes.0, &extremes.1);
        assert_eq!(unpack_box(&min, &span, 2).unwrap(), extremes);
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
        // A span that leaves the range of i32.
        let one = pack(&[1]);
        assert!(unpack_box(&pack_vector(&[i32::MAX]), &one, 1).is_err());
    }
}

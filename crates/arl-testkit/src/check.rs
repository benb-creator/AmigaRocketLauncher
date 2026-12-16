//! Checks for the tests, written apart from the builders' code so that a shared mistake cannot hide.

/// CRC-16/ARC (LHA, DMS) with a table.
pub(crate) fn crc16(data: &[u8]) -> u16 {
    let table: Vec<u16> = (0..256u16)
        .map(|i| {
            (0..8).fold(i, |c, _| {
                if c & 1 == 1 {
                    (c >> 1) ^ 0xA001
                } else {
                    c >> 1
                }
            })
        })
        .collect();
    data.iter().fold(0u16, |crc, &b| {
        table[usize::from((crc ^ u16::from(b)) & 0xFF)] ^ (crc >> 8)
    })
}

/// The 32-bit sum of big-endian longwords with end-around carry; 0xFFFFFFFF for a valid
/// bootblock or Kickstart ROM.
pub(crate) fn sum_with_carry(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, long| {
        let (next, carry) = sum.overflowing_add(u32::from_be_bytes(long.try_into().unwrap()));
        next + u32::from(carry)
    })
}

pub(crate) fn be32(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(data[at..at + 4].try_into().unwrap())
}

#[test]
fn crc16_matches_the_arc_check_value() {
    assert_eq!(crc16(b"123456789"), 0xBB3D);
}

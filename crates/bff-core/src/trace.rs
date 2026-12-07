//! Radioactive-tracer tokens (the paper's case-study technique): every soup
//! character carries a 64-bit token packing (epoch, position, char).
//!
//! Layout: `epoch:24 | position:32 | char:8`.
//! - Initialization and mutations create fresh tokens (init uses the sentinel
//!   epoch `INIT_EPOCH`).
//! - Copy ops `.`/`,` carry the token along with the byte.
//! - `+`/`-` only update the char field, so token origin survives balanced
//!   increment/decrement sequences.

/// Sentinel epoch marking initialization-time tokens.
pub const INIT_EPOCH: u64 = 0xFF_FFFF;

/// Pack (epoch, position, char) into a token.
#[inline]
pub const fn pack(epoch: u64, pos: u64, ch: u8) -> u64 {
    (epoch << 40) | ((pos & 0xFFFF_FFFF) << 8) | ch as u64
}

/// Re-derive a token after `+`/`-` changed the byte in place (keeps origin).
#[inline]
pub fn retag(tok: u64, new_char: u8) -> u64 {
    (tok & !0xFF) | new_char as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_round_trip() {
        let t = pack(7, 1234, b'x');
        assert_eq!(t >> 40, 7);
        assert_eq!((t >> 8) & 0xFFFF_FFFF, 1234);
        assert_eq!(t & 0xFF, b'x' as u64);
        assert_eq!(retag(t, b'y') & !0xFF, t & !0xFF);
    }
}

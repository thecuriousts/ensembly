use crate::error::Error;

pub const FRAME_BLOCK: usize = 1024;

pub fn frame(plain: &[u8]) -> Result<Vec<u8>, Error> {
    let len = u32::try_from(plain.len()).map_err(|_| Error::schema("plaintext too large"))?;
    let need = 4usize
        .checked_add(plain.len())
        .ok_or_else(|| Error::schema("frame length overflow"))?;
    let framed_len = if need <= FRAME_BLOCK {
        FRAME_BLOCK
    } else {
        need.div_ceil(FRAME_BLOCK) * FRAME_BLOCK
    };
    let mut out = vec![0u8; framed_len];
    out[..4].copy_from_slice(&len.to_be_bytes());
    out[4..4 + plain.len()].copy_from_slice(plain);
    Ok(out)
}

pub fn unframe(framed: &[u8]) -> Result<Vec<u8>, Error> {
    if framed.len() < FRAME_BLOCK || !framed.len().is_multiple_of(FRAME_BLOCK) {
        return Err(Error::Crypto("framing"));
    }
    if framed.len() < 4 {
        return Err(Error::Crypto("framing"));
    }
    let mut len_bytes = [0u8; 4];
    len_bytes.copy_from_slice(&framed[..4]);
    let len = u32::from_be_bytes(len_bytes);
    let len_usize = usize::try_from(len).map_err(|_| Error::Crypto("framing"))?;
    let end = 4usize
        .checked_add(len_usize)
        .ok_or(Error::Crypto("framing"))?;
    if end > framed.len() {
        return Err(Error::Crypto("framing"));
    }
    if framed[end..].iter().any(|b| *b != 0) {
        return Err(Error::Crypto("framing"));
    }
    Ok(framed[4..end].to_vec())
}

#[cfg(test)]
mod tests {
    use super::{frame, unframe};

    #[test]
    fn standard_frame_is_1024() {
        let framed = frame(b"abc").expect("frame");
        assert_eq!(framed.len(), 1024);
        assert_eq!(unframe(&framed).expect("unframe"), b"abc");
    }

    #[test]
    fn nonzero_pad_fails() {
        let mut framed = frame(b"abc").expect("frame");
        framed[1023] = 1;
        assert!(unframe(&framed).is_err());
    }

    #[test]
    fn oob_len_fails() {
        let mut framed = frame(b"abc").expect("frame");
        framed[..4].copy_from_slice(&2000u32.to_be_bytes());
        assert!(unframe(&framed).is_err());
    }

    #[test]
    fn u32_max_len_fails() {
        let mut framed = frame(b"abc").expect("frame");
        framed[..4].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(unframe(&framed).is_err());
    }
}

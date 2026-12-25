use anyhow::{anyhow, Result};

/// Encodes an RGBA8 frame using XOR-delta against the previous frame + pure-Rust LZ4 compression.
///
/// Pure-Rust implementation compiles identically on Linux, Windows, and Android NDK
/// with zero C toolchain dependencies.
pub struct FrameEncoder {
    prev_rgba: Vec<u8>,
    width: u32,
    height: u32,
}

impl FrameEncoder {
    pub fn new(_compression_level: i32) -> Self {
        Self {
            prev_rgba: Vec::new(),
            width: 0,
            height: 0,
        }
    }

    /// Returns `(is_keyframe, compressed_payload)`.
    pub fn encode(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(bool, Vec<u8>)> {
        let expected = (width as usize) * (height as usize) * 4;
        if rgba.len() != expected {
            return Err(anyhow!(
                "frame size mismatch: got {}, expected {}",
                rgba.len(),
                expected
            ));
        }

        let is_keyframe =
            self.width != width || self.height != height || self.prev_rgba.len() != expected;

        let compressed = if is_keyframe {
            self.width = width;
            self.height = height;
            self.prev_rgba.clear();
            self.prev_rgba.extend_from_slice(rgba);
            lz4_flex::compress_prepend_size(rgba)
        } else {
            let mut delta = vec![0u8; expected];
            for ((&cur, &prev), out) in rgba
                .iter()
                .zip(self.prev_rgba.iter())
                .zip(delta.iter_mut())
            {
                *out = cur ^ prev;
            }
            self.prev_rgba.copy_from_slice(rgba);
            lz4_flex::compress_prepend_size(&delta)
        };

        Ok((is_keyframe, compressed))
    }
}

/// Decodes an LZ4-compressed keyframe or XOR-delta frame back to RGBA8.
pub struct FrameDecoder {
    curr_rgba: Vec<u8>,
    width: u32,
    height: u32,
}

impl FrameDecoder {
    pub fn new() -> Self {
        Self {
            curr_rgba: Vec::new(),
            width: 0,
            height: 0,
        }
    }

    pub fn decode(
        &mut self,
        width: u32,
        height: u32,
        is_keyframe: bool,
        payload: &[u8],
    ) -> Result<&[u8]> {
        let expected = (width as usize) * (height as usize) * 4;
        let raw = lz4_flex::decompress_size_prepended(payload)
            .map_err(|e| anyhow!("lz4 decompress error: {e}"))?;
        if raw.len() != expected {
            return Err(anyhow!(
                "decompressed frame size mismatch: got {}, expected {}",
                raw.len(),
                expected
            ));
        }

        if is_keyframe
            || self.width != width
            || self.height != height
            || self.curr_rgba.len() != expected
        {
            self.width = width;
            self.height = height;
            self.curr_rgba = raw;
        } else {
            for (dst, d) in self.curr_rgba.iter_mut().zip(raw.iter()) {
                *dst ^= *d;
            }
        }

        Ok(&self.curr_rgba)
    }
}

impl Default for FrameDecoder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframe_and_delta_roundtrip() {
        let mut enc = FrameEncoder::new(3);
        let mut dec = FrameDecoder::new();

        let frame1 = vec![42u8; 64 * 64 * 4];
        let (kf1, p1) = enc.encode(64, 64, &frame1).unwrap();
        assert!(kf1);
        assert_eq!(dec.decode(64, 64, kf1, &p1).unwrap(), frame1.as_slice());

        let mut frame2 = frame1.clone();
        frame2[100..120].fill(200);
        let (kf2, p2) = enc.encode(64, 64, &frame2).unwrap();
        assert!(!kf2);
        assert_eq!(dec.decode(64, 64, kf2, &p2).unwrap(), frame2.as_slice());
    }
}

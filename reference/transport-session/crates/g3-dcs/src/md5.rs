//! MD5, because DCS verifies the whole transfer with it.
//!
//! The vendor requires it explicitly: `Windows could not calculate the DJI
//! transfer MD5.` (`0x0025561b`) and `DJI receiver rejected the final MD5.`
//! (`0x002564db`). Implemented here rather than pulled in as a crate so this
//! workspace builds with no external dependencies.
//!
//! MD5 is used as a transfer integrity check against the device, not as a
//! security primitive; it is not collision resistant and must not be used for
//! authentication.
//!
//! // FILL: confirm from a capture that the digest covers the whole file with no
//! // prefix or name, and that it is the digest the device echoes in its final
//! // status. RFC 1321 test vectors below prove the implementation, not the
//! // protocol's choice of input.

const SHIFTS: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9,
    14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15,
    21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];

const CONSTANTS: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
    0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
    0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
    0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
    0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
    0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
];

/// Incremental MD5 state.
#[derive(Debug, Clone)]
pub struct Md5 {
    state: [u32; 4],
    length_bytes: u64,
    buffer: [u8; 64],
    buffered: usize,
}

impl Md5 {
    /// Start a new digest.
    pub const fn new() -> Self {
        Self {
            state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476],
            length_bytes: 0,
            buffer: [0u8; 64],
            buffered: 0,
        }
    }

    /// Absorb more bytes.
    pub fn update(&mut self, mut data: &[u8]) {
        self.length_bytes = self.length_bytes.wrapping_add(data.len() as u64);

        if self.buffered > 0 {
            let needed = 64 - self.buffered;
            let take = needed.min(data.len());
            self.buffer[self.buffered..self.buffered + take].copy_from_slice(&data[..take]);
            self.buffered += take;
            data = &data[take..];
            if self.buffered == 64 {
                let block = self.buffer;
                compress(&mut self.state, &block);
                self.buffered = 0;
            }
            if data.is_empty() {
                return;
            }
        }

        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            compress(&mut self.state, &block);
            data = &data[64..];
        }

        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffered = data.len();
        }
    }

    /// Finish and return the 16-byte digest.
    pub fn finalize(mut self) -> [u8; 16] {
        let length_bits = self.length_bytes.wrapping_mul(8);

        let mut padding = [0u8; 72];
        padding[0] = 0x80;
        let remainder = (self.buffered + 1) % 64;
        let zeros = if remainder <= 56 {
            56 - remainder
        } else {
            120 - remainder
        };
        let pad_len = 1 + zeros;
        self.update(&padding[..pad_len]);
        self.update(&length_bits.to_le_bytes());

        let mut digest = [0u8; 16];
        for (index, word) in self.state.iter().enumerate() {
            digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_le_bytes());
        }
        digest
    }
}

impl Default for Md5 {
    fn default() -> Self {
        Self::new()
    }
}

/// One-shot digest of `data`.
pub fn md5(data: &[u8]) -> [u8; 16] {
    let mut hasher = Md5::new();
    hasher.update(data);
    hasher.finalize()
}

/// Lowercase hex, matching the vendor's `0123456789abcdef` alphabet literal
/// (`0x002521eb`).
pub fn hex(digest: &[u8; 16]) -> String {
    const ALPHABET: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(32);
    for byte in digest {
        out.push(ALPHABET[(byte >> 4) as usize] as char);
        out.push(ALPHABET[(byte & 0x0f) as usize] as char);
    }
    out
}

fn compress(state: &mut [u32; 4], block: &[u8; 64]) {
    let mut words = [0u32; 16];
    for (index, word) in words.iter_mut().enumerate() {
        let chunk = [
            block[index * 4],
            block[index * 4 + 1],
            block[index * 4 + 2],
            block[index * 4 + 3],
        ];
        *word = u32::from_le_bytes(chunk);
    }

    let mut a = state[0];
    let mut b = state[1];
    let mut c = state[2];
    let mut d = state[3];

    for step in 0..64 {
        let (mix, word_index) = match step {
            0..=15 => ((b & c) | (!b & d), step),
            16..=31 => ((d & b) | (!d & c), (5 * step + 1) % 16),
            32..=47 => (b ^ c ^ d, (3 * step + 5) % 16),
            _ => (c ^ (b | !d), (7 * step) % 16),
        };

        let rotated = a
            .wrapping_add(mix)
            .wrapping_add(CONSTANTS[step])
            .wrapping_add(words[word_index])
            .rotate_left(SHIFTS[step]);
        let next_b = b.wrapping_add(rotated);

        a = d;
        d = c;
        c = b;
        b = next_b;
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc1321_vectors() {
        assert_eq!(hex(&md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex(&md5(b"a")), "0cc175b9c0f1b6a831c399e269772661");
        assert_eq!(hex(&md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            hex(&md5(b"message digest")),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
        assert_eq!(
            hex(&md5(b"abcdefghijklmnopqrstuvwxyz")),
            "c3fcd3d76192e4007dfb496cca67e13b"
        );
    }

    #[test]
    fn incremental_matches_one_shot_across_block_boundaries() {
        let data: Vec<u8> = (0u8..=255).cycle().take(1000).collect();
        let expected = md5(&data);

        for chunk in [1usize, 7, 55, 56, 57, 63, 64, 65, 127] {
            let mut hasher = Md5::new();
            for slice in data.chunks(chunk) {
                hasher.update(slice);
            }
            assert_eq!(hasher.finalize(), expected, "chunk size {chunk}");
        }
    }

    #[test]
    fn padding_lengths_produce_distinct_digests() {
        // 55, 56, 63, 64 and 120 exercise every padding branch: the length
        // field straddles a block, lands exactly on one, and wraps to a second
        // padding block.
        let lengths = [0usize, 1, 55, 56, 57, 63, 64, 65, 119, 120];
        let mut digests: Vec<String> = lengths
            .iter()
            .map(|len| hex(&md5(&vec![0x61u8; *len])))
            .collect();
        digests.sort();
        let unique = digests.len();
        digests.dedup();
        assert_eq!(
            digests.len(),
            unique,
            "digest collision across padding lengths"
        );
    }

    #[test]
    fn one_million_byte_vector() {
        let data = vec![b'a'; 1_000_000];
        assert_eq!(hex(&md5(&data)), "7707d6ae4e027c70eea2a935c2296f21");
    }
}

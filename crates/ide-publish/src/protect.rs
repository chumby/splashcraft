//! Publish Settings' Protect from import, Permit debugging and their password: legacy 5.5 writes
//! the password as an MD5-crypt hash (`$1$<salt>$<hash>`, the salt two random characters) after two
//! zero bytes, in Protect and in EnableDebugger2. Debugging without a password hashes the empty
//! one.

pub use ide_command::md5crypt::{ITOA64, md5_crypt};

/// A source of the random parts (salts, debug IDs): `seed` makes them repeatable.
pub struct Random(u64);

impl Random {
    pub fn new(seed: Option<u64>) -> Random {
        Random(seed.unwrap_or_else(|| {
            use std::hash::{BuildHasher, Hasher};
            // The process's random hash keys and a count of the draws (no clock: the
            // browser build has none).
            static DRAWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(DRAWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
            h.finish()
        }))
    }

    /// splitmix64.
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A two-character crypt salt.
    pub fn salt(&mut self) -> String {
        let v = self.next();
        [v & 63, (v >> 6) & 63]
            .iter()
            .map(|&i| ITOA64[i as usize] as char)
            .collect()
    }

    pub fn id(&mut self) -> [u8; 16] {
        let mut out = [0; 16];
        out[..8].copy_from_slice(&self.next().to_le_bytes());
        out[8..].copy_from_slice(&self.next().to_le_bytes());
        out
    }
}

/// A Protect or EnableDebugger2 body: two zero bytes, the hash, a zero.
pub fn password_body(password: &str, salt: &str) -> Vec<u8> {
    let mut b = vec![0, 0];
    b.extend_from_slice(md5_crypt(password, salt).as_bytes());
    b.push(0);
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use ide_command::md5crypt::md5;

    #[test]
    fn hashes_as_the_legacy_does() {
        // As legacy 5.5 wrote them for a protected and a debugging movie.
        assert_eq!(md5_crypt("abc", "bO"), "$1$bO$2zSZEirUdR6SMStldnr6M1");
        assert_eq!(md5_crypt("abc", "v5"), "$1$v5$ZatbZQsd5b7W.sNaRyJTE/");
        assert_eq!(md5_crypt("", "xW"), "$1$xW$ugWNPiBnkUBkp8cFvsWKC.");
        assert_eq!(
            md5(b"")
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            "d41d8cd98f00b204e9800998ecf8427e"
        );
    }
}

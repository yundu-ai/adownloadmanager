//! Pure-Rust cryptographic primitives and Base64 utilities for HTTP Basic, Digest (RFC 7616),
//! and NTLMv2 authentication without adding external crate dependencies.

/// Lowercase hexadecimal encoding.
pub fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Standard Base64 encoding (RFC 4648).
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Standard Base64 decoding (RFC 4648), ignoring ASCII whitespace and tolerating missing `=`.
pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut clean: Vec<u8> = Vec::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        clean.push(b);
    }
    while clean.last() == Some(&b'=') {
        clean.pop();
    }
    if clean.len() % 4 == 1 {
        return None;
    }

    let mut out = Vec::with_capacity((clean.len() * 3) / 4);
    let mut i = 0;
    while i < clean.len() {
        let rem = clean.len() - i;
        let v0 = b64_val(clean[i])?;
        let v1 = b64_val(clean[i + 1])?;
        out.push((v0 << 2) | (v1 >> 4));
        if rem >= 3 {
            let v2 = b64_val(clean[i + 2])?;
            out.push((v1 << 4) | (v2 >> 2));
            if rem >= 4 {
                let v3 = b64_val(clean[i + 3])?;
                out.push((v2 << 6) | v3);
            }
        }
        i += 4;
    }
    Some(out)
}

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    }
}

/// MD5 digest (RFC 1321).
pub fn md5(data: &[u8]) -> [u8; 16] {
    crate::checksum::md5_bytes(data)
}

pub fn md5_hex(data: &[u8]) -> String {
    hex_lower(&md5(data))
}

/// HMAC-MD5 (RFC 2104) used by NTLMv2.
pub fn hmac_md5(key: &[u8], data: &[u8]) -> [u8; 16] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let hashed = md5(key);
        k_block[..16].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut i_pad = [0u8; 64];
    let mut o_pad = [0u8; 64];
    for i in 0..64 {
        i_pad[i] = k_block[i] ^ 0x36;
        o_pad[i] = k_block[i] ^ 0x5c;
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    inner.extend_from_slice(&i_pad);
    inner.extend_from_slice(data);
    let inner_hash = md5(&inner);

    let mut outer = [0u8; 80];
    outer[..64].copy_from_slice(&o_pad);
    outer[64..].copy_from_slice(&inner_hash);
    md5(&outer)
}

/// MD4 digest (RFC 1320) used for NTLM NT Hash derivation.
pub fn md4(data: &[u8]) -> [u8; 16] {
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.chunks_exact(64) {
        let mut x = [0u32; 16];
        for (i, w) in x.iter_mut().enumerate() {
            *w = u32::from_le_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);

        // Round 1
        let r1 = |a: u32, b: u32, c: u32, d: u32, k: usize, s: u32| -> u32 {
            a.wrapping_add((b & c) | ((!b) & d))
                .wrapping_add(x[k])
                .rotate_left(s)
        };
        for i in (0..16).step_by(4) {
            a = r1(a, b, c, d, i, 3);
            d = r1(d, a, b, c, i + 1, 7);
            c = r1(c, d, a, b, i + 2, 11);
            b = r1(b, c, d, a, i + 3, 19);
        }

        // Round 2
        let r2 = |a: u32, b: u32, c: u32, d: u32, k: usize, s: u32| -> u32 {
            a.wrapping_add((b & c) | (b & d) | (c & d))
                .wrapping_add(x[k])
                .wrapping_add(0x5a827999)
                .rotate_left(s)
        };
        for i in 0..4 {
            a = r2(a, b, c, d, i, 3);
            d = r2(d, a, b, c, i + 4, 5);
            c = r2(c, d, a, b, i + 8, 9);
            b = r2(b, c, d, a, i + 12, 13);
        }

        // Round 3
        let r3 = |a: u32, b: u32, c: u32, d: u32, k: usize, s: u32| -> u32 {
            a.wrapping_add(b ^ c ^ d)
                .wrapping_add(x[k])
                .wrapping_add(0x6ed9eba1)
                .rotate_left(s)
        };
        for &i in &[0usize, 2, 1, 3] {
            a = r3(a, b, c, d, i, 3);
            d = r3(d, a, b, c, i + 8, 9);
            c = r3(c, d, a, b, i + 4, 11);
            b = r3(b, c, d, a, i + 12, 15);
        }

        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

/// SHA-256 digest (FIPS 180-4) used by RFC 7616 Digest SHA-256.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    crate::checksum::sha256_bytes(data)
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex_lower(&sha256(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_standard_hash_and_base64_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(hex_lower(&md4(b"")), "31d6cfe0d16ae931b73c59d7e0c089c0");
        assert_eq!(hex_lower(&md4(b"abc")), "a448017aaf21d8525fc10ae87aa6729d");
        // RFC 2202 HMAC-MD5 test case 2
        assert_eq!(
            hex_lower(&hmac_md5(b"Jefe", b"what do ya want for nothing?")),
            "750c783e6ab0b503eaa86e310a5db738"
        );

        let raw = b"hello:world\x00\xff";
        let enc = base64_encode(raw);
        assert_eq!(base64_decode(&enc).unwrap(), raw);
        assert_eq!(base64_encode(b"Aladdin:open sesame"), "QWxhZGRpbjpvcGVuIHNlc2FtZQ==");
    }
}

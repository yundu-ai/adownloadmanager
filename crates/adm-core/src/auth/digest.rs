//! RFC 7616 HTTP Digest Access Authentication (MD5, MD5-sess, SHA-256, SHA-256-sess)
//! with RFC 5987 / RFC 7616 §3.4 UTF-8 `username*` encoding for non-ASCII usernames.

use std::collections::HashMap;

use super::crypto::{md5_hex, sha256_hex};
use crate::error::{AdmError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigestChallenge {
    pub realm: String,
    pub nonce: String,
    pub qop: Option<String>,
    pub algorithm: String,
    pub opaque: Option<String>,
}

impl DigestChallenge {
    /// Parse parameters following the `"Digest "` scheme prefix.
    pub fn parse(params_str: &str) -> Result<Self> {
        let params = parse_auth_params(params_str);
        let realm = params
            .get("realm")
            .cloned()
            .ok_or_else(|| AdmError::Protocol("Digest challenge missing realm".into()))?;
        let nonce = params
            .get("nonce")
            .cloned()
            .ok_or_else(|| AdmError::Protocol("Digest challenge missing nonce".into()))?;
        let algorithm = params
            .get("algorithm")
            .cloned()
            .unwrap_or_else(|| "MD5".to_string());
        Ok(Self {
            realm,
            nonce,
            qop: params.get("qop").cloned(),
            algorithm,
            opaque: params.get("opaque").cloned(),
        })
    }

    /// Build a complete `Authorization` / `Proxy-Authorization` `Digest ...` header value.
    ///
    /// Per RFC 7616 §3.4:
    /// - Digest hashes (`HA1`) always operate on the raw unencoded UTF-8 `username` and `password`.
    /// - When `username` contains non-ASCII characters (or control chars), emits RFC 5987
    ///   `username*=UTF-8''<percent-encoded>` instead of `username="..."` so the HTTP header
    ///   value remains valid ASCII.
    pub fn build_authorization(
        &self,
        username: &str,
        password: &str,
        method: &str,
        uri: &str,
        nc: u32,
        cnonce: &str,
    ) -> Result<String> {
        let alg_upper = self.algorithm.trim().to_ascii_uppercase();
        let (hash_fn, is_sess): (fn(&[u8]) -> String, bool) = match alg_upper.as_str() {
            "MD5" => (md5_hex, false),
            "MD5-SESS" => (md5_hex, true),
            "SHA-256" | "SHA256" => (sha256_hex, false),
            "SHA-256-SESS" | "SHA256-SESS" => (sha256_hex, true),
            other => {
                return Err(AdmError::Protocol(format!(
                    "unsupported Digest algorithm: {other}"
                )));
            }
        };

        let mut ha1 = hash_fn(format!("{username}:{}:{password}", self.realm).as_bytes());
        if is_sess {
            ha1 = hash_fn(format!("{ha1}:{}:{cnonce}", self.nonce).as_bytes());
        }
        let ha2 = hash_fn(format!("{}:{uri}", method.to_ascii_uppercase()).as_bytes());

        let selected_qop = self.qop.as_deref().and_then(|list| {
            list.split(',')
                .map(str::trim)
                .find(|q| q.eq_ignore_ascii_case("auth"))
                .map(|_| "auth")
        });

        let nc_str = format!("{nc:08x}");
        let response = if let Some(qop) = selected_qop {
            hash_fn(format!("{ha1}:{}:{nc_str}:{cnonce}:{qop}:{ha2}", self.nonce).as_bytes())
        } else {
            hash_fn(format!("{ha1}:{}:{ha2}", self.nonce).as_bytes())
        };

        let username_param = if is_header_safe_ascii(username) {
            format!("username=\"{}\"", escape_quoted(username))
        } else {
            format!("username*={}", encode_rfc5987_utf8(username))
        };

        let mut parts = vec![
            username_param,
            format!("realm=\"{}\"", escape_quoted(&self.realm)),
            format!("nonce=\"{}\"", escape_quoted(&self.nonce)),
            format!("uri=\"{}\"", escape_quoted(uri)),
            format!("algorithm={}", self.algorithm.trim()),
            format!("response=\"{response}\""),
        ];
        if let Some(qop) = selected_qop {
            parts.push(format!("qop={qop}"));
            parts.push(format!("nc={nc_str}"));
            parts.push(format!("cnonce=\"{}\"", escape_quoted(cnonce)));
        }
        if let Some(opaque) = &self.opaque {
            parts.push(format!("opaque=\"{}\"", escape_quoted(opaque)));
        }

        Ok(format!("Digest {}", parts.join(", ")))
    }
}

fn is_header_safe_ascii(s: &str) -> bool {
    s.bytes().all(|b| (0x20..=0x7E).contains(&b))
}

/// Encode a UTF-8 string using RFC 5987 / RFC 8187 `ext-value` (`UTF-8''<attr-char-or-%XX>`).
pub fn encode_rfc5987_utf8(input: &str) -> String {
    let mut out = String::with_capacity(7 + input.len() * 3);
    out.push_str("UTF-8''");
    for b in input.as_bytes() {
        let is_attr_char = b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'!' | b'#'
                    | b'$'
                    | b'&'
                    | b'+'
                    | b'-'
                    | b'.'
                    | b'^'
                    | b'_'
                    | b'`'
                    | b'|'
                    | b'~'
            );
        if is_attr_char {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn escape_quoted(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Parses comma-separated `key="value"` / `key=token` HTTP auth challenge parameters.
pub(crate) fn parse_auth_params(input: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' && bytes[i] != b',' {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            break;
        }
        let key = input[key_start..i].trim().to_ascii_lowercase();
        i += 1; // skip '='
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }

        let val = if bytes[i] == b'"' {
            i += 1;
            let mut buf = String::new();
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    buf.push(bytes[i + 1] as char);
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    let ch = input[i..].chars().next().unwrap();
                    buf.push(ch);
                    i += ch.len_utf8();
                }
            }
            buf
        } else {
            let val_start = i;
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            input[val_start..i].trim().to_string()
        };

        if !key.is_empty() {
            map.insert(key, val);
        }
    }

    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    #[test]
    fn rfc7616_md5_and_sha256_digest_vectors() {
        let md5_chal = DigestChallenge::parse(
            r#"realm="http-auth@example.org", qop="auth, auth-int", algorithm=MD5, nonce="7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v", opaque="FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS""#,
        )
        .unwrap();
        let hdr = md5_chal
            .build_authorization(
                "Mufasa",
                "Circle of Life",
                "GET",
                "/dir/index.html",
                1,
                "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ",
            )
            .unwrap();
        assert!(hdr.contains(r#"response="8ca523f5e9506fed4657c9700eebdbec""#));
        assert!(hdr.contains("qop=auth"));
        assert!(hdr.contains("nc=00000001"));

        let sha_chal = DigestChallenge::parse(
            r#"realm="http-auth@example.org", qop="auth, auth-int", algorithm=SHA-256, nonce="7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v", opaque="FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS""#,
        )
        .unwrap();
        let hdr_sha = sha_chal
            .build_authorization(
                "Mufasa",
                "Circle of Life",
                "GET",
                "/dir/index.html",
                1,
                "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ",
            )
            .unwrap();
        assert!(hdr_sha.contains(
            r#"response="753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1""#
        ));
    }

    #[test]
    fn rfc7616_utf8_username_star_produces_valid_ascii_header_and_utf8_hash() {
        let chal = DigestChallenge::parse(
            r#"realm="api@example.com", qop="auth", algorithm=SHA-256, nonce="nonce123", charset=UTF-8"#,
        )
        .unwrap();
        let hdr = chal
            .build_authorization("用户@测试", "秘密pw", "GET", "/dl.bin", 1, "abc12345")
            .unwrap();

        assert!(hdr.contains("username*=UTF-8''%E7%94%A8%E6%88%B7%40%E6%B5%8B%E8%AF%95"));
        assert!(!hdr.contains("username=\""));
        assert!(
            HeaderValue::from_str(&hdr).is_ok(),
            "header must be valid ASCII HeaderValue: {hdr}"
        );

        let expected_ha1 = sha256_hex("用户@测试:api@example.com:秘密pw".as_bytes());
        let expected_ha2 = sha256_hex(b"GET:/dl.bin");
        let expected_resp =
            sha256_hex(format!("{expected_ha1}:nonce123:00000001:abc12345:auth:{expected_ha2}").as_bytes());
        assert!(hdr.contains(&format!("response=\"{expected_resp}\"")));
    }
}

//! RFC 7616 HTTP Digest Access Authentication (MD5, MD5-sess, SHA-256, SHA-256-sess).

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

    /// Build a complete `Authorization: Digest ...` header value for a request.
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

        let mut parts = vec![
            format!("username=\"{}\"", escape_quoted(username)),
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

    #[test]
    fn rfc7616_md5_and_sha256_digest_vectors() {
        // RFC 7616 Section 3.9.1 MD5 example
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

        // RFC 7616 Section 3.9.1 SHA-256 example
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
}

//! NTLM (MS-NLMP) Type-1 Negotiate, Type-2 Challenge parser, and Type-3 NTLMv2 Authenticate builder.

use super::crypto::{base64_decode, base64_encode, hmac_md5, md4};
use crate::error::{AdmError, Result};

const NTLM_SIGNATURE: &[u8; 8] = b"NTLMSSP\0";

const NTLMSSP_NEGOTIATE_UNICODE: u32 = 0x0000_0001;
const NTLMSSP_REQUEST_TARGET: u32 = 0x0000_0004;
const NTLMSSP_NEGOTIATE_NTLM: u32 = 0x0000_0200;
const NTLMSSP_NEGOTIATE_ALWAYS_SIGN: u32 = 0x0000_8000;
const NTLMSSP_NEGOTIATE_EXTENDED_SESSIONSECURITY: u32 = 0x0008_0000;
const NTLMSSP_NEGOTIATE_TARGET_INFO: u32 = 0x0080_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NtlmChallenge {
    pub flags: u32,
    pub server_challenge: [u8; 8],
    pub target_name: String,
    pub target_info: Vec<u8>,
}

/// Build an `Authorization: NTLM <base64>` Type-1 Negotiate header.
pub fn build_ntlm_type1() -> String {
    let flags = NTLMSSP_NEGOTIATE_UNICODE
        | NTLMSSP_REQUEST_TARGET
        | NTLMSSP_NEGOTIATE_NTLM
        | NTLMSSP_NEGOTIATE_ALWAYS_SIGN
        | NTLMSSP_NEGOTIATE_EXTENDED_SESSIONSECURITY;

    let mut msg = Vec::with_capacity(32);
    msg.extend_from_slice(NTLM_SIGNATURE);
    msg.extend_from_slice(&1u32.to_le_bytes()); // Type 1
    msg.extend_from_slice(&flags.to_le_bytes());
    msg.extend_from_slice(&[0u8; 8]); // DomainNameFields (empty)
    msg.extend_from_slice(&[0u8; 8]); // WorkstationFields (empty)
    format!("NTLM {}", base64_encode(&msg))
}

/// Parse a Base64-encoded NTLM Type-2 Challenge token from `WWW-Authenticate: NTLM <token>`.
pub fn parse_ntlm_type2(token_b64: &str) -> Result<NtlmChallenge> {
    let raw = base64_decode(token_b64)
        .ok_or_else(|| AdmError::Protocol("invalid base64 in NTLM Type-2 challenge".into()))?;
    if raw.len() < 32 || &raw[0..8] != NTLM_SIGNATURE {
        return Err(AdmError::Protocol("invalid NTLM Type-2 signature".into()));
    }
    let msg_type = u32::from_le_bytes(raw[8..12].try_into().unwrap());
    if msg_type != 2 {
        return Err(AdmError::Protocol(format!(
            "expected NTLM message type 2, got {msg_type}"
        )));
    }

    let target_name_bytes = read_security_buffer(&raw, 12)?;
    let flags = u32::from_le_bytes(raw[20..24].try_into().unwrap());
    let mut server_challenge = [0u8; 8];
    server_challenge.copy_from_slice(&raw[24..32]);

    let target_name = if (flags & NTLMSSP_NEGOTIATE_UNICODE) != 0 {
        decode_utf16le(target_name_bytes)
    } else {
        String::from_utf8_lossy(target_name_bytes).into_owned()
    };

    let target_info = if (flags & NTLMSSP_NEGOTIATE_TARGET_INFO) != 0 && raw.len() >= 48 {
        read_security_buffer(&raw, 40)?.to_vec()
    } else {
        Vec::new()
    };

    Ok(NtlmChallenge {
        flags,
        server_challenge,
        target_name,
        target_info,
    })
}

/// Build an `Authorization: NTLM <base64>` Type-3 Authenticate header using NTLMv2.
pub fn build_ntlm_type3(
    challenge: &NtlmChallenge,
    username: &str,
    password: &str,
    explicit_domain: Option<&str>,
    workstation: &str,
    client_challenge: [u8; 8],
    windows_filetime: u64,
) -> String {
    let (domain, user) = split_domain_user(username, explicit_domain, &challenge.target_name);

    // NTLMv2 response key: HMAC-MD5(MD4(UTF16LE(password)), UTF16LE(UPPER(user) + domain))
    let nt_hash = md4(&encode_utf16le(password));
    let identity = format!("{}{}", user.to_uppercase(), domain);
    let response_key_nt = hmac_md5(&nt_hash, &encode_utf16le(&identity));

    // Construct NTLMv2 Client Blob (MS-NLMP 3.3.2)
    let mut blob = Vec::with_capacity(28 + challenge.target_info.len() + 4);
    blob.extend_from_slice(&[0x01, 0x01, 0x00, 0x00]); // RespType, HiRespType, Reserved1
    blob.extend_from_slice(&0u32.to_le_bytes()); // Reserved2
    blob.extend_from_slice(&windows_filetime.to_le_bytes());
    blob.extend_from_slice(&client_challenge);
    blob.extend_from_slice(&0u32.to_le_bytes()); // Reserved3
    blob.extend_from_slice(&challenge.target_info);
    blob.extend_from_slice(&0u32.to_le_bytes()); // Terminating AV_PAIR / padding

    let mut nt_hmac_input = Vec::with_capacity(8 + blob.len());
    nt_hmac_input.extend_from_slice(&challenge.server_challenge);
    nt_hmac_input.extend_from_slice(&blob);
    let nt_proof_str = hmac_md5(&response_key_nt, &nt_hmac_input);

    let mut nt_resp = Vec::with_capacity(16 + blob.len());
    nt_resp.extend_from_slice(&nt_proof_str);
    nt_resp.extend_from_slice(&blob);

    let mut lm_hmac_input = [0u8; 16];
    lm_hmac_input[..8].copy_from_slice(&challenge.server_challenge);
    lm_hmac_input[8..].copy_from_slice(&client_challenge);
    let lm_proof = hmac_md5(&response_key_nt, &lm_hmac_input);
    let mut lm_resp = Vec::with_capacity(24);
    lm_resp.extend_from_slice(&lm_proof);
    lm_resp.extend_from_slice(&client_challenge);

    let domain_bytes = encode_utf16le(domain);
    let user_bytes = encode_utf16le(user);
    let ws_bytes = encode_utf16le(workstation);
    let session_key: &[u8] = &[];

    let flags = NTLMSSP_NEGOTIATE_UNICODE
        | NTLMSSP_NEGOTIATE_NTLM
        | NTLMSSP_NEGOTIATE_EXTENDED_SESSIONSECURITY
        | (challenge.flags & NTLMSSP_NEGOTIATE_TARGET_INFO);

    // Fixed Type-3 header is 64 bytes (without Version/MIC).
    let header_len = 64usize;
    let domain_off = header_len;
    let user_off = domain_off + domain_bytes.len();
    let ws_off = user_off + user_bytes.len();
    let lm_off = ws_off + ws_bytes.len();
    let nt_off = lm_off + lm_resp.len();
    let sk_off = nt_off + nt_resp.len();

    let mut msg = Vec::with_capacity(sk_off);
    msg.extend_from_slice(NTLM_SIGNATURE);
    msg.extend_from_slice(&3u32.to_le_bytes());
    write_security_buffer(&mut msg, lm_resp.len(), lm_off);
    write_security_buffer(&mut msg, nt_resp.len(), nt_off);
    write_security_buffer(&mut msg, domain_bytes.len(), domain_off);
    write_security_buffer(&mut msg, user_bytes.len(), user_off);
    write_security_buffer(&mut msg, ws_bytes.len(), ws_off);
    write_security_buffer(&mut msg, session_key.len(), sk_off);
    msg.extend_from_slice(&flags.to_le_bytes());

    msg.extend_from_slice(&domain_bytes);
    msg.extend_from_slice(&user_bytes);
    msg.extend_from_slice(&ws_bytes);
    msg.extend_from_slice(&lm_resp);
    msg.extend_from_slice(&nt_resp);

    format!("NTLM {}", base64_encode(&msg))
}

fn split_domain_user<'a>(
    username: &'a str,
    explicit_domain: Option<&'a str>,
    target_name: &'a str,
) -> (&'a str, &'a str) {
    if let Some((dom, usr)) = username.split_once('\\') {
        return (dom, usr);
    }
    if let Some(dom) = explicit_domain.filter(|d| !d.is_empty()) {
        return (dom, username);
    }
    (target_name, username)
}

fn read_security_buffer(raw: &[u8], offset: usize) -> Result<&[u8]> {
    if raw.len() < offset + 8 {
        return Err(AdmError::Protocol("truncated NTLM security buffer header".into()));
    }
    let len = u16::from_le_bytes(raw[offset..offset + 2].try_into().unwrap()) as usize;
    let ptr = u32::from_le_bytes(raw[offset + 4..offset + 8].try_into().unwrap()) as usize;
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.checked_add(len).is_none_or(|end| end > raw.len()) {
        return Err(AdmError::Protocol("NTLM security buffer out of bounds".into()));
    }
    Ok(&raw[ptr..ptr + len])
}

fn write_security_buffer(out: &mut Vec<u8>, len: usize, offset: usize) {
    let l = len as u16;
    out.extend_from_slice(&l.to_le_bytes());
    out.extend_from_slice(&l.to_le_bytes());
    out.extend_from_slice(&(offset as u32).to_le_bytes());
}

fn encode_utf16le(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 2);
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

fn decode_utf16le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

/// Current time as Windows FILETIME (100ns intervals since 1601-01-01).
pub fn current_windows_filetime() -> u64 {
    const EPOCH_DIFF_SECS: u64 = 11_644_473_600;
    let dur = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    (dur.as_secs() + EPOCH_DIFF_SECS) * 10_000_000 + (dur.subsec_nanos() as u64 / 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ntlm_type1_type2_type3_roundtrip() {
        let t1 = build_ntlm_type1();
        assert!(t1.starts_with("NTLM "));
        let t1_bytes = base64_decode(t1.strip_prefix("NTLM ").unwrap()).unwrap();
        assert_eq!(&t1_bytes[0..8], b"NTLMSSP\0");
        assert_eq!(u32::from_le_bytes(t1_bytes[8..12].try_into().unwrap()), 1);

        // Synthesize a valid Type-2 Challenge
        let target = encode_utf16le("CORP");
        let mut t2 = Vec::new();
        t2.extend_from_slice(b"NTLMSSP\0");
        t2.extend_from_slice(&2u32.to_le_bytes());
        write_security_buffer(&mut t2, target.len(), 48);
        t2.extend_from_slice(&(NTLMSSP_NEGOTIATE_UNICODE | NTLMSSP_NEGOTIATE_NTLM).to_le_bytes());
        t2.extend_from_slice(&[0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef]); // server challenge
        t2.extend_from_slice(&[0u8; 8]); // reserved
        write_security_buffer(&mut t2, 0, 48); // empty target_info
        t2.extend_from_slice(&target);

        let parsed = parse_ntlm_type2(&base64_encode(&t2)).unwrap();
        assert_eq!(parsed.target_name, "CORP");
        assert_eq!(parsed.server_challenge, [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef]);

        let t3 = build_ntlm_type3(
            &parsed,
            "alice",
            "secret",
            None,
            "ADM-CLIENT",
            [0xaa; 8],
            133_000_000_000_000_000,
        );
        let t3_bytes = base64_decode(t3.strip_prefix("NTLM ").unwrap()).unwrap();
        assert_eq!(&t3_bytes[0..8], b"NTLMSSP\0");
        assert_eq!(u32::from_le_bytes(t3_bytes[8..12].try_into().unwrap()), 3);
        let user_slice = read_security_buffer(&t3_bytes, 36).unwrap();
        assert_eq!(decode_utf16le(user_slice), "alice");
        let dom_slice = read_security_buffer(&t3_bytes, 28).unwrap();
        assert_eq!(decode_utf16le(dom_slice), "CORP");
    }
}

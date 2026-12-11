use std::fmt;
use url::Url;

use super::{ProtocolProxies, ProxyConfig, ResolvedProxy};

/// Redact any embedded credentials (`user:pass@` -> `***@`) from a proxy URL before logging or broadcasting (ADR-0005).
pub fn redact_proxy_url(raw: &str) -> String {
    if let Ok(mut parsed) = Url::parse(raw) {
        if parsed.password().is_some() || !parsed.username().is_empty() {
            let _ = parsed.set_username("***");
            let _ = parsed.set_password(None);
            return parsed.to_string();
        }
        return raw.to_string();
    }
    if raw.contains('@') {
        return raw
            .split(';')
            .map(|part| {
                if let Some((k, v)) = part.split_once('=') {
                    if !k.contains("://") && v.contains('@') {
                        if let Some((_, rest)) = v.rsplit_once('@') {
                            return format!("{k}=***@{rest}");
                        }
                    }
                }
                match part.rsplit_once('@') {
                    Some((_, rest)) if !rest.is_empty() => format!("***@{rest}"),
                    _ => part.to_string(),
                }
            })
            .collect::<Vec<_>>()
            .join(";");
    }
    raw.to_string()
}

fn redact_opt(opt: &Option<String>) -> Option<String> {
    opt.as_deref().map(redact_proxy_url)
}

impl fmt::Debug for ProtocolProxies {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProtocolProxies")
            .field("http", &redact_opt(&self.http))
            .field("https", &redact_opt(&self.https))
            .field("ftp", &redact_opt(&self.ftp))
            .field("socks5", &redact_opt(&self.socks5))
            .finish()
    }
}

impl fmt::Debug for ProxyConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::System => f.write_str("System"),
            Self::Direct => f.write_str("Direct"),
            Self::Custom(url) => f.debug_tuple("Custom").field(&redact_proxy_url(url)).finish(),
            Self::PerProtocol(pp) => f.debug_tuple("PerProtocol").field(pp).finish(),
            Self::Pac { source, script } => f
                .debug_struct("Pac")
                .field("source", &redact_proxy_url(source))
                .field(
                    "script",
                    &script.as_ref().map(|s| format!("<{} bytes>", s.len())),
                )
                .finish(),
        }
    }
}

impl fmt::Debug for ResolvedProxy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedProxy")
            .field("url", &redact_opt(&self.url))
            .field("source", &self.source)
            .field(
                "pac_script",
                &self
                    .pac_script
                    .as_ref()
                    .map(|s| format!("<{} bytes>", s.len())),
            )
            .field("per_protocol", &self.per_protocol)
            .finish()
    }
}

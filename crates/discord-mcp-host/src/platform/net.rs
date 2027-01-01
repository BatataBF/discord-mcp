use std::env;

use super::{HOST, SECRET_ENV_VARS};

pub fn strip_secret_env(cmd: &mut tokio::process::Command) {
    for var in SECRET_ENV_VARS {
        cmd.env_remove(var);
    }
}

fn is_disallowed_ipv4(v4: std::net::Ipv4Addr) -> bool {
    v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_broadcast()
        || v4.is_multicast()
        || (v4.octets()[0] == 100 && (64..=127).contains(&v4.octets()[1]))
}

pub fn is_disallowed_remote_host(url: &reqwest::Url) -> bool {
    if !url.username().is_empty() || url.password().is_some() {
        return true;
    }
    let Some(host) = url.host_str() else {
        return true;
    };
    let lower = host.trim_matches(['[', ']']).to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
    {
        return true;
    }
    if let Ok(ip) = lower.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => is_disallowed_ipv4(v4),
            std::net::IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || v6.is_unique_local()
                    || v6.is_unicast_link_local()
                    || v6.to_ipv4_mapped().is_some_and(is_disallowed_ipv4)
            }
        };
    }
    false
}

pub async fn read_bounded_stream<R: tokio::io::AsyncRead + Unpin>(
    mut reader: R,
    max_bytes: usize,
) -> Vec<u8> {
    use tokio::io::AsyncReadExt;
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    while out.len() < max_bytes {
        match reader.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let take = (max_bytes - out.len()).min(n);
                out.extend_from_slice(&buf[..take]);
            }
        }
    }
    out
}

pub fn bridge_port() -> u16 {
    env::var("ORCA_BRIDGE_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(7842)
}

pub fn bridge_base_url() -> String {
    let configured = env::var("SUNBIRD_ORCA_BRIDGE").unwrap_or_default();
    let fallback = format!("http://{HOST}:{}", bridge_port());
    let candidate = configured.trim().trim_end_matches('/');
    if candidate.is_empty() || !is_loopback_http_url(candidate) {
        fallback
    } else {
        candidate.to_owned()
    }
}

pub fn is_loopback_http_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "http"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || parsed.path() != "/"
        || parsed.port() == Some(0)
    {
        return false;
    }
    matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
}

use axum::http::HeaderMap;

pub(super) fn is_loopback_origin(raw: &str) -> bool {
    reqwest::Url::parse(raw).ok().is_some_and(|origin| {
        matches!(origin.scheme(), "http" | "https")
            && matches!(origin.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
            && origin.username().is_empty()
            && origin.password().is_none()
            && origin.path() == "/"
            && origin.query().is_none()
            && origin.fragment().is_none()
    })
}

pub(super) fn is_loopback_host_header(raw: &str) -> bool {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("[::1]") {
        return rest.is_empty()
            || rest
                .strip_prefix(':')
                .is_some_and(|p| p.parse::<u16>().is_ok_and(|n| n > 0));
    }
    let (host, port) = match trimmed.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (trimmed, None),
    };
    (host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1")
        && port.is_none_or(|p| p.parse::<u16>().is_ok_and(|n| n > 0))
}

pub(super) fn accept_includes(headers: &HeaderMap, wanted: &[&str]) -> bool {
    headers
        .get("accept")
        .and_then(|header| header.to_str().ok())
        .is_some_and(|value| {
            value.split(',').any(|entry| {
                let media = entry.split(';').next().unwrap_or("").trim();
                wanted.iter().any(|w| media.eq_ignore_ascii_case(w))
            })
        })
}

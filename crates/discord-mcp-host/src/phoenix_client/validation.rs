use serde_json::Value;

pub(super) fn req_snowflake<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|v| crate::platform::is_snowflake(v))
        .ok_or_else(|| format!("{key} must be a Discord snowflake"))
}

pub(super) fn opt_snowflake<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_str()
            .filter(|v| crate::platform::is_snowflake(v))
            .map(Some)
            .ok_or_else(|| format!("{key} must be a Discord snowflake")),
    }
}

pub(super) fn req_nonempty<'a>(args: &'a Value, key: &str, max: usize) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty() && v.chars().count() <= max)
        .ok_or_else(|| format!("{key} must be a non-empty string (max {max} characters)"))
}

pub(super) fn opt_str_max<'a>(
    args: &'a Value,
    key: &str,
    max: usize,
) -> Result<Option<&'a str>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_str()
            .filter(|v| v.chars().count() <= max)
            .map(Some)
            .ok_or_else(|| format!("{key} must be a string (max {max} characters)")),
    }
}

fn is_disallowed_remote_host(parsed: &reqwest::Url) -> bool {
    crate::platform::is_disallowed_remote_host(parsed)
}

pub(super) fn req_http_url<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    let url = req_nonempty(args, key, 2048)?;
    let parsed = reqwest::Url::parse(url).map_err(|_| format!("{key} must be a valid URL"))?;
    if !matches!(parsed.scheme(), "http" | "https") || is_disallowed_remote_host(&parsed) {
        return Err(format!("{key} must use a public http or https URL"));
    }
    Ok(url)
}

pub(super) fn req_open_url<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    let url = req_nonempty(args, key, 2048)?;
    if url.starts_with("discord://") && !url.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Ok(url);
    }
    req_http_url(args, key)
}

pub(super) fn req_code<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    let code = req_nonempty(args, key, 64)?;
    if !code
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(format!("Invalid {key}"));
    }
    Ok(code)
}

pub(super) fn req_object(args: &Value, key: &str) -> Result<Value, String> {
    args.get(key)
        .filter(|v| v.is_object())
        .cloned()
        .ok_or_else(|| format!("{key} must be a JSON object"))
}

pub(super) fn req_confirm(args: &Value, msg: &str) -> Result<(), String> {
    if args.get("confirm").and_then(Value::as_bool) != Some(true) {
        return Err(msg.into());
    }
    Ok(())
}

pub(super) fn req_snowflake_list(
    args: &Value,
    key: &str,
    min: usize,
    max: usize,
) -> Result<Vec<Value>, String> {
    let list = args
        .get(key)
        .and_then(Value::as_array)
        .filter(|a| a.len() >= min && a.len() <= max)
        .ok_or_else(|| format!("{key} must be an array of {min} to {max} Discord snowflakes"))?;
    if !list
        .iter()
        .all(|id| id.as_str().is_some_and(crate::platform::is_snowflake))
    {
        return Err(format!("{key} must contain Discord snowflakes"));
    }
    Ok(list.clone())
}

pub(super) fn req_user_or_me<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    let raw = req_nonempty(args, key, 22)?;
    if raw == "@me" || crate::platform::is_snowflake(raw) {
        Ok(raw)
    } else {
        Err(format!("{key} must be @me or a Discord snowflake"))
    }
}

pub(super) fn req_https_url<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    let url = req_nonempty(args, key, 2048)?;
    let parsed = reqwest::Url::parse(url).map_err(|_| format!("{key} must be a valid URL"))?;
    if parsed.scheme() != "https" || is_disallowed_remote_host(&parsed) {
        return Err(format!("{key} must use a public https URL"));
    }
    Ok(url)
}

pub(super) fn req_emoji(args: &Value) -> Result<String, String> {
    let raw = req_nonempty(args, "emoji", 128)?.trim();
    if matches!(raw, "." | "..")
        || raw.contains(['/', '\\'])
        || raw.bytes().any(|b| b.is_ascii_control())
    {
        return Err("emoji contains invalid path characters".into());
    }
    Ok(crate::platform::pct_encode(raw))
}

pub(super) fn req_webhook_token<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    let tok = req_nonempty(args, key, 256)?;
    if tok == "."
        || tok.contains("..")
        || !tok
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(format!("{key} contains invalid path characters"));
    }
    Ok(tok)
}

pub(super) fn phoenix_compat_webhook_path(args: &Value, flavor: &str) -> Result<String, String> {
    let wid = req_snowflake(args, "webhook_id")?;
    let tok = req_webhook_token(args, "token")?;
    let mut query = Vec::new();
    if let Some(wait) = args.get("wait").and_then(Value::as_bool) {
        query.push(format!("wait={wait}"));
    }
    if let Some(tid) = opt_snowflake(args, "thread_id")? {
        query.push(format!("thread_id={tid}"));
    }
    let suffix = if query.is_empty() {
        String::new()
    } else {
        format!("?{}", query.join("&"))
    };
    Ok(format!("/webhooks/{wid}/{tok}/{flavor}{suffix}"))
}

pub(super) fn phoenix_webhook_msg_path(
    args: &Value,
    allow_components: bool,
) -> Result<String, String> {
    let wid = req_snowflake(args, "webhook_id")?;
    let tok = req_webhook_token(args, "token")?;
    let mid = req_snowflake(args, "message_id")?;
    let mut query = Vec::new();
    if let Some(tid) = opt_snowflake(args, "thread_id")? {
        query.push(format!("thread_id={tid}"));
    }
    if allow_components {
        if let Some(wc) = args.get("with_components").and_then(Value::as_bool) {
            query.push(format!("with_components={wc}"));
        }
    }
    let suffix = if query.is_empty() {
        String::new()
    } else {
        format!("?{}", query.join("&"))
    };
    Ok(format!("/webhooks/{wid}/{tok}/messages/{mid}{suffix}"))
}

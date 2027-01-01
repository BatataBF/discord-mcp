pub fn is_safe_readonly_sql(sql: &str) -> bool {
    let trimmed = sql.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return false;
    }
    if trimmed
        .bytes()
        .any(|b| (b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r')) || b == 0x7f)
    {
        return false;
    }
    // Strip single-quoted SQL string literals (respecting '' escapes) before checking
    // statement separators, comments, and forbidden SQL keywords.
    let mut stripped = String::with_capacity(trimmed.len());
    let mut chars = trimmed.chars().peekable();
    let mut in_quote = false;
    while let Some(ch) = chars.next() {
        if in_quote {
            if ch == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                } else {
                    in_quote = false;
                    stripped.push(' ');
                }
            }
        } else if ch == '\'' {
            in_quote = true;
            stripped.push(' ');
        } else {
            stripped.push(ch);
        }
    }
    if in_quote {
        return false;
    }
    if stripped.contains(';')
        || stripped.contains("--")
        || stripped.contains("/*")
        || stripped.contains("*/")
    {
        return false;
    }
    let normalized = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
    let upper = normalized.to_ascii_uppercase();
    if !upper.starts_with("SELECT ") {
        return false;
    }
    const FORBIDDEN: &[&str] = &[
        "INSERT",
        "UPDATE",
        "DELETE",
        "DROP",
        "ALTER",
        "CREATE",
        "REPLACE",
        "ATTACH",
        "DETACH",
        "PRAGMA",
        "VACUUM",
        "REINDEX",
        "BEGIN",
        "COMMIT",
        "ROLLBACK",
        "SAVEPOINT",
        "RELEASE",
        "WITH",
        "RECURSIVE",
        "ZEROBLOB",
        "RANDOMBLOB",
        "PRINTF",
        "FORMAT",
        "LOAD_EXTENSION",
    ];
    for word in upper.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
        if word.is_empty() {
            continue;
        }
        if FORBIDDEN.contains(&word) || word.starts_with("PRAGMA_") || word.starts_with("SQLITE_") {
            return false;
        }
    }
    true
}

use super::directives::is_valid_snowflake;

fn format_relative_time(ts: i64, now_secs: i64) -> String {
   let diff = ts.saturating_sub(now_secs);
   let abs = diff.unsigned_abs();
   let (n, unit) = if abs < 45 {
      return if diff >= 0 { "in a few seconds".into() } else { "just now".into() };
   } else if abs < 3_600 {
      ((abs / 60).max(1), "min")
   } else if abs < 86_400 {
      (abs / 3_600, "h")
   } else if abs < 86_400 * 30 {
      (abs / 86_400, "d")
   } else if abs < 86_400 * 365 {
      (abs / (86_400 * 30), "mo")
   } else {
      (abs / (86_400 * 365), "y")
   };
   if diff >= 0 {
      format!("in {n}{unit}")
   } else {
      format!("{n}{unit} ago")
   }
}

/// Format a Discord Unix timestamp (`<t:ts:style>`) supporting all 7 Discord styles
/// (`t`, `T`, `d`, `D`, `f`, `F`, `R`) using Howard Hinnant's civil calendar algorithm.
pub fn format_unix_timestamp(ts: i64, style: Option<char>, local_offset_secs: i64, now_secs: i64) -> String {
   if style == Some('R') && now_secs > 0 {
      return format_relative_time(ts, now_secs);
   }
   let adjusted = ts.saturating_add(local_offset_secs);
   let days = adjusted.div_euclid(86_400);
   let secs_of_day = adjusted.rem_euclid(86_400);
   let hour = secs_of_day / 3_600;
   let minute = (secs_of_day % 3_600) / 60;
   let second = secs_of_day % 60;

   let z = days + 719_468;
   let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
   let doe = (z - era * 146_097) as u64;
   let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
   let y = (yoe as i64) + era * 400;
   let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
   let mp = (5 * doy + 2) / 153;
   let day = doy - (153 * mp + 2) / 5 + 1;
   let month = if mp < 10 { mp + 3 } else { mp - 9 };
   let year = if month <= 2 { y + 1 } else { y };

   const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
   const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
   let m_name = MONTHS.get((month as usize).saturating_sub(1)).copied().unwrap_or("???");
   let w_name = WEEKDAYS[days.rem_euclid(7) as usize];

   match style {
      Some('t') => format!("{hour:02}:{minute:02}"),
      Some('T') => format!("{hour:02}:{minute:02}:{second:02}"),
      Some('d') => format!("{year:04}-{month:02}-{day:02}"),
      Some('D') => format!("{day:02} {m_name} {year:04}"),
      Some('F') => format!("{w_name}, {day:02} {m_name} {year:04} {hour:02}:{minute:02}"),
      _ => format!("{day:02} {m_name} {year:04} {hour:02}:{minute:02}"),
   }
}

/// Resolve all Discord-specific markup (`<@id>`, `<@!id>`, `<#id>`, `<@&id>`, `</cmd:id>`,
/// `<id:...>`, `<t:ts:style>`, `<:emoji:id>`, `<a:emoji:id>`, `<https://...>`, `||spoiler||`).
pub fn resolve_discord_syntax(
   input: &str,
   users: &[(String, String)],
   channels: &[(String, String)],
   roles: &[(String, String)],
   local_offset_secs: i64,
   now_secs: i64,
) -> String {
   let mut out = String::with_capacity(input.len());
   let bytes = input.as_bytes();
   let mut i = 0;

   while i < bytes.len() {
      // ||spoiler||
      if i + 1 < bytes.len() && bytes[i] == b'|' && bytes[i + 1] == b'|' {
         if let Some(end) = input[i + 2..].find("||") {
            let inner = &input[i + 2..i + 2 + end];
            out.push_str(&resolve_discord_syntax(inner, users, channels, roles, local_offset_secs, now_secs));
            i = i + 2 + end + 2;
            continue;
         }
      }

      if bytes[i] == b'<' {
         if let Some(close_rel) = input[i + 1..].find('>') {
            let token = &input[i + 1..i + 1 + close_rel];
            // <https://...> or <http://...> (suppressed-embed link)
            if (token.starts_with("https://") || token.starts_with("http://")) && !token.contains(char::is_whitespace) {
               out.push_str(token);
               i = i + 1 + close_rel + 1;
               continue;
            }
            // <t:1771185600:f> or <t:1771185600>
            if let Some(rest) = token.strip_prefix("t:") {
               let (ts_str, style) = match rest.split_once(':') {
                  Some((a, b)) => (a, b.chars().next()),
                  None => (rest, None),
               };
               if let Ok(ts) = ts_str.parse::<i64>() {
                  out.push_str(&format_unix_timestamp(ts, style, local_offset_secs, now_secs));
                  i = i + 1 + close_rel + 1;
                  continue;
               }
            }
            // </command:id> or </group subcommand:id>
            if let Some(rest) = token.strip_prefix('/') {
               if let Some((cmd, id)) = rest.rsplit_once(':') {
                  if !cmd.is_empty() && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                     out.push('/');
                     out.push_str(cmd);
                     i = i + 1 + close_rel + 1;
                     continue;
                  }
               }
            }
            // Guild navigation mentions (<id:customize>, <id:browse>, <id:guide>, <id:linked-roles>, <id:home>)
            if let Some(nav) = token.strip_prefix("id:") {
               let label = match nav {
                  "customize" => Some("#Channels & Roles"),
                  "browse" => Some("#Browse Channels"),
                  "guide" => Some("#Server Guide"),
                  "linked-roles" => Some("#Linked Roles"),
                  "home" => Some("#Home"),
                  _ => None,
               };
               if let Some(l) = label {
                  out.push_str(l);
                  i = i + 1 + close_rel + 1;
                  continue;
               }
            }
            // <@&role_id>
            if let Some(id) = token.strip_prefix("@&") {
               if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                  if let Some((_, name)) = roles.iter().find(|(k, _)| k == id) {
                     out.push('@');
                     out.push_str(name);
                  } else {
                     out.push_str("@role");
                  }
                  i = i + 1 + close_rel + 1;
                  continue;
               }
            }
            // <@user_id> or <@!user_id>
            if let Some(id) = token.strip_prefix("@!").or_else(|| token.strip_prefix('@')) {
               if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                  if let Some((_, name)) = users.iter().find(|(k, _)| k == id) {
                     out.push('@');
                     out.push_str(name);
                  } else {
                     out.push_str("@user");
                  }
                  i = i + 1 + close_rel + 1;
                  continue;
               }
            }
            // <#channel_id>
            if let Some(id) = token.strip_prefix('#') {
               if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                  if let Some((_, name)) = channels.iter().find(|(k, _)| k == id) {
                     if name.starts_with('@') {
                        out.push_str(name);
                     } else {
                        out.push('#');
                        out.push_str(name);
                     }
                  } else {
                     out.push_str("#channel");
                  }
                  i = i + 1 + close_rel + 1;
                  continue;
               }
            }
            // <:name:id> or <a:name:id>
            if let Some(rest) = token.strip_prefix("a:").or_else(|| token.strip_prefix(':')) {
               if let Some((name, id)) = rest.split_once(':') {
                  if !name.is_empty() && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                     out.push(':');
                     out.push_str(name);
                     out.push(':');
                     i = i + 1 + close_rel + 1;
                     continue;
                  }
               }
            }
         }
      }

      let Some(ch) = input[i..].chars().next() else { break };
      out.push(ch);
      i += ch.len_utf8();
   }
   out
}

/// Collect numeric Discord user, channel, and role IDs referenced in text.
pub fn collect_mention_ids(input: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
   let mut user_ids = Vec::new();
   let mut channel_ids = Vec::new();
   let mut role_ids = Vec::new();
   let mut rest = input;
   while let Some(open) = rest.find('<') {
      rest = &rest[open + 1..];
      let Some(close) = rest.find('>') else { break };
      let raw_token = &rest[..close];
      // If an unclosed `<` preceded a real `<@id>` token (e.g. `a < b <@123...>`),
      // evaluate only the innermost `<...>` span.
      let token = raw_token.rsplit_once('<').map_or(raw_token, |(_, tail)| tail);
      if let Some(id) = token.strip_prefix("@&") {
         if is_valid_snowflake(id) && !role_ids.iter().any(|r| r == id) {
            role_ids.push(id.to_owned());
         }
      } else if let Some(id) = token.strip_prefix("@!").or_else(|| token.strip_prefix('@')) {
         if is_valid_snowflake(id) && !user_ids.iter().any(|u| u == id) {
            user_ids.push(id.to_owned());
         }
      } else if let Some(id) = token.strip_prefix('#') {
         if is_valid_snowflake(id) && !channel_ids.iter().any(|c| c == id) {
            channel_ids.push(id.to_owned());
         }
      }
      rest = &rest[close + 1..];
   }
   (user_ids, channel_ids, role_ids)
}


/// If `s` starts with a single- or double-backtick inline code span, returns
/// `(full_span, inner_content, remainder_after_span)`.
fn split_backtick_span(s: &str) -> Option<(&str, &str, &str)> {
   let delim = if s.starts_with("``") {
      "``"
   } else if s.starts_with('`') {
      "`"
   } else {
      return None;
   };
   let after_open = &s[delim.len()..];
   let rel_end = after_open.find(delim)?;
   let full_len = delim.len() + rel_end + delim.len();
   Some((&s[..full_len], &after_open[..rel_end], &s[full_len..]))
}

/// Unwrap accidental inline-code backticks around Discord syntax tokens
/// (e.g., `` `<@123456789012345678>` `` -> `<@123456789012345678>`), skipping
/// fenced code blocks so real code examples stay untouched.
pub fn unwrap_backticked_discord_tokens(input: &str) -> String {
   let mut out = String::with_capacity(input.len());
   let mut in_fence = false;
   for (line_idx, line) in input.split('\n').enumerate() {
      if line_idx > 0 {
         out.push('\n');
      }
      if line.trim_start().starts_with("```") {
         in_fence = !in_fence;
         out.push_str(line);
         continue;
      }
      if in_fence {
         out.push_str(line);
         continue;
      }
      let mut rest = line;
      while let Some(pos) = rest.find('`') {
         out.push_str(&rest[..pos]);
         let at_tick = &rest[pos..];
         if let Some((_, inner, after)) = split_backtick_span(at_tick) {
            let trimmed = inner.trim();
            if is_discord_syntax_token(trimmed) {
               out.push_str(trimmed);
               rest = after;
               continue;
            }
         }
         out.push('`');
         rest = &at_tick[1..];
      }
      out.push_str(rest);
   }
   out
}

fn is_discord_syntax_token(inner: &str) -> bool {
   if inner == "@everyone" || inner == "@here" {
      return true;
   }
   let Some(body) = inner.strip_prefix('<').and_then(|s| s.strip_suffix('>')) else {
      return false;
   };
   if body.contains('<') || body.contains('>') || body.contains(char::is_whitespace) {
      return false;
   }
   if let Some(id) = body.strip_prefix("@&") {
      return is_valid_snowflake(id);
   }
   if let Some(id) = body.strip_prefix('@') {
      return is_valid_snowflake(id.strip_prefix('!').unwrap_or(id));
   }
   if let Some(id) = body.strip_prefix('#') {
      return is_valid_snowflake(id);
   }
   if let Some(t) = body.strip_prefix("t:") {
      let secs = t.split(':').next().unwrap_or("");
      return !secs.is_empty() && secs.parse::<i64>().is_ok();
   }
   if let Some(emoji) = body.strip_prefix("a:").or_else(|| body.strip_prefix(':')) {
      if let Some((name, id)) = emoji.split_once(':') {
         return !name.is_empty() && is_valid_snowflake(id);
      }
   }
   false
}

fn is_mention_boundary(after: &str) -> bool {
   let Some(ch) = after.chars().next() else {
      return true;
   };
   !ch.is_alphanumeric() && ch != '_'
}

fn match_entity_ci<'a>(rest: &str, entries: &'a [(String, String)]) -> Option<(&'a str, usize)> {
   for (id, name) in entries {
      if name.is_empty() || rest.len() < name.len() || !rest.is_char_boundary(name.len()) {
         continue;
      }
      if rest[..name.len()].eq_ignore_ascii_case(name) {
         let after = &rest[name.len()..];
         if is_mention_boundary(after) {
            return Some((id.as_str(), name.len()));
         }
      }
   }
   None
}

/// Upgrade plain or backticked `@Name`, `@&Role`, and `#channel` mentions
/// into native clickable Discord tags (`<@ID>`, `<@&ID>`, `<#ID>`) whenever
/// they match a cached entity, skipping fenced code blocks.
fn upgrade_plain_mentions_to_tags(
   input: &str,
   users: &[(String, String)],
   channels: &[(String, String)],
   roles: &[(String, String)],
   cached_users: &[String],
   cached_channels: &[String],
   cached_roles: &[String],
) -> String {
   let mut c_users: Vec<(String, String)> = users
      .iter()
      .filter(|(id, name)| !name.trim().is_empty() && cached_users.iter().any(|c| c == id))
      .map(|(id, name)| (id.clone(), name.trim_start_matches('@').trim().to_owned()))
      .collect();
   c_users.sort_by(|a, b| b.1.len().cmp(&a.1.len()));

   let mut c_roles: Vec<(String, String)> = roles
      .iter()
      .filter(|(id, name)| !name.trim().is_empty() && cached_roles.iter().any(|c| c == id))
      .map(|(id, name)| (id.clone(), name.trim_start_matches('@').trim().to_owned()))
      .collect();
   c_roles.sort_by(|a, b| b.1.len().cmp(&a.1.len()));

   let mut c_channels: Vec<(String, String)> = channels
      .iter()
      .filter(|(id, name)| !name.trim().is_empty() && cached_channels.iter().any(|c| c == id))
      .map(|(id, name)| (id.clone(), name.trim_start_matches('#').trim().to_owned()))
      .collect();
   c_channels.sort_by(|a, b| b.1.len().cmp(&a.1.len()));

   if c_users.is_empty() && c_roles.is_empty() && c_channels.is_empty() {
      return input.to_owned();
   }

   let try_tag = |s: &str| -> Option<(String, usize)> {
      if let Some(rest) = s.strip_prefix("@&") {
         if let Some((id, n)) = match_entity_ci(rest, &c_roles) {
            return Some((format!("<@&{id}>"), 2 + n));
         }
      } else if let Some(rest) = s.strip_prefix('@') {
         if let Some((id, n)) = match_entity_ci(rest, &c_users) {
            return Some((format!("<@{id}>"), 1 + n));
         }
         if let Some((id, n)) = match_entity_ci(rest, &c_roles) {
            return Some((format!("<@&{id}>"), 1 + n));
         }
      } else if let Some(rest) = s.strip_prefix('#') {
         if let Some((id, n)) = match_entity_ci(rest, &c_channels) {
            return Some((format!("<#{id}>"), 1 + n));
         }
      }
      None
   };

   let mut out = String::with_capacity(input.len() + 32);
   let mut in_fence = false;
   for (line_idx, line) in input.split('\n').enumerate() {
      if line_idx > 0 {
         out.push('\n');
      }
      if line.trim_start().starts_with("```") {
         in_fence = !in_fence;
         out.push_str(line);
         continue;
      }
      if in_fence {
         out.push_str(line);
         continue;
      }
      let bytes = line.as_bytes();
      let mut i = 0usize;
      while i < bytes.len() {
         if bytes[i] == b'`' {
            let ticks = if line[i..].starts_with("``") { 2 } else { 1 };
            let rest = &line[i + ticks..];
            if let Some(rel_end) = rest.find(&line[i..i + ticks]) {
               let inner = rest[..rel_end].trim();
               if let Some((tag, consumed)) = try_tag(inner) {
                  if consumed == inner.len() {
                     out.push_str(&tag);
                     i += ticks + rel_end + ticks;
                     continue;
                  }
               }
               // Preserve non-mention inline code spans verbatim without upgrading inside them
               out.push_str(&line[i..i + ticks + rel_end + ticks]);
               i += ticks + rel_end + ticks;
               continue;
            }
         }
         let prev_char = if i == 0 { None } else { line[..i].chars().next_back() };
         let prev_ok = prev_char.is_none_or(|c| {
            !c.is_alphanumeric()
               && !matches!(c, '_' | '<' | '/' | '.' | '?' | '&' | '=' | ':')
         });
         if prev_ok && matches!(bytes[i], b'@' | b'#') {
            if let Some((tag, consumed)) = try_tag(&line[i..]) {
               out.push_str(&tag);
               i += consumed;
               continue;
            }
         }
         let Some(ch) = line[i..].chars().next() else { break };
         out.push(ch);
         i += ch.len_utf8();
      }
   }
   out
}

/// Prepare Discord Markdown for Sunbird's native `create_markup` renderer:
/// 1. Unwraps accidental backticks around Discord tokens (`` `<@id>` `` -> `<@id>`).
/// 2. Upgrades plain/backticked `@Name`, `@&Role`, and `#channel` mentions
///    to real clickable `<@id>`, `<@&id>`, `<#id>` tags when cached.
/// 3. Preserves native `<@id>`, `<#id>`, `<@&id>` when verified in Phoenix's
///    SQLite cache so GPUI renders real clickable profile/channel pills and role colors.
/// 4. Falls back to readable `@Name` / `#channel` / `@Role` for IDs resolved only
///    via API so `@unknown-user` or raw snowflakes never appear.
/// 5. Keeps `<t:...>`, `<:emoji:id>`, `<a:emoji:id>`, `</cmd:id>`, `||spoiler||`,
///    and code blocks intact for native Discord GPUI rendering.
pub struct DiscordMarkupEntities<'a> {
   pub users: &'a [(String, String)],
   pub channels: &'a [(String, String)],
   pub roles: &'a [(String, String)],
   pub cached_users: &'a [String],
   pub cached_channels: &'a [String],
   pub cached_roles: &'a [String],
}

pub fn resolve_discord_syntax_for_markup(
   input: &str,
   entities: &DiscordMarkupEntities<'_>,
) -> String {
   let DiscordMarkupEntities {
      users,
      channels,
      roles,
      cached_users,
      cached_channels,
      cached_roles,
   } = *entities;
   let unwrapped = unwrap_backticked_discord_tokens(input);
   let unwrapped = upgrade_plain_mentions_to_tags(
      &unwrapped,
      users,
      channels,
      roles,
      cached_users,
      cached_channels,
      cached_roles,
   );
   let mut out = String::with_capacity(unwrapped.len());
   let mut in_fence = false;
   for (line_idx, line) in unwrapped.split('\n').enumerate() {
      if line_idx > 0 {
         out.push('\n');
      }
      if line.trim_start().starts_with("```") {
         in_fence = !in_fence;
         out.push_str(line);
         continue;
      }
      if in_fence {
         out.push_str(line);
         continue;
      }
      let mut rest = line;
      while let Some(pos) = rest.find(['`', '<']) {
         out.push_str(&rest[..pos]);
         let at_tok = &rest[pos..];
         if let Some((span, _, after)) = split_backtick_span(at_tok) {
            out.push_str(span);
            rest = after;
            continue;
         }
         if let Some(after_open) = at_tok.strip_prefix('<') {
            if let Some((token, after_close)) = after_open.split_once('>') {
               let raw_tag = &at_tok[..token.len() + 2];
               if let Some(id) = token.strip_prefix("@&").filter(|s| is_valid_snowflake(s)) {
                  if cached_roles.iter().any(|c| c == id) {
                     out.push_str(raw_tag);
                  } else if let Some((_, name)) = roles.iter().find(|(k, _)| k == id) {
                     if !name.starts_with('@') {
                        out.push('@');
                     }
                     out.push_str(name);
                  } else {
                     out.push_str("@role");
                  }
                  rest = after_close;
                  continue;
               }
               if let Some(raw_id) = token.strip_prefix('@') {
                  let id = raw_id.strip_prefix('!').unwrap_or(raw_id);
                  if is_valid_snowflake(id) {
                     if cached_users.iter().any(|c| c == id) {
                        out.push_str("<@");
                        out.push_str(id);
                        out.push('>');
                     } else if let Some((_, name)) = users.iter().find(|(k, _)| k == id) {
                        out.push('@');
                        out.push_str(name);
                     } else {
                        out.push_str("@user-");
                        out.push_str(id);
                     }
                     rest = after_close;
                     continue;
                  }
               }
               if let Some(id) = token.strip_prefix('#').filter(|s| is_valid_snowflake(s)) {
                  if cached_channels.iter().any(|c| c == id) {
                     out.push_str(raw_tag);
                  } else if let Some((_, name)) = channels.iter().find(|(k, _)| k == id) {
                     if !name.starts_with('@') {
                        out.push('#');
                     }
                     out.push_str(name);
                  } else {
                     out.push_str("#channel-");
                     out.push_str(id);
                  }
                  rest = after_close;
                  continue;
               }
            }
         }
         let Some(ch) = at_tok.chars().next() else { break };
         out.push(ch);
         rest = &at_tok[ch.len_utf8()..];
      }
      out.push_str(rest);
   }
   out
}


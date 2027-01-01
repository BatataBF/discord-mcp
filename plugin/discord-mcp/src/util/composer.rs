/// Active interactive autocomplete trigger detected at the end of the composer input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerKind {
   Slash,
   User,
   Role,
   Channel,
}

/// Detects an active `/`, `@`, `@&`, or `#` completion token at the end
/// of `input`, returning `(byte_start, kind, query)`.
pub fn extract_active_trigger(input: &str) -> Option<(usize, TriggerKind, String)> {
   if input.is_empty() {
      return None;
   }
   // `/` slash command only triggers on the first non-whitespace token
   let leading = input.len() - input.trim_start().len();
   if let Some(rest) = input[leading..].strip_prefix('/') {
      if !rest.contains(char::is_whitespace) {
         return Some((leading, TriggerKind::Slash, rest.to_owned()));
      }
      return None;
   }
   // Scan backward to the last whitespace boundary
   let start = input
      .rfind(char::is_whitespace)
      .map(|idx| idx + input[idx..].chars().next().map_or(1, char::len_utf8))
      .unwrap_or(0);
   let token = &input[start..];
   if let Some(q) = token.strip_prefix("@&") {
      return Some((start, TriggerKind::Role, q.to_owned()));
   }
   if let Some(q) = token.strip_prefix('@') {
      return Some((start, TriggerKind::User, q.to_owned()));
   }
   if let Some(q) = token.strip_prefix('#') {
      return Some((start, TriggerKind::Channel, q.to_owned()));
   }
   None
}

/// Replace the active trigger starting at `trigger_start` with `replacement` + trailing space.
pub fn apply_autocomplete_pick(input: &str, trigger_start: usize, replacement: &str) -> String {
   let safe = trigger_start.min(input.len());
   let prefix = if input.is_char_boundary(safe) {
      &input[..safe]
   } else {
      ""
   };
   let mut out = String::with_capacity(prefix.len() + replacement.len() + 1);
   out.push_str(prefix);
   out.push_str(replacement);
   if !replacement.ends_with(' ') {
      out.push(' ');
   }
   out
}

/// Remove the trailing `@`, `@&`, or `#` trigger fragment from `input` when a
/// Discord entity pill is attached directly to the composer (avoids duplicating
/// `@Name` both as a styled pill and as plain text in the input box).
pub fn strip_trigger_from_input(input: &str, trigger_start: usize) -> String {
   let safe = trigger_start.min(input.len());
   let prefix = if input.is_char_boundary(safe) {
      &input[..safe]
   } else {
      ""
   };
   let trimmed = prefix.trim_end();
   if trimmed.is_empty() {
      String::new()
   } else {
      format!("{trimmed} ")
   }
}

/// Combine attached composer mention pills (`wire` tags like `<@id>`, `<#id>`,
/// `<@&id>`) with the typed text into a single wire message.
pub fn compose_with_attached_mentions(text: &str, attached: &[(String, String)]) -> String {
   let expanded = expand_composer_mentions(text, attached);
   let trimmed = expanded.trim();
   let mut missing_tags = Vec::new();
   for (_, wire) in attached {
      if !wire.is_empty() && !trimmed.contains(wire.as_str()) {
         missing_tags.push(wire.as_str());
      }
   }
   if missing_tags.is_empty() {
      return trimmed.to_owned();
   }
   let prefix = missing_tags.join(" ");
   if trimmed.is_empty() {
      prefix
   } else {
      format!("{prefix} {trimmed}")
   }
}

/// Expand display mention tokens (`@Alice`, `#general`, `@&Admins`) bound via autocomplete
/// into real Discord wire tags (`<@123>`, `<#456>`, `<@&789>`), longest token first.
pub fn expand_composer_mentions(text: &str, bindings: &[(String, String)]) -> String {
   if bindings.is_empty() || text.is_empty() {
      return text.to_owned();
   }
   let mut sorted: Vec<(&str, &str)> = bindings
      .iter()
      .filter(|(k, v)| !k.is_empty() && !v.is_empty())
      .map(|(k, v)| (k.as_str(), v.as_str()))
      .collect();
   sorted.sort_by(|a, b| b.0.len().cmp(&a.0.len()));

   let mut out = text.to_owned();
   for (display, wire) in sorted {
      let mut rebuilt = String::with_capacity(out.len() + 16);
      let mut rest = out.as_str();
      while let Some(pos) = rest.find(display) {
         let after_idx = pos + display.len();
         let before_ok = pos == 0
            || rest[..pos]
               .chars()
               .next_back()
               .is_none_or(|c| !c.is_alphanumeric() && c != '_' && c != '<');
         let after_ok = after_idx >= rest.len()
            || rest[after_idx..]
               .chars()
               .next()
               .is_none_or(|c| !c.is_alphanumeric() && c != '_' && c != '-');
         rebuilt.push_str(&rest[..pos]);
         if before_ok && after_ok {
            rebuilt.push_str(wire);
         } else {
            rebuilt.push_str(display);
         }
         rest = &rest[after_idx..];
      }
      rebuilt.push_str(rest);
      out = rebuilt;
   }
   out
}


/// A retained history may start with the answer to an expired question.
pub fn conversation_starts<'a>(roles: impl Iterator<Item = &'a str>) -> Vec<usize> {
   roles.enumerate()
      .filter(|(index, role)| *index == 0 || *role == "user")
      .map(|(index, _)| index)
      .collect()
}

/// Discord-style fuzzy ranking score (lower is better, `None` means no match).
/// Score bands: 0 = exact, 10..=90 = prefix, 100..=300 = word-prefix,
/// 400..=700 = substring, 1000..=1800 = ordered subsequence.
pub fn fuzzy_match_score(needle: &str, candidate: &str) -> Option<u32> {
   let n = needle.trim().to_ascii_lowercase();
   if n.is_empty() {
      return Some(0);
   }
   let c = candidate.to_ascii_lowercase();
   if c.is_empty() {
      return None;
   }
   if c == n {
      return Some(0);
   }
   if c.starts_with(&n) {
      return Some(10 + (c.len().saturating_sub(n.len())).min(80) as u32);
   }
   // Word-boundary prefix match (after space, _, -, ., /, |)
   for (idx, _) in c.match_indices(&n) {
      if idx == 0 {
         return Some(10);
      }
      let prev = c[..idx].chars().next_back().unwrap_or(' ');
      if matches!(prev, ' ' | '_' | '-' | '.' | '/' | '|' | '(' | '[' | ':') {
         return Some(100 + idx.min(200) as u32);
      }
   }
   if let Some(pos) = c.find(&n) {
      return Some(400 + pos.min(300) as u32);
   }
   // Ordered subsequence match (for example `@alx` matching `Alpha Index`)
   let mut n_chars = n.chars().peekable();
   let mut first_hit: Option<usize> = None;
   let mut last_hit: usize = 0;
   let mut gaps: u32 = 0;
   for (ci, ch) in c.chars().enumerate() {
      if n_chars.peek().is_some_and(|&nc| nc == ch) {
         if first_hit.is_none() {
            first_hit = Some(ci);
         } else if ci > last_hit + 1 {
            gaps = gaps.saturating_add((ci - last_hit - 1) as u32);
         }
         last_hit = ci;
         n_chars.next();
         if n_chars.peek().is_none() {
            break;
         }
      }
   }
   if n_chars.peek().is_none() {
      let span = last_hit.saturating_sub(first_hit.unwrap_or(0)) as u32;
      return Some(1_000 + gaps.min(400) + span.min(400));
   }
   None
}

/// Build the real Discord CDN avatar URL for a user (preferring guild avatar if present).
pub fn discord_avatar_url(
   guild_id: Option<&str>,
   user_id: &str,
   guild_avatar: Option<&str>,
   user_avatar: Option<&str>,
   discriminator: Option<&str>,
) -> String {
   if let (Some(gid), Some(ga)) = (
      guild_id.filter(|s| !s.is_empty()),
      guild_avatar.filter(|s| !s.is_empty()),
   ) {
      return format!("https://cdn.discordapp.com/guilds/{gid}/users/{user_id}/avatars/{ga}.png?size=64");
   }
   if let Some(ua) = user_avatar.filter(|s| !s.is_empty()) {
      return format!("https://cdn.discordapp.com/avatars/{user_id}/{ua}.png?size=64");
   }
   let idx = if let Some(d) = discriminator.filter(|s| !s.is_empty() && *s != "0") {
      d.parse::<u64>().map(|n| n % 5).unwrap_or(0)
   } else {
      user_id.parse::<u64>().map(|id| (id >> 22) % 6).unwrap_or(0)
   };
   format!("https://cdn.discordapp.com/embed/avatars/{idx}.png")
}


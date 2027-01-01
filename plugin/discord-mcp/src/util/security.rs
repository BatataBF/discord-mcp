use super::directives::percent_decode_path;

pub fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
   if s.len() <= max_bytes {
      return s;
   }
   let mut end = max_bytes;
   while end > 0 && !s.is_char_boundary(end) {
      end -= 1;
   }
   &s[..end]
}

pub fn url_encode(input: &str) -> String {
   const HEX: &[u8; 16] = b"0123456789ABCDEF";
   let mut out = String::with_capacity(input.len() + input.len() / 2);
   for b in input.bytes() {
      match b {
         b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
         _ => {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
         },
      }
   }
   out
}

pub fn encode_base64(input: &[u8]) -> String {
   const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
   let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
   for chunk in input.chunks(3) {
      let b0 = chunk[0] as u32;
      let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
      let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
      let n = (b0 << 16) | (b1 << 8) | b2;
      out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
      out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
      if chunk.len() > 1 {
         out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
      } else {
         out.push('=');
      }
      if chunk.len() > 2 {
         out.push(TABLE[(n & 0x3f) as usize] as char);
      } else {
         out.push('=');
      }
   }
   out
}

pub fn is_loopback_url(url: &str) -> bool {
   if url.len() > 256 || url.bytes().any(|b| b <= 0x20 || b == 0x7F) {
      return false;
   }
   if !url.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://")) {
      return false;
   }
   let rest = &url[7..];
   let (authority, path) = match rest.split_once('/') {
      Some((a, p)) => (a, p),
      None => (rest, ""),
   };
   if !path.is_empty() || authority.contains(['@', '?', '#']) {
      return false;
   }
   let (host, port) = if let Some(after_open) = authority.strip_prefix('[') {
      let Some((ipv6, tail)) = after_open.split_once(']') else {
         return false;
      };
      if ipv6 != "::1" {
         return false;
      }
      if tail.is_empty() {
         ("[::1]", None)
      } else if let Some(p) = tail.strip_prefix(':') {
         ("[::1]", Some(p))
      } else {
         return false;
      }
   } else {
      match authority.split_once(':') {
         Some((h, p)) => (h, Some(p)),
         None => (authority, None),
      }
   };
   if host != "127.0.0.1" && host != "[::1]" && !host.eq_ignore_ascii_case("localhost") {
      return false;
   }
   match port {
      None => true,
      Some(p) => {
         !p.is_empty()
            && !p.starts_with('0')
            && p.bytes().all(|b| b.is_ascii_digit())
            && p.parse::<u16>().is_ok_and(|port| port > 0)
      },
   }
}

pub fn is_safe_http_url(raw: &str, https_only: bool) -> bool {
   let trimmed = raw.trim();
   if trimmed.len() > 2048 || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7F) {
      return false;
   }
   let rest = if let Some(r) = trimmed.strip_prefix("https://") {
      r
   } else if !https_only {
      let Some(r) = trimmed.strip_prefix("http://") else {
         return false;
      };
      r
   } else {
      return false;
   };
   let host_port = rest.split(['/', '?', '#']).next().unwrap_or("");
   !host_port.is_empty() && !host_port.contains('@')
}

pub fn is_safe_jump_url(raw: &str) -> bool {
   let trimmed = raw.trim();
   if trimmed.len() > 2048 || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7F) {
      return false;
   }
   if let Some(rest) = trimmed.strip_prefix("discord://-/channels/") {
      return !rest.is_empty();
   }
   is_safe_http_url(trimmed, false)
}

pub fn is_safe_theme_filename(name: &str) -> bool {
   let trimmed = name.trim();
   !trimmed.is_empty()
      && trimmed.len() <= 255
      && trimmed != "."
      && trimmed != ".."
      && !trimmed.contains(['/', '\\', '\0'])
      && !trimmed.contains("..")
      && !trimmed.bytes().any(|b| b < 0x20 || b == 0x7F)
}

pub fn is_channel_blocked(channel_id: &str, blocked_csv: &str) -> bool {
   let cid = channel_id.trim();
   if cid.is_empty() {
      return false;
   }
   blocked_csv
      .split(|c: char| c == ',' || c.is_whitespace())
      .map(str::trim)
      .any(|id| !id.is_empty() && id == cid)
}

pub fn path_hits_blocked_channel(path: &str, blocked_csv: &str) -> bool {
   let decoded = percent_decode_path(path).unwrap_or_else(|| path.to_owned());
   blocked_csv
      .split(|c: char| c == ',' || c.is_whitespace())
      .map(str::trim)
      .filter(|id| !id.is_empty())
      .any(|id| contains_digit_bounded_id(path, id) || contains_digit_bounded_id(&decoded, id))
}

fn contains_digit_bounded_id(haystack: &str, id: &str) -> bool {
   let bytes = haystack.as_bytes();
   let mut offset = 0usize;
   while let Some(rel) = haystack[offset..].find(id) {
      let start = offset + rel;
      let end = start + id.len();
      let before_ok = start == 0 || !bytes[start - 1].is_ascii_digit();
      let after_ok = end >= bytes.len() || !bytes[end].is_ascii_digit();
      if before_ok && after_ok {
         return true;
      }
      offset = start + 1;
   }
   false
}


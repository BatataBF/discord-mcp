use super::markdown::strip_inline_markdown;
use super::security::truncate_utf8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaItem {
   pub id:       u32,
   pub url:      String,
   pub label:    String,
   pub width:    u32,
   pub height:   u32,
   pub is_video: bool,
}

impl MediaItem {
   pub fn to_json(&self) -> serde_json::Value {
      serde_json::json!({
         "id": self.id,
         "url": self.url,
         "label": self.label,
         "width": self.width,
         "height": self.height,
         "is_video": self.is_video,
      })
   }

   pub fn from_json(v: &serde_json::Value) -> Option<Self> {
      let url = v.get("url")?.as_str()?.to_owned();
      if url.is_empty() {
         return None;
      }
      Some(Self {
         id:       v.get("id").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
         label:    v
            .get("label")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| friendly_link_label(&url)),
         url,
         width:    v.get("width").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
         height:   v.get("height").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
         is_video: v.get("is_video").and_then(|x| x.as_bool()).unwrap_or(false),
      })
   }
}

pub fn normalize_url_key(url: &str) -> String {
   let trimmed = url.trim().trim_end_matches('/');
   if let Some((scheme, rest)) = trimmed.split_once("://") {
      match rest.split_once('/') {
         Some((host, path)) => format!("{}://{}/{}", scheme.to_ascii_lowercase(), host.to_ascii_lowercase(), path),
         None => format!("{}://{}", scheme.to_ascii_lowercase(), rest.to_ascii_lowercase()),
      }
   } else {
      trimmed.to_ascii_lowercase()
   }
}

/// Canonical media key ignoring expiring Discord CDN query strings (`?ex=...&is=...&hm=...`)
/// and normalizing `media.discordapp.net` to `cdn.discordapp.com`.
pub fn canonical_media_key(url: &str) -> String {
   let base = url.trim().split(['?', '#']).next().unwrap_or(url).trim_end_matches('/');
   if let Some((scheme, rest)) = base.split_once("://") {
      match rest.split_once('/') {
         Some((host, path)) => {
            let h = host.to_ascii_lowercase();
            let norm_host = if h == "media.discordapp.net" {
               "cdn.discordapp.com"
            } else {
               h.as_str()
            };
            format!("{}://{}/{}", scheme.to_ascii_lowercase(), norm_host, path)
         },
         None => format!("{}://{}", scheme.to_ascii_lowercase(), rest.to_ascii_lowercase()),
      }
   } else {
      base.to_ascii_lowercase()
   }
}

/// Returns true for reaction GIF links (Tenor, Giphy, Klipy, or `.gif` media URLs).
pub fn is_gif_url(url: &str) -> bool {
   let lower = url.trim().to_ascii_lowercase();
   let path = lower.split(['?', '#']).next().unwrap_or(&lower);
   if path.ends_with(".gif") {
      return true;
   }
   let Some((_, rest)) = lower.split_once("://") else {
      return false;
   };
   let (host, tail) = rest.split_once('/').unwrap_or((rest, ""));
   matches!(
      host,
      "tenor.com"
         | "www.tenor.com"
         | "media.tenor.com"
         | "c.tenor.com"
         | "giphy.com"
         | "www.giphy.com"
         | "media.giphy.com"
         | "i.giphy.com"
         | "media0.giphy.com"
         | "media1.giphy.com"
         | "media2.giphy.com"
         | "media3.giphy.com"
         | "media4.giphy.com"
   ) || ((host == "klipy.com" || host == "www.klipy.com") && tail.starts_with("gifs/"))
}

/// Remove bare reaction-GIF URLs (Tenor, Giphy, Klipy, `.gif`) from channel message text.
pub fn strip_gif_urls(input: &str) -> String {
   let mut out_lines = Vec::new();
   for line in input.lines() {
      let mut kept = Vec::new();
      let mut removed = false;
      for word in line.split_whitespace() {
         let candidate = word.trim_matches(|c: char| matches!(c, '<' | '>' | '(' | ')' | ',' | ';'));
         if (candidate.starts_with("https://") || candidate.starts_with("http://")) && is_gif_url(candidate) {
            removed = true;
            continue;
         }
         kept.push(word);
      }
      if !removed {
         out_lines.push(line.to_owned());
      } else {
         let joined = kept.join(" ");
         if !joined.trim().is_empty() {
            out_lines.push(joined);
         }
      }
   }
   out_lines.join("\n")
}

pub(super) fn find_balanced_close_paren(s: &str) -> Option<usize> {
   let mut depth = 0usize;
   for (idx, ch) in s.char_indices() {
      match ch {
         '(' => depth += 1,
         ')' => {
            if depth == 0 {
               return Some(idx);
            }
            depth -= 1;
         },
         '\n' | '\r' => return None,
         _ => {},
      }
   }
   None
}

/// Extract clickable `(label, url)` pairs from both `[label](https://...)` Markdown links
/// and bare `http(s)://...` URLs without duplicates or greedy bracket spans.
pub fn extract_links(input: &str) -> Vec<(String, String)> {
   let mut out: Vec<(String, String)> = Vec::new();
   let mut seen_keys: Vec<String> = Vec::new();
   let mut remainder = String::with_capacity(input.len());
   let mut rest = input;

   // First pass: valid Markdown links [label](url) where label has no '[' or ']'
   while let Some(open) = rest.find('[') {
      remainder.push_str(&rest[..open]);
      let after_open = &rest[open + 1..];
      if let Some((raw_label, after_bracket)) = after_open.split_once(']') {
         if !raw_label.contains('[') && !raw_label.contains('\n') {
            if let Some(url_rest) = after_bracket.strip_prefix('(') {
               if let Some(close_par) = find_balanced_close_paren(url_rest) {
                  let url = url_rest[..close_par].trim();
                  if (url.starts_with("https://") || url.starts_with("http://"))
                     && !url.contains(char::is_whitespace)
                  {
                     let label = strip_inline_markdown(raw_label);
                     let key = normalize_url_key(url);
                     if !seen_keys.iter().any(|k| k == &key) {
                        seen_keys.push(key);
                        let clean_label = if label.is_empty() {
                           friendly_link_label(url)
                        } else {
                           label
                        };
                        out.push((clean_label, url.to_owned()));
                     }
                     remainder.push(' ');
                     rest = &url_rest[close_par + 1..];
                     continue;
                  }
               }
            }
         }
      }
      remainder.push('[');
      rest = after_open;
   }
   remainder.push_str(rest);

   // Second pass: bare http(s):// URLs from text outside Markdown links
   for word in remainder.split_whitespace() {
      let mut candidate = word.trim_start_matches(|c: char| {
         matches!(c, '(' | '<' | '[' | '"' | '\'')
      });
      loop {
         let Some(last) = candidate.chars().next_back() else { break };
         if matches!(last, '>' | ']' | '"' | '\'' | ',' | '.' | ';') {
            candidate = &candidate[..candidate.len() - last.len_utf8()];
         } else if last == ')' {
            let opens = candidate.bytes().filter(|&b| b == b'(').count();
            let closes = candidate.bytes().filter(|&b| b == b')').count();
            if closes > opens {
               candidate = &candidate[..candidate.len() - 1];
            } else {
               break;
            }
         } else {
            break;
         }
      }
      if candidate.starts_with("https://") || candidate.starts_with("http://") {
         let key = normalize_url_key(candidate);
         if !seen_keys.iter().any(|k| k == &key) {
            seen_keys.push(key);
            out.push((friendly_link_label(candidate), candidate.to_owned()));
         }
      }
   }
   out
}

fn parse_media_token_prefix(s: &str) -> Option<(u32, usize)> {
   let after_prefix = s.strip_prefix("[media:")?;
   let rel_close = after_prefix.find(']')?;
   let inner = after_prefix[..rel_close].trim_start();
   let digit_len = inner
      .bytes()
      .take_while(|b| b.is_ascii_digit())
      .count();
   let id = inner[..digit_len].parse::<u32>().ok()?;
   Some((id, 7 + rel_close + 1))
}

/// Extract `[media:N]` / `[media:N label]` tokens from a line, returning `(cleaned_line, media_ids)`.
pub fn extract_media_tokens(input: &str) -> (String, Vec<u32>) {
   let mut ids = Vec::new();
   let mut out = String::with_capacity(input.len());
   let mut rest = input;

   while let Some(pos) = rest.find("[media:") {
      out.push_str(&rest[..pos]);
      let at_tok = &rest[pos..];
      if let Some((id, consumed)) = parse_media_token_prefix(at_tok) {
         if id > 0 && !ids.contains(&id) {
            ids.push(id);
         }
         rest = &at_tok[consumed..];
      } else {
         out.push_str("[media:");
         rest = &at_tok[7..];
      }
   }
   out.push_str(rest);

   if ids.is_empty() {
      return (input.to_owned(), ids);
   }

   // Collapse extra spaces and clean empty separator punctuation left behind by stripped tokens.
   let mut cleaned = out.split_whitespace().collect::<Vec<_>>().join(" ");
   // Preserve leading indentation / bullet prefix from original line
   let indent_len = input.len() - input.trim_start().len();
   let indent = &input[..indent_len];
   cleaned = cleaned
      .replace(" ,", ",")
      .replace(" .", ".")
      .replace(", ,", ",");
   if !input.contains("()") && !input.contains("( )") {
      cleaned = cleaned.replace("()", "").replace("( )", "");
   }
   cleaned = cleaned.trim().to_owned();
   let lower = cleaned.to_ascii_lowercase();
   let is_orphan_attachment_bullet = matches!(
      lower.trim_start_matches(['-', '*', '•', ' ']).trim_end_matches([':', '.', ',', ' ']),
      "" | "adjunto" | "adjuntos" | "attachment" | "attachments" | "imagen" | "imágenes" | "media"
   );
   if is_orphan_attachment_bullet {
      return (String::new(), ids);
   }
   // Strip trailing orphan "Adjuntos:" / "Attachments:" on a line that still has real content
   for suffix in [" Adjuntos:", " Adjunto:", " Attachments:", " Attachment:", " adjuntos:", " adjunto:"] {
      if let Some(stripped) = cleaned.strip_suffix(suffix) {
         cleaned = stripped.trim_end().to_owned();
      }
   }
   (format!("{indent}{cleaned}"), ids)
}

/// Expand `[media:N]` tokens into standard Markdown links `[label](url)` (used when copying).
pub fn expand_media_tokens(input: &str, media: &[MediaItem]) -> String {
   let mut out = String::with_capacity(input.len());
   let mut rest = input;

   while let Some(pos) = rest.find("[media:") {
      out.push_str(&rest[..pos]);
      let at_tok = &rest[pos..];
      if let Some((id, consumed)) = parse_media_token_prefix(at_tok) {
         if let Some(item) = media.iter().find(|m| m.id == id) {
            out.push('[');
            out.push_str(&item.label);
            out.push_str("](");
            out.push_str(&item.url);
            out.push(')');
            rest = &at_tok[consumed..];
            continue;
         }
      }
      out.push_str("[media:");
      rest = &at_tok[7..];
   }
   out.push_str(rest);
   out
}

pub fn url_path_ext(url: &str) -> String {
   let path = url.split(['?', '#']).next().unwrap_or(url);
   path
      .rsplit('/')
      .next()
      .and_then(|seg| seg.rsplit_once('.'))
      .map(|(_, ext)| ext.to_ascii_lowercase())
      .unwrap_or_default()
}

/// Produce a short, readable button label for a URL (filename for CDN media, clean host/path otherwise).
pub fn friendly_link_label(url: &str) -> String {
   let without_query = url.split(['?', '#']).next().unwrap_or(url);
   let ext = url_path_ext(url);
   let is_video = matches!(ext.as_str(), "mp4" | "mov" | "webm" | "mkv");
   let is_media = is_video || matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif");

   if without_query.contains("images-ext-1.discordapp.net/external/")
      || without_query.contains("images-ext-2.discordapp.net/external/")
   {
      if let Some(fname) = without_query.rsplit('/').next().filter(|s| !s.is_empty() && s.contains('.')) {
         let clean = fname.replace("%20", " ");
         if clean.len() <= 36 {
            return clean;
         }
      }
      return "Image".to_owned();
   }

   if is_media || without_query.contains("cdn.discordapp.com/") || without_query.contains("media.discordapp.net/") {
      if let Some(fname) = without_query.rsplit('/').next().filter(|s| !s.is_empty()) {
         let clean = fname.replace("%20", " ");
         let short = if clean.chars().count() > 36 {
            let prefix: String = clean.chars().take(33).collect();
            format!("{prefix}…")
         } else {
            clean
         };
         return if is_video {
            format!("▶ {short}")
         } else {
            short
         };
      }
   }
   let stripped = url
      .strip_prefix("https://")
      .or_else(|| url.strip_prefix("http://"))
      .unwrap_or(url)
      .trim_end_matches('/');
   if stripped.len() > 64 {
      format!("{}…", truncate_utf8(stripped, 61))
   } else {
      stripped.to_owned()
   }
}

/// Fit original `(orig_w, orig_h)` proportionally into `(max_w, max_h)` while keeping
/// the aspect ratio exact to within ±0.5px so GPUI never overflows or leaves vertical gaps.
pub fn fit_media_dimensions(orig: (u32, u32), max_w: u32, max_h: u32) -> (u32, u32) {
   let (ow, oh) = orig;
   if ow == 0 || oh == 0 {
      return (max_w.min(280), max_h.min(180));
   }
   let scale = (f64::from(max_w) / f64::from(ow))
      .min(f64::from(max_h) / f64::from(oh))
      .min(1.0);
   let w = ((f64::from(ow) * scale).round().max(1.0) as u32).min(max_w.max(1));
   let h = ((f64::from(w) * f64::from(oh) / f64::from(ow)).round().max(1.0) as u32).min(max_h.max(1));
   (w, h)
}

/// Returns true if `url` is a Discord CDN/proxy static image or video (excluding GIFs and stickers).
pub fn is_discord_media_url(url: &str) -> bool {
   let is_ext_proxy = url.starts_with("https://images-ext-1.discordapp.net/external/")
      || url.starts_with("https://images-ext-2.discordapp.net/external/");
   let is_discord_cdn = is_ext_proxy
      || url.starts_with("https://cdn.discordapp.com/")
      || url.starts_with("https://media.discordapp.net/");
   if !is_discord_cdn || url.contains("/stickers/") || is_gif_url(url) {
      return false;
   }
   if is_ext_proxy {
      return true;
   }
   let ext = url_path_ext(url);
   matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "avif" | "mp4" | "mov" | "webm")
}

/// Build an inline `Component::Image` preview `(preview_url, width, height, is_video)` ONLY
/// when exact aspect-ratio dimensions are known (or for Discord video proxy thumbnails).
pub fn media_preview_spec(
   url: &str,
   orig_dims: Option<(u32, u32)>,
   max_w: u32,
   max_h: u32,
) -> Option<(String, u32, u32, bool)> {
   if !is_discord_media_url(url) {
      return None;
   }
   let ext = url_path_ext(url);
   if matches!(ext.as_str(), "mp4" | "mov" | "webm") {
      let dims = orig_dims.filter(|&(w, h)| w > 0 && h > 0).unwrap_or((16, 9));
      let (vw, vh) = fit_media_dimensions(dims, max_w, max_h);
      let proxied = url.replacen("https://cdn.discordapp.com/", "https://media.discordapp.net/", 1);
      let sep = if proxied.contains('?') { '&' } else { '?' };
      let req_w = (vw * 2).min(960);
      let req_h = (vh * 2).min(540);
      return Some((format!("{proxied}{sep}format=webp&width={req_w}&height={req_h}"), vw, vh, true));
   }
   // Static images require verified dimensions so GPUI never clips or overlaps adjacent text.
   let dims = orig_dims.filter(|&(w, h)| w > 0 && h > 0)?;
   let (w, h) = fit_media_dimensions(dims, max_w, max_h);
   Some((url.to_owned(), w, h, false))
}


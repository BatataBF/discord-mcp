use super::media::find_balanced_close_paren;

/// Remove inline Markdown syntax (`***`, `**`, `__`, `*`, `_`, `` ` ``, `~~`, `||`,
/// backslash escapes, and `[label](url)`) for plain-text UI components.
pub fn strip_inline_markdown(input: &str) -> String {
   let mut s = String::with_capacity(input.len());
   let bytes = input.as_bytes();
   let mut i = 0;
   while i < bytes.len() {
      // Backslash escapes (\*, \_, \~, \`, \|, \>, \#, \\, \[, \])
      if bytes[i] == b'\\' && i + 1 < bytes.len() {
         let next = bytes[i + 1];
         if matches!(next, b'*' | b'_' | b'~' | b'`' | b'|' | b'>' | b'#' | b'\\' | b'[' | b']') {
            s.push(next as char);
            i += 2;
            continue;
         }
      }
      // [label](url) -> label (only match when no '[' or ']' appears inside label)
      if bytes[i] == b'[' {
         if let Some(rel_close) = input[i + 1..].find(']') {
            let label_end = i + 1 + rel_close;
            let label = &input[i + 1..label_end];
            if !label.contains('[')
               && !label.contains('\n')
               && bytes.get(label_end + 1) == Some(&b'(')
            {
               let url_start = label_end + 2;
               if let Some(close_par) = find_balanced_close_paren(&input[url_start..]) {
                  let url = &input[url_start..url_start + close_par];
                  if !label.is_empty() && !url.is_empty() && !url.contains(' ') {
                     s.push_str(&strip_inline_markdown(label));
                     i = url_start + close_par + 1;
                     continue;
                  }
               }
            }
         }
      }
      // ***bold italic***
      if input[i..].starts_with("***") {
         if let Some(end) = input[i + 3..].find("***") {
            s.push_str(&strip_inline_markdown(&input[i + 3..i + 3 + end]));
            i = i + 3 + end + 3;
            continue;
         }
      }
      // **bold**, __underline__, ~~strike~~, ||spoiler||, ``code``
      if let Some(pair) = ["**", "__", "~~", "||", "``"]
         .into_iter()
         .find(|p| input[i..].starts_with(p))
      {
         if let Some(end) = input[i + 2..].find(pair) {
            let inner = &input[i + 2..i + 2 + end];
            if pair == "``" {
               s.push_str(inner);
            } else {
               s.push_str(&strip_inline_markdown(inner));
            }
            i = i + 2 + end + 2;
            continue;
         }
      }
      // `inline code`
      if bytes[i] == b'`' {
         if let Some(end) = input[i + 1..].find('`') {
            s.push_str(&input[i + 1..i + 1 + end]);
            i = i + 1 + end + 1;
            continue;
         }
      }
      // *italic* (only when not followed by whitespace)
      if bytes[i] == b'*' && i + 1 < bytes.len() && !bytes[i + 1].is_ascii_whitespace() {
         if let Some(end) = input[i + 1..].find('*') {
            let inner = &input[i + 1..i + 1 + end];
            if !inner.is_empty() && !inner.ends_with(char::is_whitespace) {
               s.push_str(&strip_inline_markdown(inner));
               i = i + 1 + end + 1;
               continue;
            }
         }
      }
      // _italic_ (respect Unicode word boundaries so snake_case is preserved)
      if bytes[i] == b'_' && i + 1 < bytes.len() && !bytes[i + 1].is_ascii_whitespace() {
         let prev_ok = i == 0
            || input[..i]
               .chars()
               .next_back()
               .is_none_or(|c| !c.is_alphanumeric());
         if prev_ok {
            if let Some(end) = input[i + 1..].find('_') {
               let close_idx = i + 1 + end;
               let next_ok = close_idx + 1 >= bytes.len()
                  || input[close_idx + 1..]
                     .chars()
                     .next()
                     .is_none_or(|c| !c.is_alphanumeric());
               let inner = &input[i + 1..close_idx];
               if next_ok && !inner.is_empty() && !inner.ends_with(char::is_whitespace) {
                  s.push_str(&strip_inline_markdown(inner));
                  i = close_idx + 1;
                  continue;
               }
            }
         }
      }
      let Some(ch) = input[i..].chars().next() else { break };
      s.push(ch);
      i += ch.len_utf8();
   }
   s
}

/// Remove unsafe control characters while preserving tabs and newlines.
pub fn sanitize_report_text(input: &str) -> String {
   input
      .chars()
      .filter(|&c| !c.is_control() || matches!(c, '\n' | '\t'))
      .collect()
}

/// Returns true if a line looks like a Markdown table separator (`| --- | :---: |`).
pub fn is_table_separator_line(line: &str) -> bool {
   let trimmed = line.trim();
   if !trimmed.contains('|') || !trimmed.contains('-') {
      return false;
   }
   trimmed
      .chars()
      .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn parse_raw_table_cells(line: &str) -> Vec<String> {
   let trimmed = line.trim().trim_start_matches('|').trim_end_matches('|');
   trimmed.split('|').map(|c| c.trim().to_owned()).collect()
}

/// Parse Markdown table lines into `(headers, body_rows)` preserving raw inline Markdown.
pub fn parse_markdown_table(lines: &[&str]) -> (Vec<String>, Vec<Vec<String>>) {
   let mut all_rows: Vec<Vec<String>> = Vec::new();
   for &line in lines {
      if is_table_separator_line(line) {
         continue;
      }
      let cells = parse_raw_table_cells(line);
      if !cells.is_empty() {
         all_rows.push(cells);
      }
   }
   if all_rows.is_empty() {
      return (Vec::new(), Vec::new());
   }
   let headers = all_rows.remove(0);
   (headers, all_rows)
}

/// Format a compact Markdown table into an exact-width ASCII monospaced table ONLY when
/// every cell fits cleanly without truncation, wrapping, or embedded links/media.
/// Returns `None` for wide prose tables or tables containing links so callers can render
/// them losslessly as rich Discord Markup rows.
pub fn format_compact_ascii_table(headers: &[String], rows: &[Vec<String>]) -> Option<String> {
   if headers.is_empty() || headers.len() > 4 {
      return None;
   }
   let mut plain_rows: Vec<Vec<String>> = Vec::with_capacity(rows.len() + 1);
   let check_and_strip = |cells: &[String]| -> Option<Vec<String>> {
      let mut out = Vec::with_capacity(headers.len());
      for i in 0..headers.len() {
         let raw = cells.get(i).map(String::as_str).unwrap_or("");
         if raw.contains("http://") || raw.contains("https://") || raw.contains("[media:") {
            return None;
         }
         out.push(strip_inline_markdown(raw));
      }
      Some(out)
   };
   plain_rows.push(check_and_strip(headers)?);
   for r in rows {
      plain_rows.push(check_and_strip(r)?);
   }
   let col_count = headers.len();
   let mut widths = vec![1usize; col_count];
   for row in &plain_rows {
      for (i, cell) in row.iter().enumerate() {
         widths[i] = widths[i].max(cell.chars().count());
      }
   }
   let total_width: usize = widths.iter().sum::<usize>() + 3 * col_count + 1;
   if total_width > 58 {
      return None;
   }

   let sep_line = || -> String {
      let mut s = String::from("+");
      for &w in &widths {
         for _ in 0..(w + 2) {
            s.push('-');
         }
         s.push('+');
      }
      s
   };

   let mut out = String::new();
   out.push_str(&sep_line());
   out.push('\n');
   for (r_idx, row) in plain_rows.iter().enumerate() {
      out.push('|');
      for (c_idx, &w) in widths.iter().enumerate() {
         let cell = row.get(c_idx).map(String::as_str).unwrap_or("");
         let pad = w.saturating_sub(cell.chars().count());
         out.push(' ');
         out.push_str(cell);
         for _ in 0..=pad {
            out.push(' ');
         }
         out.push('|');
      }
      out.push('\n');
      if r_idx == 0 && plain_rows.len() > 1 {
         out.push_str(&sep_line());
         out.push('\n');
      }
   }
   out.push_str(&sep_line());
   Some(out)
}

/// Split a Markdown report into top-level `(title, markdown_body)` sections by `#` / `##` headings,
/// ignoring heading markers inside fenced code blocks.
pub fn split_report_sections(body: &str) -> Vec<(String, String)> {
   let mut sections: Vec<(String, String)> = Vec::new();
   let mut cur_title = String::new();
   let mut cur_lines: Vec<&str> = Vec::new();
   let mut in_code = false;

   for line in body.lines() {
      let trimmed = line.trim();
      if trimmed.starts_with("```") {
         in_code = !in_code;
         cur_lines.push(line);
         continue;
      }
      if !in_code {
         if let Some(heading) = trimmed
            .strip_prefix("## ")
            .or_else(|| trimmed.strip_prefix("# "))
         {
            if !cur_title.is_empty() || cur_lines.iter().any(|l| !l.trim().is_empty()) {
               sections.push((cur_title, cur_lines.join("\n")));
            }
            cur_title = strip_inline_markdown(heading.trim());
            cur_lines = Vec::new();
            continue;
         }
      }
      cur_lines.push(line);
   }
   if !cur_title.is_empty() || cur_lines.iter().any(|l| !l.trim().is_empty()) {
      sections.push((cur_title, cur_lines.join("\n")));
   }
   sections
}


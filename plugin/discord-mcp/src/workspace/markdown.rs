
use crate::sunbird::plugin::{
   host,
   types::Icon,
   ui::{
      Align,
      Button,
      ButtonStyle,
      Component,
      Image,
      Node,
      Space,
      Stack,
      Text,
      TextStyle,
   },
};
use crate::util::{
   MediaItem,
   canonical_media_key,
   expand_media_tokens,
   extract_links,
   extract_media_tokens,
   format_compact_ascii_table,
   friendly_link_label,
   is_discord_media_url,
   is_gif_url,
   is_table_separator_line,
   media_preview_spec,
   parse_markdown_table,
   resolve_discord_syntax,
   resolve_discord_syntax_for_markup,
   sanitize_report_text,
   strip_inline_markdown,
   url_path_ext,
};
use crate::{
   Hook,
   ResolvedEntities,
};


use super::*;

pub(super) fn push_node(parent: &Node, children: &mut Vec<Node>, node: Node) {
   parent.insert(&node, None);
   children.push(node);
}

pub(super) fn push_text(parent: &Node, children: &mut Vec<Node>, value: String, style: TextStyle) {
   if value.is_empty() {
      return;
   }
   if let Ok(n) = Node::create(
      Hook::WsPanel.into(),
      &Component::Text(Text {
         value,
         style,
         color: None,
      }),
   ) {
      push_node(parent, children, n);
   }
}

pub(super) fn push_code(parent: &Node, children: &mut Vec<Node>, code: String, highlight: bool) {
   if code.is_empty() {
      return;
   }
   if let Ok(n) = Node::create(
      Hook::WsPanel.into(),
      &Component::Text(Text {
         value: code,
         style: TextStyle::Code,
         color: None,
      }),
   ) {
      if highlight {
         let _ = n.set_code_highlight(true);
      }
      push_node(parent, children, n);
   }
}

pub(super) fn push_markup(parent: &Node, children: &mut Vec<Node>, markdown: String) {
   let trimmed = markdown.trim();
   if trimmed.is_empty() {
      return;
   }
   match Node::create_markup(Hook::WsPanel.into(), trimmed) {
      Ok(n) => push_node(parent, children, n),
      Err(_) => push_text(parent, children, strip_inline_markdown(trimmed), TextStyle::Body),
   }
}

pub(super) fn push_divider(parent: &Node, children: &mut Vec<Node>) {
   if let Ok(div) = Node::create(Hook::WsPanel.into(), &Component::Divider) {
      push_node(parent, children, div);
   }
}

pub(super) fn push_action_button(
   parent: &Node,
   children: &mut Vec<Node>,
   actions: &mut Vec<WsActionKind>,
   label: &str,
   icon: Option<&str>,
   style: ButtonStyle,
   active: bool,
   disabled: bool,
   kind: WsActionKind,
) {
   if actions.len() >= 510 {
      return;
   }
   let idx = actions.len() as u16;
   actions.push(kind);
   if let Ok(btn) = Node::create(
      Hook::WsAction(idx).into(),
      &Component::Button(Button {
         label: label.to_owned(),
         icon: icon.map(|s| Icon::Mana(s.to_owned())),
         style,
         active,
         disabled,
      }),
   ) {
      push_node(parent, children, btn);
   }
}

pub(super) fn resolve_media_for_url(media: &[MediaItem], label_hint: &str, url: &str) -> MediaItem {
   let key = canonical_media_key(url);
   if let Some(found) = media.iter().find(|m| canonical_media_key(&m.url) == key) {
      return found.clone();
   }
   let ext = url_path_ext(url);
   let is_video = matches!(ext.as_str(), "mp4" | "mov" | "webm" | "mkv");
   let label = if label_hint.is_empty()
      || label_hint.starts_with("http://")
      || label_hint.starts_with("https://")
      || label_hint.len() > 44
   {
      friendly_link_label(url)
   } else {
      label_hint.to_owned()
   };
   MediaItem {
      id: 0,
      url: url.to_owned(),
      label,
      width: 0,
      height: 0,
      is_video,
   }
}

pub(super) fn collect_line_media(raw_line: &str, media: &[MediaItem]) -> (String, Vec<MediaItem>) {
   let (cleaned, token_ids) = extract_media_tokens(raw_line);
   let mut found = Vec::new();
   for id in token_ids {
      if let Some(item) = media.iter().find(|m| m.id == id) {
         found.push(item.clone());
      }
   }
   for (lbl, u) in extract_links(&cleaned) {
      if is_discord_media_url(&u) {
         found.push(resolve_media_for_url(media, &lbl, &u));
      }
   }
   (cleaned, found)
}

pub(super) fn push_media_gallery(
   parent: &Node,
   children: &mut Vec<Node>,
   links: &mut Vec<(String, bool)>,
   seen_media: &mut Vec<String>,
   items: &[MediaItem],
   wide: bool,
) {
   let mut unique: Vec<&MediaItem> = Vec::new();
   for item in items {
      let key = canonical_media_key(&item.url);
      if seen_media.iter().any(|k| k == &key) {
         continue;
      }
      seen_media.push(key);
      unique.push(item);
   }
   if unique.is_empty() {
      return;
   }

   let (max_w, max_h) = if unique.len() == 1 {
      if wide { (660, 340) } else { (380, 220) }
   } else if wide {
      (320, 210)
   } else {
      (184, 140)
   };

   let mut preview_nodes = Vec::new();
   let mut button_items: Vec<&MediaItem> = Vec::new();
   for item in &unique {
      let dims = (item.width > 0 && item.height > 0).then_some((item.width, item.height));
      if let Some((preview_url, width, height, _)) = media_preview_spec(&item.url, dims, max_w, max_h) {
         if let Ok(img) = Node::create(
            Hook::WsPanel.into(),
            &Component::Image(Image {
               url: preview_url,
               width,
               height,
            }),
         ) {
            preview_nodes.push(img);
            if item.is_video || !crate::runtime_caps().clickable_images {
               button_items.push(item);
            }
            continue;
         }
      }
      button_items.push(item);
   }
   if preview_nodes.len() == 1 {
      push_node(parent, children, preview_nodes.remove(0));
   } else if preview_nodes.len() > 1 {
      if let Ok(row) = Node::create(
         Hook::WsPanel.into(),
         &Component::Row(Stack {
            gap: Space::Sm,
            align: Align::End,
            wrap: true,
         }),
      ) {
         for img in preview_nodes {
            row.insert(&img, None);
         }
         push_node(parent, children, row);
      }
   }

   if !button_items.is_empty() {
      if let Ok(btn_row) = Node::create(
         Hook::WsPanel.into(),
         &Component::Row(Stack {
            gap: Space::Xs,
            align: Align::Center,
            wrap: true,
         }),
      ) {
         let mut added = 0usize;
         for item in button_items {
            if links.len() >= 510 {
               break;
            }
            let idx = links.len() as u16;
            let is_image = !item.is_video && is_discord_media_url(&item.url);
            links.push((item.url.clone(), is_image));
            let clean_label = item
               .label
               .trim_start_matches('▶')
               .trim()
               .to_owned();
            if let Ok(btn) = Node::create(
               Hook::WsLink(idx).into(),
               &Component::Button(Button {
                  label: clean_label,
                  icon: Some(Icon::Mana(if item.is_video {
                     "Play".to_owned()
                  } else {
                     "BrowserLink".to_owned()
                  })),
                  style: ButtonStyle::Pill,
                  active: false,
                  disabled: false,
               }),
            ) {
               btn_row.insert(&btn, None);
               added += 1;
            }
         }
         if added > 0 {
            push_node(parent, children, btn_row);
         }
      }
   }
}

pub(super) fn push_link_pill(
   parent: &Node,
   children: &mut Vec<Node>,
   links: &mut Vec<(String, bool)>,
   seen_media: &mut Vec<String>,
   url: String,
) {
   let key = canonical_media_key(&url);
   if seen_media.iter().any(|k| k == &key) || links.len() >= 510 {
      return;
   }
   seen_media.push(key);
   let idx = links.len() as u16;
   let label = friendly_link_label(&url);
   links.push((url, false));
   if let Ok(btn) = Node::create(
      Hook::WsLink(idx).into(),
      &Component::Button(Button {
         label,
         icon: Some(Icon::Mana("BrowserLink".to_owned())),
         style: ButtonStyle::Pill,
         active: false,
         disabled: false,
      }),
   ) {
      push_node(parent, children, btn);
   }
}

pub(super) fn render_table_into(
   parent: &Node,
   children: &mut Vec<Node>,
   table_lines: &[&str],
   media: &[MediaItem],
   links: &mut Vec<(String, bool)>,
   seen_media: &mut Vec<String>,
   wide: bool,
) {
   let (headers, rows) = parse_markdown_table(table_lines);
   if headers.is_empty() {
      return;
   }
   if let Some(ascii) = format_compact_ascii_table(&headers, &rows) {
      push_code(parent, children, ascii, false);
      return;
   }
   for row in &rows {
      let mut row_media = Vec::new();
      let mut parts = Vec::new();
      for (col_idx, header) in headers.iter().enumerate() {
         let raw_val = row.get(col_idx).map(String::as_str).unwrap_or("").trim();
         if raw_val.is_empty() || raw_val == "\u{2014}" || raw_val == "-" {
            continue;
         }
         let (clean_val, cell_media) = collect_line_media(raw_val, media);
         row_media.extend(cell_media);
         let val_trimmed = clean_val.trim();
         if val_trimmed.is_empty() {
            continue;
         }
         let clean_h = strip_inline_markdown(header);
         if col_idx == 0 {
            parts.push(format!("**{val_trimmed}**"));
         } else if !clean_h.is_empty() {
            parts.push(format!("**{clean_h}:** {val_trimmed}"));
         } else {
            parts.push(val_trimmed.to_owned());
         }
      }
      if !parts.is_empty() {
         push_markup(parent, children, format!("- {}", parts.join(" · ")));
      }
      if !row_media.is_empty() {
         push_media_gallery(parent, children, links, seen_media, &row_media, wide);
      }
   }
}

pub(super) fn format_for_display(raw: &str, entities: &ResolvedEntities) -> String {
   let sanitized = sanitize_report_text(raw);
   resolve_discord_syntax_for_markup(
      &sanitized,
      &crate::util::DiscordMarkupEntities {
         users: &entities.users,
         channels: &entities.channels,
         roles: &entities.roles,
         cached_users: &entities.cached_users,
         cached_channels: &entities.cached_channels,
         cached_roles: &entities.cached_roles,
      },
   )
}

pub(super) fn format_for_portable_copy(raw: &str, entities: &ResolvedEntities) -> String {
   let now_ms = host::now();
   let now_secs = (now_ms / 1000) as i64;
   let offset_secs = i64::from(host::local_offset(now_ms).unwrap_or(0));
   let expanded = expand_media_tokens(raw, &entities.media);
   resolve_discord_syntax(
      &expanded,
      &entities.users,
      &entities.channels,
      &entities.roles,
      offset_secs,
      now_secs,
   )
}

pub(super) fn local_file_reference(line: &str) -> Option<(&str, &str)> {
   let (label, path) = line.strip_prefix('[')?.strip_suffix(')')?.split_once("](")?;
   let absolute = (path.starts_with('/') && !path.starts_with("//"))
      || (path.as_bytes().first()?.is_ascii_alphabetic() && path[1..].starts_with(":\\"));
   (absolute && !label.is_empty() && !label.contains(']') && !path.contains("]("))
      .then_some((label, path))
}

pub(super) fn render_rich_markdown(
   parent: &Node,
   children: &mut Vec<Node>,
   raw_markdown: &str,
   entities: &ResolvedEntities,
   links: &mut Vec<(String, bool)>,
   seen_media: &mut Vec<String>,
   wide: bool,
) {
   let prepared = format_for_display(raw_markdown, entities);
   let mut lines = prepared.lines().peekable();
   let mut markup_buf = String::new();
   let mut has_content = false;

   let flush_markup = |buf: &mut String, has_content: &mut bool, children: &mut Vec<Node>| {
      let trimmed = buf.trim();
      if !trimmed.is_empty() {
         push_markup(parent, children, trimmed.to_owned());
         *has_content = true;
      }
      buf.clear();
   };

   while let Some(raw_line) = lines.next() {
      let trimmed = raw_line.trim();

      if trimmed.starts_with("```") {
         flush_markup(&mut markup_buf, &mut has_content, children);
         let mut code_buf = String::new();
         for code_line in lines.by_ref() {
            if code_line.trim().starts_with("```") {
               break;
            }
            if !code_buf.is_empty() {
               code_buf.push('\n');
            }
            code_buf.push_str(code_line);
         }
         let code = code_buf.trim_end().to_owned();
         if !code.is_empty() {
            push_code(parent, children, code, true);
            has_content = true;
         }
         continue;
      }

      // A local filesystem path is not a web link. Show a selectable path
      // without registering a navigation action or changing the stored reply.
      if let Some((label, path)) = local_file_reference(trimmed) {
         flush_markup(&mut markup_buf, &mut has_content, children);
         push_text(parent, children, label.to_owned(), TextStyle::Body);
         push_code(parent, children, path.to_owned(), false);
         has_content = true;
         continue;
      }

      if trimmed.contains('|') && lines.peek().is_some_and(|next| is_table_separator_line(next)) {
         flush_markup(&mut markup_buf, &mut has_content, children);
         let mut table_lines = vec![raw_line];
         if let Some(sep) = lines.next() {
            table_lines.push(sep);
         }
         while let Some(&next) = lines.peek() {
            let t = next.trim();
            if t.is_empty() || !t.contains('|') {
               break;
            }
            table_lines.push(next);
            lines.next();
         }
         render_table_into(parent, children, &table_lines, &entities.media, links, seen_media, wide);
         has_content = true;
         continue;
      }

      if trimmed == "---" || trimmed == "***" || trimmed == "___" {
         flush_markup(&mut markup_buf, &mut has_content, children);
         if has_content {
            push_divider(parent, children);
         }
         continue;
      }

      if (trimmed.starts_with("https://") || trimmed.starts_with("http://")) && !trimmed.contains(' ') {
         flush_markup(&mut markup_buf, &mut has_content, children);
         let url = trimmed
            .trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ')' | '>'))
            .to_owned();
         if is_gif_url(&url) {
            continue;
         }
         if is_discord_media_url(&url) {
            let item = resolve_media_for_url(&entities.media, "", &url);
            push_media_gallery(parent, children, links, seen_media, &[item], wide);
         } else {
            push_link_pill(parent, children, links, seen_media, url);
         }
         has_content = true;
         continue;
      }

      if trimmed.is_empty() {
         flush_markup(&mut markup_buf, &mut has_content, children);
         continue;
      }

      let (cleaned_line, line_media) = collect_line_media(raw_line, &entities.media);
      let is_top_bullet = !raw_line.starts_with(' ')
         && !raw_line.starts_with('\t')
         && (cleaned_line.starts_with("- ")
            || cleaned_line.starts_with("* ")
            || cleaned_line.starts_with("• "));
      if is_top_bullet && !markup_buf.is_empty() {
         flush_markup(&mut markup_buf, &mut has_content, children);
      }
      if !cleaned_line.trim().is_empty() {
         if !markup_buf.is_empty() {
            markup_buf.push('\n');
         }
         markup_buf.push_str(&cleaned_line);
         if !crate::runtime_caps().clickable_markup_links {
            let fallback_links: Vec<String> = extract_links(&cleaned_line)
               .into_iter()
               .map(|(_lbl, u)| u)
               .filter(|u| !is_discord_media_url(u) && !is_gif_url(u))
               .collect();
            if !fallback_links.is_empty() {
               flush_markup(&mut markup_buf, &mut has_content, children);
               for u in fallback_links {
                  push_link_pill(parent, children, links, seen_media, u);
               }
            }
         }
      }

      if !line_media.is_empty() {
         flush_markup(&mut markup_buf, &mut has_content, children);
         push_media_gallery(parent, children, links, seen_media, &line_media, wide);
         has_content = true;
      }
   }

   flush_markup(&mut markup_buf, &mut has_content, children);
}

// ---------------------------------------------------------------------------
// Chat history persistence (including entities & media!)
// ---------------------------------------------------------------------------


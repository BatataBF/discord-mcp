
use crate::commands::{
   SlashCommandId,
   format_help_markdown,
   parse_slash_command,
   parse_translate_args,
};
use crate::languages::{
   build_explain_prompt,
   build_summary_prompt,
   build_translate_prompt,
   find_by_code,
};
use crate::sunbird::plugin::{
   discord,
   host,
   http,
   ui::{
      current_place,
      toast,
   },
};
use crate::util::{
   ProposedAction,
   collect_mention_ids,
   compose_with_attached_mentions,
   is_channel_blocked,
   path_hits_blocked_channel,
   truncate_utf8,
   url_encode,
};
use crate::{
   DIGESTS,
   MessageTaskKind,
   MessageTaskRequest,
   Options,
   RecentChannelMessage,
   ResolvedEntities,
   active_language,
   active_translate_language,
   bridge_request,
   start_channel_digest_with_limit,
   submit_message_task,
   t,
   wt,
};


use super::*;

pub(super) async fn dispatch_composer_submit(explicit: Option<String>) {
   let (mode, raw_text, mentions, reply_target) = with_ws(|st| {
      let text = explicit.unwrap_or_else(|| st.input_text.clone());
      (
         st.composer_mode,
         text.trim().to_owned(),
         st.composer_mentions.clone(),
         st.reply_target.clone(),
      )
   });

   if let Some(cmd) = parse_slash_command(&raw_text) {
      with_ws(|st| {
         st.input_text.clear();
         st.composer_mentions.clear();
         st.ac_kind = None;
         st.ac_items.clear();
         st.show_msg_picker = false;
         if let Some(ui) = &st.ui {
            ui.input_node.set_input("");
            let _ = ui.send_btn.update(&send_control(st));
         }
      });
      execute_slash_command(cmd.id, cmd.args, mentions, reply_target).await;
      return;
   }

   let composed = compose_with_attached_mentions(&raw_text, &mentions);
   match mode {
      ComposerMode::Chat => send_chat_message(Some(composed)).await,
      ComposerMode::Translate => {
         with_ws(|st| st.composer_mode = ComposerMode::Chat);
         submit_sidebar_translate(composed, reply_target, None).await;
      },
      ComposerMode::Explain => {
         with_ws(|st| st.composer_mode = ComposerMode::Chat);
         submit_sidebar_explain(composed, reply_target, false).await;
      },
   }
}

pub(super) async fn repeat_digest(cid: String) {
   let limit = DIGESTS.with_borrow(|list| list.iter().find(|d| d.channel_id == cid).and_then(|d| d.requested_count));
   start_channel_digest_with_limit(cid, limit).await;
}

pub(super) async fn trigger_quick_summarize() {
   let (raw_text, mentions, reply_target) = with_ws(|st| {
      (
         st.input_text.trim().to_owned(),
         st.composer_mentions.clone(),
         st.reply_target.clone(),
      )
   });
   let composed = compose_with_attached_mentions(&raw_text, &mentions);
   if !composed.is_empty() || reply_target.is_some() {
      submit_sidebar_explain(composed, reply_target, true).await;
      return;
   }
   let Some(cid) = current_place().channel.map(|c| c.to_string()) else {
      toast(t().err_no_messages);
      return;
   };
   let has_digest = DIGESTS.with_borrow(|list| list.iter().any(|d| d.channel_id == cid));
   with_ws(|st| {
      st.view_summary_cid = Some(cid.clone());
      st.summary_section = "all".to_owned();
      st.composer_mode = ComposerMode::Chat;
   });
   render_workspace();
   if !has_digest {
      start_channel_digest_with_limit(cid, None).await;
   }
}

async fn trigger_quick_mode(target: ComposerMode) {
   let (raw_text, mentions, reply_target, cur_mode) = with_ws(|st| {
      (
         st.input_text.trim().to_owned(),
         st.composer_mentions.clone(),
         st.reply_target.clone(),
         st.composer_mode,
      )
   });
   let composed = compose_with_attached_mentions(&raw_text, &mentions);
   if !composed.is_empty() || reply_target.is_some() {
      with_ws(|st| st.composer_mode = ComposerMode::Chat);
      match target {
         ComposerMode::Translate => submit_sidebar_translate(composed, reply_target, None).await,
         ComposerMode::Explain => submit_sidebar_explain(composed, reply_target, false).await,
         ComposerMode::Chat => {},
      }
      return;
   }
   let next = if cur_mode == target {
      ComposerMode::Chat
   } else {
      target
   };
   with_ws(|st| st.composer_mode = next);
   if next == ComposerMode::Translate {
      toast(wt().translate_ph);
   } else if next == ComposerMode::Explain {
      toast(wt().explain_ph);
   }
   render_workspace();
}

pub(super) async fn trigger_quick_translate() {
   trigger_quick_mode(ComposerMode::Translate).await;
}

pub(super) async fn trigger_quick_explain() {
   trigger_quick_mode(ComposerMode::Explain).await;
}

pub(super) async fn execute_slash_command(
   id: SlashCommandId,
   raw_args: String,
   mentions: Vec<(String, String)>,
   reply_target: Option<RecentChannelMessage>,
) {
   let args = compose_with_attached_mentions(&raw_args, &mentions);
   let lang = active_language();
   let active_cid = current_place().channel.map(|c| c.to_string());

   match id {
      SlashCommandId::Summarize => {
         let Some(cid) = active_cid else {
            toast(t().err_no_messages);
            return;
         };
         let override_limit = args
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| matches!(n, 25 | 50 | 100));
         if !args.trim().is_empty() && override_limit.is_none() {
            toast(if lang.code.starts_with("es") { "/resumir [25|50|100]" } else { "/summarize [25|50|100]" });
            return;
         }
         with_ws(|st| {
            st.view_summary_cid = Some(cid.clone());
            st.summary_section = "all".to_owned();
         });
         render_workspace();
         start_channel_digest_with_limit(cid, override_limit).await;
      },
      SlashCommandId::Translate => {
         let (lang_code, text) = parse_translate_args(&args, |c| find_by_code(c).is_some());
         submit_sidebar_translate(text.to_owned(), reply_target, lang_code.map(str::to_owned)).await;
      },
      SlashCommandId::Explain => {
         submit_sidebar_explain(args, reply_target, false).await;
      },
      SlashCommandId::Reply => {
         load_recent_messages_for_picker(&args).await;
         with_ws(|st| {
            st.ac_kind = None;
            st.ac_items.clear();
            st.show_msg_picker = true;
         });
         render_workspace();
      },
      SlashCommandId::Search => {
         let is_es = lang.code.starts_with("es");
         if args.trim().is_empty() {
            toast(if is_es { "/buscar <consulta>" } else { "/search <query>" });
            return;
         }
         run_discord_search(args.trim().to_owned()).await;
      },
      SlashCommandId::Send => {
         let is_es = lang.code.starts_with("es");
         let Some(cid) = active_cid else {
            toast(t().err_no_messages);
            return;
         };
         if is_channel_blocked(&cid, &Options::load().blocked_digest_channels) {
            toast(t().err_channel_blocked);
            return;
         }
         if args.trim().is_empty() {
            toast(if is_es { "/enviar <mensaje>" } else { "/send <message>" });
            return;
         }
         let reply_id = reply_target.as_ref().map(|m| m.id.clone()).unwrap_or_default();
         let act = ProposedAction {
            action:      "send_message".into(),
            channel_id:  cid.clone(),
            message_id:  String::new(),
            content:     args.trim().to_owned(),
            emoji:       String::new(),
            reply_to:    reply_id,
            file_path:   String::new(),
            thread_name: String::new(),
            summary:     if is_es {
               format!("Enviar mensaje a <#{cid}>")
            } else {
               format!("Send message to <#{cid}>")
            },
            method:      String::new(),
            path:        String::new(),
            body:        String::new(),
         };
         push_local_assistant_action_turn(
            if is_es {
               "Confirma el envío del mensaje a Discord:"
            } else {
               "Confirm sending this message to Discord:"
            },
            act,
         )
         .await;
      },
      SlashCommandId::Attach => {
         let is_es = lang.code.starts_with("es");
         let Some(cid) = active_cid else {
            toast(t().err_no_messages);
            return;
         };
         if is_channel_blocked(&cid, &Options::load().blocked_digest_channels) {
            toast(t().err_channel_blocked);
            return;
         }
         let trimmed = args.trim();
         if trimmed.is_empty() {
            toast(if is_es {
               "/adjuntar <ruta> [texto]"
            } else {
               "/attach <path> [caption]"
            });
            return;
         }
         let (file_path, caption) = match trimmed.split_once(char::is_whitespace) {
            Some((p, c)) => (p.trim().to_owned(), c.trim().to_owned()),
            None => (trimmed.to_owned(), String::new()),
         };
         let act = ProposedAction {
            action:      "upload_file".into(),
            channel_id:  cid.clone(),
            message_id:  String::new(),
            content:     caption,
            emoji:       String::new(),
            reply_to:    String::new(),
            file_path:   file_path.clone(),
            thread_name: String::new(),
            summary:     if is_es {
               format!("Subir archivo {file_path}")
            } else {
               format!("Upload file {file_path}")
            },
            method:      String::new(),
            path:        String::new(),
            body:        String::new(),
         };
         push_local_assistant_action_turn(
            if is_es {
               "Confirma la subida del archivo a Discord:"
            } else {
               "Confirm uploading this file to Discord:"
            },
            act,
         )
         .await;
      },
      SlashCommandId::Thread => {
         let is_es = lang.code.starts_with("es");
         let Some(cid) = active_cid else {
            toast(t().err_no_messages);
            return;
         };
         if is_channel_blocked(&cid, &Options::load().blocked_digest_channels) {
            toast(t().err_channel_blocked);
            return;
         }
         let name = args.trim();
         if name.is_empty() {
            toast(if is_es { "/hilo <nombre>" } else { "/thread <name>" });
            return;
         }
         let act = ProposedAction {
            action:      "create_thread".into(),
            channel_id:  cid.clone(),
            message_id:  reply_target.as_ref().map(|m| m.id.clone()).unwrap_or_default(),
            content:     String::new(),
            emoji:       String::new(),
            reply_to:    String::new(),
            file_path:   String::new(),
            thread_name: name.to_owned(),
            summary:     if is_es {
               format!("Crear hilo \"{name}\"")
            } else {
               format!("Create thread \"{name}\"")
            },
            method:      String::new(),
            path:        String::new(),
            body:        String::new(),
         };
         push_local_assistant_action_turn(
            if is_es {
               "Confirma la creación del hilo en Discord:"
            } else {
               "Confirm creating this thread in Discord:"
            },
            act,
         )
         .await;
      },
      SlashCommandId::Context => {
         let a = args.trim().to_ascii_lowercase();
         with_ws(|st| match a.as_str() {
            "on" | "si" | "sí" | "true" => st.include_context = true,
            "off" | "no" | "false" => st.include_context = false,
            _ => st.include_context = !st.include_context,
         });
         render_workspace();
      },
      SlashCommandId::ScopeChat => switch_chat_scope_async("channel").await,
      SlashCommandId::ScopeGlobal => switch_chat_scope_async("global").await,
      SlashCommandId::Clear => clear_active_chat().await,
      SlashCommandId::Help => {
         let help_md = format_help_markdown(lang.code);
         with_ws(|st| {
            st.view_summary_cid = None;
            st.page = 0;
            st.turns.push(ChatTurn {
               role:     "assistant".to_owned(),
               content:  help_md,
               provider: Some("discord-mcp".to_owned()),
               ts:       host::now(),
               draft:    None,
               actions:  Vec::new(),
               entities: ResolvedEntities::default(),
            });
         });
         render_workspace();
      },
   }
}

pub(super) async fn push_local_assistant_action_turn(intro: &str, act: ProposedAction) {
   let mut entities = ResolvedEntities::default();
   if !act.channel_id.is_empty() {
      entities.cached_channels.push(act.channel_id.clone());
   }
   let (uids, cids, rids) = collect_mention_ids(&act.content);
   for u in uids {
      entities.cached_users.push(u);
   }
   for c in cids {
      entities.cached_channels.push(c);
   }
   for r in rids {
      entities.cached_roles.push(r);
   }
   with_ws(|st| {
      st.view_summary_cid = None;
      st.page = 0;
      st.turns.push(ChatTurn {
         role:     "assistant".to_owned(),
         content:  intro.to_owned(),
         provider: Some("Discord".to_owned()),
         ts:       host::now(),
         draft:    None,
         actions:  vec![(act, ChatActionStatus::Pending)],
         entities,
      });
   });
   render_workspace();
}

pub(super) async fn run_discord_search(query: String) {
   let search_prefix = if active_language().code.starts_with("es") {
      "Buscando"
   } else {
      "Searching"
   };
   toast(&format!("{search_prefix} \"{}\"...", truncate_utf8(&query, 40)));
   let blocked_csv = Options::load().blocked_digest_channels;
   let place = current_place();
   let mut matches: Vec<SearchMatch> = Vec::new();

   if let Some(gid) = place.guild {
      let gid_s = gid.to_string();
      let path = format!(
         "/guilds/{gid_s}/messages/search?content={}&sort_by=timestamp&sort_order=desc",
         url_encode(&query)
      );
      if let Ok(resp) = discord::get(path).await {
         if let Ok(val) = serde_json::from_str::<serde_json::Value>(&resp.body) {
            if let Some(groups) = val.get("messages").and_then(|v| v.as_array()) {
               for grp in groups.iter().take(16) {
                  let Some(arr) = grp.as_array() else { continue };
                  let msg = arr
                     .iter()
                     .find(|m| m.get("hit").and_then(|v| v.as_bool()) == Some(true))
                     .or_else(|| arr.first());
                  let Some(m) = msg else { continue };
                  let cid = m.get("channel_id").and_then(|v| v.as_str()).unwrap_or("").to_owned();
                  if is_channel_blocked(&cid, &blocked_csv) {
                     continue;
                  }
                  let mid = m.get("id").and_then(|v| v.as_str()).unwrap_or("").to_owned();
                  let author = m
                     .get("author")
                     .and_then(|a| {
                        a.get("global_name")
                           .and_then(|v| v.as_str())
                           .filter(|s| !s.is_empty())
                           .or_else(|| a.get("username").and_then(|v| v.as_str()))
                     })
                     .unwrap_or("user")
                     .to_owned();
                  let content = m.get("content").and_then(|v| v.as_str()).unwrap_or("").to_owned();
                  let ts = m.get("timestamp").and_then(|v| v.as_str()).unwrap_or("").to_owned();
                  let guild_name = crate::lookup_cached_guild_name(&gid_s)
                     .await
                     .unwrap_or_else(|| format!("Server {gid_s}"));
                  matches.push(SearchMatch {
                     guild_name,
                     jump_url:   format!("discord://-/channels/{gid_s}/{cid}/{mid}"),
                     message_id: mid,
                     author,
                     timestamp:  ts,
                     content,
                  });
                  if matches.len() >= 8 {
                     break;
                  }
               }
            }
         }
      }
   } else {
      // Cross-guild scan via bridge when in Global/DM
      let payload = serde_json::json!({ "query": query, "limit_per_guild": 3, "max_guilds": 30 });
      if let Ok(raw) = bridge_request(http::Method::Post, "/discord/scan-guilds", Some(&payload.to_string())).await {
         if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(arr) = val.get("matches").and_then(|v| v.as_array()) {
               for m in arr.iter().take(16) {
                  let cid = m.get("channel_id").and_then(|v| v.as_str()).unwrap_or("");
                  let jump_url = m.get("jump_url").and_then(|v| v.as_str()).unwrap_or("").to_owned();
                  if is_channel_blocked(cid, &blocked_csv)
                     || path_hits_blocked_channel(&jump_url, &blocked_csv)
                  {
                     continue;
                  }
                  matches.push(SearchMatch {
                     guild_name: m.get("guild_name").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                     message_id: m.get("message_id").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                     author:     m.get("author").and_then(|v| v.as_str()).unwrap_or("user").to_owned(),
                     timestamp:  m.get("timestamp").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                     content:    m.get("content").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                     jump_url,
                  });
                  if matches.len() >= 8 {
                     break;
                  }
               }
            }
         }
      }
   }

   with_ws(|st| {
      st.view_summary_cid = None;
      st.search_query = Some(query);
      st.search_results = matches;
   });
   render_workspace();
}

pub(super) async fn submit_sidebar_translate(
   text: String,
   reply_target: Option<RecentChannelMessage>,
   lang_override: Option<String>,
) {
   let (source_text, author, mid_opt) = if !text.trim().is_empty() {
      (text, String::new(), None)
   } else if let Some(ref target) = reply_target {
      (
         target.raw_content.clone(),
         target.author_name.clone(),
         Some(target.id.clone()),
      )
   } else {
      return;
   };

   with_ws(|st| {
      st.input_text.clear();
      st.composer_mentions.clear();
      if let Some(ui) = &st.ui {
         ui.input_node.set_input("");
      }
   });

   let lang = lang_override
      .as_deref()
      .and_then(find_by_code)
      .unwrap_or_else(active_translate_language);
   let prompt = build_translate_prompt(lang);
   let mid_snow = mid_opt.as_deref().and_then(|s| s.parse::<u64>().ok());
   let place = current_place();
   let label_suffix = format!("{} ({})", t().label_translation, lang.native);
   let pending_msg = format!("{} {}...", t().pending_translating, lang.native);
   let task_id = submit_message_task(MessageTaskRequest {
      kind: MessageTaskKind::Translate,
      mid: mid_snow,
      channel: place.channel.map(|c| c.to_string()),
      guild: place.guild.map(|g| g.to_string()),
      author_label: author,
      content: source_text,
      prompt,
      target_lang: lang.code.to_owned(),
      label_suffix: &label_suffix,
      pending_msg: &pending_msg,
      show_inline_note: mid_snow.is_some(),
   })
   .await;
   if let Some(tid) = task_id {
      notify_message_task_updated(&tid, MessageTaskKind::Translate, true);
   }
}

pub(super) async fn submit_sidebar_explain(
   text: String,
   reply_target: Option<RecentChannelMessage>,
   summarize_mode: bool,
) {
   let (source_text, author, mid_opt) = if !text.trim().is_empty() {
      (text, String::new(), None)
   } else if let Some(ref target) = reply_target {
      (
         target.raw_content.clone(),
         target.author_name.clone(),
         Some(target.id.clone()),
      )
   } else {
      return;
   };

   with_ws(|st| {
      st.input_text.clear();
      st.composer_mentions.clear();
      if let Some(ui) = &st.ui {
         ui.input_node.set_input("");
      }
   });
   let lang = active_language();
   let ui_str = t();
   let (kind, prompt, suffix, pending) = if summarize_mode {
      (
         MessageTaskKind::Summarize,
         build_summary_prompt(lang),
         ui_str.label_summary,
         ui_str.pending_summarizing,
      )
   } else {
      (
         MessageTaskKind::Explain,
         build_explain_prompt(lang),
         ui_str.label_explanation,
         ui_str.pending_explaining,
      )
   };
   let mid_snow = mid_opt.as_deref().and_then(|s| s.parse::<u64>().ok());
   let place = current_place();
   let task_id = submit_message_task(MessageTaskRequest {
      kind,
      mid: mid_snow,
      channel: place.channel.map(|c| c.to_string()),
      guild: place.guild.map(|g| g.to_string()),
      author_label: author,
      content: source_text,
      prompt,
      target_lang: lang.code.to_owned(),
      label_suffix: suffix,
      pending_msg: pending,
      show_inline_note: mid_snow.is_some(),
   })
   .await;
   if let Some(tid) = task_id {
      notify_message_task_updated(&tid, kind, true);
   }
}


use crate::sunbird::plugin::{
   appearance, discord, host, stores,
   types::Snowflake,
   ui::{
      Align, Choice, Completion, Component, Dialog, DialogSize, DmListLayout, DmSection,
      DmSectionOrder, Gesture, ImageLens, Node, PictureShape, Rgb, Space, Stack, add_completions,
      add_image_lens, add_message_fold, choose, copy, current_place, discord_texts,
      insert_composer, keys_held, notify, notify_picture, open_dialog, open_image, open_url,
      set_dm_list, set_folder_icon, start_gesture, toast,
   },
};
use crate::*;

pub(super) async fn dispatch(
   method: &str,
   path: &str,
   item: &serde_json::Value,
) -> Option<serde_json::Value> {
   let res = match method {
      "HOST_INFO" => {
         let now = host::now();
         let place = current_place();
         serde_json::json!({
            "ok": true,
            "plugin_version": PLUGIN_VERSION,
            "sunbird_version": host::sunbird_version(),
            "platform": platform_name(host::running_on()),
            "current_user": host::current_user().map(|u| u.to_string()),
            "local_offset": host::local_offset(now),
            "current_place": {
               "guild": place.guild.map(|g| g.to_string()),
               "channel": place.channel.map(|c| c.to_string()),
            }
         })
      },
      "CURRENT_PLACE" => {
         let place = current_place();
         serde_json::json!({
            "ok": true,
            "guild": place.guild.map(|g| g.to_string()),
            "channel": place.channel.map(|c| c.to_string()),
         })
      },
      "TOAST" => {
         let text = item
            .get("body")
            .and_then(|b| b.as_str().or_else(|| b.get("text").and_then(|v| v.as_str())))
            .unwrap_or(path);
         toast(text);
         serde_json::json!({ "ok": true })
      },
      "NOTIFY" => {
         let title = item.get("body").and_then(|b| b.get("title")).and_then(|v| v.as_str()).unwrap_or("discord-mcp");
         let body = item.get("body").and_then(|b| b.get("body")).and_then(|v| v.as_str()).map(String::from);
         let sticky = item.get("body").and_then(|b| b.get("sticky")).and_then(|v| v.as_bool()).unwrap_or(false);
         notify(title, body.as_deref(), sticky);
         serde_json::json!({ "ok": true })
      },
      "COPY" | "CLIPBOARD_COPY" => {
         let text = item
            .get("body")
            .and_then(|b| b.as_str().or_else(|| b.get("text").and_then(|v| v.as_str())))
            .unwrap_or(path);
         copy(text);
         serde_json::json!({ "ok": true })
      },
      "OPEN_URL" => {
         let url = item
            .get("body")
            .and_then(|b| b.as_str().or_else(|| b.get("url").and_then(|v| v.as_str())))
            .unwrap_or(path);
         if !is_safe_http_url(url, false) {
            return Some(serde_json::json!({ "ok": false, "error": "URL must be a valid http or https address" }));
         }
         match open_url(url) {
            Ok(()) => serde_json::json!({ "ok": true }),
            Err(e) => serde_json::json!({ "ok": false, "error": e.name() }),
         }
      },
      "INSERT_COMPOSER" => {
         let text = item
            .get("body")
            .and_then(|b| b.as_str().or_else(|| b.get("text").and_then(|v| v.as_str())))
            .unwrap_or(path);
         match insert_composer(text) {
            Ok(()) => serde_json::json!({ "ok": true }),
            Err(e) => serde_json::json!({ "ok": false, "error": e.name() }),
         }
      },
      "SHOW_MESSAGE_NOTE" => {
         let mid_str = item
            .get("body")
            .and_then(|b| b.get("message_id"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
         let text = item
            .get("body")
            .and_then(|b| b.get("text"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
         match mid_str.parse::<u64>() {
            Ok(mid) if !text.is_empty() => {
               set_note(mid, text.to_owned());
               serde_json::json!({ "ok": true, "message_id": mid_str })
            },
            _ => serde_json::json!({ "ok": false, "error": "Invalid message_id or empty text" }),
         }
      },
      "CLEAR_MESSAGE_NOTE" => {
         let mid_str = item
            .get("body")
            .and_then(|b| b.get("message_id"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
         match mid_str.parse::<u64>() {
            Ok(mid) => {
               clear_note(mid);
               serde_json::json!({ "ok": true, "message_id": mid_str })
            },
            _ => serde_json::json!({ "ok": false, "error": "Invalid message_id" }),
         }
      },
      "OPEN_IMAGE" => {
         let url = item
            .get("body")
            .and_then(|b| b.as_str().or_else(|| b.get("url").and_then(|v| v.as_str())))
            .unwrap_or(path);
         if !is_safe_http_url(url, false) {
            return Some(serde_json::json!({ "ok": false, "error": "URL must be a valid http or https address" }));
         }
         match open_image(url) {
            Ok(()) => serde_json::json!({ "ok": true }),
            Err(e) => serde_json::json!({ "ok": false, "error": e.name() }),
         }
      },
      "START_GESTURE" => {
         let mid_str = item.get("body").and_then(|b| b.get("message_id")).and_then(|v| v.as_str()).unwrap_or("");
         let g_name = item.get("body").and_then(|b| b.get("gesture")).and_then(|v| v.as_str()).unwrap_or("");
         let gesture = match g_name {
            "reply" => Gesture::Reply,
            "edit" => Gesture::Edit,
            _ => return Some(serde_json::json!({ "ok": false, "error": "gesture must be reply or edit" })),
         };
         match mid_str.parse::<u64>() {
            Ok(mid) => match start_gesture(mid, gesture) {
               Ok(()) => serde_json::json!({ "ok": true, "message_id": mid_str, "gesture": g_name }),
               Err(e) => serde_json::json!({ "ok": false, "error": e.name() }),
            },
            Err(_) => serde_json::json!({ "ok": false, "error": "Invalid message_id snowflake" }),
         }
      },
      "SET_TIMESTAMPS" => {
         let b = item.get("body");
         let str_opt = |k: &str| b.and_then(|v| v.get(k)).and_then(|v| v.as_str()).map(String::from);
         let formats = appearance::TimestampFormats {
            same_day: str_opt("same_day"),
            last_day: str_opt("last_day"),
            older: str_opt("older"),
            tooltip: str_opt("tooltip"),
         };
         match appearance::set_timestamps(&formats) {
            Ok(look) => {
               HELD.with(|h| {
                  if let Some(ref mut held) = *h.borrow_mut() {
                     held.timestamps = Some(look);
                  }
               });
               serde_json::json!({ "ok": true })
            },
            Err(e) => serde_json::json!({ "ok": false, "error": format!("{e:?}") }),
         }
      },
      "DRAWN_MESSAGE" => {
         let id_str = item
            .get("body")
            .and_then(|b| b.as_str().or_else(|| b.get("message_id").and_then(|v| v.as_str())))
            .unwrap_or("");
         match id_str.parse::<u64>() {
            Ok(mid) => match stores::drawn_message(mid) {
               Some(m) => serde_json::json!({
                  "ok": true,
                  "found": true,
                  "message": {
                     "id": m.id().map(|s| s.to_string()),
                     "channel_id": m.channel().map(|s| s.to_string()),
                     "guild_id": m.guild().map(|s| s.to_string()),
                     "author_id": m.author().and_then(|u| u.id().map(|s| s.to_string())),
                     "content": m.content(),
                  }
               }),
               None => serde_json::json!({ "ok": true, "found": false }),
            },
            Err(_) => serde_json::json!({ "ok": false, "error": "Invalid message snowflake" }),
         }
      },
      "KEYS_HELD" => match keys_held() {
         Some(k) => serde_json::json!({
            "ok": true,
            "keys": { "backspace": k.backspace, "shift": k.shift, "ctrl": k.ctrl, "alt": k.alt }
         }),
         None => serde_json::json!({ "ok": true, "keys": serde_json::Value::Null }),
      },
      "NOTIFY_PICTURE" => {
         let b = item.get("body");
         let title = b.and_then(|v| v.get("title")).and_then(|v| v.as_str()).unwrap_or("discord-mcp");
         let body = b.and_then(|v| v.get("body")).and_then(|v| v.as_str());
         let sticky = b.and_then(|v| v.get("sticky")).and_then(|v| v.as_bool()).unwrap_or(false);
         let url = b.and_then(|v| v.get("url")).and_then(|v| v.as_str()).unwrap_or("");
         if !is_safe_http_url(url, true) {
            return Some(serde_json::json!({ "ok": false, "error": "URL must be a valid https address" }));
         }
         let shape = match b.and_then(|v| v.get("shape")).and_then(|v| v.as_str()) {
            Some("square") => PictureShape::Square,
            _ => PictureShape::Circle,
         };
         notify_picture(title, body, sticky, url, shape);
         serde_json::json!({ "ok": true })
      },
      "SET_COMPLETIONS" => {
         let rows: Vec<Completion> = item
            .get("body")
            .and_then(|b| b.get("rows").and_then(|v| v.as_array()).or_else(|| b.as_array()))
            .map(|arr| {
               arr.iter()
                  .filter_map(|entry| {
                     let name = entry.get("name")?.as_str()?.to_owned();
                     let insert = entry.get("insert")?.as_str()?.to_owned();
                     Some(Completion { name, insert })
                  })
                  .collect()
            })
            .unwrap_or_default();
         if rows.is_empty() {
            HELD.with(|h| {
               if let Some(ref mut held) = *h.borrow_mut() {
                  held.completions = None;
               }
            });
            return Some(serde_json::json!({ "ok": true, "count": 0 }));
         }
         let count = rows.len();
         match add_completions(&rows) {
            Ok(handle) => {
               HELD.with(|h| {
                  if let Some(ref mut held) = *h.borrow_mut() {
                     held.completions = Some(handle);
                  }
               });
               serde_json::json!({ "ok": true, "count": count })
            },
            Err(e) => serde_json::json!({ "ok": false, "error": e.name() }),
         }
      },
      "FOLD_MESSAGES" => {
         let b = item.get("body");
         let ids: Vec<Snowflake> = b
            .and_then(|v| v.get("message_ids").and_then(|a| a.as_array()).or_else(|| v.as_array()))
            .map(|arr| {
               arr.iter()
                  .filter_map(|v| v.as_str().and_then(|s| s.parse::<u64>().ok()).or_else(|| v.as_u64()))
                  .collect()
            })
            .unwrap_or_default();
         let one = b.and_then(|v| v.get("one")).and_then(|v| v.as_str()).unwrap_or("1 folded message");
         let other = b.and_then(|v| v.get("other")).and_then(|v| v.as_str()).unwrap_or("{count} folded messages");
         let mut err_out: Option<String> = None;
         let count = ids.len();
         HELD.with(|h| {
            if let Some(ref mut held) = *h.borrow_mut() {
               if ids.is_empty() {
                  held.message_fold = None;
                  return;
               }
               if held.message_fold.is_none() {
                  match add_message_fold(one, other) {
                     Ok(fold) => held.message_fold = Some(fold),
                     Err(e) => {
                        err_out = Some(e.name().to_owned());
                        return;
                     },
                  }
               }
               if let Some(ref fold) = held.message_fold {
                  fold.update(&ids);
               }
            }
         });
         match err_out {
            Some(e) => serde_json::json!({ "ok": false, "error": e }),
            None => serde_json::json!({ "ok": true, "count": count }),
         }
      },
      "SET_FOLDER_ICON" => {
         let b = item.get("body");
         let folder = b.and_then(|v| v.get("folder")).and_then(|v| v.as_u64());
         let url = b.and_then(|v| v.get("url")).and_then(|v| v.as_str()).unwrap_or("");
         if !is_safe_http_url(url, false) {
            return Some(serde_json::json!({ "ok": false, "error": "folder (u64) and a valid http/https url are required" }));
         }
         match folder {
            Some(fid) => match set_folder_icon(fid, url) {
               Ok(handle) => {
                  HELD.with(|h| {
                     if let Some(ref mut held) = *h.borrow_mut() {
                        held.folder_icons.retain(|(id, _)| *id != fid);
                        held.folder_icons.push((fid, handle));
                     }
                  });
                  serde_json::json!({ "ok": true, "folder": fid })
               },
               Err(e) => serde_json::json!({ "ok": false, "error": e.name() }),
            },
            _ => serde_json::json!({ "ok": false, "error": "folder (u64) and url are required" }),
         }
      },
      "CLEAR_FOLDER_ICONS" => {
         let folder = item.get("body").and_then(|b| b.get("folder")).and_then(|v| v.as_u64());
         HELD.with(|h| {
            if let Some(ref mut held) = *h.borrow_mut() {
               match folder {
                  Some(fid) => held.folder_icons.retain(|(id, _)| *id != fid),
                  None => held.folder_icons.clear(),
               }
            }
         });
         serde_json::json!({ "ok": true })
      },
      "DISCORD_TEXTS" => {
         let pairs: Vec<(String, String)> = item
            .get("body")
            .and_then(|b| b.get("keys").and_then(|v| v.as_array()).or_else(|| b.as_array()))
            .map(|arr| {
               arr.iter()
                  .filter_map(|v| {
                     if let Some(s) = v.as_str() {
                        Some((s.to_owned(), s.to_owned()))
                     } else {
                        let k = v.get("key")?.as_str()?.to_owned();
                        let fb = v.get("fallback").and_then(|f| f.as_str()).unwrap_or(&k).to_owned();
                        Some((k, fb))
                     }
                  })
                  .collect()
            })
            .unwrap_or_default();
         let texts = discord_texts(&pairs);
         serde_json::json!({ "ok": true, "texts": texts })
      },
      "CURSOR_SCREEN" => serde_json::json!({
         "ok": true,
         "screen": discord::cursor_screen(),
         "local_offset_secs": host::local_offset(host::now()),
      }),
      "SET_IMAGE_LENS" => {
         let b = item.get("body");
         let lens = ImageLens {
            zoom:     b.and_then(|v| v.get("zoom")).and_then(|v| v.as_f64()).unwrap_or(2.0).clamp(1.0, 50.0),
            size:     b.and_then(|v| v.get("size")).and_then(|v| v.as_f64()).unwrap_or(250.0).clamp(50.0, 1000.0),
            speed:    b.and_then(|v| v.get("speed")).and_then(|v| v.as_f64()).unwrap_or(0.5).clamp(0.1, 5.0),
            inverted: b.and_then(|v| v.get("inverted")).and_then(|v| v.as_bool()).unwrap_or(false),
            square:   b.and_then(|v| v.get("square")).and_then(|v| v.as_bool()).unwrap_or(false),
            nearest:  b.and_then(|v| v.get("nearest")).and_then(|v| v.as_bool()).unwrap_or(false),
         };
         match add_image_lens(0, lens) {
            Ok(handle) => {
               HELD.with(|h| {
                  if let Some(ref mut held) = *h.borrow_mut() {
                     held.image_lens = Some(handle);
                  }
               });
               serde_json::json!({ "ok": true })
            },
            Err(e) => serde_json::json!({ "ok": false, "error": format!("{e:?}") }),
         }
      },
      "CLEAR_IMAGE_LENS" => {
         HELD.with(|h| {
            if let Some(ref mut held) = *h.borrow_mut() {
               held.image_lens = None;
            }
         });
         serde_json::json!({ "ok": true })
      },
      "SET_DM_LIST" => {
         let b = item.get("body");
         let sections: Vec<DmSection> = b
            .and_then(|v| v.get("sections"))
            .and_then(|v| v.as_array())
            .map(|arr| {
               arr.iter()
                  .filter_map(|s| {
                     let id = s.get("id")?.as_str()?.to_owned();
                     let name = s.get("name")?.as_str()?.to_owned();
                     let color: Option<Rgb> = s.get("color").and_then(|c| {
                        if let Some(hex) = c.as_u64() {
                           Some((hex & 0x00FF_FFFF) as Rgb)
                        } else {
                           let r = (c.get("r")?.as_u64()? & 0xFF) as u32;
                           let g = (c.get("g")?.as_u64()? & 0xFF) as u32;
                           let bl = (c.get("b")?.as_u64()? & 0xFF) as u32;
                           Some((r << 16) | (g << 8) | bl)
                        }
                     });
                     let channels: Vec<Snowflake> = s
                        .get("channels")
                        .and_then(|v| v.as_array())
                        .map(|c| {
                           c.iter()
                              .filter_map(|x| {
                                 x.as_str()
                                    .and_then(|id| id.parse::<u64>().ok())
                                    .or_else(|| x.as_u64())
                              })
                              .collect()
                        })
                        .unwrap_or_default();
                     let collapsed = s.get("collapsed").and_then(|v| v.as_bool()).unwrap_or(false);
                     let order = match s.get("order").and_then(|v| v.as_str()) {
                        Some("custom") => DmSectionOrder::Custom,
                        _ => DmSectionOrder::Recent,
                     };
                     Some(DmSection { id, name, color, channels, collapsed, order })
                  })
                  .collect()
            })
            .unwrap_or_default();
         let layout = DmListLayout {
            sections,
            dm_section_collapsible: b.and_then(|v| v.get("dm_section_collapsible")).and_then(|v| v.as_bool()).unwrap_or(true),
            dm_section_collapsed:   b.and_then(|v| v.get("dm_section_collapsed")).and_then(|v| v.as_bool()).unwrap_or(false),
         };
         let mut updated_existing = false;
         HELD.with(|h| {
            if let Some(ref mut held) = *h.borrow_mut() {
               if let Some(ref dl) = held.dm_list {
                  dl.update(&layout);
                  updated_existing = true;
               }
            }
         });
         if updated_existing {
            serde_json::json!({ "ok": true, "updated": true })
         } else {
            match set_dm_list(&layout) {
               Ok(handle) => {
                  HELD.with(|h| {
                     if let Some(ref mut held) = *h.borrow_mut() {
                        held.dm_list = Some(handle);
                     }
                  });
                  serde_json::json!({ "ok": true, "updated": false })
               },
               Err(e) => serde_json::json!({ "ok": false, "error": format!("{e:?}") }),
            }
         }
      },
      "CLEAR_DM_LIST" => {
         HELD.with(|h| {
            if let Some(ref mut held) = *h.borrow_mut() {
               held.dm_list = None;
            }
         });
         serde_json::json!({ "ok": true })
      },
      "CHOOSE" => {
         let b = item.get("body");
         let title = b.and_then(|v| v.get("title")).and_then(|v| v.as_str()).unwrap_or("").trim();
         let message = b
            .and_then(|v| v.get("message"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
         let labels: Vec<String> = b
            .and_then(|v| v.get("options"))
            .and_then(|v| v.as_array())
            .map(|arr| {
               arr.iter()
                  .filter_map(|o| o.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned))
                  .take(16)
                  .collect()
            })
            .unwrap_or_default();
         if title.is_empty() || labels.is_empty() {
            return Some(serde_json::json!({ "ok": false, "error": "title and non-empty options are required" }));
         }
         let choices: Vec<Choice> = labels.iter().map(|lbl| icon_choice(lbl, "Check")).collect();
         match choose(Some(title.to_owned()), message, choices).await {
            Some(idx) => {
               let label = labels.get(idx as usize).cloned().unwrap_or_default();
               serde_json::json!({ "ok": true, "cancelled": false, "index": idx, "label": label })
            },
            None => serde_json::json!({ "ok": true, "cancelled": true }),
         }
      },
      "SHOW_DIALOG" => {
         let b = item.get("body");
         let title = b.and_then(|v| v.get("title")).and_then(|v| v.as_str()).unwrap_or("").trim();
         let markdown = b.and_then(|v| v.get("markdown")).and_then(|v| v.as_str()).unwrap_or("").trim();
         if title.is_empty() || markdown.is_empty() {
            return Some(serde_json::json!({ "ok": false, "error": "title and markdown are required" }));
         }
         let Ok(root) = Node::create(
            Hook::StatusDialog.into(),
            &Component::Column(Stack {
               gap: Space::Sm,
               align: Align::Stretch,
               wrap: false,
            }),
         ) else {
            return Some(serde_json::json!({ "ok": false, "error": "Failed to create dialog container" }));
         };
         if let Ok(scroll) = Node::create(
            Hook::StatusDialog.into(),
            &Component::Scroll(crate::sunbird::plugin::ui::Scroll {
               max_height: Some(420),
               columns: 1,
            }),
         ) {
            if let Ok(body_node) = Node::create_markup(Hook::StatusDialog.into(), markdown) {
               scroll.insert(&body_node, None);
            }
            root.insert(&scroll, None);
         }
         let dialog = Dialog {
            title: title.to_owned(),
            subtitle: None,
            size: DialogSize::Medium,
         };
         match open_dialog(&dialog, &root, None) {
            Ok(mounted) => {
               STATUS_MODAL.with_borrow_mut(|slot| *slot = Some(mounted));
               serde_json::json!({ "ok": true })
            },
            Err(e) => serde_json::json!({ "ok": false, "error": format!("{e:?}") }),
         }
      },
      _ => return None,
   };
   Some(res)
}

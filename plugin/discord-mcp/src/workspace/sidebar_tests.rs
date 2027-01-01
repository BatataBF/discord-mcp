   use crate::util::split_report_sections;
   use crate::{ButtonStyle, Component, Icon};
   use super::*;

   #[test]
   fn summary_navigation_handles_intro_duplicates_removed_media_and_code() {
      let sections = split_report_sections("Intro\n## Detalles\nUna cosa\n```\n## example\n```\n## Detalles\nDos");
      let topics = summary_topics(&sections);
      assert_eq!(topics.len(), 2);
      assert_eq!(topics[0].value, "1");
      assert_eq!(topics[1].value, "2");
      for request in ["0", "3", "media", "invalid"] {
         assert_eq!(summary_selection(request, &topics, 0), "all");
      }
      assert_eq!(summary_selection("2", &topics, 0), "2");
      assert_eq!(summary_selection("media", &topics, 3), "media");
      assert!(summary_topics(&sections[..1]).is_empty());
   }

   #[test]
   fn follow_up_keeps_drafts_and_marks_truncated_unicode() {
      let seed = summary_prompt("Resumen", &"🌎".repeat(301));
      assert!(seed.ends_with("…\n\n"));
      let draft = prepend_context(&seed, "¿Qué falta?");
      assert!(draft.ends_with("¿Qué falta?"));
      assert_eq!(prepend_context(&seed, &draft), draft);
      assert_eq!(summary_prompt("Resumen", "Tema"), "Resumen\nTema\n\n");
   }

   #[test]
   fn context_uses_the_toolbar_button_and_a_non_color_selection_cue() {
      for enabled in [true, false] {
         let Component::Button(control) = context_control("Context", enabled) else { panic!() };
         assert_eq!(control.active, enabled);
         let Some(Icon::Mana(glyph)) = control.icon else { panic!() };
         assert_eq!(glyph, if enabled { "CircleCheck" } else { "CircleMinus" });
         assert!(matches!(control.style, ButtonStyle::Pill));
         assert_eq!(control.label, "Context");
      }
   }

   #[test]
   fn account_header_uses_discord_name_and_avatar() {
      let mut data = serde_json::json!({
         "global_name": " Alice ", "username": "alice", "avatar": "abc123"
      });
      let profile = AccountProfile::from_user(42, &data).unwrap();
      assert_eq!(profile.name, "Alice");
      assert_eq!(profile.avatar, "https://cdn.discordapp.com/avatars/42/abc123.png?size=64");
      data["global_name"] = " ".into();
      data["avatar"] = serde_json::Value::Null;
      let profile = AccountProfile::from_user(42, &data).unwrap();
      assert_eq!(profile.name, "alice");
      assert!(profile.avatar.contains("/embed/avatars/"));
      assert!(AccountProfile::from_user(42, &serde_json::json!({})).is_none());
   }

   #[test]
   fn submit_matches_mode_and_non_text_inputs() {
      let mut st = WorkspaceState::default();
      assert!(!can_submit(&st));
      st.input_text = "  \n".into();
      assert!(!can_submit(&st));
      st.input_text = "¿Qué pasó?".into();
      assert!(can_submit(&st));
      st.input_text.clear();
      st.composer_attachments.push(ComposerAttachment {
         name: "notes.txt".into(), path: "/tmp/notes.txt".into(), size: 10, kind: "text".into(),
      });
      assert!(can_submit(&st));
      st.composer_mode = ComposerMode::Translate;
      assert!(!can_submit(&st));
      st.composer_mentions.push(("@name".into(), "<@123>".into()));
      assert!(can_submit(&st));
   }

   #[test]
   fn local_file_labels_leave_remote_links_and_mixed_markdown_alone() {
      assert_eq!(local_file_reference("[Notes](/home/me/a (1).md)"), Some(("Notes", "/home/me/a (1).md")));
      assert_eq!(local_file_reference(r"[Notes](C:\docs\a.txt)"), Some(("Notes", r"C:\docs\a.txt")));
      for line in ["[a](//example.org)", "[a](https://example.org)", "[a](discord://-/channels/1/2)",
                   "[a](/a) [b](/b)", "[a]()", "See [a](/a)"] {
         assert_eq!(local_file_reference(line), None);
      }
   }

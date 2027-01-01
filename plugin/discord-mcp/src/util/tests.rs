   use super::*;

   #[test]
   fn chat_navigation_preserves_orphan_and_unanswered_turns() {
      let roles = ["assistant", "user", "assistant", "user", "user"];
      assert_eq!(conversation_starts(roles.into_iter()), vec![0, 1, 3, 4]);
      assert!(conversation_starts(std::iter::empty()).is_empty());
   }

   #[test]
   fn digest_index_keeps_intro_and_fenced_headings() {
      let sections = split_report_sections("Intro\n## One\n```\n# code\n```\n## Two\nFinal");
      assert_eq!(sections.len(), 3);
      assert!(sections[1].1.contains("# code"));
      assert_eq!(sections[2].0, "Two");
   }

   #[test]
   fn truncate_utf8_respects_multibyte_boundaries() {
      let s = "Hello 🎄 world";
      assert_eq!(truncate_utf8(s, 8), "Hello ");
      assert_eq!(truncate_utf8(s, 10), "Hello 🎄");
      assert_eq!(truncate_utf8(s, 100), s);
   }

   #[test]
   fn url_encode_encodes_spaces_and_symbols() {
      assert_eq!(url_encode("hello world/a?b=1"), "hello%20world%2Fa%3Fb%3D1");
   }

   #[test]
   fn base64_encodes_standard_vectors() {
      assert_eq!(encode_base64(b""), "");
      assert_eq!(encode_base64(b"f"), "Zg==");
      assert_eq!(encode_base64(b"fo"), "Zm8=");
      assert_eq!(encode_base64(b"foo"), "Zm9v");
      assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
   }

   #[test]
   fn loopback_url_check_blocks_remote_hosts() {
      assert!(is_loopback_url("http://127.0.0.1:7842"));
      assert!(is_loopback_url("http://localhost:7842"));
      assert!(is_loopback_url("HTTP://LOCALHOST:7842"));
      assert!(is_loopback_url("http://[::1]:7842"));
      assert!(is_loopback_url("http://[::1]"));
      assert!(is_loopback_url("http://127.0.0.1"));
      assert!(is_loopback_url("http://localhost"));
      assert!(is_loopback_url("http://127.0.0.1:7842/"));
      assert!(!is_loopback_url("https://example.com"));
      assert!(!is_loopback_url("http://192.168.1.10:7842"));
      assert!(!is_loopback_url("http://localhost:7842@evil.com"));
      assert!(!is_loopback_url("http://127.0.0.1:abc"));
      assert!(!is_loopback_url("http://127.0.0.1:0"));
      assert!(!is_loopback_url("http://127.0.0.1:07842"));
      assert!(!is_loopback_url("http://127.0.0.1:7842/extra"));
      assert!(!is_loopback_url("http://127.0.0.1:7842/?x=1"));
      assert!(!is_loopback_url("http://[::2]:7842"));

      assert!(is_safe_http_url("https://discord.com/channels/1/2", true));
      assert!(!is_safe_http_url("http://discord.com/channels/1/2", true));
      assert!(is_safe_http_url("http://example.com/path", false));
      assert!(!is_safe_http_url("javascript:alert(1)", false));
      assert!(!is_safe_http_url("https://user@example.com/a", true));
      assert!(is_safe_jump_url("discord://-/channels/1/2/3"));
      assert!(!is_safe_jump_url("file:///etc/passwd"));
      assert!(is_safe_theme_filename("mocha.css"));
      assert!(!is_safe_theme_filename("../secret.css"));
      assert!(!is_safe_theme_filename("dir/file.css"));
   }

   #[test]
   fn discord_api_path_and_readonly_sql_block_bypass_attempts() {
      assert!(is_safe_discord_api_path("/channels/123456789012345678/messages?limit=25"));
      assert!(!is_safe_discord_api_path("/users/@me/tokens?x=1"));
      assert!(!is_safe_discord_api_path("/users/%40me/tokens"));
      assert!(!is_safe_discord_api_path("/%61uth/login"));
      assert!(!is_safe_discord_api_path("/users/@me/./sessions"));
      assert!(!is_safe_discord_api_path("/users/@me/settings"));
      assert!(!is_safe_discord_api_path("/users/@me/connections"));
      assert!(!is_safe_discord_api_path("/oauth2/token"));
      assert!(!is_safe_discord_api_path("/applications/1/commands"));
      assert!(!is_safe_discord_api_path("/guilds/123456789012345678/mfa"));
      assert!(!is_safe_discord_write_path("/users/@me"));
      assert!(is_safe_discord_write_path("/channels/123456789012345678/messages"));

      assert!(is_safe_ai_query_path("/channels/123456789012345678/messages?limit=20"));
      assert!(is_safe_ai_query_path("/guilds/123456789012345678/roles"));
      assert!(is_safe_ai_query_path("/users/@me/guilds"));
      assert!(is_safe_ai_query_path("/users/123456789012345678"));
      assert!(!is_safe_ai_query_path("/users/@me"));
      assert!(!is_safe_ai_query_path("/science"));

      assert!(path_hits_blocked_channel("/channels/123456789012345678/messages", "123456789012345678"));
      assert!(path_hits_blocked_channel("/channels/%31%32%33456789012345678/messages", "123456789012345678"));
      assert!(!path_hits_blocked_channel("/channels/9123456789012345678/messages", "123456789012345678"));

      assert!(is_safe_readonly_sql("SELECT id FROM messages WHERE v LIKE '%update%' LIMIT 10"));
      assert!(is_safe_readonly_sql("SELECT v FROM messages WHERE v LIKE '%release%' LIMIT 5"));
      assert!(!is_safe_readonly_sql("SELECT\t* FROM pragma_table_info('messages')"));
      assert!(!is_safe_readonly_sql("SELECT * FROM sqlite_master"));
      assert!(!is_safe_readonly_sql("WITH RECURSIVE x(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM x) SELECT * FROM x"));
      assert!(!is_safe_readonly_sql("SELECT zeroblob(100000000)"));
      assert!(!is_safe_readonly_sql("SELECT 1 -- comment"));
      assert!(!is_safe_readonly_sql("PRAGMA user_version"));
   }

   #[test]
   fn channel_blocklist_matches_csv_and_whitespace() {
      assert!(is_channel_blocked("123456789012345678", "123456789012345678"));
      assert!(is_channel_blocked("222", "111, 222 , 333"));
      assert!(is_channel_blocked("333", "111 222\n333"));
      assert!(!is_channel_blocked("22", "111, 222, 333"));
      assert!(!is_channel_blocked("", "111, 222"));
   }

   #[test]
   fn strips_inline_markdown_and_preserves_unicode_and_balanced_urls() {
      assert_eq!(
         strip_inline_markdown("***Hi*** _italic_ **bold** __under__ ~~old~~ `code` ||hid|| \\*lit\\* [Docs](https://example.com)"),
         "Hi italic bold under old code hid *lit* Docs"
      );
      assert_eq!(strip_inline_markdown("keep_snake_case intact"), "keep_snake_case intact");
      assert_eq!(strip_inline_markdown("café_latte_blend"), "café_latte_blend");
      assert_eq!(
         strip_inline_markdown("[Rust](https://en.wikipedia.org/wiki/Rust_(programming_language))"),
         "Rust"
      );
      let wiki = extract_links("See [Rust](https://en.wikipedia.org/wiki/Rust_(programming_language)) and https://en.wikipedia.org/wiki/C_(programming_language)");
      assert_eq!(wiki.len(), 2);
      assert_eq!(wiki[0].1, "https://en.wikipedia.org/wiki/Rust_(programming_language)");
      assert_eq!(wiki[1].1, "https://en.wikipedia.org/wiki/C_(programming_language)");
      let (u, _, _) = collect_mention_ids("1 < 2 and <@100000000000000001>");
      assert_eq!(u, vec!["100000000000000001"]);
      assert_eq!(format_unix_timestamp(100, Some('R'), 0, 150), "1min ago");
      assert_eq!(format_unix_timestamp(150, Some('R'), 0, 100), "in 1min");
   }

   #[test]
   fn resolves_all_discord_entities_and_timestamps() {
      let users = vec![("100000000000000001".into(), "alice".into())];
      let channels = vec![("200000000000000002".into(), "announcements".into())];
      let roles = vec![("999888777666555444".into(), "Admins".into())];
      let text = "DM <@100000000000000001> in <#200000000000000002> <@&999888777666555444> </poll create:12345> <id:guide> at <t:1771185600:F> (<t:1771185600:R>) <:fire:12345> <https://example.com> ||secret||";
      let resolved = resolve_discord_syntax(text, &users, &channels, &roles, 0, 1771185600 + 7200);
      assert!(resolved.contains("@alice"));
      assert!(resolved.contains("#announcements"));
      assert!(resolved.contains("@Admins"));
      assert!(resolved.contains("/poll create"));
      assert!(resolved.contains("#Server Guide"));
      assert!(resolved.contains("Sun, 15 Feb 2026 20:00"));
      assert!(resolved.contains("2h ago"));
      assert!(resolved.contains(":fire:"));
      assert!(resolved.contains("https://example.com"));
      assert!(!resolved.contains("<https://"));
      assert!(resolved.contains("secret"));
      assert!(!resolved.contains("<@"));
      assert!(!resolved.contains("<t:"));

      let links = extract_links("See [Sample Docs](https://docs.example.com/guide#quic) and https://github.com/example-org/");
      assert_eq!(links.len(), 2);
      assert_eq!(links[0], ("Sample Docs".into(), "https://docs.example.com/guide#quic".into()));
      assert_eq!(links[1], ("github.com/example-org".into(), "https://github.com/example-org/".into()));

      assert_eq!(
         friendly_link_label("https://cdn.discordapp.com/attachments/1/2/Demo_Clip.mp4?ex=1&is=2"),
         "▶ Demo_Clip.mp4"
      );
      assert_eq!(
         friendly_link_label("https://cdn.discordapp.com/attachments/1/2/Screenshot.png?ex=1"),
         "Screenshot.png"
      );
      let (thumb, w, h, is_vid) = media_preview_spec(
         "https://cdn.discordapp.com/attachments/1/2/Demo_Clip.mp4?ex=1",
         Some((1280, 720)),
         440,
         260,
      )
      .unwrap();
      assert!(thumb.starts_with("https://media.discordapp.net/attachments/1/2/Demo_Clip.mp4?ex=1&format=webp"));
      assert!(is_vid);
      assert_eq!((w, h), (440, 248));
      // Portrait images preserve exact aspect ratio (never 280x240 overflow!)
      assert_eq!(fit_media_dimensions((182, 261), 440, 260), (181, 260));
      assert_eq!(fit_media_dimensions((1113, 435), 440, 260), (440, 172));
      assert_eq!(fit_media_dimensions((675, 156), 440, 260), (440, 102));
      // Static images with unknown dimensions must not guess an overflowing box
      assert!(media_preview_spec("https://cdn.discordapp.com/attachments/1/2/a.png", None, 440, 260).is_none());
      // Brackets before a Markdown link must NOT corrupt the extracted label
      let bracketed = extract_links("- **[2026-09-24] Alice:** Posted [image.png](https://cdn.discordapp.com/attachments/1/2/image.png)");
      assert_eq!(bracketed.len(), 1);
      assert_eq!(bracketed[0].0, "image.png");
      assert_eq!(
         strip_inline_markdown("**[2026-09-24] Alice:** [image.png](https://example.com/a.png)"),
         "[2026-09-24] Alice: image.png"
      );
      // Canonical media key matches despite query params and cdn vs media host
      assert_eq!(
         canonical_media_key("https://cdn.discordapp.com/attachments/1/2/a.png?ex=1&hm=2&"),
         canonical_media_key("https://media.discordapp.net/attachments/1/2/a.png?ex=9")
      );
      // Media tokens extract cleanly and strip orphan bilingual attachment labels
      let (clean_line, ids) = extract_media_tokens("  - Adjuntos: [media:1 image.png] [media:2]");
      assert!(clean_line.is_empty());
      assert_eq!(ids, vec![1, 2]);
      let (clean_prose, ids2) = extract_media_tokens("- Alice uploaded screenshot [media:3]");
      assert_eq!(clean_prose, "- Alice uploaded screenshot");
      assert_eq!(ids2, vec![3]);
      let (clean_code, ids3) = extract_media_tokens("Call foo() and check [media:1]");
      assert_eq!(clean_code, "Call foo() and check");
      assert_eq!(ids3, vec![1]);
      // GIF URLs are stripped from channel message text while preserving unrelated whitespace
      assert!(strip_gif_urls("https://tenor.com/view/sample-gif-123").is_empty());
      assert!(strip_gif_urls("https://klipy.com/gifs/sample-clip-2").is_empty());
      assert_eq!(strip_gif_urls("Hello https://tenor.com/abc.gif world"), "Hello world");
      assert_eq!(strip_gif_urls("  indented   code"), "  indented   code");
      // Duplicate URLs (with/without trailing slash or inside Markdown link) must deduplicate
      let dedup = extract_links("https://example.org/ | [example.org](https://example.org)");
      assert_eq!(dedup.len(), 1);
      // GIFs and stickers are ignored for previews
      assert!(media_preview_spec("https://media.tenor.com/abc/sample.gif", Some((200, 200)), 440, 260).is_none());
      assert!(media_preview_spec("https://cdn.discordapp.com/attachments/1/2/anim.gif", Some((200, 200)), 440, 260).is_none());
      assert!(media_preview_spec("https://media.discordapp.net/stickers/123.png", Some((200, 200)), 440, 260).is_none());

      // Assistant draft, action, and leftover query directive parsing
      let reply = "Here is the draft:\n```discord-query\n{\"method\":\"GET\",\"path\":\"/users/@me/guilds\"}\n```\n```discord-draft\nHello team!\n```\n```discord-action\n{\"action\":\"send_message\",\"channel_id\":\"123456789012345678\",\"content\":\"Hello team!\",\"summary\":\"Send greeting\"}\n```";
      let (disp, draft, acts) = parse_assistant_directives(reply);
      assert_eq!(disp, "Here is the draft:");
      assert_eq!(draft.as_deref(), Some("Hello team!"));
      assert_eq!(acts.len(), 1);
      assert_eq!(acts[0].action, "send_message");
      assert_eq!(acts[0].summary, "Send greeting");
   }

   #[test]
   fn unwraps_backticked_discord_tokens_and_preserves_cached_pills() {
      let raw = "Mentioned `<@100000000000000001>` and `<@100000000000000002>` in `<#200000000000000002>` with `<@&999888777666555444>` (`cargo test` stays intact) https://example.com/#general\n```\n`<@100000000000000001>`\n```";
      let unwrapped = unwrap_backticked_discord_tokens(raw);
      assert!(unwrapped.contains("Mentioned <@100000000000000001> and <@100000000000000002> in <#200000000000000002> with <@&999888777666555444> (`cargo test` stays intact)"));
      assert!(unwrapped.contains("```\n`<@100000000000000001>`\n```"));

      let rendered = resolve_discord_syntax_for_markup(
         raw,
         &DiscordMarkupEntities {
            users: &[
               ("100000000000000001".into(), "Alice".into()),
               ("100000000000000002".into(), "Bob".into()),
            ],
            channels: &[("200000000000000002".into(), "general".into())],
            roles: &[("999888777666555444".into(), "Mods".into())],
            cached_users: &["100000000000000001".into()],
            cached_channels: &["200000000000000002".into()],
            cached_roles: &["999888777666555444".into()],
         },
      );
      assert!(rendered.contains("<@100000000000000001>"));
      assert!(rendered.contains("@Bob"));
      assert!(rendered.contains("<#200000000000000002>"));
      assert!(rendered.contains("https://example.com/#general"));
      assert!(rendered.contains("```\n`<@100000000000000001>`\n```"));
      assert!(rendered.contains("<@&999888777666555444>"));
   }

   #[test]
   fn parses_key_value_cache_sql_query_blocks() {
      let raw = "```discord-query\n{\"method\":\"SQL\",\"sql\":\"SELECT json_extract(CAST(m.v AS TEXT), '$.id') FROM messages m LIMIT 10\"}\n```";
      let queries = parse_discord_queries(raw);
      assert_eq!(queries.len(), 1);
      assert_eq!(queries[0].method, "SQL");
      assert!(queries[0].sql.contains("CAST(m.v AS TEXT)"));
   }

   #[test]
   fn composer_triggers_autocomplete_and_mention_expansion() {
      assert_eq!(
         extract_active_trigger("/sum"),
         Some((0, TriggerKind::Slash, "sum".into()))
      );
      assert_eq!(extract_active_trigger("/summarize 50"), None);
      assert_eq!(
         extract_active_trigger("Hello @Rob"),
         Some((6, TriggerKind::User, "Rob".into()))
      );
      assert_eq!(
         extract_active_trigger("Notify @&Mod"),
         Some((7, TriggerKind::Role, "Mod".into()))
      );
      assert_eq!(
         extract_active_trigger("See #gen"),
         Some((4, TriggerKind::Channel, "gen".into()))
      );

      let picked = apply_autocomplete_pick("Hello @Rob", 6, "@Robert");
      assert_eq!(picked, "Hello @Robert ");

      let expanded = expand_composer_mentions(
         "Hello @Robert and @Rob in #general-chat @&Mods",
         &[
            ("@Robert".into(), "<@100000000000000002>".into()),
            ("@Rob".into(), "<@111111111111111111>".into()),
            ("#general-chat".into(), "<#222222222222222222>".into()),
            ("@&Mods".into(), "<@&333333333333333333>".into()),
         ],
      );
      assert_eq!(
         expanded,
         "Hello <@100000000000000002> and <@111111111111111111> in <#222222222222222222> <@&333333333333333333>"
      );
   }

   #[test]
   fn fuzzy_matching_and_avatar_urls_work() {
      let s_exact = fuzzy_match_score("alpha", "Alpha").unwrap();
      let s_prefix = fuzzy_match_score("alph", "Alpha Bot").unwrap();
      let s_fuzzy = fuzzy_match_score("alx", "Sample Alpha Index").unwrap();
      assert!(s_exact < s_prefix);
      assert!(s_prefix < s_fuzzy);
      assert!(fuzzy_match_score("zzzz", "Alpha").is_none());

      assert_eq!(
         discord_avatar_url(Some("100"), "200", Some("abc"), Some("def"), Some("0")),
         "https://cdn.discordapp.com/guilds/100/users/200/avatars/abc.png?size=64"
      );
      assert_eq!(
         discord_avatar_url(Some("100"), "200", None, Some("def"), Some("0")),
         "https://cdn.discordapp.com/avatars/200/def.png?size=64"
      );
      assert!(discord_avatar_url(None, "100000000000000003", None, None, Some("0"))
         .starts_with("https://cdn.discordapp.com/embed/avatars/"));

      assert_eq!(strip_trigger_from_input("@alph", 0), "");
      assert_eq!(strip_trigger_from_input("ask about @alph", 10), "ask about ");
      assert_eq!(extract_active_trigger("  /sum"), Some((2, TriggerKind::Slash, "sum".into())));
      assert_eq!(
         compose_with_attached_mentions(
            "what changed today",
            &[("@Alpha".into(), "<@100000000000000003>".into())]
         ),
         "<@100000000000000003> what changed today"
      );
      assert_eq!(
         compose_with_attached_mentions(
            "",
            &[("@Alpha".into(), "<@100000000000000003>".into())]
         ),
         "<@100000000000000003>"
      );
   }

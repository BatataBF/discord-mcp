use serde_json::{json, Value};

use crate::platform::is_disallowed_remote_host;

use super::*;

#[test]
fn dispatches_all_223_phoenix_tools_and_validates_inputs() {
    let defs = definitions();
    assert_eq!(defs.len(), 223);
    for d in defs {
        assert!(d["annotations"]["readOnlyHint"].is_boolean());
        assert!(d["annotations"]["destructiveHint"].is_boolean());
    }
    assert!(is_allowed_client_action("VOICE_ACTION"));
    assert!(!is_allowed_client_action("EVIL_ACTION"));
    assert!(dispatch("unknown_tool", &json!({})).is_none());

    let id = "123456789012345678";
    let valid: Vec<(&str, Value)> = vec![
        ("phoenix_host_info", json!({})),
        (
            "phoenix_notify",
            json!({"title":"Hi","body":"msg","sticky":true}),
        ),
        ("phoenix_clipboard_copy", json!({"text":"copied"})),
        ("phoenix_open_url", json!({"url":"https://discord.com"})),
        (
            "phoenix_open_image",
            json!({"url":"https://cdn.discordapp.com/a.png"}),
        ),
        ("phoenix_insert_composer", json!({"text":"draft"})),
        ("phoenix_mark_read", json!({"guild_ids":[id]})),
        ("phoenix_set_game_activity", json!({"shown":true})),
        (
            "phoenix_set_account_switch",
            json!({"key":"status.show_current_game","on":false}),
        ),
        ("phoenix_voice_action", json!({"action":"toggle_mute"})),
        ("phoenix_signed_in_accounts", json!({})),
        ("phoenix_share_sources", json!({})),
        ("phoenix_last_share", json!({})),
        (
            "phoenix_share_screen",
            json!({"source":"screen-handle:1","sound":true}),
        ),
        ("phoenix_stop_stream", json!({"key":"guild:1:2:3"})),
        ("phoenix_record_voice_message", json!({"channel_id":id})),
        (
            "phoenix_start_gesture",
            json!({"message_id":id,"gesture":"reply"}),
        ),
        ("phoenix_list_themes", json!({})),
        ("phoenix_apply_theme", json!({"file":"dark.css"})),
        ("phoenix_apply_css", json!({"css":"body{}"})),
        ("phoenix_clear_theme", json!({})),
        ("phoenix_list_fonts", json!({})),
        (
            "phoenix_set_fonts",
            json!({"main":"Inter","mono":"JetBrains Mono"}),
        ),
        ("phoenix_enable_tweak", json!({"name":"compact"})),
        ("phoenix_clear_tweaks", json!({"name":"compact"})),
        ("phoenix_find_message", json!({"message_id":id})),
        ("phoenix_clear_message_note", json!({"message_id":id})),
        ("phoenix_list_sounds", json!({})),
        ("phoenix_silence_sound", json!({"name":"message1"})),
        ("phoenix_clear_silenced_sounds", json!({"name":"message1"})),
        (
            "phoenix_list_reactions",
            json!({"channel_id":id,"message_id":id,"emoji":"🔥","after":id,"limit":10}),
        ),
        (
            "phoenix_delete_own_reaction",
            json!({"channel_id":id,"message_id":id,"emoji":"🔥"}),
        ),
        (
            "phoenix_delete_user_reaction",
            json!({"channel_id":id,"message_id":id,"emoji":"🔥","user_id":id,"confirm":true}),
        ),
        (
            "phoenix_pin_message",
            json!({"channel_id":id,"message_id":id}),
        ),
        (
            "phoenix_unpin_message",
            json!({"channel_id":id,"message_id":id,"confirm":true}),
        ),
        ("phoenix_create_dm", json!({"recipient_id":id})),
        ("phoenix_get_channel", json!({"channel_id":id})),
        ("phoenix_get_guild", json!({"guild_id":id})),
        ("phoenix_list_guild_webhooks", json!({"guild_id":id})),
        ("phoenix_list_guild_invites", json!({"guild_id":id})),
        (
            "phoenix_list_scheduled_events",
            json!({"guild_id":id,"with_user_count":true}),
        ),
        ("phoenix_list_active_threads", json!({"guild_id":id})),
        ("phoenix_hide_ui_element", json!({"id":"composer.gift"})),
        ("phoenix_open_themes_folder", json!({})),
        (
            "phoenix_set_timestamps",
            json!({"same_day":"[Today at] HH:mm"}),
        ),
        ("phoenix_drawn_message", json!({"message_id":id})),
        ("phoenix_cache_held_messages", json!({"message_ids":[id]})),
        ("phoenix_keys_held", json!({})),
        (
            "phoenix_notify_picture",
            json!({"title":"Hi","url":"https://cdn.discordapp.com/a.png","shape":"square"}),
        ),
        ("phoenix_set_voice_status", json!({"text":"In meeting"})),
        (
            "phoenix_set_completions",
            json!({"rows":[{"name":"shrug","insert":"¯\\_(ツ)_/¯"}]}),
        ),
        ("phoenix_fold_messages", json!({"message_ids":[id]})),
        (
            "phoenix_set_folder_icon",
            json!({"folder":1,"url":"https://cdn.discordapp.com/a.png"}),
        ),
        ("phoenix_clear_folder_icons", json!({"folder":1})),
        ("phoenix_discord_texts", json!({"keys":["OK"]})),
        (
            "phoenix_request_as",
            json!({"user_id":id,"method":"GET","path":"/users/@me"}),
        ),
        (
            "phoenix_search_guild_members",
            json!({"guild_id":id,"query":"alice","limit":10}),
        ),
        (
            "phoenix_list_bans",
            json!({"guild_id":id,"before":id,"after":id,"limit":10}),
        ),
        ("phoenix_list_automod_rules", json!({"guild_id":id})),
        ("phoenix_list_guild_emojis", json!({"guild_id":id})),
        (
            "phoenix_list_guild_soundboard_sounds",
            json!({"guild_id":id}),
        ),
        ("phoenix_get_guild_vanity_url", json!({"guild_id":id})),
        ("phoenix_get_guild_onboarding", json!({"guild_id":id})),
        ("phoenix_get_welcome_screen", json!({"guild_id":id})),
        ("phoenix_get_widget", json!({"guild_id":id})),
        (
            "phoenix_get_scheduled_event_users",
            json!({"guild_id":id,"event_id":id,"with_member":true,"before":id,"after":id,"limit":10}),
        ),
        (
            "phoenix_list_audit_logs",
            json!({"guild_id":id,"user_id":id,"action_type":22,"before":id,"after":id,"limit":10}),
        ),
        (
            "phoenix_follow_announcement_channel",
            json!({"channel_id":id,"webhook_channel_id":id}),
        ),
        (
            "phoenix_delete_all_reactions",
            json!({"channel_id":id,"message_id":id,"confirm":true}),
        ),
        (
            "phoenix_send_soundboard_sound",
            json!({"channel_id":id,"sound_id":id,"source_guild_id":id}),
        ),
        ("phoenix_import_font", json!({})),
        ("phoenix_set_face", json!({"face":"system"})),
        ("phoenix_restart_client", json!({"confirm":true})),
        ("phoenix_cursor_screen", json!({})),
        ("phoenix_use_imported_sound", json!({"name":"message1"})),
        ("phoenix_import_sound_file", json!({"name":"message1"})),
        (
            "phoenix_set_image_lens",
            json!({"zoom":3.0,"size":300.0,"speed":0.8,"inverted":true,"square":true,"nearest":false}),
        ),
        ("phoenix_clear_image_lens", json!({})),
        (
            "phoenix_set_dm_list",
            json!({"sections":[{"id":"fav","name":"Favorites","channels":[id],"order":"custom"}],"dm_section_collapsible":true}),
        ),
        ("phoenix_clear_dm_list", json!({})),
        (
            "phoenix_send_friend_request",
            json!({"username":"alice","discriminator":0}),
        ),
        ("phoenix_set_relationship", json!({"user_id":id,"type":1})),
        (
            "phoenix_remove_relationship",
            json!({"user_id":id,"confirm":true}),
        ),
        ("phoenix_get_user_note", json!({"user_id":id})),
        (
            "phoenix_set_user_note",
            json!({"user_id":id,"note":"teammate"}),
        ),
        ("phoenix_list_connections", json!({})),
        ("phoenix_get_user_affinities", json!({})),
        ("phoenix_get_guild_affinities", json!({})),
        ("phoenix_list_boost_subscriptions", json!({})),
        ("phoenix_dismiss_mention", json!({"message_id":id})),
        (
            "phoenix_ack_message",
            json!({"channel_id":id,"message_id":id}),
        ),
        (
            "phoenix_update_guild_notification_settings",
            json!({"guild_id":id,"settings":{"muted":true}}),
        ),
        (
            "phoenix_modify_own_guild_member",
            json!({"guild_id":id,"patch":{"nick":"botless"}}),
        ),
        ("phoenix_leave_guild", json!({"guild_id":id,"confirm":true})),
        (
            "phoenix_search_channel_messages",
            json!({"channel_id":id,"content":"hello","author_id":id,"offset":25}),
        ),
        ("phoenix_close_dm", json!({"channel_id":id,"confirm":true})),
        (
            "phoenix_add_group_dm_recipient",
            json!({"channel_id":id,"user_id":id}),
        ),
        (
            "phoenix_remove_group_dm_recipient",
            json!({"channel_id":id,"user_id":id,"confirm":true}),
        ),
        (
            "phoenix_ring_dm_call",
            json!({"channel_id":id,"action":"ring","recipients":[id]}),
        ),
        ("phoenix_get_member", json!({"guild_id":id,"user_id":id})),
        (
            "phoenix_create_guild_channel",
            json!({"guild_id":id,"name":"general","type":0,"topic":"hi","parent_id":id}),
        ),
        (
            "phoenix_edit_channel",
            json!({"channel_id":id,"patch":{"name":"renamed"}}),
        ),
        (
            "phoenix_delete_channel",
            json!({"channel_id":id,"confirm":true}),
        ),
        (
            "phoenix_create_thread",
            json!({"channel_id":id,"message_id":id,"name":"thread","auto_archive_duration":60,"type":11}),
        ),
        ("phoenix_list_channel_webhooks", json!({"channel_id":id})),
        (
            "phoenix_create_webhook",
            json!({"channel_id":id,"name":"hook"}),
        ),
        (
            "phoenix_delete_webhook",
            json!({"webhook_id":id,"confirm":true}),
        ),
        (
            "phoenix_get_invite",
            json!({"code":"discord-devs","with_counts":true,"with_expiration":true}),
        ),
        (
            "phoenix_create_invite",
            json!({"channel_id":id,"max_age":3600,"max_uses":5,"temporary":false,"unique":true}),
        ),
        (
            "phoenix_delete_invite",
            json!({"code":"discord-devs","confirm":true}),
        ),
        (
            "phoenix_create_role",
            json!({"guild_id":id,"name":"Mod","color":255,"hoist":true,"mentionable":true,"permissions":"8"}),
        ),
        (
            "phoenix_edit_role",
            json!({"guild_id":id,"role_id":id,"patch":{"name":"Admin"}}),
        ),
        (
            "phoenix_delete_role",
            json!({"guild_id":id,"role_id":id,"confirm":true}),
        ),
        (
            "phoenix_kick_member",
            json!({"guild_id":id,"user_id":id,"confirm":true}),
        ),
        (
            "phoenix_ban_member",
            json!({"guild_id":id,"user_id":id,"delete_message_seconds":3600,"confirm":true}),
        ),
        (
            "phoenix_unban_member",
            json!({"guild_id":id,"user_id":id,"confirm":true}),
        ),
        (
            "phoenix_bulk_delete_messages",
            json!({"channel_id":id,"messages":[id,id],"confirm":true}),
        ),
        (
            "phoenix_delete_emoji_reactions",
            json!({"channel_id":id,"message_id":id,"emoji":"🔥","confirm":true}),
        ),
        ("phoenix_list_default_soundboard_sounds", json!({})),
        ("phoenix_list_voice_regions", json!({})),
        ("phoenix_get_stage_instance", json!({"channel_id":id})),
        ("phoenix_list_guild_templates", json!({"guild_id":id})),
        ("phoenix_list_integrations", json!({"guild_id":id})),
        (
            "phoenix_get_guild_prune_count",
            json!({"guild_id":id,"days":7}),
        ),
        (
            "phoenix_create_scheduled_event",
            json!({"guild_id":id,"payload":{"name":"Live"}}),
        ),
        (
            "phoenix_delete_scheduled_event",
            json!({"guild_id":id,"event_id":id,"confirm":true}),
        ),
        (
            "phoenix_create_automod_rule",
            json!({"guild_id":id,"payload":{"name":"Filter"}}),
        ),
        (
            "phoenix_delete_automod_rule",
            json!({"guild_id":id,"rule_id":id,"confirm":true}),
        ),
        // 3 new native Sunbird WIT tools
        (
            "phoenix_choose",
            json!({"title":"Pick one","message":"Choose an option","options":["Alpha","Beta"]}),
        ),
        (
            "phoenix_show_dialog",
            json!({"title":"Notice","markdown":"**Hello** from MCP"}),
        ),
        ("phoenix_local_user_settings", json!({})),
        // 36 official-parity REST tools
        (
            "phoenix_modify_guild",
            json!({"guild_id":id,"patch":{"name":"New Name"}}),
        ),
        ("phoenix_get_widget_settings", json!({"guild_id":id})),
        (
            "phoenix_edit_widget",
            json!({"guild_id":id,"patch":{"enabled":true}}),
        ),
        (
            "phoenix_edit_welcome_screen",
            json!({"guild_id":id,"patch":{"enabled":true}}),
        ),
        (
            "phoenix_modify_guild_onboarding",
            json!({"guild_id":id,"patch":{"enabled":true}}),
        ),
        (
            "phoenix_modify_guild_incident_actions",
            json!({"guild_id":id,"patch":{"invites_disabled_until":null}}),
        ),
        (
            "phoenix_delete_integration",
            json!({"guild_id":id,"integration_id":id,"confirm":true}),
        ),
        (
            "phoenix_prune_guild",
            json!({"guild_id":id,"days":7,"compute_prune_count":true,"include_roles":[id],"confirm":true}),
        ),
        (
            "phoenix_bulk_ban_members",
            json!({"guild_id":id,"user_ids":[id],"delete_message_seconds":3600,"confirm":true}),
        ),
        ("phoenix_list_guild_voice_regions", json!({"guild_id":id})),
        (
            "phoenix_get_guild_role_member_counts",
            json!({"guild_id":id}),
        ),
        (
            "phoenix_modify_channel_positions",
            json!({"guild_id":id,"positions":[{"id":id,"position":1}]}),
        ),
        (
            "phoenix_edit_channel_permission",
            json!({"channel_id":id,"overwrite_id":id,"patch":{"type":0,"allow":"1024"},"confirm":true}),
        ),
        (
            "phoenix_delete_channel_permission",
            json!({"channel_id":id,"overwrite_id":id,"confirm":true}),
        ),
        (
            "phoenix_modify_role_positions",
            json!({"guild_id":id,"positions":[{"id":id,"position":2}]}),
        ),
        (
            "phoenix_list_members",
            json!({"guild_id":id,"limit":100,"after":id}),
        ),
        (
            "phoenix_list_joined_private_archived_threads",
            json!({"channel_id":id,"limit":50,"before":id}),
        ),
        (
            "phoenix_edit_automod_rule",
            json!({"guild_id":id,"rule_id":id,"patch":{"enabled":false}}),
        ),
        (
            "phoenix_edit_scheduled_event",
            json!({"guild_id":id,"event_id":id,"patch":{"name":"Updated"}}),
        ),
        (
            "phoenix_create_stage_instance",
            json!({"channel_id":id,"topic":"Town hall","privacy_level":2,"send_start_notification":true,"guild_scheduled_event_id":id}),
        ),
        (
            "phoenix_edit_stage_instance",
            json!({"channel_id":id,"patch":{"topic":"Updated"}}),
        ),
        (
            "phoenix_delete_stage_instance",
            json!({"channel_id":id,"confirm":true}),
        ),
        (
            "phoenix_edit_voice_state",
            json!({"guild_id":id,"user_id":"@me","patch":{"suppress":false}}),
        ),
        ("phoenix_get_guild_template", json!({"code":"abc-123"})),
        (
            "phoenix_create_guild_template",
            json!({"guild_id":id,"name":"Starter","description":"Desc"}),
        ),
        (
            "phoenix_edit_guild_template",
            json!({"guild_id":id,"code":"abc-123","patch":{"name":"Updated"}}),
        ),
        (
            "phoenix_sync_guild_template",
            json!({"guild_id":id,"code":"abc-123"}),
        ),
        (
            "phoenix_delete_guild_template",
            json!({"guild_id":id,"code":"abc-123","confirm":true}),
        ),
        ("phoenix_get_webhook", json!({"webhook_id":id})),
        (
            "phoenix_edit_webhook",
            json!({"webhook_id":id,"patch":{"name":"Hook2"}}),
        ),
        (
            "phoenix_get_guild_soundboard_sound",
            json!({"guild_id":id,"sound_id":id}),
        ),
        (
            "phoenix_create_guild_soundboard_sound",
            json!({"guild_id":id,"name":"horn","sound":"data:audio/ogg;base64,T2dnUw==","volume":0.8,"emoji_id":id,"emoji_name":"🎺"}),
        ),
        (
            "phoenix_edit_guild_soundboard_sound",
            json!({"guild_id":id,"sound_id":id,"patch":{"name":"horn2"}}),
        ),
        (
            "phoenix_delete_guild_soundboard_sound",
            json!({"guild_id":id,"sound_id":id,"confirm":true}),
        ),
        ("phoenix_get_sticker", json!({"sticker_id":id})),
        ("phoenix_get_sticker_pack", json!({"pack_id":id})),
        // 19 user-exclusive Discord Desktop/Web client tools
        (
            "phoenix_get_user_profile",
            json!({"user_id":id,"guild_id":id,"with_mutual_guilds":true,"with_mutual_friends":true}),
        ),
        (
            "phoenix_edit_user_profile",
            json!({"guild_id":id,"patch":{"bio":"Hello"}}),
        ),
        (
            "phoenix_set_friend_nickname",
            json!({"user_id":id,"nickname":"Bestie"}),
        ),
        ("phoenix_list_mutual_friends", json!({"user_id":id})),
        ("phoenix_list_friend_suggestions", json!({})),
        ("phoenix_get_user_settings_proto", json!({"type":1})),
        (
            "phoenix_ack_bulk",
            json!({"read_states":[{"channel_id":id,"message_id":id,"read_state_type":0}]}),
        ),
        ("phoenix_list_saved_messages", json!({})),
        (
            "phoenix_save_message",
            json!({"channel_id":id,"message_id":id,"due_at":"2026-12-31T00:00:00Z"}),
        ),
        (
            "phoenix_unsave_message",
            json!({"channel_id":id,"message_id":id,"confirm":true}),
        ),
        (
            "phoenix_list_notification_center",
            json!({"limit":20,"after":id}),
        ),
        (
            "phoenix_vote_poll",
            json!({"channel_id":id,"message_id":id,"answer_id":1}),
        ),
        (
            "phoenix_rsvp_scheduled_event",
            json!({"guild_id":id,"event_id":id,"interested":true}),
        ),
        ("phoenix_create_group_dm", json!({"recipients":[id]})),
        (
            "phoenix_set_channel_voice_status",
            json!({"channel_id":id,"status":"Coding"}),
        ),
        (
            "phoenix_accept_invite",
            json!({"code":"discord-devs","confirm":true}),
        ),
        ("phoenix_list_guild_commands", json!({"guild_id":id})),
        (
            "phoenix_get_member_verification",
            json!({"guild_id":id,"with_guild":true}),
        ),
        (
            "phoenix_edit_connection",
            json!({"connection_type":"github","connection_id":"octocat","patch":{"visibility":1}}),
        ),
        // 15 Additional REST-Parity Tools for Phoenix
        (
            "phoenix_timeout_member",
            json!({"guild_id":id,"user_id":id,"communication_disabled_until":"2026-12-31T00:00:00Z"}),
        ),
        ("phoenix_get_invite_target_users", json!({"code":"abc"})),
        (
            "phoenix_get_invite_target_users_job_status",
            json!({"code":"abc"}),
        ),
        (
            "phoenix_add_invite_target_user",
            json!({"code":"abc","user_id":id}),
        ),
        (
            "phoenix_remove_invite_target_user",
            json!({"code":"abc","user_id":id,"confirm":true}),
        ),
        ("phoenix_get_gateway", json!({})),
        (
            "phoenix_execute_webhook",
            json!({"webhook_id":id,"token":"tok-1.a","wait":true,"thread_id":id,"with_components":true,"content":"hi"}),
        ),
        (
            "phoenix_execute_slack_webhook",
            json!({"webhook_id":id,"token":"tok","wait":true,"thread_id":id,"payload":{"text":"hi"}}),
        ),
        (
            "phoenix_execute_github_webhook",
            json!({"webhook_id":id,"token":"tok","payload":{"action":"opened"}}),
        ),
        (
            "phoenix_get_webhook_with_token",
            json!({"webhook_id":id,"webhook_token":"tok"}),
        ),
        (
            "phoenix_edit_webhook_with_token",
            json!({"webhook_id":id,"webhook_token":"tok","patch":{"name":"H"}}),
        ),
        (
            "phoenix_delete_webhook_with_token",
            json!({"webhook_id":id,"webhook_token":"tok","confirm":true}),
        ),
        (
            "phoenix_get_webhook_message",
            json!({"webhook_id":id,"token":"tok","message_id":id,"thread_id":id,"with_components":true}),
        ),
        (
            "phoenix_edit_webhook_message",
            json!({"webhook_id":id,"token":"tok","message_id":id,"patch":{"content":"x"}}),
        ),
        (
            "phoenix_delete_webhook_message",
            json!({"webhook_id":id,"token":"tok","message_id":id,"thread_id":id,"confirm":true}),
        ),
        // 16 Additional Discord User-Client Tools for Phoenix
        (
            "phoenix_list_channel_messages",
            json!({"channel_id":id,"around":id,"limit":25}),
        ),
        ("phoenix_ignore_user", json!({"user_id":id})),
        ("phoenix_unignore_user", json!({"user_id":id})),
        ("phoenix_delete_friend_suggestion", json!({"user_id":id})),
        (
            "phoenix_set_primary_guild",
            json!({"identity_guild_id":id,"identity_enabled":true}),
        ),
        ("phoenix_list_quests", json!({})),
        ("phoenix_list_claimed_quests", json!({})),
        ("phoenix_get_quest", json!({"quest_id":id})),
        (
            "phoenix_submit_onboarding_responses",
            json!({"guild_id":id,"payload":{"onboarding_responses":[]}}),
        ),
        ("phoenix_get_join_request", json!({"guild_id":id})),
        (
            "phoenix_submit_join_request",
            json!({"guild_id":id,"payload":{"form_fields":[]}}),
        ),
        (
            "phoenix_delete_join_request",
            json!({"guild_id":id,"confirm":true}),
        ),
        (
            "phoenix_send_voice_channel_effect",
            json!({"channel_id":id,"payload":{"emoji_name":"🔥"}}),
        ),
        ("phoenix_ack_notification_center_items", json!({"ids":[id]})),
        (
            "phoenix_delete_notification_center_item",
            json!({"item_id":id,"confirm":true}),
        ),
        ("phoenix_trending_gifs", json!({"limit":10})),
        ("phoenix_list_user_commands", json!({})),
        ("phoenix_get_own_guild_member", json!({"guild_id":id})),
        ("phoenix_get_channel_call", json!({"channel_id":id})),
        (
            "phoenix_modify_channel_call",
            json!({"channel_id":id,"region":"us-east"}),
        ),
        ("phoenix_list_user_notes", json!({})),
        ("phoenix_list_discovery_categories", json!({})),
    ];
    assert_eq!(valid.len(), 223);
    let defs_by_name: std::collections::HashMap<&str, &Value> = defs
        .iter()
        .map(|d| (d["name"].as_str().unwrap(), d))
        .collect();
    for (name, args) in &valid {
        assert!(dispatch(name, args).unwrap().is_ok(), "{name} failed");
        // Verify every schema-required parameter is enforced by dispatch
        if let Some(required) = defs_by_name[name]["inputSchema"]["required"].as_array() {
            for key in required.iter().filter_map(Value::as_str) {
                let mut bad = args.clone();
                bad.as_object_mut()
                    .unwrap()
                    .insert(key.to_owned(), Value::Null);
                assert!(
                    dispatch(name, &bad).unwrap().is_err(),
                    "{name} accepted null for required field {key}"
                );
            }
        }
    }

    // Validation failures and boundary checks
    assert!(
        dispatch("phoenix_open_url", &json!({"url":"not a valid url"}))
            .unwrap()
            .is_err()
    );
    assert!(
        dispatch("phoenix_open_url", &json!({"url":"javascript:alert(1)"}))
            .unwrap()
            .is_err()
    );
    assert!(dispatch("phoenix_voice_action", &json!({"action":"bad"}))
        .unwrap()
        .is_err());
    assert!(dispatch("phoenix_mark_read", &json!({"guild_ids":[]}))
        .unwrap()
        .is_err());
    assert!(
        dispatch("phoenix_mark_read", &json!({"guild_ids": vec![id; 201]}))
            .unwrap()
            .is_err()
    );
    assert!(dispatch("phoenix_mark_read", &json!({"guild_ids":["bad"]}))
        .unwrap()
        .is_err());
    assert!(
        dispatch("phoenix_cache_held_messages", &json!({"message_ids":[]}))
            .unwrap()
            .is_err()
    );
    assert!(dispatch(
        "phoenix_cache_held_messages",
        &json!({"message_ids": vec![id; 501]})
    )
    .unwrap()
    .is_err());
    assert!(dispatch(
        "phoenix_fold_messages",
        &json!({"message_ids": vec![id; 1001]})
    )
    .unwrap()
    .is_err());
    assert!(dispatch(
        "phoenix_set_completions",
        &json!({"rows":[{"name":"","insert":"ok"}]})
    )
    .unwrap()
    .is_err());
    assert!(dispatch(
        "phoenix_set_completions",
        &json!({"rows":[{"name":"ok","insert":""}]})
    )
    .unwrap()
    .is_err());
    assert!(dispatch("phoenix_discord_texts", &json!({"keys":[""]}))
        .unwrap()
        .is_err());
    assert!(
        dispatch("phoenix_discord_texts", &json!({"keys":["x".repeat(129)]}))
            .unwrap()
            .is_err()
    );
    assert!(dispatch(
        "phoenix_request_as",
        &json!({"user_id":id,"method":"GET","path":"/users/../@me"})
    )
    .unwrap()
    .is_err());
    assert!(dispatch(
        "phoenix_request_as",
        &json!({"user_id":id,"method":"GET","path":"/users/\x01me"})
    )
    .unwrap()
    .is_err());
    assert!(dispatch(
        "phoenix_start_gesture",
        &json!({"message_id":id,"gesture":"bad"})
    )
    .unwrap()
    .is_err());
    assert!(dispatch(
        "phoenix_delete_user_reaction",
        &json!({"channel_id":id,"message_id":id,"emoji":"🔥","user_id":id,"confirm":false})
    )
    .unwrap()
    .is_err());
    assert!(dispatch(
        "phoenix_unpin_message",
        &json!({"channel_id":id,"message_id":id})
    )
    .unwrap()
    .is_err());
    // Additional edge-case validations across all Phoenix tools
    assert!(dispatch(
        "phoenix_request_as",
        &json!({"user_id": id, "method": "POST", "path": "/users/@me/channels", "confirm": true})
    )
    .unwrap()
    .is_ok());
    for (name, args) in [
        ("phoenix_open_image", json!({"url": "ftp://bad"})),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "http://a.test/x.png"}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "not-a-url"}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "https://a.test/x.png", "shape": "triangle"}),
        ),
        (
            "phoenix_list_reactions",
            json!({"channel_id": id, "message_id": id, "emoji": ".."}),
        ),
        (
            "phoenix_list_reactions",
            json!({"channel_id": id, "message_id": id, "emoji": "."}),
        ),
        (
            "phoenix_list_reactions",
            json!({"channel_id": id, "message_id": id, "emoji": "a/b"}),
        ),
        (
            "phoenix_list_reactions",
            json!({"channel_id": id, "message_id": id, "emoji": "a\x01b"}),
        ),
        ("phoenix_apply_theme", json!({"file": "../evil.css"})),
        ("phoenix_apply_theme", json!({"file": "a/b.css"})),
        ("phoenix_apply_theme", json!({"file": "a\x01.css"})),
        (
            "phoenix_request_as",
            json!({"user_id": id, "method": "POST", "path": "/channels/123456789012345678/messages"}),
        ),
        (
            "phoenix_request_as",
            json!({"user_id": id, "method": "GET", "path": "/users//me"}),
        ),
        (
            "phoenix_request_as",
            json!({"user_id": id, "method": "GET", "path": "/users\\me"}),
        ),
        (
            "phoenix_request_as",
            json!({"user_id": id, "method": "GET", "path": "/./users/@me"}),
        ),
        (
            "phoenix_request_as",
            json!({"user_id": id, "method": "TRACE", "path": "/users/@me"}),
        ),
        (
            "phoenix_request_as",
            json!({"user_id": id, "method": "GET", "path": "no-slash"}),
        ),
        (
            "phoenix_set_folder_icon",
            json!({"folder": "bad", "url": "https://a.test/x.png"}),
        ),
        ("phoenix_discord_texts", json!({"keys": []})),
        ("phoenix_discord_texts", json!({"keys": [123]})),
        ("phoenix_set_completions", json!({"rows": "not-array"})),
        (
            "phoenix_cache_held_messages",
            json!({"message_ids": ["bad"]}),
        ),
        ("phoenix_fold_messages", json!({"message_ids": ["bad"]})),
        (
            "phoenix_delete_all_reactions",
            json!({"channel_id": id, "message_id": id}),
        ),
        (
            "phoenix_follow_announcement_channel",
            json!({"channel_id": id, "webhook_channel_id": "bad"}),
        ),
        (
            "phoenix_list_audit_logs",
            json!({"guild_id": id, "user_id": "bad"}),
        ),
        (
            "phoenix_list_audit_logs",
            json!({"guild_id": id, "before": "bad"}),
        ),
        (
            "phoenix_list_audit_logs",
            json!({"guild_id": id, "after": "bad"}),
        ),
        (
            "phoenix_search_guild_members",
            json!({"guild_id": id, "query": "   "}),
        ),
        (
            "phoenix_list_bans",
            json!({"guild_id": id, "before": "bad"}),
        ),
        ("phoenix_list_bans", json!({"guild_id": id, "after": "bad"})),
        (
            "phoenix_get_scheduled_event_users",
            json!({"guild_id": id, "event_id": id, "before": "bad"}),
        ),
        (
            "phoenix_get_scheduled_event_users",
            json!({"guild_id": id, "event_id": id, "after": "bad"}),
        ),
        (
            "phoenix_list_reactions",
            json!({"channel_id": id, "message_id": id, "emoji": "🔥", "after": "bad"}),
        ),
        (
            "phoenix_send_soundboard_sound",
            json!({"channel_id": id, "sound_id": id, "source_guild_id": "bad"}),
        ),
        ("phoenix_find_message", json!({"message_id": "bad"})),
        ("phoenix_clear_message_note", json!({"message_id": "bad"})),
        ("phoenix_apply_theme", json!({"file": "   "})),
        ("phoenix_set_fonts", json!({})),
        ("phoenix_set_timestamps", json!({"same_day": 123})),
        ("phoenix_clear_tweaks", json!({"name": ""})),
        ("phoenix_clear_silenced_sounds", json!({"name": 123})),
        ("phoenix_clear_folder_icons", json!({"folder": 0})),
        ("phoenix_clear_folder_icons", json!({"folder": "bad"})),
        ("phoenix_apply_theme", json!({"file": "."})),
        ("phoenix_set_voice_status", json!({"text": "x".repeat(65)})),
        (
            "phoenix_notify",
            json!({"title": "ok", "body": "x".repeat(501)}),
        ),
        (
            "phoenix_fold_messages",
            json!({"message_ids": [id], "one": "x".repeat(129)}),
        ),
        (
            "phoenix_open_url",
            json!({"url": "http://127.0.0.1:8080/a"}),
        ),
        (
            "phoenix_open_url",
            json!({"url": "http://169.254.169.254/latest"}),
        ),
        ("phoenix_open_url", json!({"url": "http://[::1]/a"})),
        ("phoenix_open_url", json!({"url": "http://localhost/a"})),
        (
            "phoenix_open_url",
            json!({"url": "https://user@discord.com/"}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "https://10.0.0.1/a.png"}),
        ),
        (
            "phoenix_request_as",
            json!({"user_id": id, "method": "GET", "path": "/users/%2e%2e/me"}),
        ),
        (
            "phoenix_request_as",
            json!({"user_id": id, "method": "GET", "path": "/users/@me#frag"}),
        ),
        (
            "phoenix_request_as",
            json!({"user_id": id, "method": "GET", "path": "/users/@me bad"}),
        ),
        (
            "phoenix_set_dm_list",
            json!({"sections": [{"id": "a", "name": "A", "channels": ["bad"]}]}),
        ),
        (
            "phoenix_set_dm_list",
            json!({"sections": [{"id": "a", "name": "A", "channels": "bad"}]}),
        ),
        (
            "phoenix_set_dm_list",
            json!({"sections": [{"id": "a", "name": "A", "order": "bad"}]}),
        ),
        (
            "phoenix_set_relationship",
            json!({"user_id": id, "type": 2}),
        ),
        (
            "phoenix_ring_dm_call",
            json!({"channel_id": id, "action": "ring", "recipients": "bad"}),
        ),
        (
            "phoenix_ring_dm_call",
            json!({"channel_id": id, "action": "ring", "recipients": ["bad"]}),
        ),
        (
            "phoenix_create_guild_channel",
            json!({"guild_id": id, "name": "x", "parent_id": "bad"}),
        ),
        (
            "phoenix_create_thread",
            json!({"channel_id": id, "name": "x", "applied_tags": "bad"}),
        ),
        (
            "phoenix_create_thread",
            json!({"channel_id": id, "name": "x", "applied_tags": ["bad"]}),
        ),
    ] {
        assert!(
            dispatch(name, &args).unwrap().is_err(),
            "expected validation error for {name} with {args}"
        );
    }
    assert!(dispatch(
        "phoenix_set_relationship",
        &json!({"user_id": id, "type": 2, "confirm": true})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
            "phoenix_create_thread",
            &json!({"channel_id": id, "name": "forum-post", "message": {"content": "hello"}, "applied_tags": [id]})
        )
        .unwrap()
        .is_ok());
    assert!(dispatch(
        "phoenix_send_friend_request",
        &json!({"username": "alice", "discriminator": 1234})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch("phoenix_clear_tweaks", &json!({}))
        .unwrap()
        .is_ok());
    assert!(dispatch("phoenix_clear_silenced_sounds", &json!({}))
        .unwrap()
        .is_ok());
    assert!(is_disallowed_remote_host(
        &reqwest::Url::parse("mailto:a@b.c").unwrap()
    ));
    assert!(!is_disallowed_remote_host(
        &reqwest::Url::parse("https://[2606:4700:4700::1111]/").unwrap()
    ));
    assert!(is_disallowed_remote_host(
        &reqwest::Url::parse("https://[fe80::1]/").unwrap()
    ));
    assert!(is_disallowed_remote_host(
        &reqwest::Url::parse("https://[fc00::1]/").unwrap()
    ));
    // Optional-omitted variants covering all false branches
    for (name, args) in [
        (
            "phoenix_list_reactions",
            json!({"channel_id": id, "message_id": id, "emoji": "🔥"}),
        ),
        ("phoenix_list_scheduled_events", json!({"guild_id": id})),
        ("phoenix_clear_folder_icons", json!({})),
        ("phoenix_list_audit_logs", json!({"guild_id": id})),
        (
            "phoenix_send_soundboard_sound",
            json!({"channel_id": id, "sound_id": id}),
        ),
        ("phoenix_send_friend_request", json!({"username": "alice"})),
        (
            "phoenix_search_channel_messages",
            json!({"channel_id": id, "content": "hi"}),
        ),
        (
            "phoenix_create_guild_channel",
            json!({"guild_id": id, "name": "bare"}),
        ),
        (
            "phoenix_create_thread",
            json!({"channel_id": id, "name": "bare"}),
        ),
        ("phoenix_create_invite", json!({"channel_id": id})),
        (
            "phoenix_create_role",
            json!({"guild_id": id, "name": "bare"}),
        ),
        (
            "phoenix_ban_member",
            json!({"guild_id": id, "user_id": id, "confirm": true}),
        ),
        (
            "phoenix_ring_dm_call",
            json!({"channel_id": id, "action": "stop"}),
        ),
        ("phoenix_get_invite", json!({"code": "abc"})),
    ] {
        assert!(
            dispatch(name, &args).unwrap().is_ok(),
            "expected optional-omitted variant to succeed for {name}"
        );
    }
    for (name, args) in [
        ("phoenix_set_face", json!({"face": "invalid"})),
        ("phoenix_restart_client", json!({"confirm": false})),
        ("phoenix_set_dm_list", json!({"sections": "not-array"})),
        (
            "phoenix_set_relationship",
            json!({"user_id": id, "type": 9}),
        ),
        ("phoenix_remove_relationship", json!({"user_id": id})),
        (
            "phoenix_set_user_note",
            json!({"user_id": id, "note": "x".repeat(257)}),
        ),
        (
            "phoenix_update_guild_notification_settings",
            json!({"guild_id": id, "settings": "bad"}),
        ),
        (
            "phoenix_modify_own_guild_member",
            json!({"guild_id": id, "patch": "bad"}),
        ),
        ("phoenix_leave_guild", json!({"guild_id": id})),
        (
            "phoenix_search_channel_messages",
            json!({"channel_id": id, "content": "hi", "author_id": "bad"}),
        ),
        ("phoenix_close_dm", json!({"channel_id": id})),
        (
            "phoenix_remove_group_dm_recipient",
            json!({"channel_id": id, "user_id": id}),
        ),
        (
            "phoenix_ring_dm_call",
            json!({"channel_id": id, "action": "bad"}),
        ),
        (
            "phoenix_edit_channel",
            json!({"channel_id": id, "patch": "bad"}),
        ),
        ("phoenix_delete_channel", json!({"channel_id": id})),
        (
            "phoenix_create_thread",
            json!({"channel_id": id, "message_id": "bad", "name": "t"}),
        ),
        ("phoenix_delete_webhook", json!({"webhook_id": id})),
        ("phoenix_get_invite", json!({"code": "bad/code"})),
        ("phoenix_delete_invite", json!({"code": "ok"})),
        (
            "phoenix_delete_invite",
            json!({"code": "bad/code", "confirm": true}),
        ),
        (
            "phoenix_edit_role",
            json!({"guild_id": id, "role_id": id, "patch": "bad"}),
        ),
        (
            "phoenix_delete_role",
            json!({"guild_id": id, "role_id": id}),
        ),
        (
            "phoenix_kick_member",
            json!({"guild_id": id, "user_id": id}),
        ),
        ("phoenix_ban_member", json!({"guild_id": id, "user_id": id})),
        (
            "phoenix_unban_member",
            json!({"guild_id": id, "user_id": id}),
        ),
        (
            "phoenix_bulk_delete_messages",
            json!({"channel_id": id, "messages": [id, id]}),
        ),
        (
            "phoenix_bulk_delete_messages",
            json!({"channel_id": id, "messages": [id], "confirm": true}),
        ),
        (
            "phoenix_bulk_delete_messages",
            json!({"channel_id": id, "messages": [id, "bad"], "confirm": true}),
        ),
        (
            "phoenix_delete_emoji_reactions",
            json!({"channel_id": id, "message_id": id, "emoji": "🔥"}),
        ),
        (
            "phoenix_create_scheduled_event",
            json!({"guild_id": id, "payload": "bad"}),
        ),
        (
            "phoenix_delete_scheduled_event",
            json!({"guild_id": id, "event_id": id}),
        ),
        (
            "phoenix_create_automod_rule",
            json!({"guild_id": id, "payload": "bad"}),
        ),
        (
            "phoenix_delete_automod_rule",
            json!({"guild_id": id, "rule_id": id}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "body": "x".repeat(501), "url": "https://example.com/a.png"}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "https://:secret@example.com/a.png"}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "https://sub.localhost/a.png"}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "https://box.local/a.png"}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "https://169.254.1.1/a.png"}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "https://0.0.0.0/a.png"}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "https://224.0.0.1/a.png"}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "https://255.255.255.255/a.png"}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "https://[::]/a.png"}),
        ),
        (
            "phoenix_notify_picture",
            json!({"title": "t", "url": "https://[ff02::1]/a.png"}),
        ),
        (
            "phoenix_fold_messages",
            json!({"message_ids": [id], "other": "x".repeat(129)}),
        ),
        (
            "phoenix_request_as",
            json!({"user_id": id, "method": "GET", "path": "/channels/1%2f2"}),
        ),
        (
            "phoenix_request_as",
            json!({"user_id": id, "method": "GET", "path": "/channels/1%5c2"}),
        ),
        (
            "phoenix_set_dm_list",
            json!({"sections": [{"name": "Missing Id"}]}),
        ),
        ("phoenix_set_dm_list", json!({"sections": [{"id": "s1"}]})),
    ] {
        assert!(
            dispatch(name, &args).unwrap().is_err(),
            "expected validation error for {name} with {args}"
        );
    }
    // Public IPv4 URL, discord:// deep links, DM section without explicit `order`, and new optional params are accepted
    assert!(dispatch(
        "phoenix_notify_picture",
        &json!({"title": "t", "url": "https://1.1.1.1/a.png"})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_open_url",
        &json!({"url": "discord://-/channels/123456789012345678/223456789012345678"})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_list_reactions",
        &json!({"channel_id": id, "message_id": id, "emoji": "🔥", "type": 1})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_get_guild",
        &json!({"guild_id": id, "with_counts": true})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_ack_message",
        &json!({"channel_id": id, "message_id": id, "manual": true, "mention_count": 3})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
            "phoenix_search_channel_messages",
            &json!({"channel_id": id, "content": "hi", "mentions": id, "has": "link", "min_id": id, "max_id": id, "pinned": true, "include_nsfw": false, "sort_by": "timestamp", "sort_order": "asc", "limit": 10})
        )
        .unwrap()
        .is_ok());
    assert!(dispatch(
            "phoenix_search_channel_messages",
            &json!({"channel_id": id, "content": "hi", "has": "invalid", "sort_by": "invalid", "sort_order": "invalid"})
        )
        .unwrap()
        .is_ok());
    assert!(dispatch(
        "phoenix_search_channel_messages",
        &json!({"channel_id": id, "content": "hi", "sort_by": "relevance", "sort_order": "desc"})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_prune_guild",
        &json!({"guild_id": id, "confirm": true})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_list_members",
        &json!({"guild_id": id, "after": "0"})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch("phoenix_list_members", &json!({"guild_id": id}))
        .unwrap()
        .is_ok());
    assert!(dispatch(
        "phoenix_list_joined_private_archived_threads",
        &json!({"channel_id": id})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_create_stage_instance",
        &json!({"channel_id": id, "topic": "Minimal"})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_create_guild_template",
        &json!({"guild_id": id, "name": "Minimal"})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_create_guild_soundboard_sound",
        &json!({"guild_id": id, "name": "beep", "sound": "data:audio/mpeg;base64,SUQz"})
    )
    .unwrap()
    .is_ok());
    assert!(
        dispatch("phoenix_get_user_profile", &json!({"user_id": id}))
            .unwrap()
            .is_ok()
    );
    assert!(dispatch(
        "phoenix_save_message",
        &json!({"channel_id": id, "message_id": id})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_timeout_member",
        &json!({"guild_id": id, "user_id": id, "communication_disabled_until": null})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_execute_webhook",
        &json!({"webhook_id": id, "token": "tok", "content": "hi"})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_delete_own_reaction",
        &json!({"channel_id": id, "message_id": id, "emoji": "🔥", "type": 1})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_set_primary_guild",
        &json!({"identity_guild_id": null, "identity_enabled": false})
    )
    .unwrap()
    .is_ok());
    assert!(
        dispatch("phoenix_get_member_verification", &json!({"guild_id": id}))
            .unwrap()
            .is_ok()
    );
    assert!(dispatch(
        "phoenix_close_dm",
        &json!({"channel_id": id, "silent": true, "confirm": true})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_get_invite",
        &json!({"code": "abc", "guild_scheduled_event_id": id})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_get_guild_prune_count",
        &json!({"guild_id": id, "include_roles": [id]})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_edit_voice_state",
        &json!({"guild_id": id, "user_id": id, "patch": {"suppress": true}})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_edit_user_profile",
        &json!({"patch": {"bio": "Global bio"}})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_vote_poll",
        &json!({"channel_id": id, "message_id": id, "answer_id": 2, "remove": true})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_rsvp_scheduled_event",
        &json!({"guild_id": id, "event_id": id, "interested": false})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_set_friend_nickname",
        &json!({"user_id": id, "nickname": ""})
    )
    .unwrap()
    .is_ok());
    assert!(dispatch(
        "phoenix_set_dm_list",
        &json!({"sections": [{"id": "s1", "name": "Pinned"}]})
    )
    .unwrap()
    .is_ok());

    // Validation errors for the 58 new Phoenix tools and updated optional parameters
    for (name, args) in [
        ("phoenix_choose", json!({"title": "Pick", "options": []})),
        ("phoenix_choose", json!({"title": "Pick", "options": [""]})),
        (
            "phoenix_choose",
            json!({"title": "Pick", "options": ["A"], "message": "x".repeat(513)}),
        ),
        ("phoenix_show_dialog", json!({"title": "T", "markdown": ""})),
        (
            "phoenix_list_reactions",
            json!({"channel_id": id, "message_id": id, "emoji": "🔥", "type": 2}),
        ),
        (
            "phoenix_search_channel_messages",
            json!({"channel_id": id, "has": "bad"}),
        ),
        (
            "phoenix_search_channel_messages",
            json!({"channel_id": id, "has": ["invalid"]}),
        ),
        (
            "phoenix_search_channel_messages",
            json!({"channel_id": id, "sort_by": "invalid"}),
        ),
        (
            "phoenix_search_channel_messages",
            json!({"channel_id": id, "sort_order": "sideways"}),
        ),
        (
            "phoenix_get_guild_prune_count",
            json!({"guild_id": id, "include_roles": "bad"}),
        ),
        (
            "phoenix_get_guild_prune_count",
            json!({"guild_id": id, "include_roles": ["bad"]}),
        ),
        (
            "phoenix_prune_guild",
            json!({"guild_id": id, "include_roles": ["bad"], "confirm": true}),
        ),
        (
            "phoenix_bulk_ban_members",
            json!({"guild_id": id, "user_ids": [], "confirm": true}),
        ),
        (
            "phoenix_bulk_ban_members",
            json!({"guild_id": id, "user_ids": ["bad"], "confirm": true}),
        ),
        (
            "phoenix_modify_channel_positions",
            json!({"guild_id": id, "positions": []}),
        ),
        (
            "phoenix_modify_role_positions",
            json!({"guild_id": id, "positions": []}),
        ),
        (
            "phoenix_edit_guild_template",
            json!({"guild_id": id, "code": "abc", "patch": "bad"}),
        ),
        (
            "phoenix_create_guild_soundboard_sound",
            json!({"guild_id": id, "name": "x", "sound": "data:audio/ogg;base64,T2dnUw=="}),
        ),
        (
            "phoenix_create_guild_soundboard_sound",
            json!({"guild_id": id, "name": "ok", "sound": "https://bad"}),
        ),
        (
            "phoenix_set_friend_nickname",
            json!({"user_id": id, "nickname": 123}),
        ),
        ("phoenix_get_user_settings_proto", json!({"type": 3})),
        ("phoenix_ack_bulk", json!({"read_states": []})),
        (
            "phoenix_ack_bulk",
            json!({"read_states": [{"channel_id": "bad", "message_id": id}]}),
        ),
        (
            "phoenix_save_message",
            json!({"channel_id": id, "message_id": id, "due_at": 123}),
        ),
        (
            "phoenix_vote_poll",
            json!({"channel_id": id, "message_id": id, "answer_id": 0}),
        ),
        (
            "phoenix_vote_poll",
            json!({"channel_id": id, "message_id": id, "answer_id": 256}),
        ),
        ("phoenix_create_group_dm", json!({"recipients": []})),
        ("phoenix_create_group_dm", json!({"recipients": ["bad"]})),
        (
            "phoenix_set_channel_voice_status",
            json!({"channel_id": id, "status": 123}),
        ),
        (
            "phoenix_edit_connection",
            json!({"connection_type": "bad/type", "connection_id": "1", "patch": {}}),
        ),
        (
            "phoenix_open_url",
            json!({"url": "discord://-/channels/1 2"}),
        ),
        (
            "phoenix_edit_voice_state",
            json!({"guild_id": id, "user_id": "bad", "patch": {}}),
        ),
        (
            "phoenix_get_invite",
            json!({"code": "abc", "guild_scheduled_event_id": "bad"}),
        ),
        (
            "phoenix_list_members",
            json!({"guild_id": id, "after": "bad"}),
        ),
        (
            "phoenix_list_joined_private_archived_threads",
            json!({"channel_id": id, "before": "bad"}),
        ),
        (
            "phoenix_create_stage_instance",
            json!({"channel_id": id, "topic": "T", "guild_scheduled_event_id": "bad"}),
        ),
        (
            "phoenix_create_guild_template",
            json!({"guild_id": id, "name": "T", "description": "x".repeat(121)}),
        ),
        (
            "phoenix_create_guild_soundboard_sound",
            json!({"guild_id": id, "name": "ok", "sound": "data:audio/ogg;base64,T2dnUw==", "emoji_id": "bad"}),
        ),
        (
            "phoenix_create_guild_soundboard_sound",
            json!({"guild_id": id, "name": "ok", "sound": "data:audio/ogg;base64,T2dnUw==", "emoji_name": "x".repeat(65)}),
        ),
        (
            "phoenix_get_user_profile",
            json!({"user_id": id, "guild_id": "bad"}),
        ),
        (
            "phoenix_ack_bulk",
            json!({"read_states": [{"channel_id": id, "message_id": "bad"}]}),
        ),
        (
            "phoenix_edit_connection",
            json!({"connection_type": "github", "connection_id": "../bad", "patch": {}}),
        ),
        (
            "phoenix_timeout_member",
            json!({"guild_id": id, "user_id": id, "communication_disabled_until": ""}),
        ),
        (
            "phoenix_timeout_member",
            json!({"guild_id": id, "user_id": id, "communication_disabled_until": "x".repeat(65)}),
        ),
        (
            "phoenix_execute_webhook",
            json!({"webhook_id": id, "token": "tok"}),
        ),
        (
            "phoenix_execute_webhook",
            json!({"webhook_id": id, "token": "..", "content": "hi"}),
        ),
        (
            "phoenix_execute_webhook",
            json!({"webhook_id": id, "token": ".", "content": "hi"}),
        ),
        (
            "phoenix_execute_webhook",
            json!({"webhook_id": id, "token": "bad/tok", "content": "hi"}),
        ),
        (
            "phoenix_execute_webhook",
            json!({"webhook_id": id, "token": "tok", "thread_id": "bad", "content": "hi"}),
        ),
        (
            "phoenix_execute_slack_webhook",
            json!({"webhook_id": id, "token": "tok", "thread_id": "bad", "payload": {}}),
        ),
        (
            "phoenix_get_webhook_message",
            json!({"webhook_id": id, "token": "tok", "message_id": id, "thread_id": "bad"}),
        ),
        (
            "phoenix_delete_own_reaction",
            json!({"channel_id": id, "message_id": id, "emoji": "🔥", "type": 2}),
        ),
        (
            "phoenix_list_channel_messages",
            json!({"channel_id": id, "before": "bad"}),
        ),
        (
            "phoenix_list_channel_messages",
            json!({"channel_id": id, "before": id, "after": id}),
        ),
        (
            "phoenix_set_primary_guild",
            json!({"identity_guild_id": "bad", "identity_enabled": true}),
        ),
    ] {
        assert!(
            dispatch(name, &args).unwrap().is_err(),
            "expected validation error for {name} with {args}"
        );
    }
}

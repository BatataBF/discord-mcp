use std::fmt::Write as _;

use reqwest::Method;
use serde_json::{json, Map, Value};

struct ReadOperation {
    name: &'static str,
    description: &'static str,
    route: &'static str,
}

const READS: &[ReadOperation] = &[
    ReadOperation {
        name: "get_channel_message",
        description: "Get a message by channel and message ID. Requires VIEW_CHANNEL and READ_MESSAGE_HISTORY in guild channels.",
        route: "/channels/:channel_id/messages/:message_id",
    },
    ReadOperation {
        name: "get_user",
        description: "Get the public Discord user object by ID.",
        route: "/users/:user_id",
    },
    ReadOperation {
        name: "get_guild_role",
        description: "Get one role from an accessible guild.",
        route: "/guilds/:guild_id/roles/:role_id",
    },
    ReadOperation {
        name: "get_guild_emoji",
        description: "Get one custom emoji from an accessible guild.",
        route: "/guilds/:guild_id/emojis/:emoji_id",
    },
    ReadOperation {
        name: "list_guild_stickers",
        description: "List custom stickers for an accessible guild.",
        route: "/guilds/:guild_id/stickers",
    },
    ReadOperation {
        name: "get_scheduled_event",
        description: "Get a scheduled event from an accessible guild.",
        route: "/guilds/:guild_id/scheduled-events/:event_id",
    },
    ReadOperation {
        name: "get_automod_rule",
        description: "Get one AutoMod rule. Requires MANAGE_GUILD.",
        route: "/guilds/:guild_id/auto-moderation/rules/:rule_id",
    },
    ReadOperation {
        name: "list_channel_invites",
        description: "List invites for a guild channel. Requires MANAGE_CHANNELS.",
        route: "/channels/:channel_id/invites",
    },
    ReadOperation {
        name: "get_guild_ban",
        description: "Get one guild ban. Requires BAN_MEMBERS.",
        route: "/guilds/:guild_id/bans/:user_id",
    },
    ReadOperation {
        name: "get_guild_preview",
        description: "Get guild preview metadata for a guild the identity can access or a discoverable guild.",
        route: "/guilds/:guild_id/preview",
    },
    ReadOperation {
        name: "get_thread_member",
        description: "Get a thread member by user ID. Set with_member to include guild member details.",
        route: "/channels/:thread_id/thread-members/:user_id",
    },
    ReadOperation {
        name: "list_thread_members",
        description: "List thread members with paginated results and guild member details.",
        route: "/channels/:thread_id/thread-members",
    },
    ReadOperation {
        name: "list_poll_answer_voters",
        description: "List a page of voters for one answer in an accessible poll.",
        route: "/channels/:channel_id/polls/:message_id/answers/:answer_id",
    },
    ReadOperation {
        name: "get_own_voice_state",
        description: "Get the current identity's voice state in a guild.",
        route: "/guilds/:guild_id/voice-states/@me",
    },
    ReadOperation {
        name: "get_member_voice_state",
        description: "Get the voice state of a member in a guild.",
        route: "/guilds/:guild_id/voice-states/:user_id",
    },
];

struct WriteOperation {
    operation: ReadOperation,
    method: Method,
    confirm: bool,
}

const WRITES: &[WriteOperation] = &[
    WriteOperation {
        operation: ReadOperation {
            name: "join_thread",
            description: "Join an accessible, unarchived thread as the current identity.",
            route: "/channels/:thread_id/thread-members/@me",
        },
        method: Method::PUT,
        confirm: false,
    },
    WriteOperation {
        operation: ReadOperation {
            name: "leave_thread",
            description: "Leave an unarchived thread as the current identity.",
            route: "/channels/:thread_id/thread-members/@me",
        },
        method: Method::DELETE,
        confirm: true,
    },
    WriteOperation {
        operation: ReadOperation {
            name: "add_thread_member",
            description: "Add a user to an unarchived thread. Requires permission to send messages in it.",
            route: "/channels/:thread_id/thread-members/:user_id",
        },
        method: Method::PUT,
        confirm: false,
    },
    WriteOperation {
        operation: ReadOperation {
            name: "remove_thread_member",
            description: "Remove a user from an unarchived thread. Requires MANAGE_THREADS or ownership of a private thread.",
            route: "/channels/:thread_id/thread-members/:user_id",
        },
        method: Method::DELETE,
        confirm: true,
    },
    WriteOperation {
        operation: ReadOperation {
            name: "expire_poll",
            description: "End an active poll now. The current identity must have created the poll.",
            route: "/channels/:channel_id/polls/:message_id/expire",
        },
        method: Method::POST,
        confirm: true,
    },
    WriteOperation {
        operation: ReadOperation {
            name: "crosspost_message",
            description: "Publish a message from an announcement channel to its followers. Requires SEND_MESSAGES, plus MANAGE_MESSAGES to publish another author's message.",
            route: "/channels/:channel_id/messages/:message_id/crosspost",
        },
        method: Method::POST,
        confirm: true,
    },
    WriteOperation {
        operation: ReadOperation {
            name: "trigger_typing",
            description: "Show a temporary typing indicator in an accessible channel.",
            route: "/channels/:channel_id/typing",
        },
        method: Method::POST,
        confirm: false,
    },
];

fn operations() -> impl Iterator<Item = (&'static ReadOperation, Method, bool)> {
    READS
        .iter()
        .map(|operation| (operation, Method::GET, false))
        .chain(
            WRITES
                .iter()
                .map(|write| (&write.operation, write.method.clone(), write.confirm)),
        )
}

const PHOENIX_PREFIX: &str = "phoenix_";
const PHOENIX_DESC: &str = "Active Phoenix session via the Sunbird bridge.";

pub fn definitions() -> impl Iterator<Item = Value> {
    operations().map(|(operation, method, confirm)| {
        let mut required: Vec<_> = operation
            .route
            .split('/')
            .filter_map(|segment| segment.strip_prefix(':'))
            .collect();
        let mut properties: Map<String, Value> = required
            .iter()
            .map(|name| {
                (
                    name.to_string(),
                    if *name == "answer_id" {
                        json!({"type":"integer","minimum":1,"maximum":255})
                    } else {
                        json!({"type":"string","pattern":"^[0-9]{15,22}$"})
                    },
                )
            })
            .collect();
        if matches!(
            operation.name,
            "list_thread_members" | "list_poll_answer_voters"
        ) {
            properties.insert(
                "after".into(),
                json!({"type":"string","pattern":"^[0-9]{15,22}$"}),
            );
            properties.insert(
                "limit".into(),
                json!({"type":"integer","minimum":1,"maximum":100}),
            );
        }
        if matches!(operation.name, "get_thread_member" | "list_thread_members") {
            properties.insert("with_member".into(), json!({"type":"boolean"}));
        }
        if operation.name == "get_scheduled_event" {
            properties.insert("with_user_count".into(), json!({"type":"boolean"}));
        }
        if confirm {
            properties.insert("confirm".into(), json!({"type":"boolean","const":true}));
            required.push("confirm");
        }
        json!({
            "name": format!("{PHOENIX_PREFIX}{}", operation.name),
            "description": format!("{} {PHOENIX_DESC}", operation.description),
            "inputSchema":{
                "type":"object",
                "required":required,
                "properties":properties,
                "additionalProperties":false
            },
            "annotations":{"readOnlyHint":method == Method::GET,"destructiveHint":confirm}
        })
    })
}

pub fn route(name: &str, args: &Value) -> Option<Result<(Method, String), String>> {
    let operation_name = name.strip_prefix(PHOENIX_PREFIX)?;
    let (operation, method, confirm) =
        operations().find(|(operation, _, _)| operation.name == operation_name)?;
    Some(request_path(operation, args, confirm).map(|path| (method, path)))
}

fn request_path(operation: &ReadOperation, args: &Value, confirm: bool) -> Result<String, String> {
    if confirm && args["confirm"].as_bool() != Some(true) {
        return Err("This operation requires confirm=true".into());
    }

    let mut path = String::with_capacity(operation.route.len() + 64);
    for (idx, segment) in operation.route.split('/').enumerate() {
        if idx > 0 {
            path.push('/');
        }
        match segment.strip_prefix(':') {
            Some("answer_id") => {
                let answer_id = args["answer_id"]
                    .as_u64()
                    .filter(|value| (1..=255).contains(value))
                    .ok_or("answer_id must be an integer in 1..=255")?;
                let _ = write!(path, "{answer_id}");
            }
            Some(key) => path.push_str(snowflake(args, key)?),
            None => path.push_str(segment),
        }
    }

    let mut has_query = false;
    let push_sep = |buf: &mut String, has_query: &mut bool| {
        buf.push(if *has_query { '&' } else { '?' });
        *has_query = true;
    };
    if operation.name == "list_thread_members" {
        // API v10 paginates thread membership when with_member is enabled (default true).
        let with_member = match args.get("with_member").filter(|v| !v.is_null()) {
            Some(value) => value.as_bool().ok_or("with_member must be a boolean")?,
            None => true,
        };
        push_sep(&mut path, &mut has_query);
        let _ = write!(path, "with_member={with_member}");
    }
    if operation.name == "get_thread_member" {
        if let Some(value) = args.get("with_member").filter(|v| !v.is_null()) {
            let value = value.as_bool().ok_or("with_member must be a boolean")?;
            push_sep(&mut path, &mut has_query);
            let _ = write!(path, "with_member={value}");
        }
    }
    if operation.name == "get_scheduled_event" {
        if let Some(value) = args.get("with_user_count").filter(|v| !v.is_null()) {
            let value = value.as_bool().ok_or("with_user_count must be a boolean")?;
            push_sep(&mut path, &mut has_query);
            let _ = write!(path, "with_user_count={value}");
        }
    }
    if matches!(
        operation.name,
        "list_thread_members" | "list_poll_answer_voters"
    ) {
        if args.get("after").is_some_and(|v| !v.is_null()) {
            let after = snowflake(args, "after")?;
            push_sep(&mut path, &mut has_query);
            path.push_str("after=");
            path.push_str(after);
        }
        if let Some(limit) = args.get("limit").filter(|v| !v.is_null()) {
            let limit = limit
                .as_u64()
                .filter(|value| (1..=100).contains(value))
                .ok_or("limit must be an integer in 1..=100")?;
            push_sep(&mut path, &mut has_query);
            let _ = write!(path, "limit={limit}");
        }
    }
    Ok(path)
}

fn snowflake<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args[key]
        .as_str()
        .filter(|value| crate::platform::is_snowflake(value))
        .ok_or_else(|| format!("{key} must be a Discord snowflake"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_documented_cursors_and_requires_explicit_confirmation() {
        let id = "123456789012345678";
        let (_, path) = route(
            "phoenix_list_thread_members",
            &json!({"thread_id":id,"after":id,"limit":20}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            path,
            format!("/channels/{id}/thread-members?with_member=true&after={id}&limit=20")
        );

        let (_, path) = route(
            "phoenix_list_poll_answer_voters",
            &json!({"channel_id":id,"message_id":id,"answer_id":2,"limit":25}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            path,
            format!("/channels/{id}/polls/{id}/answers/2?limit=25")
        );

        for name in ["phoenix_leave_thread", "phoenix_remove_thread_member"] {
            let args = json!({"thread_id":id,"user_id":id,"confirm":false});
            assert!(route(name, &args).unwrap().is_err());
        }
        for args in [
            json!({"thread_id":id,"limit":101}),
            json!({"thread_id":id,"after":"123456789012345678&limit=99"}),
        ] {
            assert!(route("phoenix_list_thread_members", &args)
                .unwrap()
                .is_err());
        }
    }

    #[test]
    fn each_operation_maps_phoenix_catalog_name_to_a_fixed_route() {
        for (operation, method, confirm) in operations() {
            let mut args: Map<String, Value> = operation
                .route
                .split('/')
                .filter_map(|part| part.strip_prefix(':'))
                .map(|key| {
                    (
                        key.to_owned(),
                        if key == "answer_id" {
                            json!(2)
                        } else {
                            json!("123456789012345678")
                        },
                    )
                })
                .collect();
            if confirm {
                args.insert("confirm".into(), json!(true));
            }
            let args = Value::Object(args);
            let (m, path) = route(&format!("phoenix_{}", operation.name), &args)
                .unwrap()
                .unwrap();
            assert_eq!(m, method);
            assert!(!path.contains(':'));
        }
        let bad = json!({"channel_id":"123456789012345678?override=true","message_id":"123456789012345678"});
        assert!(route("phoenix_get_channel_message", &bad).unwrap().is_err());
        assert!(route("unknown_tool", &json!({})).is_none());
        assert!(route("discord_get_user", &json!({})).is_none());
        assert!(definitions().count() >= 20);
    }
}

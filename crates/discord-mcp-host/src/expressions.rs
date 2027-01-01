use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::Method;
use serde_json::{json, Map, Value};

const EMOJI_MAX: u64 = 256 * 1024;

#[derive(Clone, Copy)]
enum Operation {
    GetSticker,
    EditSticker,
    DeleteSticker,
    CreateEmoji,
    EditGuildEmoji,
    DeleteGuildEmoji,
}

const TOOLS: &[(&str, &str, Operation)] = &[
    (
        "phoenix_get_guild_sticker",
        "Get a custom sticker via Phoenix",
        Operation::GetSticker,
    ),
    (
        "phoenix_edit_guild_sticker",
        "Edit a custom sticker via Phoenix",
        Operation::EditSticker,
    ),
    (
        "phoenix_delete_guild_sticker",
        "Delete a custom sticker via Phoenix",
        Operation::DeleteSticker,
    ),
    (
        "phoenix_create_guild_emoji",
        "Upload a guild emoji via Phoenix",
        Operation::CreateEmoji,
    ),
    (
        "phoenix_edit_guild_emoji",
        "Edit a guild emoji via Phoenix",
        Operation::EditGuildEmoji,
    ),
    (
        "phoenix_delete_guild_emoji",
        "Delete a guild emoji via Phoenix",
        Operation::DeleteGuildEmoji,
    ),
];

impl Operation {
    fn identity_keys(self) -> &'static [&'static str] {
        match self {
            Self::GetSticker | Self::EditSticker | Self::DeleteSticker => {
                &["guild_id", "sticker_id"]
            }
            Self::CreateEmoji => &["guild_id"],
            Self::EditGuildEmoji | Self::DeleteGuildEmoji => &["guild_id", "emoji_id"],
        }
    }

    fn read_only(self) -> bool {
        matches!(self, Self::GetSticker)
    }

    fn deleting(self) -> bool {
        matches!(self, Self::DeleteSticker | Self::DeleteGuildEmoji)
    }
}

pub fn definitions() -> impl Iterator<Item = Value> {
    TOOLS.iter().map(|(name, description, op)| {
        let mut required = op.identity_keys().to_vec();
        let mut properties: Map<String, Value> = required
            .iter()
            .map(|key| {
                (
                    key.to_string(),
                    json!({"type":"string","pattern":"^[0-9]{15,22}$"}),
                )
            })
            .collect();
        if op.deleting() {
            required.push("confirm");
            properties.insert("confirm".into(), json!({"type":"boolean","const":true}));
        }
        let mut extra_any_of = None;
        match op {
            Operation::CreateEmoji => {
                required.push("name");
                properties.insert(
                    "name".into(),
                    json!({"type":"string","minLength":2,"maxLength":32}),
                );
                properties.insert("file_path".into(), json!({"type":"string"}));
                properties.insert(
                    "image".into(),
                    json!({"type":"string","description":"Base64 image data URI"}),
                );
                properties.insert(
                    "roles".into(),
                    json!({"type":"array","items":{"type":"string","pattern":"^[0-9]{15,22}$"}}),
                );
                extra_any_of = Some(json!([{"required":["file_path"]},{"required":["image"]}]));
            }
            Operation::EditSticker | Operation::EditGuildEmoji => {
                required.push("patch");
                properties.insert(
                    "patch".into(),
                    if matches!(op, Operation::EditSticker) {
                        json!({"type":"object","minProperties":1,"additionalProperties":false,"properties":{
                            "name":{"type":"string","minLength":2,"maxLength":30},
                            "tags":{"type":"string","minLength":1,"maxLength":200},
                            "description":{"type":["string","null"],"maxLength":100}
                        }})
                    } else {
                        json!({"type":"object","minProperties":1,"additionalProperties":false,"properties":{
                            "name":{"type":"string","minLength":2,"maxLength":32},
                            "roles":{"type":["array","null"],"items":{"type":"string","pattern":"^[0-9]{15,22}$"}}
                        }})
                    },
                );
            }
            Operation::GetSticker | Operation::DeleteSticker | Operation::DeleteGuildEmoji => {}
        }
        let mut input_schema = json!({
            "type":"object",
            "properties":properties,
            "required":required,
            "additionalProperties":false
        });
        if let Some(any_of) = extra_any_of {
            input_schema["anyOf"] = any_of;
        }
        json!({
            "name":name,
            "description":description,
            "inputSchema":input_schema,
            "annotations":{
                "readOnlyHint": op.read_only(),
                "destructiveHint": op.deleting()
            }
        })
    })
}

pub struct Request {
    pub method: Method,
    pub path: String,
    pub json: Option<Value>,
}

pub async fn request(name: &str, args: &Value) -> Option<Result<Request, String>> {
    let &(_, _, op) = TOOLS.iter().find(|(candidate, _, _)| *candidate == name)?;
    Some(build_request(op, args).await)
}

async fn build_request(op: Operation, args: &Value) -> Result<Request, String> {
    for key in op.identity_keys() {
        if !args[key]
            .as_str()
            .is_some_and(crate::platform::is_snowflake)
        {
            return Err(format!("{key} must be a Discord snowflake"));
        }
    }
    if op.deleting() && args["confirm"] != true {
        return Err("This operation requires confirm=true".into());
    }
    let value = |name| args[name].as_str().unwrap_or_default();
    let guild = value("guild_id");
    let sticker = value("sticker_id");
    let emoji = value("emoji_id");

    let (method, path, json) = match op {
        Operation::GetSticker => (
            Method::GET,
            format!("/guilds/{guild}/stickers/{sticker}"),
            None,
        ),
        Operation::EditSticker => (
            Method::PATCH,
            format!("/guilds/{guild}/stickers/{sticker}"),
            Some(sticker_patch(&args["patch"])?),
        ),
        Operation::DeleteSticker => (
            Method::DELETE,
            format!("/guilds/{guild}/stickers/{sticker}"),
            None,
        ),
        Operation::CreateEmoji => (
            Method::POST,
            format!("/guilds/{guild}/emojis"),
            Some(emoji_body(args).await?),
        ),
        Operation::EditGuildEmoji => (
            Method::PATCH,
            format!("/guilds/{guild}/emojis/{emoji}"),
            Some(emoji_patch(&args["patch"])?),
        ),
        Operation::DeleteGuildEmoji => (
            Method::DELETE,
            format!("/guilds/{guild}/emojis/{emoji}"),
            None,
        ),
    };
    Ok(Request { method, path, json })
}

fn text<'a>(field: &str, value: &'a Value, min: usize, max: usize) -> Result<&'a str, String> {
    value
        .as_str()
        .filter(|value| (min..=max).contains(&value.chars().count()))
        .ok_or_else(|| format!("{field} must contain {min} to {max} characters"))
}

fn description(value: &Value) -> Result<&str, String> {
    if value == "" {
        Ok("")
    } else {
        text("description", value, 2, 100)
    }
}

fn emoji_name(value: &Value) -> Result<&str, String> {
    let name = text("name", value, 2, 32)?;
    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err("Emoji names can contain only letters, digits, and underscores".into());
    }
    Ok(name)
}

fn role_ids(value: &Value) -> Result<(), String> {
    if value.as_array().is_some_and(|roles| {
        roles
            .iter()
            .all(|role| role.as_str().is_some_and(crate::platform::is_snowflake))
    }) {
        return Ok(());
    }
    Err("roles must be an array of Discord snowflakes".into())
}

fn sticker_patch(patch: &Value) -> Result<Value, String> {
    let fields = patch
        .as_object()
        .filter(|v| !v.is_empty())
        .ok_or("patch must be a non-empty object")?;
    for (name, value) in fields {
        match name.as_str() {
            "name" => {
                text(name, value, 2, 30)?;
            }
            "tags" => {
                text(name, value, 1, 200)?;
            }
            "description" if value.is_null() => {}
            "description" => {
                description(value)?;
            }
            _ => return Err(format!("Unknown sticker field: {name}")),
        }
    }
    Ok(patch.clone())
}

fn emoji_patch(patch: &Value) -> Result<Value, String> {
    let fields = patch
        .as_object()
        .filter(|v| !v.is_empty())
        .ok_or("patch must be a non-empty object")?;
    for (name, value) in fields {
        match name.as_str() {
            "name" => {
                emoji_name(value)?;
            }
            "roles" if value.is_null() => {}
            "roles" => role_ids(value)?,
            _ => return Err(format!("Unknown emoji field: {name}")),
        }
    }
    Ok(patch.clone())
}

async fn emoji_body(args: &Value) -> Result<Value, String> {
    let name = emoji_name(&args["name"])?;
    let image = match (
        args.get("image").filter(|v| !v.is_null()),
        args.get("file_path").filter(|v| !v.is_null()),
    ) {
        (Some(image), None) => validate_emoji_data(image)?,
        (None, Some(path)) => {
            let (_, data) = upload(path, EMOJI_MAX).await?;
            let mime =
                image_mime(&data).ok_or("Discord emoji uploads require JPEG, GIF, PNG, or WebP")?;
            format!("data:{mime};base64,{}", STANDARD.encode(data))
        }
        _ => return Err("Provide exactly one of image or file_path".into()),
    };
    let mut payload = json!({"name":name,"image":image});
    if let Some(roles) = args.get("roles").filter(|v| !v.is_null()) {
        role_ids(roles)?;
        payload["roles"] = roles.clone();
    }
    Ok(payload)
}

fn validate_emoji_data(image: &Value) -> Result<String, String> {
    let uri = image
        .as_str()
        .ok_or("image must be a Discord image data URI")?;
    let (header, encoded) = uri
        .split_once(";base64,")
        .ok_or("image must be a base64 image data URI")?;
    if encoded.len() > (EMOJI_MAX as usize).div_ceil(3) * 4 {
        return Err("Emoji exceeds 256 KiB".into());
    }
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| "Invalid emoji base64")?;
    if bytes.len() as u64 > EMOJI_MAX {
        return Err("Emoji exceeds 256 KiB".into());
    }
    let mime = image_mime(&bytes);
    if mime.is_none() || mime != header.strip_prefix("data:") {
        return Err("Image data does not match a supported Discord emoji format".into());
    }
    Ok(uri.to_owned())
}

async fn upload(path: &Value, max: u64) -> Result<(String, Vec<u8>), String> {
    let path = text("file_path", path, 1, 4096)?.to_owned();
    let validated = tokio::task::spawn_blocking(move || {
        crate::platform::validate_path_inside(&crate::platform::allowed_user_dirs(), &path)
    })
    .await
    .map_err(|err| format!("Upload path validation task failed: {err}"))??;
    let name = validated
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.chars().any(char::is_control))
        .ok_or("Invalid upload filename")?;
    let data = crate::platform::read_bounded_file(&validated, max)
        .await
        .map_err(|err| err.to_string())?;
    Ok((name.to_owned(), data))
}

fn image_mime(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sticker_and_emoji_routes_validate_and_require_confirmation() {
        let guild = "123456789012345678";
        let sticker = "223456789012345678";
        let emoji = "323456789012345678";
        let args = json!({"guild_id":guild,"sticker_id":sticker,"patch":{"description":"New description"}});
        let req = request("phoenix_edit_guild_sticker", &args)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(req.method, Method::PATCH);
        assert_eq!(req.path, format!("/guilds/{guild}/stickers/{sticker}"));
        assert_eq!(req.json.unwrap(), args["patch"]);
        assert!(request("phoenix_delete_guild_sticker", &args)
            .await
            .unwrap()
            .is_err());
        assert!(request("discord_edit_guild_sticker", &args).await.is_none());

        let dir = crate::platform::download_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let gif_path = dir.join(format!("test-emoji-{}.gif", uuid::Uuid::new_v4()));
        std::fs::write(&gif_path, b"GIF89a\x40\x01\x40\x01").unwrap();
        let gif_str = gif_path.to_string_lossy().to_string();

        assert_eq!(
            request(
                "phoenix_get_guild_sticker",
                &json!({"guild_id":guild,"sticker_id":sticker})
            )
            .await
            .unwrap()
            .unwrap()
            .method,
            Method::GET
        );
        assert_eq!(
            request(
                "phoenix_delete_guild_sticker",
                &json!({"guild_id":guild,"sticker_id":sticker,"confirm":true})
            )
            .await
            .unwrap()
            .unwrap()
            .method,
            Method::DELETE
        );
        assert_eq!(
            request(
                "phoenix_create_guild_emoji",
                &json!({"guild_id":guild,"name":"my_emoji","file_path":gif_str,"roles":[guild]})
            )
            .await
            .unwrap()
            .unwrap()
            .method,
            Method::POST
        );
        assert_eq!(
            request(
                "phoenix_edit_guild_emoji",
                &json!({"guild_id":guild,"emoji_id":emoji,"patch":{"name":"renamed"}})
            )
            .await
            .unwrap()
            .unwrap()
            .method,
            Method::PATCH
        );
        assert_eq!(
            request(
                "phoenix_delete_guild_emoji",
                &json!({"guild_id":guild,"emoji_id":emoji,"confirm":true})
            )
            .await
            .unwrap()
            .unwrap()
            .method,
            Method::DELETE
        );
        assert!(definitions().count() == 6);
        let _ = std::fs::remove_file(gif_path);
    }
}

/// Real `/` slash command catalog, parser, and autocomplete engine for the unified
/// Discord Phoenix AI Sidebar. Supports Spanish and English aliases identically.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlashCommandId {
   Summarize,
   Translate,
   Explain,
   Reply,
   Search,
   Send,
   Attach,
   Thread,
   Context,
   ScopeChat,
   ScopeGlobal,
   Clear,
   Help,
}

#[derive(Clone, Copy, Debug)]
pub struct SlashCommandSpec {
   pub id:         SlashCommandId,
   pub primary_en: &'static str,
   pub primary_es: &'static str,
   pub aliases:    &'static [&'static str],
   pub usage_es:   &'static str,
   pub usage_en:   &'static str,
   pub desc_es:    &'static str,
   pub desc_en:    &'static str,
   pub takes_arg:  bool,
}

pub const SLASH_COMMANDS: &[SlashCommandSpec] = &[
   SlashCommandSpec {
      id:         SlashCommandId::Summarize,
      primary_en: "summarize",
      primary_es: "resumir",
      aliases:    &["digest", "resumen"],
      usage_es:   "/resumir [25|50|100]",
      usage_en:   "/summarize [25|50|100]",
      desc_es:    "Resumir el canal o DM actual",
      desc_en:    "Summarize the active channel or DM",
      takes_arg:  false,
   },
   SlashCommandSpec {
      id:         SlashCommandId::Translate,
      primary_en: "translate",
      primary_es: "traducir",
      aliases:    &["tr"],
      usage_es:   "/traducir [to:idioma] <texto>",
      usage_en:   "/translate [to:lang] <text>",
      desc_es:    "Traducir texto o el mensaje seleccionado",
      desc_en:    "Translate text or the selected message",
      takes_arg:  true,
   },
   SlashCommandSpec {
      id:         SlashCommandId::Explain,
      primary_en: "explain",
      primary_es: "explicar",
      aliases:    &["exp"],
      usage_es:   "/explicar <texto>",
      usage_en:   "/explain <text>",
      desc_es:    "Explicar un mensaje o concepto en detalle",
      desc_en:    "Explain a message or concept in detail",
      takes_arg:  true,
   },
   SlashCommandSpec {
      id:         SlashCommandId::Reply,
      primary_en: "reply",
      primary_es: "responder",
      aliases:    &["citar", "quote"],
      usage_es:   "/responder [filtro]",
      usage_en:   "/reply [filter]",
      desc_es:    "Elegir un mensaje reciente del canal para responder o analizar",
      desc_en:    "Pick a recent channel message to reply to or analyze",
      takes_arg:  false,
   },
   SlashCommandSpec {
      id:         SlashCommandId::Search,
      primary_en: "search",
      primary_es: "buscar",
      aliases:    &["find"],
      usage_es:   "/buscar <consulta>",
      usage_en:   "/search <query>",
      desc_es:    "Buscar mensajes en el servidor actual (o en todos)",
      desc_en:    "Search messages in the current server (or across all)",
      takes_arg:  true,
   },
   SlashCommandSpec {
      id:         SlashCommandId::Send,
      primary_en: "send",
      primary_es: "enviar",
      aliases:    &["msg"],
      usage_es:   "/enviar <mensaje>",
      usage_en:   "/send <message>",
      desc_es:    "Preparar envío directo a Discord con menciones y confirmación",
      desc_en:    "Prepare a confirmed Discord message with mentions",
      takes_arg:  true,
   },
   SlashCommandSpec {
      id:         SlashCommandId::Attach,
      primary_en: "attach",
      primary_es: "adjuntar",
      aliases:    &["upload", "subir"],
      usage_es:   "/adjuntar <ruta> [texto]",
      usage_en:   "/attach <path> [caption]",
      desc_es:    "Subir un archivo local al canal actual (con confirmación)",
      desc_en:    "Upload a local file to the active channel (confirmed)",
      takes_arg:  true,
   },
   SlashCommandSpec {
      id:         SlashCommandId::Thread,
      primary_en: "thread",
      primary_es: "hilo",
      aliases:    &[],
      usage_es:   "/hilo <nombre>",
      usage_en:   "/thread <name>",
      desc_es:    "Crear un hilo nuevo en el canal actual",
      desc_en:    "Create a new thread in the active channel",
      takes_arg:  true,
   },
   SlashCommandSpec {
      id:         SlashCommandId::Context,
      primary_en: "context",
      primary_es: "contexto",
      aliases:    &["ctx"],
      usage_es:   "/contexto [on|off]",
      usage_en:   "/context [on|off]",
      desc_es:    "Activar o desactivar el contexto del canal",
      desc_en:    "Toggle active channel context",
      takes_arg:  false,
   },
   SlashCommandSpec {
      id:         SlashCommandId::ScopeChat,
      primary_en: "chat",
      primary_es: "chat",
      aliases:    &["canal", "channel"],
      usage_es:   "/chat",
      usage_en:   "/chat",
      desc_es:    "Usar el historial del canal o DM actual",
      desc_en:    "Switch to the active channel or DM scope",
      takes_arg:  false,
   },
   SlashCommandSpec {
      id:         SlashCommandId::ScopeGlobal,
      primary_en: "global",
      primary_es: "global",
      aliases:    &[],
      usage_es:   "/global",
      usage_en:   "/global",
      desc_es:    "Cambiar al historial global del asistente",
      desc_en:    "Switch to global assistant scope",
      takes_arg:  false,
   },
   SlashCommandSpec {
      id:         SlashCommandId::Clear,
      primary_en: "clear",
      primary_es: "limpiar",
      aliases:    &["reset"],
      usage_es:   "/limpiar",
      usage_en:   "/clear",
      desc_es:    "Limpiar el historial de esta conversación",
      desc_en:    "Clear this conversation history",
      takes_arg:  false,
   },
   SlashCommandSpec {
      id:         SlashCommandId::Help,
      primary_en: "help",
      primary_es: "ayuda",
      aliases:    &["?"],
      usage_es:   "/ayuda",
      usage_en:   "/help",
      desc_es:    "Mostrar comandos y menciones disponibles",
      desc_en:    "Show available commands and mentions",
      takes_arg:  false,
   },
];

fn is_spanish_locale(lang_code: &str) -> bool {
   lang_code
      .split(['-', '_'])
      .next()
      .is_some_and(|base| base.eq_ignore_ascii_case("es"))
}

fn fold_query(s: &str) -> String {
   let mut out = String::with_capacity(s.len());
   for ch in s.chars() {
      match ch {
         'á' | 'Á' => out.push('a'),
         'é' | 'É' => out.push('e'),
         'í' | 'Í' => out.push('i'),
         'ó' | 'Ó' => out.push('o'),
         'ú' | 'ü' | 'Ú' | 'Ü' => out.push('u'),
         'ñ' | 'Ñ' => out.push('n'),
         other => {
            for lc in other.to_lowercase() {
               out.push(lc);
            }
         },
      }
   }
   out
}

impl SlashCommandSpec {
   pub fn display_name(&self, lang_code: &str) -> &'static str {
      if is_spanish_locale(lang_code) {
         self.primary_es
      } else {
         self.primary_en
      }
   }

   pub fn usage(&self, lang_code: &str) -> &'static str {
      if is_spanish_locale(lang_code) {
         self.usage_es
      } else {
         self.usage_en
      }
   }

   pub fn description(&self, lang_code: &str) -> &'static str {
      if is_spanish_locale(lang_code) {
         self.desc_es
      } else {
         self.desc_en
      }
   }

   fn all_names(&self) -> impl Iterator<Item = &'static str> {
      [self.primary_en, self.primary_es]
         .into_iter()
         .chain(self.aliases.iter().copied())
   }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedSlashCommand {
   pub id:   SlashCommandId,
   pub name: String,
   pub args: String,
}

/// Parses a composer message starting with `/command [args]` into a known slash command.
pub fn parse_slash_command(input: &str) -> Option<ParsedSlashCommand> {
   let trimmed = input.trim();
   let rest = trimmed.strip_prefix('/')?;
   if rest.is_empty() {
      return None;
   }
   let (raw_cmd, raw_args) = match rest.find(char::is_whitespace) {
      Some(idx) => (&rest[..idx], rest[idx..].trim()),
      None => (rest, ""),
   };
   let needle = fold_query(raw_cmd);
   let spec = SLASH_COMMANDS
      .iter()
      .find(|spec| spec.all_names().any(|name| name == needle))?;
   Some(ParsedSlashCommand {
      id:   spec.id,
      name: raw_cmd.to_owned(),
      args: raw_args.to_owned(),
   })
}

/// Filter commands for live `/` autocomplete, ranking prefix matches ahead of substring matches.
pub fn filter_slash_commands(query: &str, limit: usize) -> Vec<&'static SlashCommandSpec> {
   let q = fold_query(query.trim().trim_start_matches('/'));
   if q.is_empty() {
      return SLASH_COMMANDS.iter().take(limit).collect();
   }
   let mut prefix = Vec::new();
   let mut contains = Vec::new();
   for spec in SLASH_COMMANDS {
      let is_prefix = spec.all_names().any(|a| a.starts_with(&q));
      if is_prefix {
         prefix.push(spec);
      } else if spec.all_names().any(|a| a.contains(&q))
         || fold_query(spec.desc_es).contains(&q)
         || fold_query(spec.desc_en).contains(&q)
      {
         contains.push(spec);
      }
   }
   prefix.extend(contains);
   prefix.truncate(limit);
   prefix
}

/// Common English and Spanish short words that collide with ISO 639-1 language codes
/// (such as "is" -> Icelandic, "to" -> Tongan, "it" -> Italian, "de" -> German, "en" -> English,
/// "es" -> Spanish, "no" -> Norwegian, "hi" -> Hindi). Users can still target any of these
/// explicitly with `to:<code>`, `lang:<code>`, `--to <code>`, `-l <code>`, or `<code>:`.
const AMBIGUOUS_BARE_LANG_CODES: &[&str] = &[
   "am", "an", "as", "be", "de", "en", "es", "ha", "he", "hi", "id", "is", "it", "lo", "mi", "my",
   "no", "or", "os", "se", "si", "so", "su", "te", "to", "yo",
];

/// Parses `/translate` arguments into `(optional_target_lang_code, text_to_translate)`.
/// Supports explicit `to:<code>`, `lang:<code>`, `--to <code>`, `-l <code>`, and `<code>:`
/// for every language code, plus unambiguous bare codes such as `ja`, `fr`, `pt`, or `zh-Hant`.
pub fn parse_translate_args<'a>(
   args: &'a str,
   is_valid_code: impl Fn(&str) -> bool,
) -> (Option<&'a str>, &'a str) {
   let trimmed = args.trim();
   if trimmed.is_empty() {
      return (None, "");
   }
   let Some((first, rest)) = trimmed.split_once(char::is_whitespace) else {
      return (None, trimmed);
   };
   let rest = rest.trim();
   if rest.is_empty() {
      return (None, trimmed);
   }

   if first.eq_ignore_ascii_case("--to") || first.eq_ignore_ascii_case("-l") {
      if let Some((code, body)) = rest.split_once(char::is_whitespace) {
         let code = code.trim();
         if is_valid_code(code) {
            return (Some(code), body.trim());
         }
      }
      return (None, trimmed);
   }

   if let Some(code) = first
      .strip_prefix("to:")
      .or_else(|| first.strip_prefix("TO:"))
      .or_else(|| first.strip_prefix("lang:"))
      .or_else(|| first.strip_prefix("LANG:"))
      .or_else(|| first.strip_suffix(':'))
   {
      if !code.is_empty() && is_valid_code(code) {
         return (Some(code), rest);
      }
      return (None, trimmed);
   }

   let lower = first.to_ascii_lowercase();
   if !AMBIGUOUS_BARE_LANG_CODES.contains(&lower.as_str()) && is_valid_code(first) {
      return (Some(first), rest);
   }

   (None, trimmed)
}

/// Format a concise Markdown reference card for `/help` and `/ayuda`.
pub fn format_help_markdown(lang_code: &str) -> String {
   let is_es = is_spanish_locale(lang_code);
   let mut out = String::new();
   if is_es {
      out.push_str("## Comandos y menciones disponibles\n");
      out.push_str("- Escribe `@nombre` para autocompletar usuarios, `@&rol` para roles y `#canal` para canales reales de Discord.\n");
      out.push_str("- Escribe `/` para autocompletar y ejecutar comandos directamente.\n\n");
   } else {
      out.push_str("## Available Commands & Mentions\n");
      out.push_str("- Type `@name` for live user mentions, `@&role` for guild roles, and `#channel` for real Discord channels.\n");
      out.push_str("- Type `/` to autocomplete and run commands directly.\n\n");
   }
   for spec in SLASH_COMMANDS {
      out.push_str(&format!(
         "- `{}`: {}\n",
         spec.usage(lang_code),
         spec.description(lang_code)
      ));
   }
   out
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn parses_spanish_and_english_slash_commands() {
      let a = parse_slash_command("/resumir 50").unwrap();
      assert_eq!(a.id, SlashCommandId::Summarize);
      assert_eq!(a.args, "50");

      let b = parse_slash_command("/translate en Hola mundo").unwrap();
      assert_eq!(b.id, SlashCommandId::Translate);
      assert_eq!(b.args, "en Hola mundo");

      let c = parse_slash_command("/adjuntar /path/to/pic.png Look at this").unwrap();
      assert_eq!(c.id, SlashCommandId::Attach);
      assert_eq!(c.args, "/path/to/pic.png Look at this");

      let chat_spec = SLASH_COMMANDS.iter().find(|s| s.id == SlashCommandId::ScopeChat).unwrap();
      assert_eq!(chat_spec.display_name("en"), "chat");
      assert_eq!(chat_spec.display_name("ES_AR"), "chat");

      let sum_spec = SLASH_COMMANDS.iter().find(|s| s.id == SlashCommandId::Summarize).unwrap();
      assert_eq!(sum_spec.display_name("EN-US"), "summarize");
      assert_eq!(sum_spec.display_name("es-419"), "resumir");

      assert!(parse_slash_command("hello world").is_none());
      assert!(parse_slash_command("/unknown").is_none());
   }

   #[test]
   fn filters_commands_by_prefix_first() {
      let hits = filter_slash_commands("tr", 6);
      assert_eq!(hits[0].id, SlashCommandId::Translate);

      let slash_prefixed = filter_slash_commands("/res", 6);
      assert!(slash_prefixed.iter().any(|s| s.id == SlashCommandId::Summarize));
      assert!(slash_prefixed.iter().any(|s| s.id == SlashCommandId::Reply));

      let accented = filter_slash_commands("confirmacion", 6);
      assert!(accented.iter().any(|s| s.id == SlashCommandId::Send));

      assert!(format_help_markdown("en-US").contains("## Available Commands"));
      assert!(format_help_markdown("ES_MX").contains("## Comandos y menciones"));
   }

   #[test]
   fn parses_translate_args_without_stopword_collisions() {
      let valid = |code: &str| {
         matches!(
            code.to_ascii_lowercase().as_str(),
            "en" | "es" | "ja" | "fr" | "pt" | "is" | "to" | "it" | "de" | "hi" | "zh-hant"
         )
      };

      assert_eq!(parse_translate_args("to:en Hola mundo", valid), (Some("en"), "Hola mundo"));
      assert_eq!(parse_translate_args("lang:es Hello world", valid), (Some("es"), "Hello world"));
      assert_eq!(parse_translate_args("--to it Good morning", valid), (Some("it"), "Good morning"));
      assert_eq!(parse_translate_args("-l de Good evening", valid), (Some("de"), "Good evening"));
      assert_eq!(parse_translate_args("en: Buenas tardes", valid), (Some("en"), "Buenas tardes"));
      assert_eq!(parse_translate_args("ja Good morning", valid), (Some("ja"), "Good morning"));
      assert_eq!(parse_translate_args("zh-Hant Hello", valid), (Some("zh-Hant"), "Hello"));

      // Common English and Spanish words are preserved verbatim unless prefixed
      assert_eq!(parse_translate_args("is this working?", valid), (None, "is this working?"));
      assert_eq!(parse_translate_args("to be or not to be", valid), (None, "to be or not to be"));
      assert_eq!(parse_translate_args("es muy bueno", valid), (None, "es muy bueno"));
      assert_eq!(parse_translate_args("en la casa", valid), (None, "en la casa"));
      assert_eq!(parse_translate_args("de verdad?", valid), (None, "de verdad?"));
      assert_eq!(parse_translate_args("hi everyone", valid), (None, "hi everyone"));
      assert_eq!(parse_translate_args("", valid), (None, ""));
   }
}

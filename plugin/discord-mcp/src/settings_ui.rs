
use crate::sunbird::plugin::{
   settings,
   ui::{
      Action, MenuAction, MenuTarget, MessageAction, add_menu_action, add_message_action, add_message_button,
   },
};
use crate::*;

pub(crate) fn define_settings_page() {
   let ui = t();
   let active_lang = active_language();
   let translate_lang = active_translate_language();
   let provider_choices: Vec<settings::Choice> = AI_PROVIDER_OPTIONS
      .iter()
      .map(|(v, l)| {
         let label = match *v {
            "auto" => ui.provider_auto,
            "custom" => ui.provider_custom,
            _ => *l,
         };
         settings::Choice {
            value: (*v).to_owned(),
            label: label.to_owned(),
         }
      })
      .collect();

   let fields = vec![
      settings::Field {
         key: "ai_provider".into(),
         title: ui.s_ai_provider_title.into(),
         description: Some(ui.s_ai_provider_desc.into()),
         kind: settings::FieldKind::Basic(settings::Kind::Select(settings::Select {
            options: provider_choices,
            default: "auto".into(),
         })),
      },
      settings::Field {
         key: "ai_model".into(),
         title: ui.s_model_title.into(),
         description: Some(ui.s_model_desc.into()),
         kind: settings::FieldKind::Basic(settings::Kind::Text(String::new())),
      },
      settings::Field {
         key: "target_language_picker".into(),
         title: active_lang.display_label(),
         description: Some(format!("{}\n{}", ui.s_lang_title, ui.s_lang_desc)),
         kind: settings::FieldKind::Basic(settings::Kind::Button(None)),
      },
      settings::Field {
         key: "translate_language_picker".into(),
         title: translate_lang.display_label(),
         description: Some(format!(
            "{}\n{}",
            ui.s_translate_lang_title, ui.s_translate_lang_desc
         )),
         kind: settings::FieldKind::Basic(settings::Kind::Button(None)),
      },
      settings::Field {
         key: "digest_limit".into(),
         title: ui.s_digest_limit_title.into(),
         description: Some(ui.s_digest_limit_desc.into()),
         kind: settings::FieldKind::Basic(settings::Kind::Select(settings::Select {
            options: vec![
               settings::Choice { value: "25".into(), label: "25".into() },
               settings::Choice { value: "50".into(), label: "50".into() },
               settings::Choice { value: "100".into(), label: ui.digest_limit_max.into() },
            ],
            default: "100".into(),
         })),
      },
      settings::Field {
         key: "chat_context_depth".into(),
         title: wt().s_chat_depth_title.into(),
         description: Some(wt().s_chat_depth_desc.into()),
         kind: settings::FieldKind::Basic(settings::Kind::Select(settings::Select {
            options: vec![
               settings::Choice { value: "15".into(), label: "15".into() },
               settings::Choice { value: "35".into(), label: "35".into() },
               settings::Choice { value: "50".into(), label: "50".into() },
               settings::Choice { value: "100".into(), label: "100".into() },
            ],
            default: "35".into(),
         })),
      },
      settings::Field {
         key: "blocked_digest_channels".into(),
         title: ui.s_blocked_channels_title.into(),
         description: Some(ui.s_blocked_channels_desc.into()),
         kind: settings::FieldKind::Basic(settings::Kind::Text(String::new())),
      },
      settings::Field {
         key: "show_hover_translate".into(),
         title: ui.s_show_translate_title.into(),
         description: Some(ui.s_show_translate_desc.into()),
         kind: settings::FieldKind::Basic(settings::Kind::Switch(settings::SwitchSpec {
            default: true,
            holds: None,
         })),
      },
      settings::Field {
         key: "show_hover_summarize".into(),
         title: ui.s_show_summarize_title.into(),
         description: Some(ui.s_show_summarize_desc.into()),
         kind: settings::FieldKind::Basic(settings::Kind::Switch(settings::SwitchSpec {
            default: true,
            holds: None,
         })),
      },
      settings::Field {
         key: "show_hover_ask_ai".into(),
         title: ui.s_show_ask_ai_title.into(),
         description: Some(ui.s_show_ask_ai_desc.into()),
         kind: settings::FieldKind::Basic(settings::Kind::Switch(settings::SwitchSpec {
            default: true,
            holds: None,
         })),
      },
      settings::Field {
         key: "custom_tool_btn".into(),
         title: ui.btn_configure.into(),
         description: Some(format!("{}\n{}", ui.s_custom_exec_title, ui.s_custom_exec_desc)),
         kind: settings::FieldKind::Basic(settings::Kind::Button(None)),
      },
      settings::Field {
         key: "bridge_url".into(),
         title: ui.s_bridge_url_title.into(),
         description: Some(ui.s_bridge_url_desc.into()),
         kind: settings::FieldKind::Basic(settings::Kind::Text("http://127.0.0.1:7842".into())),
      },
      settings::Field {
         key: "bridge_token".into(),
         title: ui.s_bridge_token_title.into(),
         description: Some(ui.s_bridge_token_desc.into()),
         kind: settings::FieldKind::Basic(settings::Kind::Secret(String::new())),
      },
      settings::Field {
         key: "bridge_status_btn".into(),
         title: ui.s_status_title.into(),
         description: Some(ui.s_status_desc.into()),
         kind: settings::FieldKind::Basic(settings::Kind::Button(None)),
      },
      settings::Field {
         key: "forward_events".into(),
         title: ui.s_gateway_sync_title.into(),
         description: Some(ui.s_gateway_sync_desc.into()),
         kind: settings::FieldKind::Basic(settings::Kind::Switch(settings::SwitchSpec {
            default: true,
            holds: None,
         })),
      },
   ];
   settings::define_page(&fields);
}

pub(crate) fn register_ui_actions() -> Vec<Action> {
   let ui = t();
   let tr_lang = active_translate_language();
   let mut actions = Vec::new();
   let msg_action = MessageAction {
      row: icon_choice("AI", "Sparkles"),
      priority: 0,
      conditional: false,
      children: vec![
         icon_choice(&format!("{} {}", ui.ask_opt_translate_prefix, tr_lang.native), "Language"),
         icon_choice(ui.ask_opt_summarize, "ListBullets"),
         icon_choice(ui.ask_opt_explain, "Book"),
      ],
   };
   if let Ok(a) = add_message_action(Hook::MsgAction.into(), &msg_action) {
      actions.push(a);
   }

   for (hook, label, icon) in [
      (Hook::TranslateButton, ui.btn_translate, "Language"),
      (Hook::SummarizeButton, ui.btn_summarize, "ListBullets"),
      (Hook::AiButton, ui.btn_ask_ai, "Sparkles"),
   ] {
      let btn = MessageAction {
         row: icon_choice(label, icon),
         priority: 0,
         conditional: true,
         children: vec![],
      };
      if let Ok(a) = add_message_button(hook.into(), &btn) {
         actions.push(a);
      }
   }

   let chan_menu = MenuAction {
      row: icon_choice(ui.menu_channel_digest, "ListBullets"),
      priority: 0,
      conditional: false,
      children: vec![],
   };
   if let Ok(a) = add_menu_action(Hook::ChannelMenu.into(), MenuTarget::Channel, &chan_menu) {
      actions.push(a);
   }
   if let Ok(a) = add_menu_action(Hook::UserMenu.into(), MenuTarget::User, &chan_menu) {
      actions.push(a);
   }
   actions
}

pub(crate) fn apply_language_globally() {
   define_settings_page();
   HELD.with(|h| {
      if let Some(held) = h.borrow_mut().as_mut() {
         held._actions = register_ui_actions();
      }
   });
   refresh_digest_ui();
   if workspace::is_open() {
      workspace::render_workspace();
   }
}


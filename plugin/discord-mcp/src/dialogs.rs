
use crate::sunbird::plugin::{
   http,
   ui::{
      Align, Button, ButtonStyle, Component,
      Dialog, DialogSize, Input, InputStyle, Node, Select,
      SelectEntry, Space, Stack, Text, TextStyle, open_dialog,
   },
};
use crate::*;

pub(crate) fn open_language_picker_dialog(target: LangPickerTarget) {
   let ui = t();
   let current_code = match target {
      LangPickerTarget::PluginUi => load_plugin_ui_lang(),
      LangPickerTarget::TranslateTarget => load_translate_target_lang(),
   };
   let (title, subtitle) = match target {
      LangPickerTarget::PluginUi => (ui.modal_lang_settings_title, ui.modal_lang_settings_sub),
      LangPickerTarget::TranslateTarget => (ui.modal_translate_lang_title, ui.modal_translate_lang_sub),
   };
   let (entries, selected) = build_select_entries("", &current_code);

   let Ok(root) = Node::create(
      Hook::TranslateDialog.into(),
      &Component::Column(Stack {
         gap: Space::Sm,
         align: Align::Stretch,
         wrap: false,
      }),
   ) else {
      return;
   };
   let Ok(search_node) = Node::create(
      Hook::TranslateSearch.into(),
      &Component::Input(Input {
         initial: String::new(),
         placeholder: ui.modal_lang_search_ph.to_owned(),
         style: InputStyle::Search,
         multiline: false,
      }),
   ) else {
      return;
   };
   let Ok(select_node) = Node::create_select(
      Hook::TranslateSelect.into(),
      &Select {
         entries,
         selected: Some(selected.clone()),
      },
   ) else {
      return;
   };
   let Ok(count_node) = Node::create(
      Hook::TranslateDialog.into(),
      &Component::Text(Text {
         value: format!(
            "{} {}",
            languages::LIVING_LANGUAGES.len(),
            ui.modal_lang_count_suffix
         ),
         style: TextStyle::Muted,
         color: None,
      }),
   ) else {
      return;
   };
   root.insert(&search_node, None);
   root.insert(&select_node, None);
   root.insert(&count_node, None);

   let Ok(footer) = Node::create(
      Hook::TranslateDialog.into(),
      &Component::Row(Stack {
         gap: Space::Sm,
         align: Align::Center,
         wrap: false,
      }),
   ) else {
      return;
   };
   if let Ok(cancel_btn) = Node::create(
      Hook::TranslateCancel.into(),
      &Component::Button(Button {
         label: ui.btn_cancel.to_owned(),
         icon: None,
         style: ButtonStyle::Secondary,
         active: false,
         disabled: false,
      }),
   ) {
      footer.insert(&cancel_btn, None);
   }
   if let Ok(ok_btn) = Node::create(
      Hook::TranslateConfirm.into(),
      &Component::Button(Button {
         label: ui.btn_save_lang.to_owned(),
         icon: None,
         style: ButtonStyle::Primary,
         active: false,
         disabled: false,
      }),
   ) {
      footer.insert(&ok_btn, None);
   }

   if let Ok(mounted) = open_dialog(
      &Dialog {
         title: title.to_owned(),
         subtitle: Some(subtitle.to_owned()),
         size: DialogSize::Medium,
      },
      &root,
      Some(&footer),
   ) {
      TRANSLATE_MODAL.with_borrow_mut(|slot| {
         *slot = Some(TranslateModalState {
            _mounted: mounted,
            select_node,
            count_node,
            selected,
            target,
         });
      });
   }
}

pub(crate) fn open_custom_tool_dialog() {
   let ui = t();
   let opts = Options::load();
   let Ok(root) = Node::create(
      Hook::CustomDialog.into(),
      &Component::Column(Stack {
         gap: Space::Sm,
         align: Align::Stretch,
         wrap: false,
      }),
   ) else {
      return;
   };
   let Ok(bin_label) = Node::create(
      Hook::CustomDialog.into(),
      &Component::Text(Text {
         value: ui.modal_custom_bin_label.to_owned(),
         style: TextStyle::Label,
         color: None,
      }),
   ) else {
      return;
   };
   let Ok(bin_input) = Node::create(
      Hook::CustomBinInput.into(),
      &Component::Input(Input {
         initial: opts.ai_custom_bin.clone(),
         placeholder: "/usr/local/bin/my-ai or C:\\tools\\ai.exe".to_owned(),
         style: InputStyle::Plain,
         multiline: false,
      }),
   ) else {
      return;
   };
   let Ok(args_label) = Node::create(
      Hook::CustomDialog.into(),
      &Component::Text(Text {
         value: ui.modal_custom_args_label.to_owned(),
         style: TextStyle::Label,
         color: None,
      }),
   ) else {
      return;
   };
   let Ok(args_input) = Node::create(
      Hook::CustomArgsInput.into(),
      &Component::Input(Input {
         initial: opts.ai_custom_args.clone(),
         placeholder: "--print \"{prompt}\"".to_owned(),
         style: InputStyle::Plain,
         multiline: false,
      }),
   ) else {
      return;
   };
   let Ok(mode_label) = Node::create(
      Hook::CustomDialog.into(),
      &Component::Text(Text {
         value: ui.modal_custom_mode_label.to_owned(),
         style: TextStyle::Label,
         color: None,
      }),
   ) else {
      return;
   };
   let mode_entries: Vec<SelectEntry> = EXEC_MODE_OPTIONS
      .iter()
      .map(|(v, _)| {
         let label = match *v {
            "cli" => ui.exec_cli,
            "stdin" => ui.exec_stdin,
            "desktop" => ui.exec_desktop,
            _ => ui.exec_auto,
         };
         SelectEntry {
            value: (*v).to_owned(),
            label: label.to_owned(),
         }
      })
      .collect();
   let Ok(mode_select) = Node::create_select(
      Hook::CustomModeSelect.into(),
      &Select {
         entries: mode_entries,
         selected: Some(opts.ai_exec_mode.clone()),
      },
   ) else {
      return;
   };

   root.insert(&bin_label, None);
   root.insert(&bin_input, None);
   root.insert(&args_label, None);
   root.insert(&args_input, None);
   root.insert(&mode_label, None);
   root.insert(&mode_select, None);

   let Ok(footer) = Node::create(
      Hook::CustomDialog.into(),
      &Component::Row(Stack {
         gap: Space::Sm,
         align: Align::Center,
         wrap: false,
      }),
   ) else {
      return;
   };
   if let Ok(cancel_btn) = Node::create(
      Hook::CustomCancel.into(),
      &Component::Button(Button {
         label: ui.btn_cancel.to_owned(),
         icon: None,
         style: ButtonStyle::Secondary,
         active: false,
         disabled: false,
      }),
   ) {
      footer.insert(&cancel_btn, None);
   }
   if let Ok(save_btn) = Node::create(
      Hook::CustomSave.into(),
      &Component::Button(Button {
         label: ui.btn_save.to_owned(),
         icon: None,
         style: ButtonStyle::Primary,
         active: false,
         disabled: false,
      }),
   ) {
      footer.insert(&save_btn, None);
   }

   if let Ok(mounted) = open_dialog(
      &Dialog {
         title: ui.modal_custom_title.to_owned(),
         subtitle: Some(ui.modal_custom_sub.to_owned()),
         size: DialogSize::Medium,
      },
      &root,
      Some(&footer),
   ) {
      CUSTOM_MODAL.with_borrow_mut(|slot| {
         *slot = Some(CustomModalState {
            _mounted: mounted,
            bin: opts.ai_custom_bin,
            args: opts.ai_custom_args,
            mode: opts.ai_exec_mode,
         });
      });
   }
}

pub(crate) async fn open_bridge_status_dialog() {
   let ui = t();
   let opts = Options::load();
   let lang = active_language();
   let mut lines = Vec::new();
   match bridge_request(http::Method::Get, "/health", None).await {
      Ok(raw) => {
         if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            let ver = v.get("bridgeVersion").and_then(|x| x.as_str()).unwrap_or("?");
            let rt = v.get("runtime").and_then(|x| x.as_str()).unwrap_or("rust");
            let up = v.get("uptimeSeconds").and_then(|x| x.as_u64()).unwrap_or(0);
            let conn = v.get("pluginConnected").and_then(|x| x.as_bool()).unwrap_or(false);
            let ev = v.get("eventsBuffered").and_then(|x| x.as_u64()).unwrap_or(0);
            lines.push(format!("Bridge: v{ver} ({rt}) · Connected: {}", if conn { "Yes" } else { "No" }));
            lines.push(format!("URL: {} · Uptime: {}s · Events: {ev}", opts.bridge_url, up));
         }
      },
      Err(err) => {
         lines.push(format!("Bridge offline: {}", truncate_utf8(&err, 120)));
      },
   }
   let model_s = if opts.ai_model.trim().is_empty() { "auto" } else { opts.ai_model.trim() };
   lines.push(format!("Provider: {} · Model: {model_s}", opts.ai_provider));
   lines.push(format!("Plugin Language: {}", lang.display_label()));
   lines.push(format!(
      "Translation Language: {}",
      active_translate_language().display_label()
   ));
   if let Ok(raw) = bridge_request(http::Method::Get, "/discord/mcp-tools", None).await {
      if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
         if let Some(arr) = v.get("tools").and_then(|x| x.as_array()) {
            lines.push(format!("MCP tools: {}", arr.len()));
         }
      }
   }

   let Ok(root) = Node::create(
      Hook::StatusDialog.into(),
      &Component::Column(Stack {
         gap: Space::Sm,
         align: Align::Stretch,
         wrap: false,
      }),
   ) else {
      return;
   };
   if let Ok(code) = Node::create(
      Hook::StatusDialog.into(),
      &Component::Text(Text {
         value: lines.join("\n"),
         style: TextStyle::Code,
         color: None,
      }),
   ) {
      root.insert(&code, None);
   }
   let footer = Node::create(
      Hook::StatusDialog.into(),
      &Component::Row(Stack {
         gap: Space::Sm,
         align: Align::Center,
         wrap: false,
      }),
   )
   .ok();
   if let Some(ref f) = footer {
      if let Ok(close_btn) = Node::create(
         Hook::StatusClose.into(),
         &Component::Button(Button {
            label: ui.btn_close.to_owned(),
            icon: None,
            style: ButtonStyle::Primary,
            active: false,
            disabled: false,
         }),
      ) {
         f.insert(&close_btn, None);
      }
   }
   if let Ok(mounted) = open_dialog(
      &Dialog {
         title: ui.s_status_title.to_owned(),
         subtitle: Some(ui.s_status_desc.to_owned()),
         size: DialogSize::Medium,
      },
      &root,
      footer.as_ref(),
   ) {
      STATUS_MODAL.with_borrow_mut(|slot| *slot = Some(mounted));
   }
}

pub(crate) fn build_select_entries(query: &str, selected: &str) -> (Vec<SelectEntry>, String) {
   let matches = filter_languages(query);
   let mut entries: Vec<SelectEntry> = matches
      .iter()
      .map(|l| SelectEntry {
         value: l.code.to_owned(),
         label: l.display_label(),
      })
      .collect();
   let effective_selected = if entries.iter().any(|e| e.value == selected) {
      selected.to_owned()
   } else if let Some(first) = entries.first() {
      first.value.clone()
   } else {
      entries.push(SelectEntry {
         value: selected.to_owned(),
         label: find_by_code(selected)
            .or_else(|| find_by_code(DEFAULT_LANG_CODE))
            .map(|l| l.display_label())
            .unwrap_or_else(|| "English (en)".to_owned()),
      });
      selected.to_owned()
   };
   (entries, effective_selected)
}


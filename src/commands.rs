use crate::config::{find_config_candidates, module_name_for_file, read_from_xml, YapiProjectConfig};
use crate::dubbo;
use crate::java_parse::{find_method_at_line, find_type_at_line, parse_java};
use crate::settings::YapiSettings;
use crate::spring;
use crate::types::{ProjectStore, TypeIndex};
use crate::upload::upload_save;
use crate::yapi_client::YapiClient;
use openidea_plugin::host;
use openidea_plugin::{Error, Invocation, NotificationAction, NotificationLevel, Project};

pub fn upload_current(ctx: &Invocation) -> Result<Option<String>, Error> {
    let project = ctx.project().ok_or("no project is open")?;
    let editor = ctx.editor().ok_or("no Java file is open")?;
    let path = editor.path();
    if !path.to_lowercase().ends_with(".java") && editor.language() != "java" {
        notify_error("Please open a Java file.");
        return Ok(None);
    }
    let document = editor.document()?;
    let selections = editor.selections().unwrap_or_default();
    let selected_text = selections
        .iter()
        .find(|r| !r.is_empty())
        .and_then(|r| document.text_in(*r))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let caret_line = selections
        .first()
        .map(|r| r.start.line)
        .unwrap_or(0);

    let root = project.root()?;
    let Some((config_path, config)) = load_config(&project, &path, &root) else {
        notify_error("Not found config file yapi.xml.");
        return Ok(None);
    };
    let _ = config_path;
    if !config.is_validate() {
        notify_error("Yapi config required, please check config,[projectId,projectType]");
        return Ok(None);
    }

    let settings = YapiSettings::load();
    if !settings.is_validate() {
        let _ = host::open_settings(None);
        notify_error("YAPI settings required: URL, account and password.");
        return Ok(None);
    }

    let source = document.text.clone();
    let file = parse_java(&path, &source);
    let class = match find_type_at_line(&file, caret_line) {
        Some(ty) => ty.clone(),
        None => {
            notify_error("Cannot find class at caret.");
            return Ok(None);
        }
    };

    let selected_method = if selected_text.is_empty() || selected_text == class.name {
        if config.is_dubbo() && selected_text.is_empty() {
            notify_error("please select method or class");
            return Ok(None);
        }
        None
    } else if class.methods.iter().any(|m| m.name == selected_text) {
        Some(selected_text)
    } else if let Some(method) = find_method_at_line(&class, caret_line) {
        if selected_text == method.name {
            Some(method.name.clone())
        } else {
            notify_error(&format!("can not find method:{selected_text}"));
            return Ok(None);
        }
    } else {
        notify_error(&format!("can not find method:{selected_text}"));
        return Ok(None);
    };

    let mut index = TypeIndex::new(ProjectStore { project: &project });
    let _ = index.parse_path(&path);
    try_lsp_enrich(&project, &path, caret_line);

    let draft = if config.is_dubbo() {
        dubbo::extract_class(&mut index, &file, &class, selected_method.as_deref())
    } else if config.is_api() {
        spring::extract_class(
            &mut index,
            &file,
            &class,
            &config,
            selected_method.as_deref(),
        )
    } else {
        notify_error("Yapi config required, please check config,[projectId,projectType]");
        return Ok(None);
    };

    if draft.methods.is_empty() {
        notify_error("No uploadable methods found.");
        return Ok(None);
    }

    let task = host::begin_task("Upload to YAPI", true);
    let mut client = YapiClient::new(settings.yapi_url, settings.account, settings.password);
    let project_id: i64 = config.project_id.parse().unwrap_or(0);
    let mut cat_url = None;
    let total = draft.methods.len() as u32;
    for (i, mut api) in draft.methods.into_iter().enumerate() {
        if task.is_cancelled() {
            break;
        }
        api.project_id = Some(project_id);
        if !config.project_token.is_empty() {
            api.token = Some(config.project_token.clone());
        }
        let label = format!(
            "[{}/{}] {} {}",
            i + 1,
            total,
            api.method.clone().unwrap_or_default(),
            api.path.clone().unwrap_or_default()
        );
        task.report(i as u32, Some(total), Some(&label));
        match upload_save(&mut client, &mut api, &config) {
            Ok(cat_id) => {
                cat_url = Some(client.calculate_cat_url(project_id, &cat_id));
            }
            Err(err) => {
                notify_error(&format!("Yapi Upload failed: {err}"));
            }
        }
        task.report((i as u32) + 1, Some(total), Some(&label));
    }
    client.persist_auth();
    if let Some(url) = cat_url {
        notify_success(&url);
    }
    Ok(None)
}

/// 在默认浏览器中打开通知里的 YAPI 分类地址。
pub fn open_yapi_url(url: Option<&str>) -> Result<Option<String>, Error> {
    let url = require_http_url(url)?;
    host::open_url(url)?;
    Ok(None)
}

/// 把通知里的 YAPI 地址再次写入剪贴板。
pub fn copy_yapi_url(url: Option<&str>) -> Result<Option<String>, Error> {
    let url = require_http_url(url)?;
    host::copy_to_clipboard(url)?;
    Ok(None)
}

fn load_config(project: &Project, file_path: &str, root: &str) -> Option<(String, YapiProjectConfig)> {
    for candidate in find_config_candidates(file_path, root) {
        if let Ok(xml) = project.read_file(&candidate) {
            let module = module_name_for_file(file_path, &candidate);
            match read_from_xml(&xml, module.as_deref()) {
                Ok(config) => return Some((candidate, config)),
                Err(_) => continue,
            }
        }
    }
    None
}

fn try_lsp_enrich(project: &Project, path: &str, line: u32) {
    let at = openidea_plugin::Position::new(line, 0);
    let _ = project.lsp_document_symbols(path);
    let _ = project.lsp_definition(path, at);
}

fn notify_error(message: &str) {
    host::notify(NotificationLevel::Error, "YAPI", message);
}

fn notify_success(url: &str) {
    let _ = host::copy_to_clipboard(url);
    let clickable = url.len() <= 256;
    let open_label = if clickable { url } else { "Open" };
    let body = if clickable { "" } else { url };
    let actions = [
        NotificationAction::new(open_label, "open-yapi-url").argument(url),
        NotificationAction::new("Copy", "copy-yapi-url").argument(url),
    ];
    if host::notify_with_actions(
        NotificationLevel::Info,
        "Yapi Upload successful",
        body,
        &actions,
    )
    .is_err()
    {
        host::notify(NotificationLevel::Info, "Yapi Upload successful", url);
    }
}

fn require_http_url(url: Option<&str>) -> Result<&str, Error> {
    let url = url.map(str::trim).filter(|value| !value.is_empty()).ok_or("missing YAPI URL")?;
    if url.starts_with("http://") || url.starts_with("https://") {
        Ok(url)
    } else {
        Err(Error::Invalid(format!("{url:?}: expected an http:// or https:// URL")))
    }
}

use crate::config::YapiProjectConfig;
use crate::model::{QueryParam, YapiSaveParam};
use crate::yapi_client::YapiClient;
use serde_json::Value;

pub const DEFAULT_MENU: &str = "tool-temp";

pub fn upload_save(
    client: &mut YapiClient,
    param: &mut YapiSaveParam,
    config: &YapiProjectConfig,
) -> Result<String, String> {
    if param.title.as_deref().unwrap_or("").is_empty() {
        param.title = param.path.clone();
    }
    if param.req_body_type.is_empty() {
        param.req_body_type = "json".into();
    }
    apply_content_type_header(param);
    let cat_id = ensure_category(client, param)?;
    param.catid = Some(Value::from(cat_id));
    change_desc_by_path(client, param, config);
    add_or_update(client, param, config)?;
    Ok(cat_id.to_string())
}

fn apply_content_type_header(param: &mut YapiSaveParam) {
    if param.req_body_type.is_empty() {
        return;
    }
    let value = if param.req_body_type == "json" {
        "application/json"
    } else {
        "application/x-www-form-urlencoded"
    };
    param.req_headers.push(QueryParam {
        name: "Content-Type".into(),
        required: "1".into(),
        example: value.into(),
        desc: String::new(),
        param_type: String::new(),
    });
}

fn ensure_category(client: &mut YapiClient, param: &YapiSaveParam) -> Result<i64, String> {
    let project_id = param.project_id.ok_or_else(|| "missing projectId".to_string())?;
    let menu = param
        .menu
        .clone()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_MENU.to_string());
    match client.get_categories(project_id) {
        Ok(mut list) => {
            let mut parent_id = -1;
            let mut now_id = None;
            let parts: Vec<&str> = menu.split('/').filter(|v| !v.is_empty()).collect();
            for (i, name) in parts.iter().enumerate() {
                let found = list.iter().find(|c| c.name == *name).map(|c| c.id);
                now_id = if let Some(id) = found {
                    Some(id)
                } else {
                    let created = client.add_category(project_id, name, parent_id)?;
                    list.push(created.clone());
                    Some(created.id)
                };
                if i + 1 == parts.len() {
                    return now_id.ok_or_else(|| "failed to resolve category".into());
                }
                parent_id = now_id.unwrap_or(-1);
            }
            now_id.ok_or_else(|| "failed to resolve category".into())
        }
        Err(_) => {
            let created = client.add_category(project_id, &menu, -1)?;
            Ok(created.id)
        }
    }
}

fn change_desc_by_path(client: &mut YapiClient, param: &mut YapiSaveParam, config: &YapiProjectConfig) {
    let cat_id = catid_string(param);
    let path = param.path.clone().unwrap_or_default();
    let method = param.method.clone().unwrap_or_default();
    let Ok(Some(exist)) = client.find_interface_by_path(&cat_id, &path, &method) else {
        return;
    };
    let exist_desc = exist.desc.clone().unwrap_or_default();
    if exist_desc.is_empty() {
        return;
    }
    if !config.update_api_desc {
        param.desc = Some(exist_desc);
        return;
    }
    let current = param.desc.clone().unwrap_or_default();
    if let Some(idx) = exist_desc.find("java类") {
        let end = exist_desc.find("</pre>").unwrap_or(exist_desc.len());
        param.desc = Some(format!("{}{}{}", &exist_desc[..idx], current, &exist_desc[end..]));
    } else if let Some(idx) = exist_desc.find("<pre>") {
        let end = exist_desc.find("</pre>").unwrap_or(exist_desc.len());
        param.desc = Some(format!("{}{}{}", &exist_desc[..idx], current, &exist_desc[end..]));
    }
}

fn add_or_update(
    client: &mut YapiClient,
    param: &mut YapiSaveParam,
    config: &YapiProjectConfig,
) -> Result<(), String> {
    if let Some(old) = find_old_by_title(client, param)? {
        merge_save_param(param, &old, config);
    }
    let cat_id = catid_string(param);
    let list = client.list_interface_by_cat(&cat_id)?;
    if list.is_empty() {
        return client.save_interface(param);
    }
    let mut should_save = true;
    for item in &list {
        if param.path.as_deref() == Some(item.path.as_str())
            && param.method.as_deref() == Some(item.method.as_str())
        {
            param.id = Some(Value::from(item.id));
            if config.sync_by_document {
                should_save = param.status.as_deref() == Some("undone");
            } else if item.status.as_deref() == Some("done") {
                should_save = false;
            }
            break;
        }
    }
    if should_save {
        client.save_interface(param)?;
    }
    Ok(())
}

fn find_old_by_title(
    client: &mut YapiClient,
    param: &YapiSaveParam,
) -> Result<Option<YapiSaveParam>, String> {
    let cat_id = catid_string(param);
    let title = param.title.clone().unwrap_or_default();
    for item in client.list_interface_by_cat(&cat_id)? {
        if item.title == title {
            return Ok(Some(client.get_interface(item.id)?));
        }
    }
    Ok(None)
}

pub fn merge_save_param(new_param: &mut YapiSaveParam, old_param: &YapiSaveParam, config: &YapiProjectConfig) {
    if !config.update_field_desc {
        merge_list_desc(&mut new_param.req_headers, &old_param.req_headers);
        merge_list_desc(&mut new_param.req_query, &old_param.req_query);
        merge_list_desc(&mut new_param.req_params, &old_param.req_params);
        if let (Some(new_json), Some(old_json)) = (
            new_param.req_body_other.clone(),
            old_param.req_body_other.clone(),
        ) {
            if let Some(merged) = merge_json_desc(&new_json, &old_json) {
                new_param.req_body_other = Some(merged);
            }
        }
    }
    if new_param.res_body_type != old_param.res_body_type || new_param.res_body_type != "json" {
        return;
    }
    let (Some(new_body), Some(old_body)) = (new_param.res_body.clone(), old_param.res_body.clone()) else {
        return;
    };
    if let (Ok(mut new_obj), Ok(old_obj)) = (
        serde_json::from_str::<Value>(&new_body),
        serde_json::from_str::<Value>(&old_body),
    ) {
        recursion_mock(&mut new_obj, &old_obj);
        if !config.update_field_desc {
            recursion_preserve_description(&mut new_obj, &old_obj);
        }
        new_param.res_body = serde_json::to_string(&new_obj).ok();
    }
}

fn merge_list_desc(new_list: &mut [QueryParam], old_list: &[QueryParam]) {
    for item in new_list.iter_mut() {
        if let Some(old) = old_list.iter().find(|o| o.name == item.name) {
            if !old.desc.is_empty() {
                item.desc = old.desc.clone();
            }
        }
    }
}

fn merge_json_desc(new_json: &str, old_json: &str) -> Option<String> {
    let mut new_obj: Value = serde_json::from_str(new_json).ok()?;
    let old_obj: Value = serde_json::from_str(old_json).ok()?;
    recursion_preserve_description(&mut new_obj, &old_obj);
    serde_json::to_string(&new_obj).ok()
}

fn recursion_preserve_description(new_obj: &mut Value, old_obj: &Value) {
    if let Some(desc) = old_obj.get("description") {
        if desc.is_string() {
            new_obj["description"] = desc.clone();
        }
    }
    let ty = old_obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if ty == "object" {
        if let (Some(new_props), Some(old_props)) = (
            new_obj.get_mut("properties").and_then(|v| v.as_object_mut()),
            old_obj.get("properties").and_then(|v| v.as_object()),
        ) {
            for (key, old_child) in old_props {
                if let Some(new_child) = new_props.get_mut(key) {
                    recursion_preserve_description(new_child, old_child);
                }
            }
        }
    } else if ty == "array" {
        if let (Some(new_items), Some(old_items)) = (new_obj.get_mut("items"), old_obj.get("items")) {
            recursion_preserve_description(new_items, old_items);
        }
    }
}

fn recursion_mock(new_obj: &mut Value, old_obj: &Value) {
    let ty = old_obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if ty == "object" {
        if let (Some(new_props), Some(old_props)) = (
            new_obj.get_mut("properties").and_then(|v| v.as_object_mut()),
            old_obj.get("properties").and_then(|v| v.as_object()),
        ) {
            for (key, old_child) in old_props {
                if let Some(new_child) = new_props.get_mut(key) {
                    recursion_mock(new_child, old_child);
                }
            }
        }
    } else if ty == "array" {
        if let (Some(new_items), Some(old_items)) = (new_obj.get_mut("items"), old_obj.get("items")) {
            recursion_mock(new_items, old_items);
        }
    } else if old_obj.get("mock").is_some()
        && new_obj.get("type").and_then(|v| v.as_str()) == Some(ty)
    {
        if let Some(mock) = old_obj.get("mock") {
            new_obj["mock"] = mock.clone();
        }
    }
}

fn catid_string(param: &YapiSaveParam) -> String {
    match &param.catid {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::YapiProjectConfig;

    #[test]
    fn preserves_old_mock_and_optional_desc() {
        let mut config = YapiProjectConfig::new();
        config.update_field_desc = false;
        let mut new_param = YapiSaveParam {
            res_body_type: "json".into(),
            res_body: Some(r#"{"type":"object","properties":{"name":{"type":"String","mock":{"mock":"@string"},"description":"new"}}}"#.into()),
            req_query: vec![QueryParam { name: "id".into(), desc: "new".into(), ..Default::default() }],
            ..Default::default()
        };
        let old_param = YapiSaveParam {
            res_body_type: "json".into(),
            res_body: Some(r#"{"type":"object","properties":{"name":{"type":"String","mock":{"mock":"custom"},"description":"old"}}}"#.into()),
            req_query: vec![QueryParam { name: "id".into(), desc: "old-id".into(), ..Default::default() }],
            ..Default::default()
        };
        merge_save_param(&mut new_param, &old_param, &config);
        let body: Value = serde_json::from_str(new_param.res_body.as_deref().unwrap()).unwrap();
        assert_eq!(body["properties"]["name"]["mock"]["mock"], "custom");
        assert_eq!(body["properties"]["name"]["description"], "old");
        assert_eq!(new_param.req_query[0].desc, "old-id");
    }
}

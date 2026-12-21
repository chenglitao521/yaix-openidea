use crate::java_parse::{simple_type, JavaFile, JavaMethod, JavaTypeDecl};
use crate::javadoc;
use crate::model::{ApiDraft, YapiSaveParam};
use crate::schema::{dubbo_value, schema_for_type};
use crate::types::{is_normal_type, SourceStore, TypeIndex};
use serde_json::{json, Map, Value};
use std::collections::HashSet;

pub fn extract_class<S: SourceStore>(
    index: &mut TypeIndex<S>,
    file: &JavaFile,
    class: &JavaTypeDecl,
    selected_method: Option<&str>,
) -> ApiDraft {
    let class_menu = javadoc::menu(class.javadoc.as_deref());
    let mut methods = Vec::new();
    for method in &class.methods {
        if method.is_private() {
            continue;
        }
        if let Some(selected) = selected_method {
            if method.name != selected {
                continue;
            }
        }
        let mut request = build_method(index, file, class, method);
        if request.menu.is_none() {
            request.menu = class_menu.clone();
        }
        methods.push(request);
    }
    ApiDraft {
        methods,
        class_name: class.name.clone(),
        class_remark: javadoc::description(class.javadoc.as_deref()).unwrap_or_default(),
    }
}

fn build_method<S: SourceStore>(
    index: &mut TypeIndex<S>,
    file: &JavaFile,
    class: &JavaTypeDecl,
    method: &JavaMethod,
) -> YapiSaveParam {
    let mut request = YapiSaveParam {
        req_body_is_json_schema: serde_json::json!(false),
        res_body_is_json_schema: serde_json::json!(true),
        req_body_type: "json".into(),
        res_body_type: "json".into(),
        status: Some("undone".into()),
        method: Some("POST".into()),
        path: Some(format!(
            "/{}.{}/1.0/{}",
            file.package, class.name, method.name
        )),
        title: javadoc::description(method.javadoc.as_deref()).or_else(|| Some(method.name.clone())),
        ..Default::default()
    };
    if let Some(menu) = javadoc::menu(method.javadoc.as_deref()) {
        request.menu = Some(menu);
    }
    if let Some(status) = javadoc::status(method.javadoc.as_deref()) {
        request.status = Some(status);
    }
    if let Some(tags) = javadoc::tags(method.javadoc.as_deref()) {
        request.tag = tags
            .split(',')
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect();
    }
    let method_text = method.signature.clone();
    request.desc = Some(format!(
        "<pre><code> {} </code></pre>",
        method_text.replace('<', "&lt;").replace('>', "&gt;")
    ));

    let mut list = Vec::new();
    for param in &method.params {
        list.push(param_json(index, file, &param.ty));
    }
    request.req_body_other = Some(serde_json::to_string_pretty(&list).unwrap_or_default());
    if simple_type(&method.return_type) != "void" {
        request.res_body = Some(schema_for_type(
            index,
            file,
            &method.return_type,
            false,
            None,
            None,
            None,
        ));
    }
    request
}

fn param_json<S: SourceStore>(
    index: &mut TypeIndex<S>,
    file: &JavaFile,
    ty: &str,
) -> Value {
    let simple = simple_type(ty);
    if is_normal_type(&simple) {
        return json!({ ty: crate::types::example_for(&simple) });
    }
    if simple.starts_with("List") || simple == "List" || simple == "Set" {
        let args = crate::schema::type_args(ty);
        let child = args.first().cloned().unwrap_or_else(|| "Object".into());
        return json!({ raw_name(ty): [dubbo_value(index, file, &child, &mut HashSet::new())] });
    }
    if simple == "Map" || simple == "HashMap" {
        return json!({ raw_name(ty): { "String": "Object" } });
    }
    if let Some(resolved) = index.resolve_type(file, ty) {
        let fqn = resolved.decl.fqn.clone();
        let mut obj = Map::new();
        obj.insert(fqn, dubbo_value(index, file, ty, &mut HashSet::new()));
        return Value::Object(obj);
    }
    json!({ ty: {} })
}

fn raw_name(ty: &str) -> String {
    ty.split('<').next().unwrap_or(ty).to_string()
}

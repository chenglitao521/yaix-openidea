use crate::config::YapiProjectConfig;
use crate::java_parse::{simple_type, JavaFile, JavaMethod, JavaParam, JavaTypeDecl};
use crate::javadoc;
use crate::model::{ApiDraft, QueryParam, YapiSaveParam, RES_BODY};
use crate::schema::{schema_for_type, type_args, unwrap_reactive};
use crate::types::{is_normal_type, SourceStore, TypeIndex};

pub fn extract_class<S: SourceStore>(
    index: &mut TypeIndex<S>,
    file: &JavaFile,
    class: &JavaTypeDecl,
    config: &YapiProjectConfig,
    selected_method: Option<&str>,
) -> ApiDraft {
    let class_menu = javadoc::menu(class.javadoc.as_deref())
        .unwrap_or_else(|| javadoc::camel_to_line(&class.name));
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
        if let Some(mut request) = build_method(index, file, class, method, config) {
            if request.menu.is_none() {
                request.menu = Some(class_menu.clone());
            }
            methods.push(request);
        }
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
    config: &YapiProjectConfig,
) -> Option<YapiSaveParam> {
    let mapping = mapping_of(class, method)?;
    let mut request = YapiSaveParam {
        req_body_is_json_schema: serde_json::json!(true),
        res_body_is_json_schema: serde_json::json!(true),
        req_body_type: "json".into(),
        res_body_type: "json".into(),
        status: Some("undone".into()),
        method: Some(mapping.http_method.clone()),
        path: Some(mapping.path.clone()),
        ..Default::default()
    };
    if let Some(operation) = method
        .annotation("ApiOperation")
        .and_then(|a| a.value().map(|v| v.to_string()))
        .filter(|v| !v.is_empty())
    {
        request.title = Some(operation);
    }
    if let Some(tags) = javadoc::tags(method.javadoc.as_deref()) {
        request.tag = tags
            .split(',')
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect();
    }
    if request.title.as_deref().unwrap_or("").is_empty() {
        request.title = javadoc::description(method.javadoc.as_deref()).or_else(|| Some(method.name.clone()));
        if let Some(menu) = javadoc::menu(method.javadoc.as_deref()) {
            request.menu = Some(menu);
        }
        if let Some(status) = javadoc::status(method.javadoc.as_deref()) {
            request.status = Some(status);
        }
        if let Some(path) = javadoc::path_override(method.javadoc.as_deref()) {
            request.path = Some(path);
        }
    }
    let method_text = method.signature.clone();
    request.desc = Some(format!(
        " <pre><code>    {}</code></pre>",
        method_text.replace('<', "&lt;").replace('>', "&gt;")
    ));

    fill_request(index, file, method, &mapping, &mut request);

    let ret = unwrap_reactive(&method.return_type);
    if simple_type(&ret) != "void" && !ret.is_empty() {
        let return_class = if config.return_class.is_empty() {
            None
        } else {
            Some(config.return_class.as_str())
        };
        if simple_type(&ret) == "PageInfo" {
            let args = type_args(&ret);
            let child = args.first().cloned().unwrap_or_else(|| "Object".into());
            request.res_body = Some(schema_for_type(
                index,
                file,
                &format!("List<{child}>"),
                false,
                None,
                None,
                Some("list"),
            ));
        } else {
            request.res_body = Some(schema_for_type(index, file, &ret, false, return_class, None, None));
        }
    } else {
        request.res_body = Some(RES_BODY.to_string());
    }
    Some(request)
}

fn fill_request<S: SourceStore>(
    index: &mut TypeIndex<S>,
    file: &JavaFile,
    method: &JavaMethod,
    mapping: &MappingInfo,
    request: &mut YapiSaveParam,
) {
    let mut query = Vec::new();
    let mut path_params = Vec::new();
    let mut headers = Vec::new();
    let mut form = Vec::new();
    for param in &method.params {
        if skip_param(&param.ty) || param.annotation("ApiIgnore").is_some() {
            continue;
        }
        if param.annotation("RequestBody").is_some() {
            request.req_body_other = Some(schema_for_type(
                index,
                file,
                &param.ty,
                true,
                None,
                collection_desc(method, param).as_deref(),
                collection_name(param).as_deref(),
            ));
            request.req_body_type = "json".into();
            continue;
        }
        if let Some(path) = param.annotation("PathVariable") {
            path_params.push(named_param(method, param, path));
            continue;
        }
        if let Some(header) = param.annotation("RequestHeader") {
            headers.push(named_param(method, param, header));
            continue;
        }
        if let Some(query_ann) = param
            .annotation("RequestParam")
            .or_else(|| param.annotation("RequestAttribute"))
        {
            let mut item = named_param(method, param, query_ann);
            if !is_normal_type(&simple_type(&param.ty)) && item.name.is_empty() {
                request.req_body_other = Some(schema_for_type(
                    index,
                    file,
                    &param.ty,
                    true,
                    None,
                    collection_desc(method, param).as_deref(),
                    collection_name(param).as_deref(),
                ));
            } else {
                if item.name.is_empty() {
                    item.name = param.name.clone();
                }
                query.push(item);
            }
            continue;
        }
        if mapping.http_method == "GET"
            || mapping.http_method == "DELETE"
            || mapping.http_method == "PUT"
        {
            if is_normal_type(&simple_type(&param.ty)) {
                query.push(plain_param(method, param));
            } else if let Some(resolved) = index.resolve_type(file, &param.ty) {
                for field in index.collect_fields(&resolved) {
                    if field.is_final() {
                        continue;
                    }
                    query.push(QueryParam {
                        name: field.name.clone(),
                        required: if field.annotation("NotNull").is_some()
                            || field.annotation("NotEmpty").is_some()
                        {
                            "1"
                        } else {
                            "0"
                        }
                        .into(),
                        example: String::new(),
                        desc: javadoc::field_desc(field.javadoc.as_deref()),
                        param_type: "text".into(),
                    });
                }
            }
        } else if mapping.http_method == "POST" {
            request.req_body_type = "form".into();
            form.extend(form_fields(index, file, method, param));
        } else if is_normal_type(&simple_type(&param.ty)) {
            query.push(plain_param(method, param));
        }
    }
    request.req_query = query;
    request.req_params = path_params;
    request.req_headers = headers;
    request.req_body_form = form;
}

fn form_fields<S: SourceStore>(
    index: &mut TypeIndex<S>,
    file: &JavaFile,
    method: &JavaMethod,
    param: &JavaParam,
) -> Vec<QueryParam> {
    if is_normal_type(&simple_type(&param.ty)) {
        return vec![plain_param(method, param)];
    }
    let mut out = Vec::new();
    if let Some(resolved) = index.resolve_type(file, &param.ty) {
        if resolved.is_enum() {
            out.push(QueryParam {
                name: param.name.clone(),
                required: "1".into(),
                example: String::new(),
                desc: resolved.decl.name.clone(),
                param_type: "text".into(),
            });
            return out;
        }
        for field in index.collect_fields(&resolved) {
            if field.is_final() {
                continue;
            }
            out.push(QueryParam {
                name: field.name.clone(),
                required: if field.annotation("NotNull").is_some() || field.annotation("NotEmpty").is_some()
                {
                    "1"
                } else {
                    "0"
                }
                .into(),
                example: String::new(),
                desc: javadoc::field_desc(field.javadoc.as_deref()),
                param_type: if simple_type(&field.ty).contains("MultipartFile") {
                    "file".into()
                } else {
                    "text".into()
                },
            });
        }
    }
    out
}

fn named_param(method: &JavaMethod, param: &JavaParam, ann: &crate::java_parse::Annotation) -> QueryParam {
    let name = ann
        .named("name")
        .or_else(|| ann.named("value"))
        .or_else(|| ann.value())
        .unwrap_or("")
        .to_string();
    let required = match ann.named("required") {
        Some("false") | Some("0") => "0",
        _ => "1",
    };
    let example = ann.named("defaultValue").unwrap_or("").to_string();
    let desc = javadoc::param_desc(method.javadoc.as_deref(), &param.name);
    QueryParam {
        name,
        required: required.into(),
        example,
        desc: if desc.is_empty() {
            format!("({})", param.ty)
        } else {
            format!("{desc}({})", param.ty)
        },
        param_type: "text".into(),
    }
}

fn plain_param(method: &JavaMethod, param: &JavaParam) -> QueryParam {
    let desc = javadoc::param_desc(method.javadoc.as_deref(), &param.name);
    QueryParam {
        name: param.name.clone(),
        required: "1".into(),
        example: String::new(),
        desc: if desc.is_empty() {
            format!("({})", param.ty)
        } else {
            format!("{desc}({})", param.ty)
        },
        param_type: "text".into(),
    }
}

fn collection_desc(method: &JavaMethod, param: &JavaParam) -> Option<String> {
    if is_collection_or_map(&param.ty) {
        let desc = javadoc::param_desc(method.javadoc.as_deref(), &param.name);
        if desc.is_empty() {
            None
        } else {
            Some(desc)
        }
    } else {
        None
    }
}

fn collection_name(param: &JavaParam) -> Option<String> {
    if is_collection_or_map(&param.ty) {
        Some(param.name.clone())
    } else {
        None
    }
}

fn is_collection_or_map(ty: &str) -> bool {
    matches!(
        simple_type(ty).as_str(),
        "List" | "Set" | "Map" | "HashMap" | "LinkedHashMap"
    )
}

struct MappingInfo {
    http_method: String,
    path: String,
}

fn mapping_of(class: &JavaTypeDecl, method: &JavaMethod) -> Option<MappingInfo> {
    let mut path = String::new();
    if let Some(ann) = class.annotation("RequestMapping") {
        if let Some(value) = mapping_path(ann) {
            javadoc::add_path(&mut path, &value);
        }
    }
    let mut http_method = "POST".to_string();
    if let Some(ann) = method.annotation("RequestMapping") {
        if let Some(method_name) = request_method_of(ann) {
            http_method = method_name;
        }
        if let Some(value) = mapping_path(ann) {
            javadoc::add_path(&mut path, &value);
        }
        return Some(MappingInfo { http_method, path });
    }
    let named = [
        ("GetMapping", "GET"),
        ("PostMapping", "POST"),
        ("PutMapping", "PUT"),
        ("DeleteMapping", "DELETE"),
        ("PatchMapping", "PATCH"),
    ];
    for (ann_name, http) in named {
        if let Some(ann) = method.annotation(ann_name) {
            http_method = http.into();
            if let Some(value) = mapping_path(ann) {
                javadoc::add_path(&mut path, &value);
            }
            if path.contains("version") {
                if let Some(version) = method
                    .annotation("ApiVersion")
                    .or_else(|| class.annotation("ApiVersion"))
                    .and_then(|a| a.value())
                {
                    path = path.replace("{version}", &format!("v{version}")).replace("{ version }", &format!("v{version}"));
                }
            }
            return Some(MappingInfo { http_method, path });
        }
    }
    None
}

fn mapping_path(ann: &crate::java_parse::Annotation) -> Option<String> {
    ann.named("value")
        .or_else(|| ann.named("path"))
        .or_else(|| ann.value())
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn request_method_of(ann: &crate::java_parse::Annotation) -> Option<String> {
    let method = ann.named("method")?;
    let upper = method.to_uppercase();
    for name in ["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"] {
        if upper.contains(name) {
            return Some(name.to_string());
        }
    }
    None
}

fn skip_param(ty: &str) -> bool {
    matches!(
        simple_type(ty).as_str(),
        "HttpServletRequest" | "HttpServletResponse"
    ) || ty.ends_with("HttpServletRequest")
        || ty.ends_with("HttpServletResponse")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::java_parse::parse_java;
    use crate::types::{MemoryStore, TypeIndex};
    use std::collections::HashMap;

    #[test]
    fn joins_class_and_method_paths() {
        let src = r#"
package demo;
@RestController
@RequestMapping("/api/station")
public class TestController {
    /**
     * 导出
     * @menu 站点/配置
     */
    @GetMapping("/export")
    public String export(@RequestParam("key") String key) {
        return "ok";
    }
}
"#;
        let file = parse_java("/project/TestController.java", src);
        let mut store = MemoryStore { files: HashMap::new() };
        store.files.insert("/project/TestController.java".into(), src.into());
        let mut index = TypeIndex::new(store);
        let config = YapiProjectConfig::new();
        let draft = extract_class(&mut index, &file, &file.types[0], &config, None);
        assert_eq!(draft.methods.len(), 1);
        assert_eq!(draft.methods[0].path.as_deref(), Some("/api/station/export"));
        assert_eq!(draft.methods[0].method.as_deref(), Some("GET"));
        assert_eq!(draft.methods[0].req_query[0].name, "key");
        assert_eq!(draft.methods[0].menu.as_deref(), Some("站点/配置"));
    }

    #[test]
    fn extracts_sample_station_controller() {
        let src = r#"
package com.streamax.bus.station.adapter.web.standard.test;

import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;

import javax.servlet.http.HttpServletResponse;

@RestController
@RequestMapping("/api/station")
public class TestController {
    @GetMapping (value = "/exportExcelLanguage")
    public void exportExcelLanguage(String key,HttpServletResponse response) throws Exception {
    }

    public void languageListExportExcel(String key){
    }
}
"#;
        let file = parse_java("TestController.java", src);
        let mut store = MemoryStore { files: HashMap::new() };
        store.files.insert("TestController.java".into(), src.into());
        let mut index = TypeIndex::new(store);
        let config = YapiProjectConfig::new();
        let draft = extract_class(&mut index, &file, &file.types[0], &config, None);
        assert_eq!(draft.methods.len(), 1);
        assert_eq!(
            draft.methods[0].path.as_deref(),
            Some("/api/station/exportExcelLanguage")
        );
        assert_eq!(draft.methods[0].method.as_deref(), Some("GET"));
        assert_eq!(draft.methods[0].req_query.len(), 1);
        assert_eq!(draft.methods[0].req_query[0].name, "key");
        assert_eq!(draft.methods[0].req_body_type, "json");
    }
}

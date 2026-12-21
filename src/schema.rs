use crate::java_parse::{raw_type, simple_type, split_type_args, JavaField, JavaTypeDecl};
use crate::javadoc;
use crate::types::{example_for, is_normal_type, mock_for, ResolvedType, SourceStore, TypeIndex};
use serde_json::{json, Map, Value};
use std::collections::HashSet;

pub fn schema_for_type<S: SourceStore>(
    index: &mut TypeIndex<S>,
    from_file: &crate::java_parse::JavaFile,
    ty: &str,
    req_param: bool,
    return_class: Option<&str>,
    root_desc: Option<&str>,
    root_name: Option<&str>,
) -> String {
    let ty = unwrap_reactive(ty);
    if let Some(wrapper) = return_class.filter(|v| !v.is_empty()) {
        let wrapper_simple = simple_type(wrapper);
        if simple_type(&ty) != wrapper_simple {
            if let Some(resolved) = index.resolve_type(from_file, wrapper) {
                return wrap_return(index, from_file, &ty, &resolved, req_param);
            }
        } else if let Some(resolved) = index.resolve_type(from_file, wrapper) {
            let args = type_args(&ty);
            let actual = args.first().cloned().unwrap_or_else(|| "Object".into());
            return wrap_return(index, from_file, &actual, &resolved, req_param);
        }
    }
    let value = pojo_json(index, from_file, &ty, req_param, root_desc, &mut HashSet::new());
    if let Some(name) = root_name {
        if is_collection_or_map(&ty) {
            return serde_json::to_string_pretty(&json!({
                "type": "object",
                "properties": { name: value },
                "required": [name]
            }))
            .unwrap_or_default();
        }
    }
    serde_json::to_string_pretty(&value).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::java_parse::parse_java;
    use crate::types::{MemoryStore, TypeIndex};
    use std::collections::HashMap;

    #[test]
    fn builds_dto_schema_with_required_field() {
        let dto = r#"
package demo;
public class User {
    /** 用户名 */
    @NotNull
    private String name;
    private int age;
}
"#;
        let mut files = HashMap::new();
        files.insert("/project/User.java".into(), dto.into());
        let file = parse_java("/project/User.java", dto);
        let mut index = TypeIndex::new(MemoryStore { files });
        let schema = schema_for_type(&mut index, &file, "User", true, None, None, None);
        assert!(schema.contains("\"name\""));
        assert!(schema.contains("用户名") || schema.contains("name"));
        let value: serde_json::Value = serde_json::from_str(&schema).unwrap();
        let required = value["required"].as_array().unwrap();
        assert!(required.iter().any(|v| v == "name"));
    }

    #[test]
    fn unwraps_mono_and_web_result() {
        let wrapper = r#"
package demo;
public class WebResult<T> {
    private int code;
    private T data;
}
"#;
        let mut files = HashMap::new();
        files.insert("/project/WebResult.java".into(), wrapper.into());
        let file = parse_java("/project/Demo.java", "package demo; public class Demo {}");
        let mut index = TypeIndex::new(MemoryStore { files });
        let schema = schema_for_type(
            &mut index,
            &file,
            "Mono<WebResult<String>>",
            false,
            Some("demo.WebResult"),
            None,
            None,
        );
        assert!(schema.contains("code") || schema.contains("data"), "{schema}");
    }
}

fn wrap_return<S: SourceStore>(
    index: &mut TypeIndex<S>,
    from_file: &crate::java_parse::JavaFile,
    actual: &str,
    wrapper: &ResolvedType,
    req_param: bool,
) -> String {
    let mut required = Vec::new();
    let mut props = fields_schema(index, wrapper, req_param, None, &mut HashSet::new(), &mut required);
    for field in index.collect_fields(wrapper) {
        if is_generic_name(&simple_type(&field.ty)) {
            if let Some(obj) = props.as_object_mut() {
                obj.insert(
                    field.name.clone(),
                    pojo_json(index, from_file, actual, req_param, None, &mut HashSet::new()),
                );
            }
        }
    }
    serde_json::to_string_pretty(&json!({
        "type": "object",
        "title": wrapper.decl.name,
        "required": required,
        "description": wrapper.decl.fqn,
        "properties": props
    }))
    .unwrap_or_default()
}

pub fn pojo_json<S: SourceStore>(
    index: &mut TypeIndex<S>,
    from_file: &crate::java_parse::JavaFile,
    ty: &str,
    req_param: bool,
    desc: Option<&str>,
    visiting: &mut HashSet<String>,
) -> Value {
    let ty = unwrap_reactive(ty);
    let simple = simple_type(&ty);
    if is_normal_type(&simple) || is_normal_type(&ty) {
        return json!({
            "type": simple,
            "mock": { "mock": mock_for(&simple) }
        });
    }
    if ty.ends_with("[]") {
        let inner = ty.trim_end_matches("[]");
        return json!({
            "type": "array",
            "title": ty,
            "description": desc.unwrap_or(&ty),
            "items": pojo_json(index, from_file, inner, req_param, None, visiting)
        });
    }
    if is_list_like(&simple) {
        let args = type_args(&ty);
        let child = args.first().cloned().unwrap_or_else(|| "Object".into());
        return json!({
            "type": "array",
            "title": ty,
            "description": desc.unwrap_or(&ty),
            "items": pojo_json(index, from_file, &child, req_param, None, visiting)
        });
    }
    if is_map_like(&simple) {
        let args = type_args(&ty);
        if args.len() > 1 {
            return json!({
                "type": "object",
                "description": desc.unwrap_or("(该参数为map)"),
                "properties": {
                    "mapKey": { "type": "object", "description": args[0] },
                    "mapValue": pojo_json(index, from_file, &args[1], req_param, None, visiting)
                }
            });
        }
        return json!({ "type": "object", "description": "请完善Map<?,?>" });
    }
    if let Some(resolved) = index.resolve_type(from_file, &ty) {
        if resolved.is_enum() {
            return json!({
                "type": "string",
                "description": enum_remark(&resolved.decl, desc.unwrap_or(""))
            });
        }
        if !visiting.insert(resolved.decl.fqn.clone()) {
            return json!({ "type": resolved.decl.name });
        }
        let mut required = Vec::new();
        let props = fields_schema(index, &resolved, req_param, Some(&ty), visiting, &mut required);
        visiting.remove(&resolved.decl.fqn);
        return json!({
            "type": "object",
            "title": simple,
            "required": required,
            "description": desc.unwrap_or(&format!("{} : {}", ty, resolved.decl.name)),
            "properties": props
        });
    }
    json!({
        "type": "object",
        "title": simple,
        "description": desc.unwrap_or(&ty),
        "properties": {}
    })
}

fn fields_schema<S: SourceStore>(
    index: &mut TypeIndex<S>,
    resolved: &ResolvedType,
    req_param: bool,
    generic_owner: Option<&str>,
    visiting: &mut HashSet<String>,
    required: &mut Vec<String>,
) -> Value {
    let mut props = Map::new();
    let generic_args = generic_owner.map(type_args).unwrap_or_default();
    for field in index.collect_fields(resolved) {
        if field.is_final() || field.annotation("Deprecated").is_some() {
            continue;
        }
        if req_param {
            if is_required_field(&field) {
                required.push(field.name.clone());
            }
        } else {
            required.push(field.name.clone());
        }
        props.insert(
            field.name.clone(),
            field_schema(index, resolved, &field, req_param, &generic_args, visiting),
        );
    }
    Value::Object(props)
}

fn field_schema<S: SourceStore>(
    index: &mut TypeIndex<S>,
    owner: &ResolvedType,
    field: &JavaField,
    req_param: bool,
    generic_args: &[String],
    visiting: &mut HashSet<String>,
) -> Value {
    let mut remark = field
        .annotation("ApiModelProperty")
        .and_then(|a| a.value().map(|v| v.to_string()))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| javadoc::field_desc(field.javadoc.as_deref()));
    remark = append_size_remark(field, &remark);

    let mut ty = field.ty.clone();
    if is_generic_name(&simple_type(&ty)) {
        if let Some(idx) = owner.decl.type_params.iter().position(|p| p == &simple_type(&ty)) {
            if let Some(actual) = generic_args.get(idx) {
                ty = actual.clone();
            }
        } else if let Some(actual) = generic_args.first() {
            ty = actual.clone();
        }
    }

    let simple = simple_type(&ty);
    if is_normal_type(&simple) {
        let mut obj = json!({
            "type": simple,
            "mock": { "mock": mock_for(&simple) }
        });
        if !remark.is_empty() {
            obj["description"] = json!(remark);
        }
        return obj;
    }
    if let Some(resolved) = index.resolve_type(&owner.file, &ty) {
        if resolved.is_enum() {
            return json!({
                "type": "string",
                "description": enum_remark(&resolved.decl, &remark)
            });
        }
    }
    let mut value = pojo_json(index, &owner.file, &ty, req_param, Some(&remark), visiting);
    if !remark.is_empty() {
        if let Some(obj) = value.as_object_mut() {
            obj.insert("description".into(), json!(remark));
        }
    }
    value
}

fn is_required_field(field: &JavaField) -> bool {
    ["NotNull", "NotEmpty", "NotBlank"]
        .iter()
        .any(|name| field.annotation(name).is_some())
}

fn append_size_remark(field: &JavaField, remark: &str) -> String {
    let mut parts = Vec::new();
    if let Some(size) = field.annotation("Size").or_else(|| field.annotation("Length")) {
        let min = size.named("min").unwrap_or("0");
        let max = size.named("max").unwrap_or("不限");
        parts.push(format!("最小长度{min}，最大长度{max}"));
    }
    if let Some(min) = field.annotation("Min").and_then(|a| a.value()) {
        parts.push(format!("最小值{min}"));
    }
    if let Some(max) = field.annotation("Max").and_then(|a| a.value()) {
        parts.push(format!("最大值{max}"));
    }
    if parts.is_empty() {
        remark.to_string()
    } else if remark.is_empty() {
        parts.join("；")
    } else {
        format!("{remark} {}", parts.join("；"))
    }
}

fn enum_remark(decl: &JavaTypeDecl, remark: &str) -> String {
    let mut text = remark.to_string();
    if !decl.enum_constants.is_empty() {
        if !text.is_empty() {
            text.push(',');
        }
        text.push_str(&decl.name);
        text.push('[');
        for (i, c) in decl.enum_constants.iter().enumerate() {
            if i > 0 {
                text.push(',');
            }
            text.push_str(&c.name);
            if let Some(v) = &c.value {
                text.push(':');
                text.push_str(v);
            }
        }
        text.push(']');
    }
    text
}

pub fn unwrap_reactive(ty: &str) -> String {
    let raw = raw_type(ty);
    let simple = simple_type(&raw);
    if simple == "Mono" || simple == "Flux" || raw.ends_with(".Mono") || raw.ends_with(".Flux") {
        let args = type_args(ty);
        if let Some(inner) = args.first() {
            return unwrap_reactive(inner);
        }
    }
    ty.to_string()
}

pub fn type_args(ty: &str) -> Vec<String> {
    if let Some(start) = ty.find('<') {
        split_type_args(&ty[start..])
    } else {
        Vec::new()
    }
}

fn is_list_like(simple: &str) -> bool {
    matches!(simple, "List" | "Set" | "HashSet" | "ArrayList" | "Collection" | "LinkedList")
}

fn is_map_like(simple: &str) -> bool {
    matches!(simple, "Map" | "HashMap" | "LinkedHashMap")
}

fn is_collection_or_map(ty: &str) -> bool {
    let simple = simple_type(ty);
    is_list_like(&simple) || is_map_like(&simple)
}

fn is_generic_name(name: &str) -> bool {
    matches!(name, "T" | "E" | "A" | "B" | "K" | "V")
}

pub fn dubbo_value<S: SourceStore>(
    index: &mut TypeIndex<S>,
    from_file: &crate::java_parse::JavaFile,
    ty: &str,
    visiting: &mut HashSet<String>,
) -> Value {
    let simple = simple_type(ty);
    if is_normal_type(&simple) {
        return json!(example_for(&simple));
    }
    if is_list_like(&simple) {
        let args = type_args(ty);
        let child = args.first().cloned().unwrap_or_else(|| "Object".into());
        return json!([dubbo_value(index, from_file, &child, visiting)]);
    }
    if is_map_like(&simple) {
        return json!({"String": "Object"});
    }
    if let Some(resolved) = index.resolve_type(from_file, ty) {
        if resolved.is_enum() {
            return json!(resolved.decl.name);
        }
        if !visiting.insert(resolved.decl.fqn.clone()) {
            return json!(resolved.decl.name);
        }
        let mut obj = Map::new();
        for field in index.collect_fields(&resolved) {
            if field.is_final() {
                continue;
            }
            obj.insert(
                field.name.clone(),
                dubbo_value(index, &resolved.file, &field.ty, visiting),
            );
        }
        visiting.remove(&resolved.decl.fqn);
        return Value::Object(obj);
    }
    json!({})
}

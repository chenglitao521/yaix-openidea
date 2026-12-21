use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct QueryParam {
    pub name: String,
    #[serde(default = "default_one")]
    pub required: String,
    #[serde(default)]
    pub example: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default, rename = "type")]
    pub param_type: String,
}

fn default_one() -> String {
    "1".into()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct YapiSaveParam {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catid: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default)]
    pub tag: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub req_query: Vec<QueryParam>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub req_params: Vec<QueryParam>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub req_headers: Vec<QueryParam>,
    #[serde(default = "default_is_json_schema", rename = "req_body_is_json_schema")]
    pub req_body_is_json_schema: Value,
    #[serde(default = "default_json", rename = "req_body_type")]
    pub req_body_type: String,
    #[serde(default = "default_is_json_schema", rename = "res_body_is_json_schema")]
    pub res_body_is_json_schema: Value,
    #[serde(default = "default_json", rename = "res_body_type")]
    pub res_body_type: String,
    #[serde(skip_serializing_if = "Option::is_none", rename = "req_body_other")]
    pub req_body_other: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub req_body_form: Vec<QueryParam>,
    #[serde(skip_serializing_if = "Option::is_none", rename = "res_body")]
    pub res_body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub markdown: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", alias = "_id")]
    pub id: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub menu: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "project_id")]
    pub project_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

fn default_is_json_schema() -> Value {
    json_bool(true)
}

fn json_bool(v: bool) -> Value {
    Value::Bool(v)
}

fn default_json() -> String {
    "json".into()
}

#[derive(Clone, Debug, Default)]
pub struct ApiDraft {
    pub methods: Vec<YapiSaveParam>,
    pub class_name: String,
    pub class_remark: String,
}

pub const RES_BODY: &str = r#"{
    "type": "object",
    "title": "empty object",
    "properties": {
    }
}"#;

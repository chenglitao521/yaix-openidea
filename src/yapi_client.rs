use crate::model::YapiSaveParam;
use crate::settings::{load_cookies, save_cookies};
use openidea_plugin::host;
use openidea_plugin::{HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Deserialize)]
pub struct YapiCat {
    #[serde(rename = "_id")]
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct InterfaceVo {
    #[serde(rename = "_id")]
    pub id: i64,
    pub title: String,
    pub path: String,
    pub method: String,
    pub status: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct ListByCat {
    #[serde(default)]
    list: Vec<InterfaceVo>,
}

#[derive(Clone, Debug, Deserialize)]
struct Envelope {
    errcode: Option<i64>,
    errmsg: Option<String>,
    data: Option<Value>,
}

pub struct YapiClient {
    url: String,
    account: String,
    password: String,
    cookies: String,
    cookies_ttl: i64,
}

impl YapiClient {
    pub fn new(url: String, account: String, password: String) -> Self {
        let (cookies, cookies_ttl) = load_cookies();
        Self {
            url,
            account,
            password,
            cookies,
            cookies_ttl,
        }
    }

    pub fn persist_auth(&self) {
        save_cookies(&self.cookies, self.cookies_ttl);
    }

    pub fn calculate_cat_url(&self, project_id: i64, cat_id: &str) -> String {
        format!("{}/project/{}/interface/api/cat_{}", self.url, project_id, cat_id)
    }

    pub fn get_categories(&mut self, project_id: i64) -> Result<Vec<YapiCat>, String> {
        let data = self.get(&format!("/api/interface/getCatMenu?project_id={project_id}"))?;
        serde_json::from_value(data).map_err(|e| e.to_string())
    }

    pub fn add_category(&mut self, project_id: i64, name: &str, parent_id: i64) -> Result<YapiCat, String> {
        let body = json!({
            "name": name,
            "project_id": project_id,
            "desc": "工具上传临时文件夹",
            "parent_id": parent_id
        });
        let data = self.post("/api/interface/add_cat", &body)?;
        serde_json::from_value(data).map_err(|e| e.to_string())
    }

    pub fn list_interface_by_cat(&mut self, cat_id: &str) -> Result<Vec<InterfaceVo>, String> {
        let data = self.get(&format!(
            "/api/interface/list_cat?catid={}&page=1&limit=1000",
            urlencoding(cat_id)
        ))?;
        let parsed: ListByCat = serde_json::from_value(data).unwrap_or_default();
        Ok(parsed.list)
    }

    pub fn get_interface(&mut self, id: i64) -> Result<YapiSaveParam, String> {
        let data = self.get(&format!("/api/interface/get?id={id}"))?;
        serde_json::from_value(data).map_err(|e| e.to_string())
    }

    pub fn find_interface_by_path(
        &mut self,
        cat_id: &str,
        path: &str,
        method: &str,
    ) -> Result<Option<YapiSaveParam>, String> {
        for item in self.list_interface_by_cat(cat_id)? {
            if item.path == path && item.method == method {
                return Ok(Some(self.get_interface(item.id)?));
            }
        }
        Ok(None)
    }

    pub fn save_interface(&mut self, request: &YapiSaveParam) -> Result<(), String> {
        let body = serde_json::to_value(request).map_err(|e| e.to_string())?;
        self.post("/api/interface/save", &body)?;
        Ok(())
    }

    fn get(&mut self, path: &str) -> Result<Value, String> {
        self.request("GET", path, None, false)
    }

    fn post(&mut self, path: &str, body: &Value) -> Result<Value, String> {
        self.request("POST", path, Some(body), false)
    }

    fn request(
        &mut self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        retried: bool,
    ) -> Result<Value, String> {
        self.fresh_auth(false)?;
        let response = self.send(method, path, body, Some(&self.cookies))?;
        match parse_envelope(&response) {
            Ok(data) => Ok(data),
            Err(err) if err.code == Some(40011) && !retried => {
                self.fresh_auth(true)?;
                let response = self.send(method, path, body, Some(&self.cookies))?;
                parse_envelope(&response).map_err(|e| e.message)
            }
            Err(err) => Err(err.message),
        }
    }

    fn fresh_auth(&mut self, force: bool) -> Result<(), String> {
        if !force && self.cookies_ttl > now_ms() && !self.cookies.is_empty() {
            return Ok(());
        }
        let body = json!({
            "email": self.account,
            "password": self.password
        });
        let response = self.send("POST", "/api/user/login_by_ldap", Some(&body), None)?;
        parse_envelope(&response).map_err(|e| format!("login failed: {}", e.message))?;
        self.store_cookie(&response);
        if self.cookies.is_empty() {
            return Err("login failed: missing cookie".into());
        }
        self.persist_auth();
        Ok(())
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        cookie: Option<&str>,
    ) -> Result<HttpResponse, String> {
        let url = format!("{}{}", self.url, path);
        let mut req = if method == "GET" {
            HttpRequest::get(&url)
        } else {
            let bytes = body
                .map(|v| serde_json::to_vec(v).unwrap_or_default())
                .unwrap_or_default();
            HttpRequest::post(&url, bytes).header("Content-type", "application/json;charset=utf-8")
        };
        req.timeout_ms = Some(15000);
        if let Some(cookie) = cookie {
            if !cookie.is_empty() {
                req = req.header("Cookie", cookie);
            }
        }
        host::fetch(&req).map_err(|e| format!("{e:?}"))
    }

    fn store_cookie(&mut self, response: &HttpResponse) {
        let mut cookies = String::new();
        for (name, value) in &response.headers {
            if !name.eq_ignore_ascii_case("set-cookie") {
                continue;
            }
            if let Some((cookie_name, cookie_value, max_age)) = parse_set_cookie(value) {
                cookies.push_str(&cookie_name);
                cookies.push('=');
                cookies.push_str(&cookie_value);
                cookies.push(';');
                if cookie_name == "_yapi_token" {
                    let age = max_age.unwrap_or(86400).saturating_sub(20);
                    self.cookies_ttl = now_ms() + age * 1000;
                }
            }
        }
        if !cookies.is_empty() {
            self.cookies = cookies;
        }
    }
}

struct YapiErr {
    code: Option<i64>,
    message: String,
}

fn parse_envelope(response: &HttpResponse) -> Result<Value, YapiErr> {
    if response.status >= 400 {
        return Err(YapiErr {
            code: None,
            message: format!("http {}", response.status),
        });
    }
    let parsed: Envelope = serde_json::from_str(&response.text()).map_err(|e| YapiErr {
        code: None,
        message: e.to_string(),
    })?;
    if parsed.errcode.unwrap_or(-1) != 0 {
        return Err(YapiErr {
            code: parsed.errcode,
            message: parsed.errmsg.unwrap_or_else(|| "yapi error".into()),
        });
    }
    Ok(parsed.data.unwrap_or(Value::Null))
}

fn parse_set_cookie(header: &str) -> Option<(String, String, Option<i64>)> {
    let mut parts = header.split(';');
    let first = parts.next()?.trim();
    let (name, value) = first.split_once('=')?;
    let mut max_age = None;
    for part in parts {
        let part = part.trim();
        if let Some(age) = part.strip_prefix("Max-Age=").or_else(|| part.strip_prefix("max-age=")) {
            max_age = age.parse().ok();
        }
    }
    Some((name.trim().to_string(), value.trim().to_string(), max_age))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn urlencoding(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cookie_header() {
        let (name, value, age) = parse_set_cookie("_yapi_token=abc; Max-Age=100; Path=/").unwrap();
        assert_eq!(name, "_yapi_token");
        assert_eq!(value, "abc");
        assert_eq!(age, Some(100));
    }
}

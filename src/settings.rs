use openidea_plugin::host;

#[derive(Clone, Debug, Default)]
pub struct YapiSettings {
    pub yapi_url: String,
    pub account: String,
    pub password: String,
}

impl YapiSettings {
    pub fn load() -> Self {
        Self {
            yapi_url: trim_slash(&setting("yapiUrl")),
            account: setting("account"),
            password: setting("password"),
        }
    }

    pub fn is_validate(&self) -> bool {
        !self.yapi_url.is_empty() && !self.account.is_empty() && !self.password.is_empty()
    }
}

fn setting(key: &str) -> String {
    host::setting_string(key).unwrap_or_default().trim().to_string()
}

fn trim_slash(url: &str) -> String {
    url.trim().trim_end_matches('/').to_string()
}

pub const COOKIE_KEY: &str = "yapi.cookies";
pub const COOKIE_TTL_KEY: &str = "yapi.cookiesTtl";

pub fn load_cookies() -> (String, i64) {
    let cookies = host::storage::get(COOKIE_KEY).ok().flatten().unwrap_or_default();
    let ttl = host::storage::get(COOKIE_TTL_KEY)
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    (cookies, ttl)
}

pub fn save_cookies(cookies: &str, ttl: i64) {
    let _ = host::storage::set(COOKIE_KEY, cookies);
    let _ = host::storage::set(COOKIE_TTL_KEY, &ttl.to_string());
}

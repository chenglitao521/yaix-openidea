/// yapi.xml lookup and parsing, matching the IntelliJ plugin behavior.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct YapiProjectConfig {
    pub yapi_url: String,
    pub project_id: String,
    pub project_token: String,
    pub project_type: String,
    pub return_class: String,
    pub attach_upload: String,
    pub update_api_desc: bool,
    pub update_field_desc: bool,
    pub sync_by_document: bool,
}

impl YapiProjectConfig {
    pub fn new() -> Self {
        Self {
            update_api_desc: true,
            update_field_desc: true,
            sync_by_document: false,
            ..Self::default()
        }
    }

    pub fn is_validate(&self) -> bool {
        !self.project_id.is_empty()
            && !self.project_type.is_empty()
            && self.project_id.chars().all(|c| c.is_ascii_digit())
    }

    pub fn is_dubbo(&self) -> bool {
        self.project_type == "dubbo"
    }

    pub fn is_api(&self) -> bool {
        self.project_type == "api"
    }
}

pub fn find_config_candidates(file_path: &str, project_root: &str) -> Vec<String> {
    let file = normalize(file_path);
    let root = normalize(project_root);
    let mut dirs = Vec::new();
    let mut current = parent_dir(&file);
    while let Some(dir) = current {
        dirs.push(dir.clone());
        if dir.eq_ignore_ascii_case(&root) {
            break;
        }
        current = parent_dir(&dir);
        if dirs.len() > 64 {
            break;
        }
    }
    if !dirs.iter().any(|d| d.eq_ignore_ascii_case(&root)) {
        dirs.push(root.clone());
    }

    let mut candidates = Vec::new();
    for dir in &dirs {
        push_unique(&mut candidates, join(dir, "src/main/resources/yapi.xml"));
        push_unique(&mut candidates, join(dir, "yapi.xml"));
    }
    candidates
}

pub fn module_name_for_file(file_path: &str, config_path: &str) -> Option<String> {
    let config = normalize(config_path);
    let module_root = if config.ends_with("/src/main/resources/yapi.xml") {
        config.trim_end_matches("/src/main/resources/yapi.xml").to_string()
    } else if config.ends_with("/yapi.xml") {
        config.trim_end_matches("/yapi.xml").to_string()
    } else {
        parent_dir(&config)?
    };
    let name = module_root.rsplit('/').next()?.to_string();
    if name.is_empty() {
        None
    } else {
        let _ = file_path;
        Some(name)
    }
}

pub fn read_from_xml(xml: &str, module_name: Option<&str>) -> Result<YapiProjectConfig, String> {
    let stripped = strip_comments(xml);
    let root = first_tag_name(&stripped).ok_or_else(|| "empty yapi.xml".to_string())?;
    if root == "project" {
        return Ok(read_old_options(&stripped));
    }
    let mut config = read_direct_fields(&stripped);
    if let Some(module) = module_name {
        if let Some(module_xml) = find_named_project(&stripped, module) {
            let module_config = read_direct_fields(&module_xml);
            merge_into(&mut config, &module_config);
        }
    }
    Ok(config)
}

fn read_old_options(xml: &str) -> YapiProjectConfig {
    let mut config = YapiProjectConfig::new();
    for (name, value) in option_pairs(xml) {
        apply_field(&mut config, &name, &value);
    }
    config
}

fn read_direct_fields(xml: &str) -> YapiProjectConfig {
    let mut config = YapiProjectConfig::new();
    let inner = inner_of_root(xml);
    for tag in [
        "yapiUrl",
        "projectToken",
        "projectId",
        "projectType",
        "returnClass",
        "attachUpload",
        "updateApiDesc",
        "updateFieldDesc",
        "syncByDocument",
    ] {
        if let Some(value) = first_direct_child_text(&inner, tag) {
            apply_field(&mut config, tag, &value);
        }
    }
    config
}

fn apply_field(config: &mut YapiProjectConfig, name: &str, value: &str) {
    let value = value.trim();
    match name {
        "yapiUrl" => config.yapi_url = value.to_string(),
        "projectToken" => config.project_token = value.to_string(),
        "projectId" => config.project_id = value.to_string(),
        "projectType" => config.project_type = value.to_string(),
        "returnClass" => config.return_class = value.to_string(),
        "attachUpload" => config.attach_upload = value.to_string(),
        "updateApiDesc" => config.update_api_desc = !value.eq_ignore_ascii_case("false"),
        "updateFieldDesc" => config.update_field_desc = !value.eq_ignore_ascii_case("false"),
        "syncByDocument" => config.sync_by_document = value.eq_ignore_ascii_case("true"),
        _ => {}
    }
}

fn merge_into(base: &mut YapiProjectConfig, extra: &YapiProjectConfig) {
    if !extra.yapi_url.is_empty() {
        base.yapi_url = extra.yapi_url.clone();
    }
    if !extra.project_token.is_empty() {
        base.project_token = extra.project_token.clone();
    }
    if !extra.project_id.is_empty() {
        base.project_id = extra.project_id.clone();
    }
    if !extra.project_type.is_empty() {
        base.project_type = extra.project_type.clone();
    }
    if !extra.return_class.is_empty() {
        base.return_class = extra.return_class.clone();
    }
    if !extra.attach_upload.is_empty() {
        base.attach_upload = extra.attach_upload.clone();
    }
    base.update_api_desc = extra.update_api_desc;
    base.update_field_desc = extra.update_field_desc;
    base.sync_by_document = extra.sync_by_document;
}

fn find_named_project(xml: &str, module_name: &str) -> Option<String> {
    let inner = inner_of_root(xml);
    let mut rest = inner.as_str();
        while let Some(start) = find_project_tag(rest) {
        rest = &rest[start..];
        let tag_end = rest.find('>')?;
        let tag = &rest[..=tag_end];
        let name = attr_value(tag, "name").unwrap_or_default();
        if rest[tag_end..].starts_with("/>") || tag.ends_with("/>") {
            rest = &rest[tag_end + 1..];
            continue;
        }
        let close = find_matching_close(rest, "project")?;
        if name.eq_ignore_ascii_case(module_name) {
            return Some(rest[..close].to_string());
        }
        rest = &rest[close..];
    }
    None
}

fn first_direct_child_text(inner: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut rest = inner;
    while let Some(pos) = rest.find(&open) {
        let before = &inner[..inner.len() - rest.len() + pos];
        if nesting_depth(before) == 0 {
            let after = &rest[pos + open.len()..];
            let gt = after.find('>')?;
            if after[..gt].trim_end().ends_with('/') {
                return Some(String::new());
            }
            let body = &after[gt + 1..];
            let end = body.find(&close)?;
            return Some(decode_xml(body[..end].trim()));
        }
        rest = &rest[pos + open.len()..];
    }
    None
}

fn nesting_depth(text: &str) -> i32 {
    let mut depth = 0;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if text[i..].starts_with("</") {
                depth -= 1;
            } else if !text[i..].starts_with("<!") && !text[i..].starts_with("<?") {
                let end = text[i..].find('>').unwrap_or(0);
                if end > 0 && !text[i..i + end].ends_with('/') {
                    depth += 1;
                }
            }
        }
        i += 1;
    }
    depth
}

fn option_pairs(xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find("<option") {
        rest = &rest[pos..];
        let end = match rest.find('>') {
            Some(v) => v,
            None => break,
        };
        let tag = &rest[..=end];
        if let Some(name) = attr_value(tag, "name") {
            if tag.trim_end().ends_with("/>") {
                out.push((name, String::new()));
                rest = &rest[end + 1..];
                continue;
            }
            let after = &rest[end + 1..];
            if let Some(close) = after.find("</option>") {
                out.push((name, decode_xml(after[..close].trim())));
                rest = &after[close + 9..];
                continue;
            }
        }
        rest = &rest[end + 1..];
    }
    out
}

fn find_project_tag(text: &str) -> Option<usize> {
    let mut rest = text;
    let mut offset = 0;
    while let Some(pos) = rest.find("<project") {
        let abs = offset + pos;
        let after = text[abs + 8..].chars().next();
        if matches!(after, Some('>') | Some('/') | Some(' ') | Some('\n') | Some('\r') | Some('\t')) {
            return Some(abs);
        }
        offset = abs + 8;
        rest = &text[offset..];
    }
    None
}

fn first_tag_name(xml: &str) -> Option<String> {
    let start = xml.find('<')?;
    let rest = &xml[start + 1..];
    if rest.starts_with('?') || rest.starts_with('!') {
        return first_tag_name(&xml[start + 1..]);
    }
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn inner_of_root(xml: &str) -> String {
    let start = match xml.find('>') {
        Some(v) => v + 1,
        None => return String::new(),
    };
    let end = xml.rfind("</").unwrap_or(xml.len());
    xml[start..end].to_string()
}

fn find_matching_close(xml: &str, tag: &str) -> Option<usize> {
    let close = format!("</{tag}>");
    let mut depth = 0;
    let mut i = 0;
    while i < xml.len() {
        if is_tag_at(xml, i, tag, false) {
            depth += 1;
            i += 1;
            continue;
        }
        if xml[i..].starts_with(&close) {
            depth -= 1;
            if depth == 0 {
                return Some(i + close.len());
            }
            i += close.len();
            continue;
        }
        i += 1;
    }
    None
}

fn is_tag_at(xml: &str, i: usize, tag: &str, closing: bool) -> bool {
    let prefix = if closing {
        format!("</{tag}")
    } else {
        format!("<{tag}")
    };
    if !xml[i..].starts_with(&prefix) {
        return false;
    }
    match xml[i + prefix.len()..].chars().next() {
        None => true,
        Some(ch) => matches!(ch, '>' | '/' | ' ' | '\n' | '\r' | '\t'),
    }
}

fn attr_value(tag: &str, name: &str) -> Option<String> {
    let key = format!("{name}=");
    let pos = tag.find(&key)?;
    let rest = tag[pos + key.len()..].trim_start();
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let rest = &rest[1..];
    let end = rest.find(quote)?;
    Some(decode_xml(&rest[..end]))
}

fn strip_comments(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        if let Some(end) = rest[start + 4..].find("-->") {
            rest = &rest[start + 4 + end + 3..];
        } else {
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

fn decode_xml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn normalize(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_string()
}

fn parent_dir(path: &str) -> Option<String> {
    let path = normalize(path);
    let idx = path.rfind('/')?;
    if idx == 0 {
        Some("/".to_string())
    } else {
        Some(path[..idx].to_string())
    }
}

fn join(dir: &str, rel: &str) -> String {
    format!("{}/{}", dir.trim_end_matches('/'), rel.trim_start_matches('/'))
}

fn push_unique(items: &mut Vec<String>, value: String) {
    if !items.iter().any(|v| v.eq_ignore_ascii_case(&value)) {
        items.push(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_old_project_options() {
        let xml = r#"
        <project version="4">
            <component name="yapi">
                <option name="projectToken">abc</option>
                <option name="projectId">1962</option>
                <option name="yapiUrl">http://192.168.150.124:3000</option>
                <option name="projectType">api</option>
            </component>
        </project>
        "#;
        let config = read_from_xml(xml, None).unwrap();
        assert_eq!(config.project_id, "1962");
        assert_eq!(config.project_type, "api");
        assert!(config.is_validate());
        assert!(config.update_api_desc);
    }

    #[test]
    fn parse_new_xml_and_merge_module() {
        let xml = r#"
        <yapi>
            <projectId>1</projectId>
            <projectType>api</projectType>
            <project name="bus-station-server">
                <projectId>1962</projectId>
                <returnClass>com.streamax.bus.web.WebResult</returnClass>
            </project>
        </yapi>
        "#;
        let config = read_from_xml(xml, Some("bus-station-server")).unwrap();
        assert_eq!(config.project_id, "1962");
        assert_eq!(config.return_class, "com.streamax.bus.web.WebResult");
        assert_eq!(config.project_type, "api");
    }

    #[test]
    fn config_candidates_walk_up() {
        let file = r"C:\workspaces\bus-station\bus-station-server\src\main\java\demo\A.java";
        let root = r"C:\workspaces\bus-station";
        let candidates = find_config_candidates(file, root);
        assert!(candidates.iter().any(|p| p.ends_with("bus-station-server/src/main/resources/yapi.xml")));
        assert!(candidates.iter().any(|p| p.ends_with("bus-station/yapi.xml")));
    }
}

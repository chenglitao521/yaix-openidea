/// Javadoc helpers ported from DesUtil.

pub fn trim_first_and_last(source: &str, element: char) -> String {
    let mut source = source.to_string();
    loop {
        if source.trim().is_empty() || source == element.to_string() {
            return String::new();
        }
        let begin = if source.starts_with(element) { 1 } else { 0 };
        let last = source.rfind(element).map(|v| v + 1).unwrap_or(0);
        let end = if last == source.len() { last.saturating_sub(1) } else { source.len() };
        if begin >= end {
            return String::new();
        }
        source = source[begin..end].to_string();
        if !(source.starts_with(element) || source.ends_with(element)) {
            break;
        }
    }
    source
}

pub fn description(javadoc: Option<&str>) -> Option<String> {
    let text = javadoc?;
    for line in text.lines() {
        if line.contains("@description") || line.contains("@Description") {
            return Some(
                trim_first_and_last(
                    &line
                        .replace("@description", "")
                        .replace("@Description", "")
                        .replace(':', "")
                        .replace('*', "")
                        .replace('\n', " "),
                    ' ',
                )
                .trim()
                .to_string(),
            );
        }
    }
    let head = text.split('@').next().unwrap_or(text);
    let cleaned = head
        .replace("@description", "")
        .replace("@Description", "")
        .replace(':', "")
        .replace('*', "")
        .replace('/', "")
        .replace('\n', " ");
    let value = trim_first_and_last(cleaned.trim(), ' ').trim().to_string();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

pub fn param_desc(javadoc: Option<&str>, param_name: &str) -> String {
    let Some(text) = javadoc else {
        return String::new();
    };
    for line in text.lines() {
        if (line.contains("@param") || line.contains("@Param"))
            && !line.contains('[')
            && line.contains(param_name)
        {
            return trim_first_and_last(
                &line
                    .replace("@param", "")
                    .replace("@Param", "")
                    .replace(param_name, "")
                    .replace(':', "")
                    .replace('*', "")
                    .replace('\n', " "),
                ' ',
            )
            .trim()
            .to_string();
        }
    }
    String::new()
}

pub fn field_desc(javadoc: Option<&str>) -> String {
    let Some(text) = javadoc else {
        return String::new();
    };
    if text.is_empty() {
        return String::new();
    }
    let cleaned = text
        .replace('*', "")
        .replace('/', "")
        .replace(' ', "")
        .replace('\n', ",")
        .replace('\t', "");
    let trimmed = trim_first_and_last(&cleaned, ',');
    trimmed.split("{@link").next().unwrap_or("").to_string()
}

pub fn tag_value(javadoc: Option<&str>, tag: &str) -> Option<String> {
    let text = javadoc?;
    if !text.contains("*/") && !text.contains(tag) {
        // still try
    }
    let body = text.split("*/").next().unwrap_or(text);
    let marker = tag;
    let parts: Vec<&str> = body.split(marker).collect();
    if parts.len() > 1 {
        let value = trim_first_and_last(
            &parts[1]
                .split('*')
                .next()
                .unwrap_or("")
                .replace('*', "")
                .replace(':', "")
                .replace('\n', " ")
                .replace(' ', ""),
            ' ',
        )
        .trim()
        .to_string();
        if value.is_empty() {
            None
        } else {
            Some(value)
        }
    } else {
        None
    }
}

pub fn menu(javadoc: Option<&str>) -> Option<String> {
    tag_value(javadoc, "@menu")
}

pub fn tag_by_yapi(javadoc: Option<&str>) -> Option<String> {
    tags(javadoc)
}

pub fn status_by_yapi(javadoc: Option<&str>) -> Option<String> {
    status(javadoc)
}

pub fn path_override(javadoc: Option<&str>) -> Option<String> {
    tag_value(javadoc, "@path")
}

pub fn status(javadoc: Option<&str>) -> Option<String> {
    tag_value(javadoc, "@status").map(|v| normalize_status(&v))
}

pub fn tags(javadoc: Option<&str>) -> Option<String> {
    tag_value(javadoc, "@tags")
}

pub fn normalize_status(message: &str) -> String {
    match message {
        "已发布" | "done" => "done",
        "设计中" | "design" => "design",
        "开发中" | "undone" => "undone",
        "已提测" | "testing" => "testing",
        "已过时" | "deprecated" => "deprecated",
        "暂停发布" | "stoping" => "stoping",
        _ => "undone",
    }
    .to_string()
}

pub fn camel_to_line(camel: &str) -> String {
    let mut out = String::new();
    for (i, ch) in camel.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn add_path(path: &mut String, sub: &str) {
    if sub.is_empty() {
        return;
    }
    if sub.starts_with('/') {
        path.push_str(sub);
    } else {
        path.push('/');
        path.push_str(sub);
    }
}

pub fn link_targets(javadoc: Option<&str>) -> Vec<String> {
    let Some(text) = javadoc else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for part in text.split("@link").skip(1) {
        if let Some(end) = part.find('}') {
            let addr = part[..end].trim();
            let class_name = addr.split('#').next().unwrap_or(addr).trim();
            if !class_name.is_empty() {
                out.push(class_name.to_string());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_custom_tags() {
        let doc = "/**\n * 查询站点\n * @menu 站点/配置\n * @status 已发布\n * @tags 1.0,public\n * @path /custom\n */";
        assert_eq!(menu(Some(doc)).as_deref(), Some("站点/配置"));
        assert_eq!(status(Some(doc)).as_deref(), Some("done"));
        assert_eq!(tags(Some(doc)).as_deref(), Some("1.0,public"));
        assert_eq!(path_override(Some(doc)).as_deref(), Some("/custom"));
        assert_eq!(description(Some(doc)).as_deref(), Some("查询站点"));
    }
}

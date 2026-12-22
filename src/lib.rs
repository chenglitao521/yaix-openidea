mod commands;
mod config;
mod dubbo;
mod java_parse;
mod javadoc;
mod model;
mod schema;
mod settings;
mod spring;
mod types;
mod upload;
mod yapi_client;

use openidea_plugin::{Error, Invocation, Plugin, register_plugin};

#[derive(Default)]
pub struct Main;

impl Plugin for Main {
    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        match id {
            "upload-to-yapi" | "upload-to-yapi-json5" => commands::upload_current(ctx),
            "open-yapi-url" => commands::open_yapi_url(arg),
            "copy-yapi-url" => commands::copy_yapi_url(arg),
            _ => Err(Error::NotFound(format!("command {id}"))),
        }
    }
}

register_plugin!(Main);

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::mock::MockHost;
    use openidea_plugin::{HttpRequest, HttpResponse};
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    const YAPI_XML: &str = r#"
        <project version="4">
            <component name="yapi">
                <option name="projectId">1001</option>
                <option name="projectType">api</option>
            </component>
        </project>
    "#;

    const CONTROLLER: &str = r#"
package demo;
import org.springframework.web.bind.annotation.*;
/**
 * 站点接口
 * @menu 站点
 */
@RestController
@RequestMapping("/api/station")
public class TestController {
    /**
     * 导出
     */
    @GetMapping("/export")
    public String export(@RequestParam("key") String key) {
        return "ok";
    }
}
"#;

    #[test]
    fn upload_command_saves_interface() {
        let host = MockHost::install().with_capabilities(&[
            "project.read",
            "editor.read",
            "storage",
            "clipboard",
            "net:127.0.0.1",
            "net.http:127.0.0.1",
        ]);
        host.set_project_root(Some("/project"));
        host.add_file("/project/src/main/resources/yapi.xml", YAPI_XML);
        host.add_file("/project/src/main/java/demo/TestController.java", CONTROLLER);
        host.open_editor(
            "/project/src/main/java/demo/TestController.java",
            "java",
            CONTROLLER,
            &[(0, 0, 0, 0)],
        );
        host.set_setting("yapiUrl", "\"http://127.0.0.1:3000\"");
        host.set_setting("account", "\"dev\"");
        host.set_setting("password", "\"secret\"");

        let saved = Arc::new(Mutex::new(Vec::<String>::new()));
        let saved_clone = saved.clone();
        host.on_fetch(move |req: &HttpRequest| {
            let url = req.url.clone();
            saved_clone.lock().unwrap().push(format!("{} {}", req.method, url));
            if url.contains("/api/user/login_by_ldap") {
                return Ok(HttpResponse {
                    status: 200,
                    headers: vec![("set-cookie".into(), "_yapi_token=tok; Max-Age=3600".into())],
                    body: br#"{"errcode":0,"errmsg":"ok","data":{}}"#.to_vec(),
                });
            }
            if url.contains("/api/interface/getCatMenu") {
                return Ok(json_ok(json!([{ "_id": 11, "name": "站点" }])));
            }
            if url.contains("/api/interface/list_cat") {
                return Ok(json_ok(json!({ "list": [] })));
            }
            if url.contains("/api/interface/save") {
                return Ok(json_ok(json!({})));
            }
            Ok(json_ok(json!({})))
        });

        let mut plugin = Main::default();
        plugin
            .run_command("upload-to-yapi", &host.invocation(), None)
            .unwrap();
        let calls = saved.lock().unwrap().clone();
        assert!(
            calls.iter().any(|c| c.contains("/api/interface/save")),
            "calls={calls:?} notes={:?}",
            host.notifications()
        );
        let expected = "http://127.0.0.1:3000/project/1001/interface/api/cat_11";
        assert!(
            host.notifications()
                .iter()
                .any(|n| n.title.contains("successful")),
            "notes={:?}",
            host.notifications()
        );
        assert_eq!(host.clipboard().as_deref(), Some(expected));
        let actions = host.notifications_with_actions();
        assert_eq!(actions.len(), 1, "actions={actions:?}");
        assert_eq!(actions[0].actions[0].label, expected);
        assert_eq!(actions[0].actions[0].command, "open-yapi-url");
        assert_eq!(actions[0].actions[0].argument.as_deref(), Some(expected));
        assert_eq!(actions[0].actions[1].command, "copy-yapi-url");
        plugin
            .run_command("open-yapi-url", &host.invocation(), Some(expected))
            .unwrap();
        assert_eq!(host.opened_urls(), vec![expected.to_string()]);
        host.set_clipboard(None, None);
        plugin
            .run_command("copy-yapi-url", &host.invocation(), Some(expected))
            .unwrap();
        assert_eq!(host.clipboard().as_deref(), Some(expected));
    }

    fn json_ok(data: serde_json::Value) -> HttpResponse {
        HttpResponse {
            status: 200,
            headers: vec![],
            body: serde_json::to_vec(&json!({ "errcode": 0, "errmsg": "ok", "data": data })).unwrap(),
        }
    }
}

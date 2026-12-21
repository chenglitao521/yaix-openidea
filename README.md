# SteamaX YAPI（OpenIDEA）

将当前 Java 控制器或 Dubbo 接口上传到 YAPI。功能对齐 IntelliJ 插件 `yaix`。

插件 id：`streamax.yaix`。许可证：Apache-2.0。

## 这个插件做什么

打开带 `yapi.xml` 的模块后，插件读取当前 Java 文件、光标或选中内容，解析 Spring MVC 或 Dubbo 接口，并调用设置中的 YAPI 地址完成登录和接口同步。

- 未选中文本或选中类名：上传当前类全部可导出方法。
- 选中方法名：只上传该方法。
- `yapi.xml` 查找顺序：当前模块 `src/main/resources/yapi.xml`、模块根 `yapi.xml`，再回退项目根。
- `projectType` 为 `api` 时按 Spring MVC 解析；为 `dubbo` 时按接口方法上传。
- `UploadToYapiJson5` 与默认上传行为一致，对应原 IDEA 插件。
- `attachUpload` 附件打包在 WASM 环境下降级为不附带下载链接，接口正文仍会上传。
- 上传成功后，分类地址会写入剪贴板。通知里的地址可以点击，用默认浏览器打开；也可以点 Copy 再次复制。

插件包不包含任何人的 YAPI 账号。每位使用者需要自己填写设置。

## 为什么需要这些能力

| 能力 | 是否必须 | 用途 |
| --- | --- | --- |
| `project.read` | 必须 | 读取打开项目中的 Java 源码和 `yapi.xml`。 |
| `editor.read` | 必须 | 读取当前 Java 文件、光标和选区，决定上传哪些接口。 |
| `storage` | 必须 | 在插件自己的存储里缓存 YAPI 登录 Cookie，避免每次上传都重新登录。 |
| `clipboard` | 必须 | 上传成功后把 YAPI 分类地址写入剪贴板，方便粘贴。 |
| `net:setting:yapiUrl` | 可选 | 通过 HTTPS 访问设置里填写的 YAPI 主机。只连接该设置对应的主机。 |
| `net.http:setting:yapiUrl` | 可选 | 通过 HTTP 访问设置里填写的 YAPI 主机。内网 YAPI 常用 HTTP，因此单独申请。 |
| `code.semantics` | 可选 | Java 语言服务就绪时，用来解析类型。拒绝后插件仍用源码解析。 |

插件不申请进程、任意文件读写或本机密钥库能力。网络请求只发往 `yapiUrl` 设置中的主机，用于登录、查询分类和保存接口。

YAPI 账户和密码保存在插件设置中，登录时只提交给该 YAPI 主机。密码不会写入项目文件。请使用仅有 YAPI 权限的账号，不要把填好密码的设置分享给其他人。

## 安装

市场安装以 OpenIDEA 插件市场中的 `streamax.yaix` 为准。从磁盘安装时：

1. 打开 **设置 › 插件**。
2. 打开右上角齿轮菜单，选择 **从插件包文件安装…**。
3. 选中签名包 `streamax.yaix-0.1.0.oiplugin`。
4. 在授权对话框中允许插件运行，并批准上表中的能力。
5. 打开 **设置 › 插件 › SteamaX YAPI**，填写 YAPI 地址、账户、密码并应用。首次应用地址时，批准该主机的网络访问。
6. 打开带 `yapi.xml` 的模块中的 Java 文件，右键 **Uploadyapi › UploadToYapi**，或按 `Alt+U`。

要求 OpenIDEA 插件 API `^1.24`。

## 从源码构建

需要 Rust、`wasm32-wasip2` 目标和 `openidea-plugin`：

```powershell
cargo install --locked --git https://github.com/l0ng-ai/openidea --tag v0.1.61 ide-host --bin openidea-plugin
rustup target add wasm32-wasip2
cargo test
openidea-plugin build
openidea-plugin check
```

`vendor/openidea-plugin` 是 OpenIDEA `v0.1.61` 的插件 SDK 源码副本，许可证为 Apache-2.0。构建产物是 `dist/plugin.wasm`。

签名打包时使用发布者自己的密钥，不要把密钥放进仓库：

```powershell
openidea-plugin pack . --key streamax.key --publisher streamax --out dist/streamax.yaix-0.1.0.oiplugin
openidea-plugin check dist/streamax.yaix-0.1.0.oiplugin
```

## 测试

```powershell
cargo test
```

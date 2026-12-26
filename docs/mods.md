# Mod 管理与 Nexus 集成：实现与验证

本次实现需求池中的 MOD-01～MOD-04：扫描并展示已安装的 Mod、启用停用、删除、从本地压缩包安装，以及浏览 Nexus Mods 并把 Mod 装进游戏目录。

## 结构与职责

```text
src-tauri/src/mods/
  model.rs      InstalledMod、安装结果
  scan.rs       扫描 Mods 目录、解析 manifest.json
  updates.rs    过滤公开更新标识、查询 SMAPI、判断可用版本
  manage.rs     启用/停用（重命名）与删除
  install.rs    从 zip 安装：解压、定位 manifest、落盘
  commands.rs   Tauri 命令
src-tauri/src/nexus/
  model.rs      搜索结果类型
  graphql.rs    匿名搜索（v2 GraphQL）
  nxm.rs        nxm:// 解析、换取下载地址、下载
  credentials.rs  API key 的存储（0600 权限）
  commands.rs   Tauri 命令
src/features/mods/    Mod 管理页面与状态
src/features/nexus/   Nexus 浏览页面、nxm 安装入口，API key 设置
```

页面不读文件、不拼平台路径。所有命令都先用游戏目录校验解析出 `Mods`，因此任意路径都无法用来改名或删除别处的文件。

## Mod 扫描与启用停用

- 从 `游戏目录/Mods` 递归扫描分组，遇到 `manifest.json` 就把所在目录作为一条 Mod 记录，停止深入该目录。扫描和文件操作不跟随目录符号链接。
- 字段按大小写不敏感读取（SMAPI 各版本拼写不一致）；`UpdateKeys` 里的 `Nexus:<id>` 会解析出来，用于「在 Nexus 打开」。
- 合并 `Dependencies` 中的必需项与 `ContentPackFor.UniqueID`，按 ID 忽略大小写去重。`IsRequired` 默认为 `true`。没有安装的前置标「缺少前置」，只有停用副本的标「前置已停用」。多个启用副本使用相同 ID 时会提示冲突。可选依赖不提示，暂不校验最低版本。
- 停用时给 Mod 目录名加前导点，启用时去掉前导点。父目录名以点开头时，整个分组都处于停用状态，无法单独启用子项。
- 忽略 `.cache`、`__MACOSX`、`.DS_Store` 和无清单的隐藏目录。顶层普通目录内没有任何清单时仍会列出，但不提供启停操作。
- 启停和删除使用真实路径 `modPath` 和清单 ID `uniqueId`。后端重新扫描所选游戏，路径或 ID 不匹配即停止。改名遇到已占用的目标也会停止。
- 同一游戏内刷新时保留当前列表，扫描成功后复用未变化的卡片。仅在管理器成功启停后，才将同一父目录中的改名结果与原卡片关联。卡片标识只用于界面，不能替代真实路径。切换游戏或扫描失败会清空旧列表。

## Mod 更新检查

- 「Mod 管理 → 检查更新」先重新扫描所选目录，再检查启用和停用的 Mod。侧栏显示有新版的数量，列表支持只看有新版的 Mod。「查看新版」打开发布页，检查本身不下载、不改动 Mod。
- 默认每次启动后只为第一个选中的游戏目录检查一次。「设置 → Mod 更新」可关闭自动检查，偏好保存在本机。刷新列表、切换目录或安装、删除后，旧结果失效。启停时保留 ID、版本和更新键均未变化的检查结果。这些操作不会触发额外联网。
- 通过 [SMAPI 更新接口](https://github.com/Pathoschild/SMAPI/blob/develop/docs/technical/web.md#mods-endpoint) 每批查询最多 100 项，无需 Nexus API Key。只发送清单 ID、版本、公开更新标识和已知的 SMAPI 版本。支持 Nexus、GitHub、ModDrop、CurseForge 和 Chucklefish。不发送自定义更新网址、文件路径或配置。没有更新标识时仍可按 ID 匹配 SMAPI 收录的 Mod。
- 优先显示 SMAPI 推荐的新版。无法确定 SMAPI 版本时，仅比较公开主版本并标明兼容性未知。不会向稳定版提示预发布版。缺少 ID、版本无法解析或查不到版本时显示「无法判断版本」，请求失败时显示「检查失败」。

## 从压缩包安装

- 只支持 zip。在游戏目录内的临时目录中流式解压，最多 100000 个条目，单文件上限 2 GiB，清单上限 1 MiB，解压总量上限 8 GiB。
- 同一个包内的所有 Mod 先一起检查，再逐个移动到 `Mods`。移动失败时撤销本批已完成的移动，无法撤销的路径会列在技术详情中。
- 单个 Mod 沿用外层目录名。多个 Mod 共用包装目录时分别用各自的清单目录名。清单位于包根时，本地安装取压缩包文件名，Nexus 安装取 `UniqueID`。目录名会清洗非法字符并去掉前导点。
- 目标已存在或包内多个目录清洗后重名时，返回 `modFolderTaken`。包内重名检查忽略大小写。
- 安装前先校验每个 `manifest.json`：`Name`、`Author`、`Version`、`UniqueID` 缺一不可（字段名大小写不敏感，`Version` 可以是字符串或对象），否则报 `modManifestInvalid`。SMAPI 会拒绝加载清单损坏的 Mod，提前拦住比装完再报错更好。
- 同一个 `UniqueID` 已在 `Mods` 中存在（不论启用与否），或同一个包里出现两次时，返回 `modDuplicate`。
- 解压会拒绝绝对路径、`..` 穿越与符号链接条目。

## Nexus 集成

### 搜索（无需登录）

`https://api.nexusmods.com/v2/graphql`，实测**匿名可查**，无需 API key：

```graphql
query Search($game: String!, $name: String!, $count: Int!) {
  mods(filter: { gameDomainName: [{ value: $game }], name: [{ value: $name, op: WILDCARD }] }, count: $count) {
    nodes { modId name summary version downloads author }
  }
}
```

游戏域为 `stardewvalley`。空查询会走另一条只按游戏过滤的查询，用于浏览最新 Mod。按 Nexus API 使用条款，请求带 `Application-Name`、`Application-Version` 与可识别应用的 User-Agent。

### 按 Mod ID 查询

社区分享 Mod 时通常给的是 ID（例如「装一下 5815」）而不是链接，所以搜索框里**输入纯数字就按 ID 查**，其余输入按名称搜：

```graphql
query ById($game: String!, $id: String!, $count: Int!) {
  mods(filter: { gameId: [{ value: $game }], modId: [{ value: $id }] }, count: $count) {
    nodes { modId name summary version downloads author }
  }
}
```

两个容易踩的点，都是实测确认的：

- 按 `modId` 过滤时端点**要求同时给 `gameId`**，用 `gameDomainName` 会报 `gameId is required when filtering by modId`；星露谷的数值 ID 是 **1303**（与 MO2 的 `GameNexusId` 一致）。
- `modId` / `gameId` 的 `value` 必须是**字符串**（`BaseFilterValue.value` 是 `String!`），传数字会被拒。

实测：查 `5815` 返回 `Fishing Assistant 3`（作者 I3lanketGhost，版本 3.4.1）。

### 下载（需要 API key，免费账号可用）

Nexus 的限制是服务端强制的：**非 Premium 账号不能直接调用下载接口**，必须带上网站签发的 `key` 与 `expires`。所以下载链路是：

1. 用户在 Nexus 网页点「Mod Manager Download」得到 `nxm://stardewvalley/mods/<id>/files/<id>?key=…&expires=…`；
2. 把该链接粘贴进「从链接安装」（面板里给的就是这个入口）；
3. 应用解析链接（游戏域必须是 `stardewvalley`，否则拒绝），用保存的 API key 调 `…/files/<id>/download_link.json` 换取临时下载地址；
4. 下载到临时文件后用与本地安装相同的流程装进 `Mods`。

下载有三道约束：只接受 `https` 且最终主机属于 `*.nexusmods.com` / `*.nexus-cdn.com`（防止 `download_link.json` 被伪造或跳转到别处）、总量不超过 4 GiB、写盘前校验 zip 文件头。任一不满足都会中止，临时文件被删除。

API key 在设置页填入，保存在应用数据目录的 `nexus/credentials.json`（Unix 下 0600 权限），**不会回传给界面**——界面只询问「是否已保存」。

## 与同类实现的差异

Mod Organizer 2 的源码显示它拦截 `nxm://` 协议并把链接交给自己的下载器（`NXMAccessManager::createRequest`、`NXMUrl` 解析出 `key`/`expires`/`user_id`），免费账号走的正是这条带 key 的路径。本实现复用了同一套下载授权逻辑，并同样注册了系统协议：

| 项 | MO2 | 本实现 |
| --- | --- | --- |
| 下载授权 | nxm 链接的 key/expires | 同左 |
| 接收链接 | 注册 `nxm://` 系统协议，网页点击即唤起 | 同左，外加手动粘贴入口 |
| 认证 | OAuth SSO 为主，API key 兜底 | 仅 API key |

### 注册 nxm:// 协议

网页上的「Mod Manager Download」把 `nxm://…` 交给系统，系统再转给认领了该协议的应用。认领由三部分组成：

- `tauri-plugin-deep-link` 声明并注册 `nxm` scheme（`tauri.conf.json` 的 `plugins.deep-link.desktop.schemes`）；
- `tauri-plugin-single-instance`（启用 `deep-link` feature）**必须最先注册**——浏览器启动的是**第二个进程**，它把参数交给已在运行的实例而不是再开一个窗口；回调里顺带把主窗口带到前台；
- Rust 将 `on_open_url` 和 `get_current` 收到的链接暂存在内存中。`nxm://received` 仅通知前端有新链接。前端先注册监听，再调用 `take_nxm_links` 领取启动链接，后续收到通知时再次领取。

启动时还会调用 `register_all()` **在运行时注册**一次，所以从源码运行的二进制、开发模式或 AppImage 也能认领协议，不必先做成安装包。注册失败只打印一行日志，不影响应用启动。

若游戏尚未选定，链接会等到选定目录再处理。搜索或安装期间收到的链接排队并去重。已关联目录的链接要等切回该目录才会继续，退出应用会清空队列。

**已知限制**：

- 运行时注册的桌面条目指向**当前可执行文件的绝对路径**。AppImage 被移动到别处后旧条目失效，重新启动一次该 AppImage 就会重新注册（`register_all()` 每次启动都执行）。
- 开发模式注册的条目指向 `target/debug/lingrid`，需要 dev server 同时运行才有意义。
- macOS 不能运行时注册，必须在打包时声明。

### 链接的两种形式

网页上能看到两种链接，用途不同：

| 形式 | 例子 | 行为 |
| --- | --- | --- |
| 文件链接 | `nxm://stardewvalley/mods/5815/files/123456?key=…&expires=…` | 用它换取下载地址并安装 |
| Mod 链接 | `nxm://stardewvalley/mods/5815`、`https://www.nexusmods.com/stardewvalley/mods/5815` | 只指向 Mod，**没有文件也没有下载授权**；界面会打开该 Mod 页面，让用户去 Files 标签选文件 |

只带 mod id 的链接返回 `nxmNeedsFile`，而不是笼统的「无效链接」——它是合法链接，只是不够具体。

协议没生效（例如开发模式）时，还有两条路可走：把链接**粘贴**进「从链接安装」，或者用文件的 Manual download 下载 zip 再用「从文件安装」——后者连 API key 都不需要。

## 范围与已知限制

- **只支持 zip**：`.7z` / `.rar` 会报「压缩包内容异常」。Nexus 上这类包少见但存在。
- **搜索结果是按相关度返回的前 20 条**，没有分页、排序、分类或按作者筛选。
- **不读取 Mod 的远程详情页**（描述、图片、文件列表需要额外的 API 调用与 key）。
- 删除操作**不会进回收站**，直接 `remove_dir_all`。
- Nexus 的下载次数配额（免费/Premium 的每日上限）未在界面中提示，超限时表现为下载被拒。
- 修改 `Mods` 目录前不会检查游戏是否在运行；游戏运行中改名或删除可能导致 SMAPI 报错（界面错误文案里提示先关闭游戏）。

## 接口

| 命令 | 输入 | 返回 |
| --- | --- | --- |
| `list_mods` | `{ path }` | `InstalledMod[]` |
| `check_mod_updates` | `{ mods: [{ id, installedVersion, updateKeys }], apiVersion }` | 与请求顺序一致的 `ModUpdate[]` |
| `set_mod_enabled` | `{ path, modPath, uniqueId, enabled }` | 无 |
| `remove_mod` | `{ path, modPath, uniqueId }` | 无 |
| `pick_mod_archive` | 无 | 路径或取消时的 `null` |
| `install_mod` | `{ path, archive }` | `{ folders }` |
| `search_nexus_mods` | `{ query }` | `NexusModSummary[]` |
| `nexus_api_key_status` | 无 | `boolean` |
| `set_nexus_api_key` | `{ key }` | 无 |
| `take_nxm_links` | 无 | `string[]` |
| `install_mod_from_nxm` | `{ path, url }` | `{ folders }` |

新增错误码：`modsUnreadable`、`modArchiveUnreadable`、`modArchiveInvalid`、`modInstallFailed`、`modFolderTaken`、`modFolderInvalid`、`modNotFound`、`modRenameFailed`、`modRemoveFailed`、`nexusUnavailable`、`nexusQueryFailed`、`nexusKeyMissing`、`nexusKeyNotSaved`、`nexusDownloadDenied`、`nxmInvalid`、`nxmUnsupportedGame`。

## 验证

```sh
npm test
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
cargo build --manifest-path src-tauri/Cargo.toml --locked
```

自动测试覆盖：manifest 解析（含 `Nexus:` 更新键）、禁用目录的识别与还原、包装目录与无清单目录、忽略 `Mods/.cache`、启停重命名与冲突拒绝、删除的路径穿越拒绝、zip 安装（包装结构/根目录/多 Mod/冲突/穿越/前导点），以及前端的状态流转与 IPC 契约。

2026-09-13 的验证记录：

- `npm test` 34 项通过，`npm run build` 通过（含三语言 201 键校验与 `vue-tsc`）。
- `cargo test --lib` 46 项通过、3 项跳过；`cargo clippy --all-targets -- -D warnings` 与 `cargo fmt --check` 无输出。
- **Nexus 匿名搜索已实测**：对 `api.nexusmods.com/v2/graphql` 发 POST，返回了真实结果（`mods(filter: { gameDomainName: [{ value: "stardewvalley" }], name: [{ value: "Smapi", op: WILDCARD }] })` → `modId`/`name`/`summary`/`version`/`downloads`/`author`）。
- **按 ID 查询已实测**：`mods(filter: { gameId: [{ value: "1303" }], modId: [{ value: "5815" }] })` 返回 `Fishing Assistant 3`。
- Nexus 的下载端点、API key 认证与 `nxm://` 换取流程**未在本机实测**：需要一个已登录账号签发的 nxm 链接，且要在游戏目录里真实安装一次。

**未验证**：真实 Nexus 下载与安装全流程；`nxm://` 协议注册只做到「插件接入 + 编译通过」，**没有在打包安装后实测网页点击能否唤起应用**；`.7z`/`.rar` 包；界面观感（本机无桌面会话）。

## 参考

- [Nexus Mods API 文档](https://app.swaggerhub.com/apis-docs/NexusMods/nexus-mods_public_api_params_in_form_data/1.0)
- [Nexus API 使用条款](https://help.nexusmods.com/article/114-api-terms-of-service)
- [Mod Organizer 2 的 nxm 处理](https://github.com/ModOrganizer2/modorganizer/blob/master/src/nxmaccessmanager.cpp)
- [SMAPI 的 Mod 扫描规则](https://github.com/Pathoschild/SMAPI/blob/develop/src/SMAPI.Toolkit/Framework/ModScanning/ModScanner.cs)

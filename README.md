# Lingrid

Lingrid 是面向 Windows 和 Linux 的《星露谷物语》Mod 管理器，使用 Tauri 2、Vue 3、TypeScript 和 Rust 构建。支持简体中文、英语和日语，可切换亮色、暗色或跟随系统，并提供四组主题色。

0.4.0 改进了 Linux 高刷新率屏幕上的列表滚动和 Material Design 3 动画。切换页面会记住滚动位置和表单内容。启停 Mod 后，列表就地更新依赖提示。系统开启减少动态效果时，界面会停用过渡动画。

## 快速上手

1. 在「游戏目录」中选择自动发现的游戏，或手动选择游戏根目录。装有多份游戏时，先确认当前路径。
2. 在同一页的 SMAPI 面板检查安装状态，按需安装、更新或卸载。面板会显示操作进度，也可以查看 SMAPI 游戏日志。
3. 在「Mod 管理」中点击「从文件安装」选择 ZIP，或在「浏览 Nexus」中按名称或 Mod ID 搜索。搜索无需登录，通过 Nexus 下载需要在「设置」中填写自己的 API Key。
4. 缺少前置 Mod 时，点击提示旁的「前往下载」打开发布页。无法匹配时，管理器会转到 Nexus 搜索。若前置已安装但停用，可直接点击「启用」。切换游戏目录会取消尚未确认的删除操作，并只显示当前目录的扫描结果。
5. 在「Mod 管理」中点击「检查更新」，可筛选有新版的 Mod 并打开发布页。默认每次启动后自动检查首个选中的游戏目录，可在「设置 → Mod 更新」中关闭。检查只向 smapi.io 发送 Mod ID、版本、公开更新标识和已知的 SMAPI 版本，不会自动下载或安装。

## 管理与恢复

- **分组与同名副本**　Lingrid 按清单所在目录分别列出 Mod。停用时会给目录名加上前导点。启停和删除前会核对路径和 `UniqueID`，区分 `Alpha` 与 `.Alpha`。父目录已停用时无法单独启用子项，无可读清单的目录不提供启停操作。
- **前置依赖**　检查 `Dependencies` 中的必需项和 `ContentPackFor` 指定的框架，区分「缺少前置」与「前置已停用」。停用的备份不影响已启用副本的判断，多个已启用副本使用同一个 ID 时会提示冲突。
- **多 Mod 安装**　一个 ZIP 可以包含多个 Mod。安装前会检查整批目录名和 ID，遇到冲突会停止。移动失败时会尝试撤销本批已完成的操作，未能撤销的目录会列在技术详情中。
- **Nexus 链接**　免费账号可在 Nexus 的文件页点击「Mod Manager Download」唤起应用，也可以在「从链接安装」中粘贴 `nxm://` 链接。启动、搜索或安装期间收到的系统链接会在内存中排队去重。已关联游戏目录的链接只在该目录下处理，退出应用会清空队列。
- **SMAPI 安装与回滚**　从 GitHub 官方发行版下载安装包并校验 SHA-256，缓存校验不通过时重新下载。升级会保留 `config.user.json`。若读取配置失败或无法确认同名捆绑 Mod 的归属，安装会中止。若回滚不完整，请保留游戏目录下的 `.lingrid-install-*` 备份，按技术详情中的路径恢复原件。

修改 Mod 前请先关闭游戏。**删除 Mod 会直接删除整个目录及其中的个人设置，不经过回收站。** 卸载 SMAPI 默认保留用户 Mod。勾选「同时删除 Mods 目录中的所有 Mod」会清空 `Mods`。

目前只支持 ZIP，不支持 `.7z` 和 `.rar`。尚未实现游戏启动或前置依赖最低版本校验。

## 开发

安装 Node.js 24+、Rust stable 及 [Tauri 系统依赖](https://v2.tauri.app/start/prerequisites/)，然后运行：

```sh
npm ci
npm run tauri dev
```

`npm run dev` 仅打开前端开发服务；本机目录访问需要 Tauri 桌面应用。

### 打包 AppImage

```sh
NO_STRIP=1 npm run tauri build -- --bundles appimage
```

产物在 `src-tauri/target/release/bundle/appimage/`。Arch 等使用新版 binutils 的发行版需要 `NO_STRIP=1`：Tauri 调用的 linuxdeploy 自带旧版 `strip`，不认识 `.relr.dyn` 段，会在打包阶段中止（应用本身已经编译成功）。

若系统无法通过 FUSE 挂载 AppImage，可在产物目录中使用自带的解压运行模式。文件名按实际版本替换。

```sh
./lingrid_0.4.0_amd64.AppImage --appimage-extract-and-run
```

### Linux 刷新率与 NVIDIA 兼容模式

在 Wayland 会话中，AppImage 默认优先使用原生 Wayland。GTK 的帧时钟慢于当前显示器时，窗口会按合成器的帧回调处理 WebKit 已提交的画面，静止时不主动刷新。动效优先使用可合成的 `transform` 和 `opacity`。JavaScript 的 `requestAnimationFrame` 仍受 WebKit 和驱动限制。缺少 Wayland 开发库时，构建会保留 GTK 默认调度。

检测到 NVIDIA 驱动时，只有原生 Wayland 且 WebKitGTK 版本至少为 2.54.6 才默认保留 DMA-BUF 加速。X11、Xwayland 和旧版 WebKitGTK 继续使用防灰屏处理。应用会保留手动设置的 `WEBKIT_DISABLE_DMABUF_RENDERER`。如遇灰屏，可用兼容模式启动：

```sh
WEBKIT_DISABLE_DMABUF_RENDERER=1 ./lingrid_0.4.0_amd64.AppImage
```

若问题仍然存在，可同时设置 `WEBKIT_DISABLE_COMPOSITING_MODE=1`。

## 检查

```sh
npm test
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
cargo build --manifest-path src-tauri/Cargo.toml --locked
```

## 验证范围

- [Windows 和 Ubuntu 自动检查](https://github.com/hdcy/lingrid/actions/runs/52050274789)已在提交 `31ae7a7` 上通过，覆盖前端构建和测试、Rust 测试、格式检查、Clippy 与编译。
- Linux x86-64 AppImage 已在隔离桌面中通过解压模式启动。使用临时游戏目录验证了分组内同名副本删除、启停、前置提示、多 Mod ZIP 安装，以及冷启动和运行中接收 `nxm://` 链接。
- Linux 本机游戏发现、真实 SMAPI 发行包在游戏副本上的安装与卸载、Nexus 匿名搜索均有实测记录。Windows 真机游戏目录与 SMAPI 安装、浏览器唤起应用及真实 Nexus 账号下载全流程仍待验证。尚未支持 macOS。

## 文档

- [产品需求](docs/需求文档.md)
- [目录识别：架构、覆盖范围、接口、扩展方式和验证记录](docs/game-discovery.md)
- [SMAPI 安装：流程、进度上报、与官方安装器的差异、限制和验证记录](docs/smapi.md)
- [Mod 扫描、更新检查、前置依赖、ZIP 安装与 Nexus 下载](docs/mods.md)
- [主题系统：调色板变量、跟随系统行为、新增主题色的步骤](docs/theme.md)

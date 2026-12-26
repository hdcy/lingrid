# 主题与界面样式

`src/styles.css` 定义四组主题色、明暗两套外观，以及桌面端的排版、间距、圆角和动效。各页面引用同一套 CSS 变量。新增组件时先按用途选变量，避免在组件内重复写色值。

## 外观与偏好

- `index.html` 在首次绘制前读取偏好。`src/shared/theme.ts` 在 Vue 启动后接管。外观无效时跟随系统，主题色无效时使用森林绿。
- `lingrid.themeMode.v1` 保存用户选择的 `light`、`dark` 或 `system`。`lingrid.themeAccent.v1` 保存主题色。系统切换只改变显示效果，不重写用户选择。
- `<html>` 的 `data-theme` 只取 `light` 或 `dark`。`data-accent` 取 `forest`、`ocean`、`violet` 或 `amber`。手动指定外观期间仍记录系统变化，恢复跟随时直接使用最新状态。
- `src/main.ts` 监听系统的减少动态效果偏好，同步 `data-reduced-motion`。该属性令共享时长归零，并关闭按钮的按压缩放。

## 样式变量

| 用途 | 变量或用法 |
| --- | --- |
| 页面、卡片、输入框、悬停背景 | `--bg-app`、`--bg-panel`、`--bg-input`、`--bg-hover` |
| 正文、说明、分隔线、控件轮廓 | `--text`、`--text-muted`、`--border`、`--border-strong` |
| 主按钮 | `--accent` 或 `--accent-hover` 搭配 `--accent-contrast` |
| 选中项和浅色标签 | `--accent-soft` 或 `--accent-tint` 搭配 `--accent-text` |
| 状态与键盘焦点 | `--warning`、`--danger-*`、`--success-*`、`--notice-*`、`--focus` |
| 排版 | 用 `font: var(--type-body)` 这样的简写同时指定字重、字号、行高和字体。标题用 `--type-headline`、`--type-title-large`、`--type-title`，路径和日志用 `--type-code` |
| 间距 | `--space-*` 的数字表示 4 px 的倍数，例如 `--space-3` 为 12 px |
| 圆角 | `--shape-small`、`--shape-medium`、`--shape-large`、`--shape-panel`、`--shape-full` |
| 动效 | `--duration-fast` 为 120 ms，`--duration-medium` 为 250 ms，`--duration-page` 为 320 ms，`--duration-theme` 为 480 ms。进度用单调的 `--ease-standard`，按钮回弹用 `--ease-spatial` |

动画优先改变 `transform` 和 `opacity`。按实际时长播放，静止时不持续请求绘制。进度条用 `scaleX` 展示真实下载比例，避免回弹导致进度超出范围。

## 复用基础控件

- 卡片用 `.panel`，标题与状态标签用 `.card-heading` 和 `.badge`。原生按钮与 `.button-link` 由应用统一处理水波纹。纯图标按钮加 `.icon-button` 和可翻译的 `aria-label`。开关用 `<input type="checkbox" role="switch">` 并关联文字标签。
- `src/shared/AppField.vue` 支持文本、搜索、密码三种输入。用 `v-model` 绑定字符串，`id`、`aria-describedby` 等属性会传给内部输入框。只有搜索框带清空按钮。
- 用 `v-if` 在等待用户确认时挂载 `AppConfirm`，并处理 `confirm` 和 `cancel`。取消按钮默认获焦。操作对象和删除权限由调用方校验。
- 操作期间挂载 `AppProgress`。进度已知时传入 0 到 100 的百分比，未知时省略 `value`。减少动态效果时，未知进度以静态条纹表示。
- `AppSnackbar` 用于简短回执，鼠标悬停或键盘聚焦时暂停自动关闭。错误和需要核对的安装报告留在原页面。

## 新增主题色

1. 在 `src/shared/theme.ts` 的 `themeAccents` 和 `index.html` 的首屏列表加入标识符。
2. 在 `src/styles.css` 为新色定义亮暗两种主色。用 `:root[data-accent='…']` 选择主色、页面底色和相关色阶，再用 `:root[data-theme='dark'][data-accent='…']` 调整暗色表面与选中状态。
3. 在 `SettingsPage.vue` 的 `.swatch-*` 引用同一主色变量。在 `src/shared/AppMotif.vue` 中添加对应插画，补齐三种语言的名称。

## 验证

`npm test` 覆盖偏好回退、运行中切换系统外观、手动模式和主题色保留。`npm run build` 检查翻译键、类型和生产构建。

在设置页分别检查四种配色的亮暗外观。重点核对主按钮、悬停文字、选中项和焦点轮廓。切换系统外观及减少动态效果偏好时，当前窗口应立即响应。

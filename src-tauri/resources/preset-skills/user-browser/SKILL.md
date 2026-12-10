---
name: user-browser
description: 当需要打开网页、读取页面内容、点击链接、填写表单、提取登录后信息，或调试你自己写的 Web 页面时，必须立刻阅读我。
---

# 使用用户的浏览器

用 `open-browser-use` 驱动**用户自己正在用的浏览器**（Chrome、Chromium、Edge 均可）。

## 前置检查

```bash
obu version            # 命令在，看一眼版本
obu ping               # 返回 pong 才算真连通
```

`obu` 与 `open-browser-use` 是同一个程序，短名更好敲。没有这个命令时才走安装流程，见文末「首次接入」。

## 连接模型

- `obu` 是短命客户端，连上 Chrome 扩展后执行、打印、退出；**扩展和 Chrome 常驻**，所以页面、标签、登录态在你退出后都还在。
- 不需要挂在后台 shell 里常驻，也不需要 MCP。每条命令独立可用。
- 多次调用默认共用同一会话 `obu-cli`，`open-tab` / `claim-tab` 定下的默认标签会被后续命令沿用。

先探已连通的实例再动手，不要重复装或重复 setup：

```bash
obu ping && obu info      # info 里能看到扩展 id 与版本
```

同一台机器上可能有别的会话（PAI 的其它会话、Claude、Codex）已经在用同一个扩展。**不要重复 setup、不要重装**：setup 会重写原生消息宿主注册，正常情况一次就够；重复跑只会打扰用户。用不同 `--session-id` 分标签组即可，彼此不干扰。

## 命令

只读与定位：

```bash
obu user-tabs                                   # 用户已经开着的标签（含 id、标题、URL）
obu tabs                                        # 本会话的标签
obu open-tab --url <url>                        # 新开标签，返回 tab.id
obu claim-tab --tab-id <id>                     # 接管用户已有的某个标签
obu navigate --tab-id <id> --url <url>
obu history --query "关键词" --limit 20          # 查用户浏览历史
```

页面内容与脚本：

```bash
obu cdp --tab-id <id> --method Runtime.evaluate \
  --params '{"expression":"document.title","returnByValue":true}'
```

`cdp` 能发任何 Chrome DevTools Protocol 命令，点击、填表、滚动、截图都靠它，见下节。

一次做完多个动作用动作计划，省得反复起进程：

```bash
obu run -c '
open-tab https://example.com
wait-load domcontentloaded
page-info
finalize-tabs []
'
```

`run` 支持的动作只有：`ping` `info` `tabs` `user-tabs` `turn-ended` `open-tab` `claim-tab` `navigate` `wait-load` `page-info` `history` `cdp` `call` `move-mouse` `wait-file-chooser` `set-file-chooser-files` `finalize-tabs`。

**没有 click、fill、snapshot**。想要这些就直接用 `cdp`，不要在 `run` 里试。

收尾：

```bash
obu finalize-tabs --keep '[]'                   # 关掉本会话开的、没交接的标签
```

## 用 cdp 做交互

在页面里执行一段脚本，返回值必须可序列化：

```bash
# 读正文
obu cdp --tab-id <id> --method Runtime.evaluate \
  --params '{"expression":"document.body.innerText.slice(0,3000)","returnByValue":true}'

# 点击
obu cdp --tab-id <id> --method Runtime.evaluate \
  --params '{"expression":"document.querySelector(\"#submit\").click();1","returnByValue":true}'

# 填输入框并触发事件
obu cdp --tab-id <id> --method Runtime.evaluate \
  --params '{"expression":"(()=>{const i=document.querySelector(\"input[name=q]\");i.value=\"关键词\";i.dispatchEvent(new Event(\"input\",{bubbles:true}));return 1})()","returnByValue":true}'

# 截图，落盘后再看
obu cdp --tab-id <id> --method Page.captureScreenshot --params '{"format":"png"}'
```

要点：

- 先定位再动手。用 `querySelector` 取不到就先返回页面上有哪些可交互元素，别盲点：

```bash
obu cdp --tab-id <id> --method Runtime.evaluate --params '{"expression":"[...document.querySelectorAll(\"a,button,input\")].slice(0,40).map(e=>e.tagName+\" \"+(e.innerText||e.placeholder||\"\").slice(0,30)).join(\"\\n\")","returnByValue":true}'
```

- 返回值带 `returnByValue:true` 才会给出内容；不带只回对象句柄，读不到东西。
- 只取需要的片段，`slice` 截断。整页正文直接灌进上下文既慢又没用。
- 脚本返回 `undefined` 时看不到结果，最后补个 `;1`。
- 点击后用 `location.href` 或 `document.title` 核对确实跳转了，不要假定成功。

## 参数转义的坑

在 Git Bash / PowerShell 里手拼那串 JSON，引号会被 shell 先吃掉一层。踩过两次：一次整段被当命令、一次转义不合法。稳妥做法是把参数写进文件再喂进去：

```bash
obu cdp --tab-id <id> --method Runtime.evaluate --params "$(cat params.json)"
```

`params.json` 内容：

```json
{"expression":"document.title","returnByValue":true}
```

临时文件放进项目的 `.pai/temp/`，用完删掉。

## 权限与边界

这个扩展在用户浏览器里申请了很宽的权限：读取所有网站、调试器、下载、历史记录、标签分组。也就是说——

- **用户点得到、你也点得到**。扩展驱动的是他自己那个窗口，没有锁定机制。任何「用户不可操作」的说法在这里都不成立。
- 只做用户明确要求的事。不要顺手读与他请求无关的标签、历史或登录信息。
- 不要在页面里替用户提交支付、删除、发帖、修改账号设置这类不可逆操作，除非他明确说了要这么做。
- 涉及用户真实账号的敏感页面，先把要做什么说清楚，再动手。
- 不读取、不导出 cookie 内容。需要身份就用他现成的登录态，别把票据搬走。

## 收尾

- 自己开的标签用 `finalize-tabs` 清掉，别留在用户浏览器里。
- 接管（`claim-tab`）来的标签，`finalize-tabs --keep '[{"tabId":<id>,"status":"handoff"}]'` 交还，**不要关掉用户正在看的页面**。
- 关标签前按 `user-tabs` 返回的实际 id 和 URL 核对，不要凭记忆猜 id。
- 临时脚本文件清掉。

## 首次接入：装好并启用扩展

只在 `obu` 不存在或 `obu ping` 连不上时走这里。Chrome、Chromium、Edge 三者都可用。先自己查，别先问用户：

```bash
obu version
obu                 # 未安装 / 已安装未连接 / 已连接，会直接打印
obu ping            # JSON 里 result 为 pong 才算通
obu info            # 看 extensionId 与版本
obu profiles        # 只列 Chrome / Chrome Beta；Edge、Chromium 以 ping/info 为准
```

`obu` 显示 `Ready, installed and connected` 就到此为止，不要重复 setup、不要重装。

**本机侧由你做**

```bash
npm i -g open-browser-use
obu setup --no-open
```

运行前告诉用户：这会在当前用户下登记浏览器集成，并让 Chrome 自动装好扩展。装完让用户完全退出浏览器再重开（不是只关窗口），然后重跑上面的检查。Chrome 把自动装上的扩展标成「已停用」是正常的，只差打开开关。商店条目不可用、或列表里始终没有扩展时：

```bash
obu setup beta --no-open
```

按它输出的目录/压缩包，在扩展页用「加载已解压的扩展程序」装上。

**只有浏览器里的确认和开关必须用户点**

安装确认与启用开关受浏览器安全策略保护，命令行和页面脚本都绕不过去。不要只说「你去装一下」，把页面、位置、开关长什么样一次说清，并让用户看清它要读取所有网站、调试器、下载、历史记录：

- **Chrome / Chrome Beta**：打开 `chrome://extensions`，找「Open Browser Use」卡片，点**卡片右下角**的开关（灰=关、圆点在左；蓝=开、圆点在右）。弹出「启用扩展程序」提示就点确认。
- **Chromium**：同样打开 `chrome://extensions`，卡片右下角开关打开；商店装不上就用上面的 beta 本地加载。
- **Edge**：打开 `edge://extensions`，先开**左侧栏最下方**的「允许来自其他商店的扩展」，弹窗点「允许」（找不到时，Chrome 商店页顶部横幅或安装弹窗里的「允许」是同一个开关）。再从 Chrome 商店的 Open Browser Use 页面（`https://chromewebstore.google.com/detail/open-browser-use/bgjoihaepiejlfjinojjfgokghnodnhd`）点「获取」/「Add to Chrome」，权限弹窗点「添加扩展」。卡片右下角开关没开就点开。Edge 自身没有登记时会回退读 Chromium、Chrome 的登记，所以 `obu setup` 跑一次就能连上，不用重复 setup；连不上时先看 `obu` 状态和扩展卡片。

**装完自己验，不要让用户回报**

```bash
obu ping      # 预期 JSON 里 "result": "pong"
obu info      # extensionId 与安装来源一致（商店版 bgjoihaepiejlfjinojjfgokghnodnhd；beta 版以 setup beta 输出的 Extension id 为准），version 与 obu version 一致
obu profiles  # 预期至少一个 profile
```

`ping` 仍失败时按顺序查，不要猜：

- 状态 `Installed v…, but not connected`：扩展在但没启用，回去只点开关。
- 状态 `Not installed`：回安装步骤；Chrome 商店不可用就走 beta 本地加载。
- 不要用窗口自动化替用户点开关，也不要在用户没同意时重装或清扩展。

## 不做

- 不做自动化测试、批量爬取、可重复流水线。
- 不主动重装、不重复 `setup`，也不清用户的扩展。
- 不动用户没提到的标签页，不导出 cookie，不读取无关的历史记录。

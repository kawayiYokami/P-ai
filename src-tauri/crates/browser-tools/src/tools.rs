//! 内置浏览器工具面（最终 9 条）：一个脚本工具 + 四个「读了才知道下一步」的
//! 观察工具 + 设备档 + 用户点选 + GIF 演示录制开始/结束。只放纯数据：工具名、
//! 描述、JSON Schema。
//!
//! 不依赖主 crate，主 crate 负责适配成运行时类型；执行逻辑见 `tool_exec`。

use serde_json::Value;

/// 全部 browser 工具名（顺序按「执行 → 观察 → 会话态 → 人工参与 → 演示」分组）。
pub const BROWSER_TOOL_NAMES: &[&str] = &[
    "browser_operate",
    "browser_snapshot",
    "browser_inspect",
    "browser_console_logs",
    "browser_network",
    "browser_set_device",
    "browser_pick_element",
    "browser_gif_start",
    "browser_gif_stop",
];

/// 一条工具定义：名字、描述、参数 schema。
#[derive(Debug, Clone)]
pub struct BrowserToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub parameters: Value,
}

/// 按名取工具定义；未知名字返回 `None`。
pub fn browser_tool_spec(name: &str) -> Option<BrowserToolSpec> {
    let canonical = *BROWSER_TOOL_NAMES
        .iter()
        .find(|candidate| **candidate == name)?;
    let (description, parameters) = browser_tool_parts(canonical)?;
    Some(BrowserToolSpec {
        name: canonical,
        description,
        parameters,
    })
}

/// 全部工具定义，顺序与 [`BROWSER_TOOL_NAMES`] 一致。
pub fn browser_tool_specs() -> Vec<BrowserToolSpec> {
    BROWSER_TOOL_NAMES
        .iter()
        .filter_map(|name| browser_tool_spec(name))
        .collect()
}

fn browser_tool_parts(name: &str) -> Option<(&'static str, Value)> {
    let (description, parameters): (&str, Value) = match name {
        "browser_operate" => (
            "何时用：两个以上有先后依赖的浏览器动作要一次做完（导航→等元素→点→填→截图、或采样/首屏注入），且中间不需要读页面再决定下一步。何时不用：需要先看页面结构、控制台或网络才能决定下一步时，先调观察类工具再回来（选型见系统提示里的浏览器规则块）；只改设备档、只读日志、只读网络时用对应的单职责工具；条件不确定就先观察，别把推测写进脚本。代价：一次调用内不能中途决策，任一行写错都要重发整段脚本；脚本内多次 screenshot 只有最后一张作为图片回给模型，更早的只留存盘路径、要看就单独再截一张；CPU 采样需先 profile start 再 profile stop 才落盘。参数：script 必填；一行一个动作，只有行首 # 是注释（行中 # 不是注释，如 click \"#a\" # note 会按「参数过多」报错），双引号内只认 \\\"、\\\\、\\n 三种转义（正例 init_script \"window.__a=1;\\nwindow.__b=\\\"ok\\\";\"，反例跨物理行断行或写 \\'）；下拉框没有 select 动作，统一用 fill；type 的 delay 默认 0、上限 1000ms（写更大按 1000 执行）；timeoutMs 可选，默认 120000、上限 600000。语义：脚本严格串行、失败即停，失败行之后不执行、页面停在失败现场，回执给「第 N 行（动作）失败」与已生效行数；fill 走 Input.insertText 整段置值并回读实际值，不发逐字符键盘事件与 input 的 change，遇依赖按键/联想防抖的输入框改用 click 聚焦 + type；脚本内 set_device 只对本脚本生效、结束自动恢复原档，回执 page.deviceInScript 是脚本内切到的档、page.device 是恢复后的当前档；profile start/stop 把原始 .cpuprofile 写入会话附件 browser-profiles/ 目录（无会话目录时直接拒绝），回执返回路径/体积/样本数/时长与 top 10 热点；脚本中断时未闭合的采样会自动中止清理；init_script 注册后对当前页面此后每次新文档加载（navigate/reload）均在业务脚本前执行，与 eval 打桩是同一段 hook 代码的两个时机入口，用 clear_init_scripts 一次性清全部注册（已加载页面的全局副作用需 reload/navigate 才清）；close 必须最后一行，之后不允许再有动作，下次调用自动重新拉起且登录态保留；wait_for 只认 CSS 选择器与 text=可见文本，不支持 @uid，默认 10000ms、上限 15000ms（写更大按 15000 执行），超时回执「等待超时」而不是表达式错误；navigate 返回只代表文档 load 完成、不代表渲染完成，截图前先用 wait_for 等关键元素出现。用户可见面：用户只在右侧浏览器面板看到实时画面；脚本明细、回执、profile 产物与中间截图用户都看不到，需要他知道进度就用正文写一句。失败：解析失败回执带「第 N 行第 M 列」，按行号修正；执行失败按失败行与页面现状修正，不要原样重发整段脚本。",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "script": {
                        "type": "string",
                        "description": "多行脚本，一行一个动作。语法：navigate \"https://…\" / back / forward / reload / click 目标 / fill 目标 \"值\"（不发逐字符键盘事件；依赖按键监听的框改用 click + type） / hover 同 click / drag \"起点\" \"终点\"（如 drag \"#slider\" \"#drop\"） / press \"Enter\" [目标] / type \"文本\" [delay <毫秒>]（可省略 delay 直接写毫秒） / check 目标 / uncheck 目标 / scroll [目标] <像素>（负数向上；无目标从焦点向上找可滚动祖先） / wait 毫秒 / wait_for <CSS 选择器|text=可见文本> [毫秒]（默认 10000、上限 15000；不认 @uid） / screenshot [文件名] / eval \"JS 表达式\" / upload 目标 \"绝对路径\" / dialog accept|dismiss（仅原生 alert/confirm/prompt；页面内 modal 用 click） / set_device desktop|phone|tablet / profile start / profile stop [文件名] / init_script \"<JS>\"（持久跨文档、仅支持 \\\" \\\\ \\n 转义，与 eval 共用同一套 hook 写法） / clear_init_scripts / close（必须最后一行，关闭进程，下次自动拉起）。目标写法：CSS 选择器（如 \"#submit\"）、@uid（如 \"@n12\"）、text=可见文本（完全相等，多命中取第一个可见）；其中 wait_for 只接受 CSS 选择器与 text=。行首 # 为注释（行中 # 不是注释）；下拉框没有 select 动作，统一用 fill；type 的 delay 上限 1000ms。"
                    },
                    "timeoutMs": {
                        "type": "integer",
                        "minimum": 0,
                        "maximum": 600000,
                        "description": "整段脚本最长运行毫秒，默认 120000"
                    }
                },
                "required": ["script"]
            }),
        ),
        "browser_snapshot" => (
            "何时用：第一次进页面要建立元素索引，或导航、点击、换设备档之后 DOM 变了要重新定位。返回无障碍树文本，每行带元素 uid（如 n12）、角色、名字与 checked/hover 状态；uid 可直接写进脚本（click \"@n12\"），不要猜 CSS 选择器。何时不用：要某个元素的计算样式、盒子坐标或外层 HTML 时用 inspect；只要一段静态正文时用 fetch；已知稳定 CSS 选择器且只差一次点击或填写时直接写脚本，不必先快照。代价：整棵树很占上下文，最多 1000 节点，文本超过 16000 字符截断并置 snapshotTruncated=true，此时看 nodeCount 收窄。参数：selector 与 uid 二选一，两个都给会被拒绝；都不给回整棵树（selector \"#submit\" 合法，\"//button\" 不是 CSS）。语义：uid 只在当前文档有效，页面一变就作废。用户可见面：回执是内部调试信息，用户看不到，要让他知道页面有什么就用正文说。失败：无障碍树为空时回执带 snapshotNote，改用截图或坐标点选；快照本身失败（页面崩溃、接管超时）会给出原因与下一步。",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "selector": { "type": "string", "description": "CSS 选择器，只回该子树（与 uid 二选一）" },
                    "uid": { "type": "string", "description": "snapshot 返回的 uid，只回该子树（与 selector 二选一）" }
                }
            }),
        ),
        "browser_inspect" => (
            "何时用：需要某个元素的计算样式、盒子坐标或外层 HTML 时，一次调用拿全。何时不用：只想知道元素在不在、能不能点时用 snapshot 就够，不要拿本工具巡逻全页；已有稳定 CSS 选择器且只差一次点击或填写时直接写脚本；要的是整页结构时用 snapshot。代价：outerHtml 截到 4000 字符（超出置 htmlTruncated=true），样式只回固定 8 个键。参数：selector 与 uid 二选一必填（selector \"#submit\" 合法，\"//button\" 这种 XPath 不是 CSS，会报选择器错误）。语义：回执给两套坐标——rect 是 CSS 像素（与页面内 getBoundingClientRect 同口径，算布局用它），frameRect 是截图帧像素（与脚本 screenshot 的图同坐标系，对图像素时用它），两者不许互相换算或混用。用户可见面：回执是内部调试信息，用户看不到，要让他知道某个元素长什么样就把关键几项写进正文。失败：元素找不到时回执会点名，先重新快照拿新 uid，不要拿旧 uid 反复 inspect。",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "selector": { "type": "string", "description": "CSS 选择器（与 uid 二选一）" },
                    "uid": { "type": "string", "description": "snapshot 返回的元素 uid，如 n12（与 selector 二选一）" }
                },
                "anyOf": [
                    { "required": ["selector"] },
                    { "required": ["uid"] }
                ]
            }),
        ),
        "browser_console_logs" => (
            "何时用：页面报错、白屏、点了没反应，要看控制台输出定位问题。何时不用：接口失败、资源 404 这类网络层问题用 network；要看布局或样式计算值用 inspect；页面还没加载完就先等，不是缺日志。代价：条数越多越占上下文，先用 level=error 过滤；lines 默认 50、上限 500。参数：level 可选 all/error/warn/info/log/debug，默认 all，写 \"ERROR\" 这类大写不在枚举内会被拒绝；lines 小于 1 按 1、大于 500 按 500。用户可见面：回执是内部调试信息，用户看不到，要让他知道报错原文就把关键几行写进正文。失败：缓冲为空表示本次会话没有采集到日志，不等于页面没问题，不要据此推测原因；其它失败回执给出原因与下一步。",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "level": { "type": "string", "enum": ["all", "error", "warn", "info", "log", "debug"], "description": "日志级别过滤，默认 all" },
                    "lines": { "type": "integer", "minimum": 1, "maximum": 500, "description": "取最后 N 条，默认 50" }
                }
            }),
        ),
        "browser_network" => (
            "何时用：接口失败、资源 404、慢请求排查时看网络清单；已知某条请求的 requestId、要看它的响应体时把 requestId 传进来。何时不用：页面 JS 报错用 console_logs；还不知道是哪个请求时不要猜 requestId，先不带 requestId 列清单；已知是渲染或样式问题就用 inspect，网络里看不到。代价：清单只回最近 100 条，更早的滚出缓冲；响应体在 8000 字符处截断并置 responseTruncated=true，空响应体给 bodyChars=0 与 bodyNote，不把 body 键藏掉。参数：requestId 从清单条目的 requestId 原样复制（如 \"1234.5\"）；filter 可选 all（默认）或 failed（只留 4xx/5xx 与网络失败）；url 可选，按 URL 子串过滤，与 filter 取交集（url \"/api/\" 只留接口请求）。用户可见面：回执是内部调试信息，用户看不到，要让他知道哪条接口坏了就把方法、状态码与地址写进正文。失败：请求不存在或响应体不可得时回执会点名原因，不要拿同一 requestId 反复取。",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "requestId": { "type": "string", "description": "要取响应体的请求 id（来自网络清单条目）" },
                    "filter": { "type": "string", "enum": ["all", "failed"], "description": "清单过滤：all=全部，failed=只留失败请求" },
                    "url": { "type": "string", "description": "按 URL 子串过滤，与 filter 取交集" }
                }
            }),
        ),
        "browser_set_device" => (
            "何时用：要切设备档、并同时定页面的明暗偏好（device + colorScheme）。这是会话级状态，改一次后本次浏览器实例后续所有操作都沿用它，直到再次切档或关闭浏览器。何时不用：脚本内只想临时换档时用脚本动作 set_device，结束自动恢复，不必为此单独调一次；只想确认当前档位时看最近一次回执的 page.device，不要为了看一眼而改档。代价：换档会 re-layout，此前拿到的 uid 全部失效；三档视口固定为桌面 1280×800、手机 390×844、平板 768×1024，帧像素即此尺寸。参数：device 必填，desktop/phone/tablet；colorScheme 可选 light/dark/noPreference，不给则保持当前模拟不变（noPreference 才是清除明暗模拟）。用户可见面：用户在右侧浏览器面板会立刻看到画面按新档重排，不必再用文字描述尺寸变化。失败：回执给出未生效的期望与实际截图尺寸，按它换一个档位重试一次，仍不生效就告诉用户。",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "device": { "type": "string", "enum": ["desktop", "phone", "tablet"], "description": "设备档（必填）" },
                    "colorScheme": { "type": "string", "enum": ["light", "dark", "noPreference"], "description": "页面明暗偏好；不给则保持当前模拟不变" }
                },
                "required": ["device"]
            }),
        ),
        "browser_pick_element" => (
            "何时用：元素只在截图或面板上看得见、快照里没有对应 uid（无障碍树之外的纯视觉元素，如 canvas 里画出来的按钮）时，按帧坐标反查它。何时不用：元素有 uid 时直接用 uid，先快照再操作更快；已有稳定 CSS 选择器时直接把选择器写进脚本，不要用坐标反查；想找某个元素在哪时用快照，不是用坐标试探。代价：每次调用是一次全页坐标命中测试，不要当轮询用；outerHtml 截到 500 字符（超出置 htmlTruncated=true）。参数：x/y 必填，单位是帧像素（与脚本 screenshot 的图同坐标系，推流面板坐标同样是帧像素）；图被缩放显示时写成 \"450@1024x768\"（你看到的图上坐标 + 图实际宽高），服务端按当前视口换算，不带 @ 就按帧像素原样用；三档帧尺寸固定为桌面 1280×800、手机 390×844、平板 768×1024，同一套入参口径，不许按档位自己乘缩放（桌面点右上角写 \"1270@1280x800\"，不要写成 4000 多）。语义：回执给 uid（拿得到时）、frameRect（帧像素、左上角为原点、与 screenshot 同坐标系，不是页面 CSS 坐标）、details（标签/id/class/路径/关键样式/兄弟元素，抓不到时该键不出现）与外层 HTML 片段。用户可见面：命中时用户在右侧面板看到该元素被高亮，不必再用文字复述它长什么样。失败：点在空白处回 picked=false 不是错误，note 里给出本次坐标、当前帧尺寸与有效范围，按它换坐标再点。",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "x": { "type": ["number", "string"], "description": "帧坐标 x（像素）；可写成 \"像素@图宽x图高\"（如 \"450@1024x768\"），服务端按当前视口换算" },
                    "y": { "type": ["number", "string"], "description": "帧坐标 y（像素）；可写成 \"像素@图宽x图高\"（如 \"300@1024x768\"），服务端按当前视口换算" }
                },
                "required": ["x", "y"]
            }),
        ),
        "browser_gif_start" => (
            "何时用：需要给用户看一段操作动画（菜单展开、表单填写、列表翻页等）且静态截图说不清时，先 browser_operate 把页面演到起点，再调本工具开始录，演完立刻 browser_gif_stop 取文件。何时不用：只是自己核对页面状态时用 screenshot 或 snapshot，不需要动画；用户要实时画面时让右侧浏览器面板保持打开，录制不是推流；已有一次录制在跑时不要再次 start（会被拒绝），先 stop 取走产物。代价：按固定 10fps 抓帧，页面越复杂每帧截图越慢，录制期间额外占用 CPU 与截图锁；最长 15 秒到点自动停止并由后端落盘，不能续录，更长的演示只能分段录；落盘后的产物仍要 browser_gif_stop 取走，只能取一次；同一实例同时只允许一路录制；录制中换设备档会被拒绝，页面尺寸变化的帧按尺寸不符丢弃。参数：无参数，传了其他键会被忽略。用户可见面：GIF 不会自动出现在对话或右侧面板里，录制本身也没有明显提示；要让用户看到动画，必须在 browser_gif_stop 后把回执路径写进正文，或让用户去浏览器面板打开文件。失败：回执「已在录制中」表示上一段还没停，先 browser_gif_stop；浏览器拉不起来会给出启动原因，按原文处理，不要不带新信息地反复重试。",
            serde_json::json!({ "type": "object", "properties": {} }),
        ),
        "browser_gif_stop" => (
            "何时用：一段演示动作演完后立即调用，取回 GIF 的本地路径、帧数、时长、字节数与截断标记；录满 15 秒时后端已自动停止并落盘，但仍要调本工具把文件取走（取一次就没了）。何时不用：没有调用过 browser_gif_start 时不要调（回执「当前没有进行中的录制」）；动作还没演完时不要提前 stop，半截动画没有可看性；只要一张静态图时用 browser_operate 的 screenshot，不要占用录制。代价：停录会等抓帧任务收尾并把全部帧编码成 GIF（默认 10fps、最多 150 帧），帧越多编码越久；到时自动收割时编码已在后台完成，本工具只负责取走产物。参数：无参数，传了其他键会被忽略。用户可见面：GIF 不会自动出现在对话或面板历史里，回执的 path 是本机绝对路径；要让用户看到文件就把 path 写进正文，不要只说「已录制完成」。失败：回执「当前没有进行中的录制」时先 browser_gif_start 再 stop，或产物已经被取走过一次；回执「录制没有抓到任何帧」通常是页面不可见或抓帧持续失败，确认面板打开后重录；编码失败会给出原因，重录一次仍失败就把原文告诉用户。",
            serde_json::json!({ "type": "object", "properties": {} }),
        ),
        _ => return None,
    };
    Some((description, parameters))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_tool_names_are_pinned_to_nine() {
        // 7 → 9 只放行 browser_gif_start/stop：模型要自己产出演示动图，而录制按钮在
        // 前端面板上，模型点不到；其余新能力仍进 browser_operate 脚本动作或观察工具参数。
        assert_eq!(
            BROWSER_TOOL_NAMES.len(),
            9,
            "工具面固定为 9 条；除 GIF 演示录制外禁止再增减，新增能力进 browser_operate 脚本动作或观察工具参数"
        );
        assert_eq!(
            BROWSER_TOOL_NAMES,
            &[
                "browser_operate",
                "browser_snapshot",
                "browser_inspect",
                "browser_console_logs",
                "browser_network",
                "browser_set_device",
                "browser_pick_element",
                "browser_gif_start",
                "browser_gif_stop",
            ]
        );
    }

    #[test]
    fn gif_tools_should_pin_duration_single_recording_and_receipt() {
        let empty_schema = serde_json::json!({ "type": "object", "properties": {} });

        let start = browser_tool_spec("browser_gif_start").expect("gif start 必须存在");
        assert_eq!(start.parameters, empty_schema, "GIF 开始不接受参数");
        for token in ["15 秒", "不能续录", "只允许一路录制", "换设备档会被拒绝"] {
            assert!(start.description.contains(token), "缺少「{token}」：{}", start.description);
        }
        assert!(
            start.description.contains("不会自动出现在对话"),
            "必须写明 GIF 不会自动展示：{}",
            start.description
        );

        let stop = browser_tool_spec("browser_gif_stop").expect("gif stop 必须存在");
        assert_eq!(stop.parameters, empty_schema, "GIF 停止不接受参数");
        for token in ["path", "帧数", "时长", "字节数", "截断"] {
            assert!(stop.description.contains(token), "回执字段缺少「{token}」：{}", stop.description);
        }
        assert!(
            stop.description.contains("当前没有进行中的录制"),
            "必须点名空录制的回执原文：{}",
            stop.description
        );
    }

    #[test]
    fn every_name_has_one_well_formed_spec() {
        let specs = browser_tool_specs();
        assert_eq!(specs.len(), BROWSER_TOOL_NAMES.len());
        for (spec, expected) in specs.iter().zip(BROWSER_TOOL_NAMES) {
            assert_eq!(spec.name, *expected);
            assert!(
                spec.description.contains("何时用") && spec.description.contains("何时不用"),
                "{} 描述必须同时含「何时用 / 何时不用」",
                spec.name
            );
            assert_eq!(
                spec.parameters.get("type").and_then(Value::as_str),
                Some("object"),
                "{} 的参数 schema 必须是 object",
                spec.name
            );
        }
    }

    #[test]
    fn operate_description_pins_wait_for_targets_and_timeout() {
        let spec = browser_tool_spec("browser_operate").expect("operate 必须存在");
        assert!(
            spec.description.contains("wait_for 只认 CSS 选择器与 text=可见文本，不支持 @uid"),
            "描述必须点名 wait_for 不接受 @uid：{}",
            spec.description
        );
        assert!(
            spec.description.contains("默认 10000ms") && spec.description.contains("15000"),
            "描述必须写明 wait_for 默认与上限：{}",
            spec.description
        );
        let script = spec
            .parameters
            .get("properties")
            .and_then(|properties| properties.get("script"))
            .and_then(|script| script.get("description"))
            .and_then(Value::as_str)
            .expect("script 参数必须有描述");
        assert!(script.contains("wait_for <CSS 选择器|text=可见文本>"), "{script}");
        assert!(script.contains("不认 @uid"), "{script}");
    }

    #[test]
    fn pick_description_should_pin_frame_rect_and_details() {
        let spec = browser_tool_spec("browser_pick_element").expect("pick 必须存在");
        assert!(spec.description.contains("frameRect"), "{}", spec.description);
        assert!(spec.description.contains("左上角"), "{}", spec.description);
        assert!(spec.description.contains("details"), "{}", spec.description);
        assert!(
            !spec.description.contains("帧像素 rect"),
            "描述不得再提旧字段名 rect：{}",
            spec.description
        );
    }

    #[test]
    fn descriptions_follow_measurable_template() {
        for spec in browser_tool_specs() {
            for section in ["何时用：", "何时不用：", "代价：", "参数：", "失败："] {
                assert!(
                    spec.description.contains(section),
                    "{} 缺少「{section}」段",
                    spec.name
                );
            }
            let after = spec
                .description
                .split_once("何时不用：")
                .and_then(|(_, rest)| rest.split_once("代价："))
                .map(|(segment, _)| segment)
                .expect("何时不用段必须存在");
            assert!(
                after.matches('；').count() >= 1,
                "{} 的「何时不用」必须至少两条可判定条件",
                spec.name
            );
            for phrase in ["真失败", "管很久", "连续一串"] {
                assert!(
                    !spec.description.contains(phrase),
                    "{} 仍有不可判定措辞「{phrase}」，改写成可数条件",
                    spec.name
                );
            }
        }
    }

    #[test]
    fn device_descriptions_carry_real_viewport_pixels() {
        let set_device = browser_tool_spec("browser_set_device").expect("set_device 必须存在");
        for size in ["1280×800", "390×844", "768×1024"] {
            assert!(set_device.description.contains(size), "缺少视口 {size}");
        }
        let pick = browser_tool_spec("browser_pick_element").expect("pick 必须存在");
        for size in ["1280×800", "390×844", "768×1024"] {
            assert!(pick.description.contains(size), "pick 缺少帧尺寸 {size}");
        }
    }

    #[test]
    fn operate_script_notes_match_parser_rules() {
        let spec = browser_tool_spec("browser_operate").expect("operate 必须存在");
        assert!(spec.description.contains("上限 1000ms"), "{}", spec.description);
        let script = spec
            .parameters
            .get("properties")
            .and_then(|properties| properties.get("script"))
            .and_then(|script| script.get("description"))
            .and_then(Value::as_str)
            .expect("script 参数必须有描述");
        assert!(script.contains("只有行首 # 是注释") || script.contains("# 为注释"), "{script}");
        assert!(script.contains("select"), "写明下拉框用 fill、没有 select 动作：{script}");
        for token in [
            "profile start",
            "profile stop",
            "init_script",
            "clear_init_scripts",
        ] {
            assert!(script.contains(token), "script 参数缺少 {token}：{script}");
        }
        assert!(
            spec.description.contains("browser-profiles/")
                && spec.description.contains("Input.insertText"),
            "{}",
            spec.description
        );
    }

    #[test]
    fn unknown_name_has_no_spec() {
        assert!(browser_tool_spec("browser_click").is_none());
        assert!(browser_tool_spec("browser_operate").is_some());
    }
}

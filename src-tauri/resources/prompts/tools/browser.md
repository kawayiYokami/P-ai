网页内容优先用 fetch：只读正文或 JSON、不需要登录态与交互时用它；要登录态、点击填表、滚动、截图、看控制台或网络时才用 browser_*。
需要用户在浏览器里登录、扫码、付款时，改用 browse 技能把标签页交给他；browser_* 与 browse 技能不要混在同一条流程里。
所有 browser_* 共用同一个页面实例：operate 与 snapshot、inspect、console_logs、network 看到的是同一页，不要假设每次调用会新开页面。
不确定页面长什么样时就先观察，四类观察各管一件事：页面结构未知用 snapshot；要某元素的样式、盒子或 HTML 用 inspect；要报错原文用 console_logs；要接口状态与响应体用 network。四类都不需要，就别先观察，直接写一条脚本做完。
操作前先用 browser_snapshot 拿 uid；导航、点击、换设备档之后旧 uid 全部作废，必须重新 snapshot。
browser_* 由运行时强制串行：脚本内部逐行执行、失败即停，不要把多个 browser_* 放在同一条消息里并发调用。
截图保存在会话附件目录；只有最后一张随回执作为图片发送，更早的截图只留存盘路径，需要看中间状态就单独再截一张。
右侧浏览器面板打开时用户能看到实时画面与截图；snapshot、inspect、console_logs、network 的回执是内部调试信息，用户看不到，不要当作已展示给用户。

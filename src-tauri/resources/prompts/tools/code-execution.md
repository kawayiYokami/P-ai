`code_execution` 用来在 Python 协程里批量或组合调用工具：需要循环、计算后再调工具，或一次处理多条数据时用它；单步调用、需要用户或界面交互的操作用对应工具直接调。
脚本里可直接 `await` 本会话允许的同名工具函数，也可 `await call_tool("工具原名", {...})`；`print()` 会拼进输出，不写 `return` 也能拿到 print 的结果。
脚本里不能调用 `question`、`update_todo`、`operate`、`windows` 等会话控制与独占界面工具，也拿不到未装配的工具。
`description` 用一句话说明这段脚本要干什么，界面工具行的摘要用它；不填时按默认摘要展示。

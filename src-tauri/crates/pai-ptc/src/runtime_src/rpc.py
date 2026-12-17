"""PTC 宿主 RPC 客户端（嵌入脚本，由宿主拼在包装函数之前）。"""

import asyncio
import json
import sys
import threading


class ToolError(Exception):
    """宿主工具调用失败（is_error 为真）或调用超时。"""


class RpcClient:
    """经 stdin/stdout 的 NDJSON 与宿主通信。

    读 stdin 用独立后台线程阻塞读取，再经 ``call_soon_threadsafe`` 投回事件循环——
    Windows 下 Proactor 事件循环对管道读的异步支持不稳定，线程读法跨平台一致。
    """

    def __init__(self):
        self._next_id = 0
        self._pending = {}
        self._loop = None
        self._reader_started = False

    async def start_reader(self):
        self._loop = asyncio.get_running_loop()
        if self._reader_started:
            return
        self._reader_started = True
        thread = threading.Thread(
            target=self._stdin_reader,
            name="ptc-stdin-reader",
            daemon=True,
        )
        thread.start()

    def _stdin_reader(self):
        try:
            for raw_line in sys.stdin.buffer:
                line = raw_line.decode("utf-8", errors="replace").strip()
                if not line:
                    continue
                try:
                    message = json.loads(line)
                except json.JSONDecodeError as error:
                    print(f"ptc: 宿主消息解析失败：{error}", file=sys.stderr, flush=True)
                    continue
                if self._loop is not None:
                    self._loop.call_soon_threadsafe(self._handle_message, message)
        except Exception as error:
            print(f"ptc: 读取宿主输入失败：{error}", file=sys.stderr, flush=True)
        finally:
            if self._loop is not None:
                self._loop.call_soon_threadsafe(self._fail_pending, "宿主已关闭输入通道")

    def _handle_message(self, message):
        if not isinstance(message, dict):
            return
        call_id = message.get("id")
        future = self._pending.pop(call_id, None)
        if future is None or future.done():
            return
        content = message.get("content", "")
        if message.get("is_error"):
            future.set_exception(ToolError(str(content)))
        else:
            future.set_result(str(content))

    def _fail_pending(self, reason):
        pending = list(self._pending.values())
        self._pending.clear()
        for future in pending:
            if not future.done():
                future.set_exception(ToolError(reason))

    async def call(self, tool, params, timeout=300.0) -> str:
        self._next_id += 1
        call_id = self._next_id
        future = asyncio.get_running_loop().create_future()
        self._pending[call_id] = future
        request = {
            "type": "tool_call",
            "id": call_id,
            "tool": str(tool),
            "params": params if isinstance(params, dict) else {},
        }
        print(json.dumps(request, ensure_ascii=True), flush=True)
        try:
            return await asyncio.wait_for(future, timeout=timeout)
        except asyncio.TimeoutError:
            self._pending.pop(call_id, None)
            raise ToolError(f"工具 '{tool}' 调用超时（{timeout:.0f}s）")


_rpc = RpcClient()


async def _rpc_call(tool: str, params: dict) -> str:
    """供生成的包装函数调用：把工具请求发给宿主并等待文本回执。"""
    return await _rpc.call(tool, params)

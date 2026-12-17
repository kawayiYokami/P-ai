"""PTC 宿主 RPC 客户端（嵌入脚本，由宿主拼在包装函数之前）。"""

import asyncio
import json
import os
import sys
import threading

_PTC_PROTOCOL_PREFIX = os.environ.pop("PAI_PTC_PROTOCOL_PREFIX", "")


def _emit_protocol(message: dict):
    """协议事件统一出口：只有带本轮随机前缀的行才会被宿主当成协议消息。"""
    print(_PTC_PROTOCOL_PREFIX + json.dumps(message, ensure_ascii=True), flush=True)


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
        self._aborted = False
        self._abort_event = None

    async def start_reader(self):
        self._loop = asyncio.get_running_loop()
        if self._abort_event is None:
            self._abort_event = asyncio.Event()
        if self._reader_started:
            return
        self._reader_started = True
        thread = threading.Thread(
            target=self._stdin_reader,
            name="ptc-stdin-reader",
            daemon=True,
        )
        thread.start()

    async def wait_abort(self):
        if self._abort_event is None:
            self._abort_event = asyncio.Event()
        if self._aborted:
            return
        await self._abort_event.wait()

    def _stdin_reader(self):
        # 用 os.read 原始字节读，不碰 sys.stdin.buffer 的锁：Python 3.13 解释器收尾时
        # 守护线程若正持有/等待 BufferedReader 锁，会触发 _enter_buffered_busy fatal error。
        try:
            pending = b""
            while True:
                chunk = os.read(sys.stdin.fileno(), 65536)
                if not chunk:
                    break
                pending += chunk
                while b"\n" in pending:
                    raw_line, pending = pending.split(b"\n", 1)
                    self._dispatch_raw_line(raw_line)
            if pending.strip():
                self._dispatch_raw_line(pending)
        except Exception as error:
            print(f"ptc: 读取宿主输入失败：{error}", file=sys.stderr, flush=True)
        finally:
            if self._loop is not None:
                self._loop.call_soon_threadsafe(self._fail_pending, "宿主已关闭输入通道")

    def _dispatch_raw_line(self, raw_line):
        line = raw_line.decode("utf-8", errors="replace").strip()
        if not line:
            return
        try:
            message = json.loads(line)
        except json.JSONDecodeError as error:
            print(f"ptc: 宿主消息解析失败：{error}", file=sys.stderr, flush=True)
            return
        if self._loop is not None:
            self._loop.call_soon_threadsafe(self._handle_message, message)

    def _handle_message(self, message):
        if not isinstance(message, dict):
            return
        if message.get("type") == "abort":
            self._aborted = True
            if self._abort_event is not None:
                self._abort_event.set()
            self._fail_pending("Python 执行已取消")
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
        _emit_protocol(request)
        try:
            return await asyncio.wait_for(future, timeout=timeout)
        except asyncio.TimeoutError:
            self._pending.pop(call_id, None)
            raise ToolError(f"工具 '{tool}' 调用超时（{timeout:.0f}s）")


_rpc = RpcClient()


async def _rpc_call(tool: str, params: dict) -> str:
    """供生成的包装函数调用：把工具请求发给宿主并等待文本回执。"""
    return await _rpc.call(tool, params)

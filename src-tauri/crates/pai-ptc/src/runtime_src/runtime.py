"""PTC Python 执行运行时（嵌入脚本，由宿主拼在包装函数之后、用户代码之前）。"""

import asyncio
import json
import sys
import traceback


def _emit(message: dict):
    print(json.dumps(message, ensure_ascii=True), flush=True)


def _trace_lines(frame, event, arg):
    """把 user_main 的逐行执行位置发回宿主（仅行事件）。"""
    if event != "line":
        return _trace_lines
    if frame.f_code.co_name == "user_main":
        try:
            _emit({"type": "execution_progress", "line": frame.f_lineno})
        except Exception:
            # 跟踪失败不能打断用户代码
            pass
    return _trace_lines


async def _runtime_main(user_main):
    try:
        await _rpc.start_reader()
        sys.settrace(_trace_lines)
        try:
            output = await user_main()
        finally:
            sys.settrace(None)
        _emit(
            {
                "type": "complete",
                "output": "" if output is None else str(output),
            }
        )
    except Exception as error:
        sys.settrace(None)
        _emit(
            {
                "type": "error",
                "message": str(error),
                "traceback": traceback.format_exc(),
            }
        )
        sys.exit(1)

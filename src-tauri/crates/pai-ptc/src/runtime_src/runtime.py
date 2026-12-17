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


async def _run_user_main(user_main):
    return await user_main()


async def _runtime_main(user_main):
    await _rpc.start_reader()
    sys.settrace(_trace_lines)
    main_task = asyncio.create_task(_run_user_main(user_main))
    abort_task = asyncio.create_task(_rpc.wait_abort())
    try:
        done, _ = await asyncio.wait(
            {main_task, abort_task},
            return_when=asyncio.FIRST_COMPLETED,
        )
        if abort_task in done and not main_task.done():
            # 宿主取消：取消用户协程并让 finally 跑完，正常退出（不输出 error/traceback）。
            main_task.cancel()
            try:
                await main_task
            except asyncio.CancelledError:
                pass
            except Exception:
                pass
            return
        abort_task.cancel()
        try:
            output = main_task.result()
        except Exception as error:
            _emit(
                {
                    "type": "error",
                    "message": str(error),
                    "traceback": traceback.format_exc(),
                }
            )
            sys.exit(1)
        _emit(
            {
                "type": "complete",
                "output": "" if output is None else str(output),
            }
        )
    finally:
        sys.settrace(None)
        if not main_task.done():
            main_task.cancel()
        if not abort_task.done():
            abort_task.cancel()

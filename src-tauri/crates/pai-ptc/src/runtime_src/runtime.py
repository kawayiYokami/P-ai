"""PTC Python 执行运行时（嵌入脚本，由宿主拼在包装函数之后、用户代码之前）。"""

import ast
import asyncio
import sys
import traceback

_EXECUTION_FILENAME = "<code_execution>"


def _trace_lines(frame, event, arg):
    """把 user_main 的逐行执行位置发回宿主（仅行事件）。"""
    if event != "line":
        return _trace_lines
    if frame.f_code.co_name == "user_main":
        try:
            _emit_protocol({"type": "execution_progress", "line": frame.f_lineno})
        except Exception:
            # 跟踪失败不能打断用户代码
            pass
    return _trace_lines


def _compile_user_main(user_code: str):
    module = ast.parse(user_code, filename=_EXECUTION_FILENAME, mode="exec")
    body = module.body if module.body else [ast.Pass(lineno=1, col_offset=0)]
    args = ast.arguments(
        posonlyargs=[],
        args=[],
        vararg=None,
        kwonlyargs=[],
        kw_defaults=[],
        kwarg=None,
        defaults=[],
    )
    function = ast.AsyncFunctionDef(
        name="user_main",
        args=args,
        body=body,
        decorator_list=[],
        lineno=1,
        col_offset=0,
    )
    wrapped = ast.Module(body=[function], type_ignores=[])
    namespace = globals()
    exec(compile(wrapped, _EXECUTION_FILENAME, "exec"), namespace)
    return namespace["user_main"]


def _format_syntax_error(error: SyntaxError) -> str:
    return "".join(traceback.format_exception_only(type(error), error)).strip()


def _format_user_traceback(error: Exception) -> str:
    frames = [
        frame
        for frame in traceback.extract_tb(error.__traceback__)
        if frame.filename == _EXECUTION_FILENAME
    ]
    parts = []
    if frames:
        parts.append("Traceback (most recent call last):\n")
        parts.extend(traceback.format_list(frames))
    parts.extend(traceback.format_exception_only(type(error), error))
    return "".join(parts).rstrip()


async def _run_user_main(user_main):
    return await user_main()


async def _runtime_main(user_code: str):
    try:
        user_main = _compile_user_main(user_code)
    except SyntaxError as error:
        _emit_protocol(
            {
                "type": "error",
                "message": str(error),
                "traceback": _format_syntax_error(error),
            }
        )
        sys.exit(1)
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
            _emit_protocol(
                {
                    "type": "error",
                    "message": str(error),
                    "traceback": _format_user_traceback(error),
                }
            )
            sys.exit(1)
        _emit_protocol(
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

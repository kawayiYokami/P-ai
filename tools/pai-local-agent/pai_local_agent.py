#!/usr/bin/env python3
"""PAI 自带的本地外部 agent。

它就是一个「外部 CLI」：PAI 拉它起来、把用户这句话交给它、它按 stream-json 协议
一行一行往外吐事件、跑完退出。它不连任何模型、不发任何网络请求，行为完全由本文件
的规则决定——所以整条外部执行链路可以在没有 API key 的机器上被真正跑一遍。

协议对齐 Claude Code 的 `--print --output-format stream-json --input-format stream-json`：

  输入（stdin，一行）：  {"type":"user","message":{"role":"user","content":[{"type":"text","text":"..."}]}}
  输出（stdout，多行）：  system / assistant / user(tool_result) / result

续接：会话存在自己的数据目录里，`--resume <session_id>` 把历史读回来。第二句问它
「我刚才说了什么」，它必须答得出——这是「续接真的生效」唯一的证据。

指令（看正文前缀，不认模型）：

  read:<path>            读一个文件，发 tool_call + tool_result
  write:<path>::<text>   写一个文件，发 tool_call + tool_result
  sleep:<seconds>        只让本进程挂住（每 0.5s 一条心跳），用来验「中途停止」
  tree:<seconds>         起一个真子进程（`sys.executable -I -c` 跑 sleep）再挂住，
                         父/子 PID 同时写 stderr 与正文。这里**不 kill 子进程**：
                         本轮要验的正是「父进程被杀之后它还在不在」。
"""

from __future__ import annotations

import json
import os
import random
import subprocess
import sys
import tempfile
import time

# 一次回答里每一小段之间的间隔：让流式上屏看得见，也给「点停止」留出窗口。
CHUNK_DELAY_SECONDS = 0.08

# `tree:` 起的子进程只做一件事：睡参数秒数。不碰外部程序、不联网、不读写文件，
# 它存在的唯一目的就是让「父进程被杀之后它还活着吗」变得可观测。
CHILD_SLEEP_SOURCE = "import sys, time\ntime.sleep(float(sys.argv[1]))\n"

# 「这一轮不是正常跑完」的唯一退出码：管道断开、KeyboardInterrupt、BrokenPipe 都走它。
# 之前这里用 0，于是「被停止」在进程表里看起来和「正常跑完」一模一样——
# 验收正是靠进程退出码区分这两件事，用 0 等于把判据抹掉。
INTERRUPT_EXIT_CODE = 130


def emit(payload: dict) -> None:
    """一行一个事件，立刻 flush：接收方是按行读的，攒着不发等于没发。

    接收方提前断开时（Windows 上 flush 报的是 EINVAL 而不是 BrokenPipeError），
    直接把进程收掉——对着已经关掉的管道继续吐只会刷一屏栈，什么也证明不了。
    收场用 [`INTERRUPT_EXIT_CODE`]：这不是「跑完了」，是「被中止了」。
    """
    line = json.dumps(payload, ensure_ascii=False) + "\n"
    try:
        sys.stdout.write(line)
        sys.stdout.flush()
    except OSError:
        os._exit(INTERRUPT_EXIT_CODE)


def session_root() -> str:
    """会话目录。测试要隔离就改 PAI_LOCAL_AGENT_HOME，不要碰默认目录。"""
    root = os.environ.get("PAI_LOCAL_AGENT_HOME", "").strip()
    if root:
        return root
    return os.path.join(tempfile.gettempdir(), "pai-local-agent")


def session_path(session_id: str) -> str:
    return os.path.join(session_root(), f"{session_id}.json")


def load_session(session_id: str) -> dict:
    path = session_path(session_id)
    try:
        with open(path, "r", encoding="utf-8") as handle:
            data = json.load(handle)
            if isinstance(data, dict) and isinstance(data.get("turns"), list):
                return data
    except (OSError, ValueError):
        pass
    return {"id": session_id, "turns": []}


def save_session(session: dict) -> None:
    """先写临时文件再改名：中途被杀也不会留下半截会话文件。"""
    os.makedirs(session_root(), exist_ok=True)
    path = session_path(session["id"])
    tmp = f"{path}.tmp-{os.getpid()}"
    with open(tmp, "w", encoding="utf-8") as handle:
        json.dump(session, handle, ensure_ascii=False, indent=2)
        handle.flush()
        os.fsync(handle.fileno())
    os.replace(tmp, path)


def read_prompt() -> str:
    """从 stdin 读这一轮的正文。

    正常情况下是一行 stream-json 的 user 帧；读不成 JSON 就把原文当正文收下
    （手工在终端里喂一句话时也是这个形态）。
    """
    raw = sys.stdin.readline()
    if not raw:
        return ""
    text = raw.strip()
    if not text:
        return ""
    try:
        frame = json.loads(text)
    except ValueError:
        return text
    if isinstance(frame, dict) and isinstance(frame.get("message"), dict):
        for block in frame["message"].get("content", []) or []:
            if isinstance(block, dict) and block.get("type") == "text":
                value = str(block.get("text", "")).strip()
                if value:
                    return value
    if isinstance(frame, dict) and isinstance(frame.get("text"), str):
        return frame["text"].strip()
    return text


def chunk_text(text: str, size: int = 6) -> list[str]:
    return [text[index:index + size] for index in range(0, len(text), size)] or [""]


def say(text: str) -> None:
    """发一条助手正文。心跳与正文都是这个形状，别在调用点重复拼 message。"""
    emit({
        "type": "assistant",
        "message": {"role": "assistant", "content": [{"type": "text", "text": text}]},
    })


def build_turns(session_before: dict, prompt: str) -> tuple[list[dict], str]:
    """把这一句变成一个事件序列，按顺序由调用方逐条吐出。

    正文最后一句话固定包含「你上一句说的是……」——只有当会话真的被续上时才有上一句，
    所以它同时是回答，也是续接是否生效的判据。
    """
    turns: list[dict] = []
    previous = str(session_before["turns"][-1]) if session_before["turns"] else ""

    lower = prompt.lower()
    if lower.startswith("read:"):
        target = prompt.split(":", 1)[1].strip()
        turns.append({"kind": "thinking", "text": f"要读文件：{target}"})
        turns.append({
            "kind": "tool_call",
            "id": "call-read-1",
            "name": "read_file",
            "input": {"path": target},
        })
        try:
            with open(target, "r", encoding="utf-8", errors="replace") as handle:
                content = handle.read(1200)
            turns.append({
                "kind": "tool_result",
                "id": "call-read-1",
                "output": content,
                "is_error": False,
            })
            answer = f"读到了 {target}，前 {len(content)} 个字符：\n{content[:400]}"
        except OSError as err:
            turns.append({
                "kind": "tool_result",
                "id": "call-read-1",
                "output": f"读取失败：{err}",
                "is_error": True,
            })
            answer = f"读不了 {target}：{err}"
    elif lower.startswith("write:"):
        rest = prompt.split(":", 1)[1]
        target, _, content = rest.partition("::")
        target = target.strip()
        turns.append({"kind": "thinking", "text": f"要写文件：{target}"})
        turns.append({
            "kind": "tool_call",
            "id": "call-write-1",
            "name": "write_file",
            "input": {"path": target, "content": content},
        })
        try:
            directory = os.path.dirname(os.path.abspath(target))
            if directory:
                os.makedirs(directory, exist_ok=True)
            tmp = f"{target}.tmp-{os.getpid()}"
            with open(tmp, "w", encoding="utf-8") as handle:
                handle.write(content)
                handle.flush()
                os.fsync(handle.fileno())
            os.replace(tmp, target)
            turns.append({
                "kind": "tool_result",
                "id": "call-write-1",
                "output": f"已写入 {len(content)} 个字符",
                "is_error": False,
            })
            answer = f"写好了：{target}（{len(content)} 个字符）"
        except OSError as err:
            turns.append({
                "kind": "tool_result",
                "id": "call-write-1",
                "output": f"写入失败：{err}",
                "is_error": True,
            })
            answer = f"写不了 {target}：{err}"
    else:
        turns.append({"kind": "thinking", "text": "这一句没有工具要做，直接回答。"})
        answer = f"收到：{prompt}"
        if previous:
            answer += f"\n你上一句说的是：{previous}"

    for piece in chunk_text(answer):
        turns.append({"kind": "text", "text": piece})
    return turns, answer


def log_argv(argv: list[str]) -> None:
    """把这一次收到的 argv 追加到会话目录下的 argv.log，供验收核对真实参数。

    只写测试用的一行记录，不影响流协议；目录取 PAI_LOCAL_AGENT_HOME。
    """
    try:
        path = os.path.join(session_root(), "argv.log")
        with open(path, "a", encoding="utf-8") as handle:
            handle.write(json.dumps(argv, ensure_ascii=False) + "\n")
    except OSError:
        pass


def main() -> int:
    argv = sys.argv[1:]
    log_argv(argv)
    resume_id = ""
    for index, arg in enumerate(argv):
        if arg == "--resume" and index + 1 < len(argv):
            resume_id = argv[index + 1].strip()

    prompt = read_prompt()
    if not prompt:
        # 没有正文就没有要做的事；仍然给一个合法收尾，别让调用方等到超时。
        emit({"type": "result", "subtype": "error", "is_error": True, "result": "没有收到正文"})
        return 1

    session_id = resume_id or f"local-{int(time.time())}-{random.randint(1000, 9999)}"
    session_before = load_session(session_id)
    emit({"type": "system", "subtype": "init", "session_id": session_id})

    # `tree:` 是唯一需要真子进程的一条：自己发事件、等子进程、再收尾，不借用 turn 序列。
    if prompt.lower().startswith("tree:"):
        try:
            seconds = min(max(float(prompt.split(":", 1)[1].strip() or "20"), 1.0), 120.0)
        except ValueError:
            seconds = 20.0
        # 三路都接 DEVNULL：子进程不继承 stdout，父进程一死管道就关，于是「子进程还在不在」
        # 只能按 PID 结论，不会被一个还开着的管道伪装成还有输出。
        child = subprocess.Popen(
            [sys.executable, "-I", "-c", CHILD_SLEEP_SOURCE, f"{seconds:.3f}"],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        print(
            f"[pai-local-agent] [tree-test] 父 pid={os.getpid()} 子 pid={child.pid} 睡 {seconds:g}s",
            file=sys.stderr,
            flush=True,
        )
        # 有标记正文：PID 写在这里是为了让看前端的人直接看得见。
        say(
            f"[tree-test] 父进程 pid={os.getpid()}，子进程 pid={child.pid}；"
            f"子进程只跑 sleep({seconds:g})，无网络、无外部程序，{seconds:g} 秒后自己退出。"
        )
        # 真实但未完成的 ToolCall：这一轮挂在这里，取消时它不会有 tool_result。
        emit({"type": "assistant", "message": {"role": "assistant", "content": [{
            "type": "tool_use",
            "id": "call-tree-1",
            "name": "run_sleep_child",
            "input": {"child_pid": child.pid, "seconds": seconds},
        }]}})
        # 等它自己退出：不 kill、不 finally 清理。本进程被杀前自己收干净，就等于冒充 runner
        # 杀了进程树，这个用例什么也证不了。
        while child.poll() is None:
            say("·")
            time.sleep(0.5)
        child_ok = child.returncode == 0
        # 工具结果、收尾正文、终态三处必须同一个口径：返回码非零就别说「没有残留」，
        # 也别把 result 写成 success。验收照着正文与终态判，两处打架等于没有判据。
        emit({"type": "user", "message": {"role": "user", "content": [{
            "type": "tool_result",
            "tool_use_id": "call-tree-1",
            "content": f"子进程 pid={child.pid} 已自行结束，返回码 {child.returncode}",
            "is_error": not child_ok,
        }]}})
        if child_ok:
            answer = f"[tree-test] 子进程 pid={child.pid} 已经自己跑完（详见工具结果），没有残留。"
        else:
            answer = (
                f"[tree-test] 子进程 pid={child.pid} 异常结束，返回码 {child.returncode}"
                "（详见工具结果），这一轮不算完成。"
            )
        for piece in chunk_text(answer):
            say(piece)
            time.sleep(CHUNK_DELAY_SECONDS)
        session_before["turns"].append(prompt)
        save_session(session_before)
        emit({
            "type": "result",
            "subtype": "success" if child_ok else "error",
            "is_error": not child_ok,
            "session_id": session_id,
            "result": answer,
        })
        return 0 if child_ok else 1

    turns, answer = build_turns(session_before, prompt)

    # 纯本地「手动」任务，顺手让 sleep: 指令能撑住一轮，便于验证中途停止。
    if prompt.lower().startswith("sleep:"):
        try:
            seconds = float(prompt.split(":", 1)[1].strip() or "3")
        except ValueError:
            seconds = 3.0
        deadline = time.time() + max(0.0, min(seconds, 60.0))
        while time.time() < deadline:
            say("·")
            time.sleep(0.5)

    for turn in turns:
        if turn["kind"] == "thinking":
            block = {"type": "thinking", "thinking": turn["text"]}
        elif turn["kind"] == "text":
            block = {"type": "text", "text": turn["text"]}
        elif turn["kind"] == "tool_call":
            block = {
                "type": "tool_use",
                "id": turn["id"],
                "name": turn["name"],
                "input": turn["input"],
            }
        else:
            emit({
                "type": "user",
                "message": {
                    "role": "user",
                    "content": [{
                        "type": "tool_result",
                        "tool_use_id": turn["id"],
                        "content": turn["output"],
                        "is_error": turn["is_error"],
                    }],
                },
            })
            time.sleep(CHUNK_DELAY_SECONDS)
            continue
        emit({"type": "assistant", "message": {"role": "assistant", "content": [block]}})
        time.sleep(CHUNK_DELAY_SECONDS)

    session_before["turns"].append(prompt)
    save_session(session_before)

    emit({
        "type": "result",
        "subtype": "success",
        "is_error": False,
        "session_id": session_id,
        "result": answer,
    })
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (KeyboardInterrupt, BrokenPipeError):
        # 被停止时不该再往外吐半截数据：直接把进程收掉，退出码与管道断开同源。
        sys.exit(INTERRUPT_EXIT_CODE)

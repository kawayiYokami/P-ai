import { fileNameFromPath } from "./chat-attachment-display";

export type TranslateFn = (key: string, params?: Record<string, string | number>) => string;

export type ToolCallPresentationOptions = {
  t: TranslateFn;
  agentName: (agentId: string) => string;
};

export type SemanticToolPresentation = {
  action: string;
  fileExt?: string;
  summary: string;
  lineRange?: string;
  extra?: string;
  adds?: number;
  removes?: number;
  text: string;
};

export function createToolCallPresentation(options: ToolCallPresentationOptions) {
  const t = options.t;

  const internalToolNames = new Set<string>([
    "apply_patch",
    "exec",
    "shell_exec",
    "code_execution",
    "read",
    "read_file",
    "read_media",
    "write",
    "delete",
    "update",
    "move",
    "write_file",
    "append_text",
    "delete_file",
    "create_file",
    "rename_file",
    "move_file",
    "list_dir",
    "read_dir",
    "find",
    "search",
    "update_todo",
    "todo",
    "wrap_up",
    "mark_chapter",
    "progress",
    "plan",
    "create_goal",
    "update_goal",
    "get_session",
    "background",
    "inform_session",
    "task",
    "deeprecall",
    "deeprecall_search",
    "deeprecall_context",
    "delegate",
    "contact_send_files",
    "contact_reply",
    "contact_no_reply",
    "meme",
    "image_generate",
    "image_edit",
    "image_to_video",
    "remember",
    "recall",
    "fetch",
    "websearch",
    "operate",
    "windows",
    "wait",
    "get_tool",
    "kanban_list",
    "kanban_set_plan",
    "kanban_upsert",
    "team_info",
    "team_candidates",
    "team_recruit",
    "team_send",
    "team_read",
    "team_model",
    "team_report",
    "team_dismiss_member",
    "config",
    "pai_config",
    "configure_pai",
    "app_config",
    "automation",
    "browser_operate",
    "browser_snapshot",
    "browser_inspect",
    "browser_console_logs",
    "browser_network",
    "browser_set_device",
    "browser_pick_element",
  ]);

  function normalizeToolCallArgs(argsText: string): unknown {
    const text = String(argsText || "").trim();
    if (!text) return undefined;
    try {
      return JSON.parse(text);
    } catch {
      return text;
    }
  }

  // 外置智能体各带一套工具方言：Claude Code / Qoder 是 PascalCase，agy 是 snake 小写，
  // codex 混着用。这里只把它们化成内置口径，存储里的原始调用一个字都不动。
  //
  // 两张表分开：首字母大写的（`Read`、`Read D:\a\b.ts`）走 Pascal 表，小写的（`edit_file`、
  // `shell_command`）只认外置专属名——否则内置的 `find` / `read` / `write` 会被误判成别的东西。
  const externalToolPascalAliases: Record<
    string,
    { name: string; inline?: "path" | "pattern" | "url" }
  > = {
    read: { name: "read", inline: "path" },
    write: { name: "write", inline: "path" },
    edit: { name: "update", inline: "path" },
    search: { name: "search", inline: "pattern" },
    grep: { name: "search", inline: "pattern" },
    glob: { name: "search", inline: "pattern" },
    find: { name: "search", inline: "pattern" },
    fetch: { name: "fetch", inline: "url" },
    webfetch: { name: "fetch", inline: "url" },
    bash: { name: "exec" },
    shell: { name: "exec" },
    agent: { name: "delegate" },
    todowrite: { name: "update_todo" },
    askuserquestion: { name: "question" },
    enterplanmode: { name: "plan" },
    exitplanmode: { name: "plan" },
    taskstop: { name: "background" },
    taskget: { name: "background" },
  };

  // Claude Code Desktop 自带的回合工具走 `mcp__` 前缀（`mcp__ccd_turn__update_plan`），
  // 名字里带命名空间，首词是 `mcp` 而不是工具名。只归一到真实出现过的这几个；
  // 其余 `mcp__` 工具（浏览器预览、会话管理等）保持原样，继续按 MCP 工具显示。
  const externalQualifiedAliases: Record<string, string> = {
    "mcp__ccd_turn__update_plan": "update_todo",
    "mcp__ccd_turn__wrap_up": "wrap_up",
    "mcp__ccd_session__mark_chapter": "mark_chapter",
  };

  const externalToolStandaloneAliases: Record<
    string,
    { name: string; inline?: "path" | "pattern" | "url" }
  > = {
    readfile: { name: "read" },
    writefile: { name: "write" },
    editfile: { name: "update" },
    edit: { name: "update" },
    runcommand: { name: "exec" },
    run: { name: "exec" },
    runworkflow: { name: "exec" },
    invokesubagent: { name: "delegate" },
    managetask: { name: "background" },
    askquestion: { name: "question" },
    updatesteps: { name: "update_todo" },
    updatetodo: { name: "update_todo" },
    updatetodos: { name: "update_todo" },
    todowrite: { name: "update_todo" },
    writetodos: { name: "update_todo" },
    // codex 方言
    shellcommand: { name: "exec" },
    updateplan: { name: "update_todo" },
    requestuserinput: { name: "question" },
    requestuserinputasync: { name: "question" },
    js: { name: "exec" },
  };

  // 名字首词是这些时，整条名字就是一条命令行：qoder 会把命令本身当工具名上报。
  const externalShellHeads = new Set<string>([
    "cd",
    "ls",
    "git",
    "rg",
    "grep",
    "sed",
    "awk",
    "cat",
    "head",
    "tail",
    "wc",
    "find",
    "python",
    "node",
    "pnpm",
    "npm",
    "mkdir",
    "rm",
    "cp",
    "mv",
    "which",
    "df",
    "curl",
    "echo",
    "sleep",
    "cargo",
    "for",
    "while",
    "if",
    "until",
    "do",
    "source",
    "sh",
    "bash",
    "powershell",
    "env",
    "xargs",
    "diff",
    "sort",
    "uniq",
    "tee",
    "kill",
    "ps",
    "printf",
    "export",
    "pwd",
    "r2",
  ]);

  // 参数键归一：`Path` → `path`、`CommandLine` → `command`、`Target`/`Replacement` → 旧/新文本。
  const externalArgKeyAliases: Record<string, string> = {
    path: "path",
    filepath: "path",
    filename: "path",
    file: "path",
    commandline: "command",
    content: "content",
    steps: "steps",
    todos: "todos",
    pattern: "pattern",
    query: "query",
    url: "url",
    description: "description",
    prompt: "prompt",
    action: "action",
    status: "status",
    title: "title",
    taskid: "taskId",
  };

  function looksLikePath(text: string): boolean {
    return /[\\/]/.test(text) || /\.\w{1,8}$/.test(text);
  }

  function lowerFirst(text: string): string {
    return text ? text.charAt(0).toLowerCase() + text.slice(1) : text;
  }

  function squeezeKey(text: string): string {
    // 命令行名字里可能带 `;` `|` `&`（`pwd; ls ...`），一并去掉才认得出首个命令词。
    return text.toLowerCase().replace(/[-_\s;|&]/g, "");
  }

  function normalizeExternalArgs(obj: Record<string, unknown>): Record<string, unknown> {
    const out: Record<string, unknown> = {};
    for (const [rawKey, value] of Object.entries(obj)) {
      // 命令行 flag（`-n` / `-C`）不是语义键，原样留着。
      if (rawKey.startsWith("-")) {
        out[rawKey] = value;
        continue;
      }
      const camelKey = lowerFirst(rawKey.trim());
      out[externalArgKeyAliases[squeezeKey(camelKey)] ?? camelKey] = value;
    }
    return out;
  }

  // MCP 工具名带命名空间前缀，工具本身是无穷的，这里不查白名单，只做去前缀。
  // 分隔符形态各家不同：`mcp__pai__team_report` 是双下划线，也有被压成单下划线的
  // `mcp_pai_team_report`、连字符或点号的写法；服务器名自己还可能带单下划线
  // （`mcp__ccd_turn__update_plan`）。所以先按「两侧都是连续分隔符」剥，
  // 剥不动再按「单分隔符」剥；前缀叠两层时循环剥到不再以 mcp 开头为止。
  function stripMcpNamespace(name: string): string {
    const qualified = /^mcp[^a-z0-9]{2,}[a-z0-9]+(?:_[a-z0-9]+)*[^a-z0-9]{2,}/i;
    const compressed = /^mcp[^a-z0-9]+[a-z0-9]+[^a-z0-9]+/i;
    let current = name;
    while (true) {
      const match = qualified.exec(current) ?? compressed.exec(current);
      if (!match || match[0].length >= current.length) return current;
      current = current.slice(match[0].length);
    }
  }

  // 外置工具名 → 内置口径。参数被拼在名字里的，拆出来当缺省参数。
  function normalizeExternalToolName(rawName: string): {
    name: string;
    inlineArg?: { key: string; value: string };
  } {
    const text = String(rawName ?? "").trim();
    if (!text) return { name: "" };
    const qualified = externalQualifiedAliases[text.toLowerCase()];
    if (qualified) return { name: qualified };
    // 先把 MCP 命名空间前缀剥掉：`mcp__pai__team_report` 之类剥完剩下 `team_report`，
    // 它是不是内置工具都不重要——展示层只需要干净的裸名，剥完照样走下面的别名归一。
    const base = stripMcpNamespace(text);
    const spaceAt = base.indexOf(" ");
    const head = spaceAt > 0 ? base.slice(0, spaceAt) : base;
    const rest = spaceAt > 0 ? base.slice(spaceAt + 1).trim() : "";
    const squeezed = squeezeKey(head);
    const pascal = /^[A-Z]/.test(head);
    // 环境变量赋值开头（`CARGO_TARGET_DIR=x cargo check`）整行是一条命令。
    // 这一条必须在 PascalCase 判断之前：全大写变量名首字母也是大写，会被误认成工具名。
    if (/^[A-Za-z_][A-Za-z0-9_]*=/.test(head)) return { name: "exec" };
    // 小写首词带空格的，多半是一条命令行（qoder 会把命令本身当工具名上报）。
    if (!pascal && spaceAt > 0) {
      if (externalShellHeads.has(squeezed)) return { name: "exec" };
      // 首词带路径分隔符（`tools/uv`、`./script.sh`）是命令本体，不是工具名。
      if (/[\\/]/.test(head) && !squeezed.startsWith("mcp")) return { name: "exec" };
    }
    const alias = pascal
      ? externalToolPascalAliases[squeezed]
      : externalToolStandaloneAliases[squeezed];
    if (!alias) return { name: base };
    if (!rest || !alias.inline) return { name: alias.name };
    // `Edit file` 这类短语里的 rest 不是参数，别把它当路径。
    if (alias.inline === "path" && !looksLikePath(rest)) return { name: alias.name };
    return { name: alias.name, inlineArg: { key: alias.inline, value: rest } };
  }

  function normalizeExternalToolCall(toolCall: { name: string; argsText: string }): {
    name: string;
    argsText: string;
  } {
    const { name, inlineArg } = normalizeExternalToolName(toolCall.name);
    if (!inlineArg) return { name, argsText: toolCall.argsText };
    const parsed = normalizeToolCallArgs(toolCall.argsText);
    const base =
      typeof parsed === "object" && parsed !== null && !Array.isArray(parsed)
        ? (parsed as Record<string, unknown>)
        : {};
    const existing = base[inlineArg.key];
    if (existing !== undefined && existing !== null && String(existing).trim() !== "") {
      return { name, argsText: toolCall.argsText };
    }
    return { name, argsText: JSON.stringify({ ...base, [inlineArg.key]: inlineArg.value }) };
  }

  function toolTimelineText(key: string, params?: Record<string, string | number>): string {
    return String(t(`status.toolTimeline.${key}`, params ?? {}));
  }

  function toolTimelineNameValue(name: string, value: string): string {
    return `${name}：${value}`;
  }

  function compactText(text: string, maxLen = 120): string {
    const trimmed = text.replace(/\s+/g, " ").trim();
    if (trimmed.length <= maxLen) return trimmed;
    return `${trimmed.slice(0, maxLen - 3)}...`;
  }

  // 文件名中间省略并保留扩展名：标题行整体超长时由尾部截断，会把括号里的说明挤掉，
  // 所以在数据层先把文件名压到固定长度，把空间留给后面的描述。
  function compactFileName(name: string, maxLen = 18): string {
    const text = String(name || "").trim();
    if (text.length <= maxLen) return text;
    const dotIndex = text.lastIndexOf(".");
    const hasExt = dotIndex > 0 && text.length - dotIndex <= 8;
    const ext = hasExt ? text.slice(dotIndex) : "";
    const base = hasExt ? text.slice(0, dotIndex) : text;
    const budget = maxLen - ext.length - 1;
    if (budget <= 1) return `${text.slice(0, Math.max(1, maxLen - 1))}…`;
    const head = Math.ceil(budget / 2);
    const tail = budget - head;
    const headText = base.slice(0, head);
    const tailText = tail > 0 ? base.slice(base.length - tail) : "";
    return `${headText}…${tailText}${ext}`;
  }

  function joinNonEmpty(parts: (string | undefined | null)[], separator = " · "): string {
    return parts
      .map((part) => (typeof part === "string" ? part.trim() : ""))
      .filter(Boolean)
      .join(separator);
  }

  function safeStringValue(data: Record<string, unknown>, key: string): string {
    const value = data[key];
    return typeof value === "string" ? value.trim() : "";
  }

  function safeTextFromRecord(data: Record<string, unknown>, keys: string[]): string {
    for (const key of keys) {
      const value = data[key];
      if (typeof value === "string") {
        const trimmed = value.trim();
        if (trimmed) return trimmed;
      }
      if (Array.isArray(value)) {
        const joined = value
          .map((item) => (typeof item === "string" ? item.trim() : ""))
          .filter(Boolean)
          .join(" ");
        if (joined) return joined;
      }
    }
    return "";
  }

  function countTextLines(text: string): number {
    const normalized = String(text || "").replace(/\r\n/g, "\n");
    if (!normalized.trim()) return 0;
    return normalized.split("\n").length;
  }

  function extractFileExt(filePath: string): string {
    const name = fileNameFromPath(filePath);
    const dotIndex = name.lastIndexOf(".");
    if (dotIndex <= 0 || dotIndex === name.length - 1) return "";
    const ext = name.slice(dotIndex + 1).toLowerCase();
    if (ext.length > 8 || /[^a-z0-9_-]/i.test(ext)) return "";
    return ext;
  }

  function extractLineRange(argsObj: Record<string, unknown>, pathStr?: string): string {
    if (pathStr) {
      const match = pathStr.match(/:(\d+(?:-\d+)?)$/);
      if (match?.[1]) return `#${match[1]}`;
    }
    const startLine = argsObj.start_line ?? argsObj.startLine;
    const endLine = argsObj.end_line ?? argsObj.endLine;
    if (startLine !== undefined && startLine !== null && endLine !== undefined && endLine !== null) {
      return `#${startLine}-${endLine}`;
    }
    if (startLine !== undefined && startLine !== null) {
      return `#${startLine}`;
    }
    const offset = argsObj.offset ?? argsObj.start;
    const limit = argsObj.limit ?? argsObj.count;
    if (offset !== undefined && offset !== null && limit !== undefined && limit !== null) {
      const numOffset = Number(offset);
      const numLimit = Number(limit);
      if (!Number.isNaN(numOffset) && !Number.isNaN(numLimit)) {
        return `#${numOffset}-${numOffset + numLimit}`;
      }
      return `#${offset}-${limit}`;
    }
    if (offset !== undefined && offset !== null) {
      return `#${offset}`;
    }
    if (argsObj.line !== undefined && argsObj.line !== null) {
      return `#${argsObj.line}`;
    }
    return "";
  }

  function collapseCommandForSummary(command: string): string {
    const text = String(command || "");
    const lines = text.split(/\r\n|\n|\r/);
    const firstLine = lines[0].replace(/\s+/g, " ").trim();
    if (lines.length <= 1) return firstLine;
    return `${firstLine} (${lines.length} 行)`;
  }

  function toSingleLineJsonText(payload: unknown): string {
    if (payload === undefined || payload === null) return "";
    if (typeof payload === "string") return payload.trim() || "";
    try {
      return JSON.stringify(payload);
    } catch {
      return String(payload);
    }
  }

  function compactSingleLineJson(payload: unknown, maxLen = 120): string {
    const text = toSingleLineJsonText(payload);
    if (!text) return "";
    const oneLine = text.replace(/\s+/g, " ").trim();
    if (oneLine.length <= maxLen) return oneLine;
    return `${oneLine.slice(0, maxLen - 3)}...`;
  }

  function toCompactValue(value: unknown, depth = 0): string {
    if (value === undefined || value === null) return "";
    if (typeof value === "string") return value.trim();
    if (typeof value === "number" || typeof value === "boolean") return String(value);
    if (depth > 1) return "";

    if (Array.isArray(value)) {
      const parts = value
        .map((item) => toCompactValue(item, depth + 1))
        .filter((item) => item !== "")
        .slice(0, 3);
      return parts.join(" | ");
    }

    if (typeof value === "object") {
      const obj = value as Record<string, unknown>;
      const orderedKeys = [
        "path",
        "file",
        "target",
        "source",
        "destination",
        "from",
        "to",
        "command",
        "cmd",
        "url",
        "query",
        "name",
        "id",
        "text",
        "content",
        "input",
        "output",
        "method",
      ];

      for (const key of orderedKeys) {
        const valueText = toCompactValue(obj[key], depth + 1);
        if (valueText) return `${key}: ${valueText}`;
      }

      const pairs = Object.entries(obj)
        .map(([key, rawValue]) => {
          const compactVal = toCompactValue(rawValue, depth + 1);
          return compactVal ? `${key}: ${compactVal}` : "";
        })
        .filter(Boolean)
        .slice(0, 2);
      if (pairs.length > 0) {
        return pairs.join("；");
      }
    }

    return "";
  }

  function taskTriggerSummary(value: unknown): string {
    if (typeof value !== "object" || value === null) return "";
    const obj = value as Record<string, unknown>;
    return joinNonEmpty([
      safeStringValue(obj, "run_at") || safeStringValue(obj, "runAt") || safeStringValue(obj, "runAtLocal"),
      safeStringValue(obj, "cron_expression")
        ? toolTimelineNameValue("cron", safeStringValue(obj, "cron_expression"))
        : (safeStringValue(obj, "cronExpression")
          ? toolTimelineNameValue("cron", safeStringValue(obj, "cronExpression"))
          : (safeStringValue(obj, "every_minutes")
            ? toolTimelineNameValue("everyMinutes", safeStringValue(obj, "every_minutes"))
            : (safeStringValue(obj, "everyMinutes")
              ? toolTimelineNameValue("everyMinutes", safeStringValue(obj, "everyMinutes"))
              : ""))),
      safeStringValue(obj, "end_at")
        ? toolTimelineText("until", { time: safeStringValue(obj, "end_at") })
        : (safeStringValue(obj, "endAt")
          ? toolTimelineText("until", { time: safeStringValue(obj, "endAt") })
          : (safeStringValue(obj, "endAtLocal")
            ? toolTimelineText("until", { time: safeStringValue(obj, "endAtLocal") })
            : "")),
    ]);
  }

  function delegateModeDisplayText(mode: string): string {
    const normalized = mode.trim().toLowerCase();
    if (normalized === "wait" || normalized === "sync") return "等待结果";
    if (normalized === "background" || normalized === "async") return "后台运行";
    return mode.trim();
  }

  function delegateAgentDisplayText(agentId: string): string {
    const normalized = agentId.trim();
    if (!normalized) return "";
    return String(options.agentName(normalized) || "").trim() || normalized;
  }

  function formatFullText(action: string, target: string, lineRange?: string, extra?: string): string {
    const parts = [action, target, lineRange, extra].filter(Boolean);
    return parts.join(" ");
  }

  // 看板六态沿用看板界面的用词（chat.kanban.status.*），避免两处各叫一套
  function kanbanStatusText(raw: string): string {
    const status = String(raw || "").trim().toLowerCase();
    if (!status) return "";
    const key = `chat.kanban.status.${status}`;
    const text = String(t(key, {}));
    return text && text !== key ? text : status;
  }

  // ==================== 语义化解析入口 ====================

  function toolCallSemanticPresentation(toolCall: {
    name: string;
    argsText: string;
    status?: "doing" | "done";
  }): SemanticToolPresentation {
    // 先过一遍外置方言归一：名字里带的参数拆出来，PascalCase 键化成内置口径。
    const normalizedCall = normalizeExternalToolCall(toolCall);
    const toolName = String(normalizedCall.name || "").trim() || "unknown";
    const args = normalizeToolCallArgs(normalizedCall.argsText);
    const obj = normalizeExternalArgs(
      (typeof args === "object" && args !== null && !Array.isArray(args) ? args : {}) as Record<string, unknown>,
    );

    // 1. 阅读文件 (read / read_file)
    if (toolName === "read" || toolName === "read_file") {
      const rawPath = safeTextFromRecord(obj, ["absolute_path", "absolutePath", "path", "file"]) || (typeof args === "string" ? args.trim() : "");
      const target = compactFileName(fileNameFromPath(rawPath) || toolTimelineText("missingArgs"));
      const lineRange = extractLineRange(obj, rawPath);
      const action = toolTimelineText("actionRead");
      return {
        action,
        fileExt: extractFileExt(target),
        summary: target,
        lineRange,
        text: formatFullText(action, target, lineRange),
      };
    }

    // 2. 阅读媒体 (read_media)
    if (toolName === "read_media") {
      const rawPath = safeTextFromRecord(obj, ["path", "absolute_path", "absolutePath", "file"]);
      const target = compactFileName(fileNameFromPath(rawPath) || toolTimelineText("missingArgs"));
      const action = toolTimelineText("actionRead");
      // 描述进摘要行：一眼看出这次读它是为了核对什么，不必展开参数才看得到。
      const focus =
        safeStringValue(obj, "description") ||
        safeStringValue(obj, "focus") ||
        safeStringValue(obj, "prompt");
      const extra = focus ? `（${compactText(focus, 24)}）` : undefined;
      return {
        action,
        fileExt: extractFileExt(target),
        summary: target,
        extra,
        // 括号紧贴文件名，读起来更自然：阅读 p4.png（核对深蓝底经营业绩页）
        text: `${action} ${target}${extra ?? ""}`,
      };
    }

    // 3. 更新文件 (update)
    if (toolName === "update") {
      const rawPath = safeTextFromRecord(obj, ["path", "file", "absolute_path", "absolutePath", "target"]);
      const target = compactFileName(fileNameFromPath(rawPath) || toolTimelineText("missingArgs"));
      // 外置智能体把旧/新文本放在 target / replacement（agy 的 edit_file），一并认。
      const oldLines = countTextLines(String(obj.oldString || obj.old_string || obj.target || ""));
      const newLines = countTextLines(String(obj.newString || obj.new_string || obj.replacement || ""));
      const action = toolTimelineText("actionUpdate");
      return {
        action,
        fileExt: extractFileExt(target),
        summary: target,
        adds: newLines,
        removes: oldLines,
        text: formatFullText(action, target),
      };
    }

    // 4. 写入文件 (write / write_file / create_file / append_text)
    if (toolName === "write" || toolName === "write_file" || toolName === "create_file" || toolName === "append_text") {
      const rawPath = safeTextFromRecord(obj, ["path", "file", "absolute_path", "absolutePath", "target"]);
      const target = compactFileName(fileNameFromPath(rawPath) || toolTimelineText("missingArgs"));
      const lines = countTextLines(String(obj.content || obj.text || ""));
      const action = toolTimelineText("actionWrite");
      return {
        action,
        fileExt: extractFileExt(target),
        summary: target,
        adds: lines,
        text: formatFullText(action, target),
      };
    }

    // 5. 删除文件 (delete / delete_file)
    if (toolName === "delete" || toolName === "delete_file") {
      const rawPath = safeTextFromRecord(obj, ["path", "file", "absolute_path", "absolutePath", "target"]);
      const target = compactFileName(fileNameFromPath(rawPath) || toolTimelineText("missingArgs"));
      const action = toolTimelineText("actionDelete");
      return {
        action,
        fileExt: extractFileExt(target),
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 6. 移动文件 (move / move_file / rename_file)
    if (toolName === "move" || toolName === "move_file" || toolName === "rename_file") {
      const fromPath = safeTextFromRecord(obj, ["source", "from", "old_path", "oldPath", "path"]);
      const toPath = safeTextFromRecord(obj, ["destination", "to", "target", "new_path", "newPath"]);
      const fromName = compactFileName(fileNameFromPath(fromPath));
      const toName = compactFileName(fileNameFromPath(toPath));
      const target = fromName && toName ? `${fromName} → ${toName}` : (fromName || toName || toolTimelineText("missingArgs"));
      const action = toolTimelineText("actionMove");
      return {
        action,
        fileExt: extractFileExt(toName || fromName),
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 7. 应用补丁 (apply_patch)
    if (toolName === "apply_patch") {
      const action = toolTimelineText("actionPatch");
      const patchInput = typeof args === "string" ? args : safeTextFromRecord(obj, ["input", "patch", "diff"]);
      const fileNames: string[] = [];
      let adds = 0;
      let removes = 0;

      if (patchInput) {
        for (const line of patchInput.split(/\r?\n/)) {
          const updateMatch = line.match(/^\*\*\* Update File:\s+(.+)$/);
          const addMatch = line.match(/^\*\*\* Add File:\s+(.+)$/);
          const delMatch = line.match(/^\*\*\* Delete File:\s+(.+)$/);
          const gitMatch = line.match(/^diff --git\s+(?:a\/|\S+)\s+(?:b\/|\S+)(.+)$/);
          const filePath = updateMatch?.[1] || addMatch?.[1] || delMatch?.[1] || gitMatch?.[1];
          if (filePath) {
            fileNames.push(fileNameFromPath(filePath));
          }
          if (line.startsWith("+") && !line.startsWith("+++")) adds += 1;
          if (line.startsWith("-") && !line.startsWith("---")) removes += 1;
        }
      }

      const explicitFile = safeTextFromRecord(obj, ["file", "target", "path", "files"]);
      if (explicitFile) fileNames.push(fileNameFromPath(explicitFile));

      const uniqueFiles = Array.from(new Set(fileNames.filter(Boolean)));
      const target = uniqueFiles.length > 0 ? uniqueFiles.slice(0, 3).join(", ") : toolTimelineText("inlinePatch");
      const fileExt = uniqueFiles[0] ? extractFileExt(uniqueFiles[0]) : undefined;
      return {
        action,
        fileExt,
        summary: target,
        adds: adds || undefined,
        removes: removes || undefined,
        text: formatFullText(action, target),
      };
    }

    // 8. 执行命令 (exec / shell_exec)
    if (toolName === "exec" || toolName === "shell_exec") {
      // 摘要报这次执行是干什么的：模型给的 description 比整条命令好读得多，
      // 命令本身在参数区里完整可见。描述放括号里，比用空格接在后面自然。
      const description = safeStringValue(obj, "description");
      const rawCmd = safeTextFromRecord(obj, ["command", "cmd", "shell", "input", "commandText"])
        || (typeof args === "string" ? args : safeTextFromRecord(obj, ["args", "arguments"]));
      const action = toolTimelineText("actionExec");
      if (description) {
        const target = compactText(description, 50);
        return {
          action,
          summary: target,
          text: `${action}（${target}）`,
        };
      }
      const target = collapseCommandForSummary(rawCmd) || toolTimelineText("notProvided");
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 8a. 执行 Python 脚本 (code_execution)：摘要优先讲用途，没填时回退默认文案
    if (toolName === "code_execution") {
      const description = safeStringValue(obj, "description");
      const target = compactText(description || "执行 Python 脚本", 50);
      const action = toolTimelineText("actionCodeExecution");
      return {
        action,
        summary: target,
        text: `${action}（${target}）`,
      };
    }

    // 8b. 启动服务 (server)：还在跑的后台服务，摘要同样优先讲用途而不是命令本身
    if (toolName === "server") {
      const description = safeStringValue(obj, "description");
      const rawCmd = safeTextFromRecord(obj, ["command", "cmd"]);
      const action = toolTimelineText("actionServer");
      if (description) {
        const target = compactText(description, 50);
        return {
          action,
          summary: target,
          text: `${action}（${target}）`,
        };
      }
      const target = collapseCommandForSummary(rawCmd) || toolTimelineText("notProvided");
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 9. 配置 PAI (config / pai_config / configure_pai / app_config)
    if (toolName === "config" || toolName === "pai_config" || toolName === "configure_pai" || toolName === "app_config") {
      const action = toolTimelineText("actionConfig");
      const cmd = safeStringValue(obj, "command") || safeStringValue(obj, "cmd") || (typeof args === "string" ? args : "");
      const target = cmd ? collapseCommandForSummary(cmd) : (toCompactValue(args) || toolTimelineText("checkArgs"));
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 10. 计划 (plan)
    if (toolName === "plan") {
      const action = toolTimelineText("actionPlan");
      const rawPath = safeStringValue(obj, "path") || (typeof args === "string" ? args : "");
      const target = fileNameFromPath(rawPath) || rawPath || toolTimelineText("missingArgs");
      const act = safeStringValue(obj, "action");
      const extra = act === "complete" ? "完成" : (act === "present" ? "提交" : act || undefined);
      return {
        action,
        fileExt: extractFileExt(target),
        summary: target,
        extra,
        text: formatFullText(action, target, undefined, extra),
      };
    }

    // 11. 待办清单 (update_todo / 兼容历史 todo)
    if (toolName === "update_todo" || toolName === "todo") {
      const action = toolTimelineText("actionTodo");
      // 外置智能体的待办：agy 用 steps，codex 用 plan（元素是 {step, status}），
      // Claude Code Desktop 的 mcp__ccd_turn__update_plan 用 items（元素是 {content, status}）。
      const todos = Array.isArray(obj.todos)
        ? obj.todos
        : (Array.isArray(obj.steps)
          ? obj.steps
          : (Array.isArray(obj.plan)
            ? obj.plan
            : (Array.isArray(obj.items) ? obj.items : undefined)));
      if (Array.isArray(todos)) {
        const counts = todos.reduce((acc, item) => {
          const status = typeof item === "object" && item !== null ? String((item as Record<string, unknown>).status || "pending") : "pending";
          acc[status] = (acc[status] || 0) + 1;
          return acc;
        }, {} as Record<string, number>);
        const parts = [
          toolTimelineText("todoItems", { count: todos.length }),
          counts.in_progress ? toolTimelineText("todoInProgress", { count: counts.in_progress }) : "",
        ].filter(Boolean);
        const target = parts.join(" ");
        return {
          action,
          summary: target,
          text: formatFullText(action, target),
        };
      }
      if (obj.advance === true) {
        const target = toolTimelineText("todoAdvance");
        return {
          action,
          summary: target,
          text: formatFullText(action, target),
        };
      }
      const doneSteps = Array.isArray(obj.done)
        ? obj.done.map((n) => Number(n)).filter((n) => Number.isInteger(n) && n > 0)
        : [];
      const startStep = Number(obj.start);
      if (doneSteps.length > 0 || (Number.isInteger(startStep) && startStep > 0)) {
        const parts = [
          doneSteps.length > 0 ? toolTimelineText("todoDoneSteps", { steps: doneSteps.join(", ") }) : "",
          Number.isInteger(startStep) && startStep > 0 ? toolTimelineText("todoStartStep", { step: startStep }) : "",
        ].filter(Boolean);
        const target = parts.join(" · ");
        return {
          action,
          summary: target,
          text: formatFullText(action, target),
        };
      }
      return {
        action,
        summary: compactSingleLineJson(args, 40),
        text: formatFullText(action, compactSingleLineJson(args, 40)),
      };
    }

    // 11b. 回合收尾 (wrap_up)
    if (toolName === "wrap_up") {
      const action = toolTimelineText("actionWrapUp");
      const ask = String(obj.ask || "").trim();
      const recap = String(obj.recap || "").trim();
      const rawSummary = ask || recap;
      const summary = rawSummary.length > 48 ? `${rawSummary.slice(0, 48)}…` : rawSummary;
      return {
        action,
        summary,
        text: formatFullText(action, summary),
      };
    }

    // 11c. 章节标记 (mark_chapter)
    if (toolName === "mark_chapter") {
      const action = toolTimelineText("actionMarkChapter");
      const title = String(obj.title || "").trim();
      return {
        action,
        summary: title,
        text: formatFullText(action, title),
      };
    }

    // 11.5. 会话提问 (question)：list 读全部，update 按 items 条数报
    if (toolName === "question") {
      const action = toolTimelineText("actionQuestion");
      const items = Array.isArray(obj.items) ? obj.items : [];
      const updateMode = safeStringValue(obj, "action") === "update";
      const target = updateMode && items.length
        ? toolTimelineText("todoItems", { count: items.length })
        : "";
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 12. 目标管理 (create_goal / update_goal)
    if (toolName === "create_goal" || toolName === "update_goal") {
      const action = toolTimelineText("actionGoal");
      const objText = safeStringValue(obj, "objective");
      const status = safeStringValue(obj, "status");
      const evidence = safeStringValue(obj, "evidence") || safeStringValue(obj, "blocking_condition");
      const statusLabel = status === "complete" ? "完成" : (status === "blocked" ? "阻塞" : status);
      const target = compactText(objText || (statusLabel && evidence ? `${statusLabel}: ${evidence}` : (statusLabel || toCompactValue(args))), 50);
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 13. 会话查询与治理 (get_session / background / inform_session)
    if (toolName === "get_session") {
      const action = toolTimelineText("actionGetSession");
      const kw = safeStringValue(obj, "keyword") || (typeof args === "string" ? args : "");
      const target = kw ? compactText(kw, 40) : "全部会话";
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    if (toolName === "background") {
      const action = toolTimelineText("actionBackground");
      const act = safeStringValue(obj, "action") || "list";
      const id = safeStringValue(obj, "id");
      const target = id ? `${act} ${compactText(id, 30)}` : act;
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    if (toolName === "inform_session") {
      const action = toolTimelineText("actionInformSession");
      const sessionId = safeStringValue(obj, "session_id");
      const content = safeStringValue(obj, "content");
      const target = sessionId ? compactText(sessionId, 30) : (toCompactValue(args) || toolTimelineText("missingArgs"));
      const extra = content ? compactText(content, 30) : undefined;
      return {
        action,
        summary: target,
        extra,
        text: formatFullText(action, target, undefined, extra),
      };
    }

    // 14. 定时任务 (task)
    if (toolName === "task") {
      const action = toolTimelineText("actionTimer");
      const act = safeStringValue(obj, "action");
      const goal = safeStringValue(obj, "goal");
      const trigger = taskTriggerSummary(obj.trigger);
      const target = compactText(joinNonEmpty([act, goal || trigger]), 50) || toCompactValue(args);
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 15. 深度回忆 (deeprecall / deeprecall_search / deeprecall_context)
    if (toolName === "deeprecall" || toolName === "deeprecall_search") {
      const action = toolTimelineText("actionDeepRecall");
      const query = safeStringValue(obj, "query") || (typeof args === "string" ? args : "");
      const target = compactText(query || toCompactValue(args), 50);
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    if (toolName === "deeprecall_context") {
      const action = toolTimelineText("actionDeepRecall");
      const convIdx = obj.conversation_index ?? obj.conversationIndex;
      const startIdx = obj.start_index ?? obj.startIndex;
      const endIdx = obj.end_index ?? obj.endIndex;
      const range = (startIdx !== undefined && endIdx !== undefined) ? `#${startIdx}-${endIdx}` : (startIdx ? `#${startIdx}` : "");
      const target = convIdx !== undefined ? `会话 ${convIdx}${range ? ` ${range}` : ""}` : (toCompactValue(args) || toolTimelineText("missingArgs"));
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 16. 委托 (delegate)
    if (toolName === "delegate") {
      const action = toolTimelineText("actionDelegate");
      const targetAgent = delegateAgentDisplayText(safeStringValue(obj, "agent_id"));
      const content = compactText(
        safeStringValue(obj, "goal")
          || safeStringValue(obj, "task_name")
          || safeStringValue(obj, "question")
          || safeStringValue(obj, "specific_goal")
          || safeStringValue(obj, "instruction")
          // Claude Code 的 Agent 把子任务写成 description，正文在 prompt 里。
          || safeStringValue(obj, "description"),
        40,
      );
      const target = targetAgent || content || toCompactValue(args);
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 17. 记忆 (remember / recall)
    if (toolName === "remember") {
      const action = toolTimelineText("actionRemember");
      const mem = (obj.memory && typeof obj.memory === "object" ? obj.memory : {}) as Record<string, unknown>;
      const judgment = safeStringValue(mem, "judgment") || safeStringValue(obj, "judgment");
      const memType = safeStringValue(mem, "memoryType") || safeStringValue(obj, "memoryType");
      const act = safeStringValue(obj, "action");
      const target = compactText(judgment || toCompactValue(args), 50);
      const extraParts = [act, memType].filter(Boolean);
      const extra = extraParts.length > 0 ? extraParts.join(" · ") : undefined;
      return {
        action,
        summary: target,
        extra,
        text: formatFullText(action, target, undefined, extra),
      };
    }

    if (toolName === "recall") {
      const action = toolTimelineText("actionRecall");
      const query = safeStringValue(obj, "query");
      const time = safeStringValue(obj, "time");
      const target = query ? compactText(query, 50) : (time ? `时间: ${time}` : "全部可见记忆");
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 18. 网络 / 网页搜索 (fetch / websearch / tavily_*)
    if (toolName === "fetch") {
      const action = toolTimelineText("actionFetch");
      const target = safeStringValue(obj, "url") || toCompactValue(args);
      return {
        action,
        summary: compactText(target, 50),
        text: formatFullText(action, compactText(target, 50)),
      };
    }

    if (toolName === "websearch") {
      const action = toolTimelineText("actionWebSearch");
      const target = safeStringValue(obj, "query") || safeStringValue(obj, "url") || toCompactValue(args);
      return {
        action,
        summary: compactText(target, 50),
        text: formatFullText(action, compactText(target, 50)),
      };
    }

    // 19. 桌面操作 (operate)
    if (toolName === "operate") {
      const action = toolTimelineText("actionOperate");
      const script = safeStringValue(obj, "script");
      const lines = script ? script.split(/\r?\n/).map((l) => l.trim()).filter(Boolean) : [];
      let target = "";
      if (lines.length > 0) {
        target = lines.length > 1 ? `${compactText(lines[0], 40)} (${lines.length} 步)` : compactText(lines[0], 50);
      } else {
        target = toCompactValue(args) || toolTimelineText("missingArgs");
      }
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 19b. 窗口管理 (windows)
    if (toolName === "windows") {
      const action = toolTimelineText("actionWindows");
      const script = safeStringValue(obj, "script");
      const steps = script ? script.split(/\r?\n/).map((line) => line.trim()).filter(Boolean) : [];
      const describeStep = (line: string): string => {
        if (/^list\s+windows$/i.test(line)) return toolTimelineText("windowsList");
        const activateMatch = line.match(/^activate\s+window\s+id\s*=\s*(\S+)$/i);
        if (activateMatch) return toolTimelineText("windowsActivate", { id: activateMatch[1] });
        return compactText(line, 30);
      };
      const target = steps.length > 0
        ? joinNonEmpty([
            ...steps.slice(0, 2).map(describeStep),
            steps.length > 2 ? toolTimelineText("windowsMoreSteps", { count: steps.length - 2 }) : "",
          ])
        : (toCompactValue(args) || toolTimelineText("missingArgs"));
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 20. 联系人发送附件 (contact_send_files)
    if (toolName === "contact_send_files") {
      const action = toolTimelineText("actionContactSendFiles");
      const filePaths = Array.isArray(obj.file_paths) ? obj.file_paths : (Array.isArray(obj.files) ? obj.files : []);
      const fileNames = filePaths.map((p) => fileNameFromPath(p)).filter(Boolean);
      const target = fileNames.length > 0 ? compactText(fileNames.join(", "), 50) : (toCompactValue(args) || toolTimelineText("missingArgs"));
      return {
        action,
        fileExt: fileNames[0] ? extractFileExt(fileNames[0]) : undefined,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 20b. 联系人回应 (contact_reply / contact_no_reply)
    if (toolName === "contact_reply" || toolName === "contact_no_reply") {
      const isReply = toolName === "contact_reply";
      const action = toolTimelineText(isReply ? "actionContactReply" : "actionContactNoReply");
      const contact = safeTextFromRecord(obj, ["contact_name", "contact", "contact_id", "session_id", "conversation_id"]);
      const detail = isReply
        ? safeTextFromRecord(obj, ["text", "content", "message"])
        : safeTextFromRecord(obj, ["reason", "note", "text"]);
      const target = compactText(contact, 30) || toolTimelineText("contactCurrent");
      const extra = detail ? compactText(detail, 40) : undefined;
      return {
        action,
        summary: target,
        extra,
        text: formatFullText(action, target, undefined, extra),
      };
    }

    // 21. 表情收藏 (meme)
    if (toolName === "meme") {
      const action = toolTimelineText("actionMeme");
      const emotion = safeStringValue(obj, "emotion");
      const rawPath = safeStringValue(obj, "path");
      const fileName = fileNameFromPath(rawPath);
      const target = emotion ? `:${emotion}:` : (fileName || toCompactValue(args));
      return {
        action,
        summary: target,
        extra: emotion && fileName ? fileName : undefined,
        text: formatFullText(action, target),
      };
    }

    // 22. 图像生成与编辑 (image_generate / image_edit)
    if (toolName === "image_generate") {
      const action = toolTimelineText("actionImageGenerate");
      const prompt = safeStringValue(obj, "prompt") || (typeof args === "string" ? args : "");
      const resolution = safeStringValue(obj, "resolution");
      const target = compactText(prompt || toCompactValue(args), 50);
      return {
        action,
        summary: target,
        extra: resolution || undefined,
        text: formatFullText(action, target, undefined, resolution || undefined),
      };
    }

    if (toolName === "image_to_video") {
      const action = toolTimelineText("actionImageToVideo");
      const prompt = safeStringValue(obj, "prompt") || (typeof args === "string" ? args : "");
      const image = fileNameFromPath(safeStringValue(obj, "image"));
      const target = compactText(prompt || image || toCompactValue(args), 50);
      return {
        action,
        summary: target,
        extra: image || undefined,
        text: formatFullText(action, target, undefined, image || undefined),
      };
    }

    if (toolName === "image_edit") {
      const action = toolTimelineText("actionImageEdit");
      const prompt = safeStringValue(obj, "prompt") || (typeof args === "string" ? args : "");
      const images = Array.isArray(obj.images) ? obj.images : [];
      const firstImg = images[0] ? fileNameFromPath(images[0]) : "";
      const target = compactText(prompt || toCompactValue(args), 50);
      return {
        action,
        fileExt: firstImg ? extractFileExt(firstImg) : undefined,
        summary: target,
        extra: firstImg || undefined,
        text: formatFullText(action, target, undefined, firstImg || undefined),
      };
    }

    // 23. 目录与搜索 (list_dir / read_dir / find / search)
    if (toolName === "list_dir" || toolName === "read_dir") {
      const action = toolTimelineText("actionListDir");
      const rawPath = safeTextFromRecord(obj, ["path", "dir", "directory", "folder"]) || (typeof args === "string" ? args.trim() : "");
      const target = fileNameFromPath(rawPath) || rawPath || ".";
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    if (toolName === "find" || toolName === "search") {
      const action = toolTimelineText("actionSearch");
      const target = safeTextFromRecord(obj, ["pattern", "query", "path", "keyword"]) || toCompactValue(args) || toolTimelineText("missingArgs");
      return {
        action,
        summary: compactText(target, 40),
        text: formatFullText(action, compactText(target, 40)),
      };
    }

    // 24. 等待 (wait)
    if (toolName === "wait") {
      const action = toolTimelineText("actionWait");
      const ms = obj.ms ?? obj.timeout_ms ?? args;
      const target = ms !== undefined && ms !== null ? `${ms}ms` : "";
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }


    // 25. 队伍工具 (team_info / team_candidates / team_recruit / team_send / team_read / team_report)
    if (toolName === "team_info") {
      const action = toolTimelineText("actionTeamInfo");
      const scope = safeStringValue(obj, "scope");
      const target = scope === "history"
        ? toolTimelineText("teamScopeHistory")
        : toolTimelineText("teamScopeActive");
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    if (toolName === "team_candidates") {
      const action = toolTimelineText("actionTeamCandidates");
      const target = toolTimelineText("teamCandidatesSummary");
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    if (toolName === "team_recruit") {
      const action = toolTimelineText("actionTeamRecruit");
      const role = safeStringValue(obj, "role");
      const target = compactText(role || toCompactValue(args), 40);
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    if (toolName === "team_send") {
      const action = toolTimelineText("actionTeamSend");
      const role = compactText(safeStringValue(obj, "role"), 40);
      const content = compactText(safeStringValue(obj, "content") || toCompactValue(args), 40);
      const target = [role, content].filter(Boolean).join(" ");
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    if (toolName === "team_read") {
      const action = toolTimelineText("actionTeamRead");
      const role = compactText(safeStringValue(obj, "role"), 40);
      const conversationId = compactText(safeStringValue(obj, "conversation_id"), 40);
      const target = role || conversationId || toCompactValue(args);
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    if (toolName === "team_model") {
      // 两个动作展示重点不同：list 是查推荐列表，share 是推模型给队员。
      const action = toolTimelineText("actionTeamModel");
      const rawAction = String(obj.action ?? "").trim().toLowerCase();
      const summary = toolTimelineText(
        rawAction === "list" ? "actionTeamModelList" : "actionTeamModelShare",
      );
      return {
        action,
        summary,
        text: formatFullText(action, summary),
      };
    }

    if (toolName === "team_report") {
      const action = toolTimelineText("actionTeamReport");
      const target = compactText(safeStringValue(obj, "content") || toCompactValue(args), 40);
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    if (toolName === "team_dismiss_member") {
      const action = toolTimelineText("actionTeamDismissMember");
      const displayName = compactText(safeStringValue(obj, "displayName"), 40);
      const target = displayName || toCompactValue(args);
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 25b. 队伍议题看板 (kanban_upsert / kanban_list / kanban_set_plan)
    if (toolName === "kanban_upsert") {
      const issues = Array.isArray(obj.issues) ? obj.issues : [];

      if (issues.length > 0) {
        const entries = issues.map((raw) => {
          const issue = (typeof raw === "object" && raw !== null ? raw : {}) as Record<string, unknown>;
          const number = issue.number;
          const hasNumber = typeof number === "number" || (typeof number === "string" && number.trim() !== "");
          const title = compactText(safeStringValue(issue, "title"), 24);
          const status = kanbanStatusText(safeStringValue(issue, "status"));
          if (!hasNumber) {
            return { hasNumber, text: title ? `「${title}」` : toolTimelineText("kanbanNewIssue") };
          }
          if (status) return { hasNumber, text: `#${number} → ${status}` };
          return { hasNumber, text: title ? `#${number} ${title}` : `#${number}` };
        });
        const creatingOnly = entries.every((entry) => !entry.hasNumber);
        const action = entries.length > 1
          ? toolTimelineText("actionKanban")
          : toolTimelineText(creatingOnly ? "actionKanbanCreate" : "actionKanbanUpdate");
        const target = entries.length > 1
          ? `${toolTimelineText("kanbanIssueCount", { count: entries.length })} · ${entries[0].text}`
          : entries[0].text;
        return {
          action,
          summary: target,
          text: formatFullText(action, target),
        };
      }

      // 没给议题等于没做任何事，不假装成一次列表查询
      const action = toolTimelineText("actionKanban");
      const target = toolTimelineText("missingArgs");
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    if (toolName === "kanban_list") {
      const action = toolTimelineText("actionKanbanList");
      // status 必填；缺了按「全部」说，不显示空
      const status = kanbanStatusText(safeStringValue(obj, "status"));
      const assignee = compactText(safeStringValue(obj, "assignee"), 24);
      const target = status || toolTimelineText("kanbanAllStatuses");
      return {
        action,
        summary: target,
        extra: assignee || undefined,
        text: formatFullText(action, target, undefined, assignee || undefined),
      };
    }

    if (toolName === "kanban_set_plan") {
      const action = toolTimelineText("actionKanbanSetPlan");
      const number = obj.number;
      const planPath = safeStringValue(obj, "planPath") || safeStringValue(obj, "plan_path");
      const target = typeof number === "number" || (typeof number === "string" && String(number).trim() !== "")
        ? `#${number}`
        : toolTimelineText("missingArgs");
      const extra = fileNameFromPath(planPath) || undefined;
      return {
        action,
        summary: target,
        extra,
        text: formatFullText(action, target, undefined, extra),
      };
    }

    // 25c. 取用折叠的 MCP 工具 (get_tool)
    if (toolName === "get_tool") {
      const action = toolTimelineText("actionGetTool");
      const names = Array.isArray(obj.tool_names)
        ? obj.tool_names.map((item) => String(item ?? "").trim()).filter(Boolean)
        : [];
      const target = names.length > 0
        ? compactText(names.join("、"), 50)
        : (toCompactValue(args) || toolTimelineText("missingArgs"));
      return {
        action,
        summary: target,
        text: formatFullText(action, target),
      };
    }

    // 25d. 会话自动化 (automation)
    if (toolName === "automation") {
      const action = toolTimelineText("actionAutomation");
      // reload 和 get 是两件事：一个把清单读进来起停任务，一个只是拿托管入口。
      const command = safeStringValue(obj, "command").toLowerCase();
      const summary =
        command === "reload"
          ? toolTimelineText("automationReload")
          : toolTimelineText("automationGet");
      return {
        action,
        summary,
        text: formatFullText(action, summary),
      };
    }

    // 26. 浏览器工具：模型侧工具名仍是英文（browser_operate 等），
    // 直接走 MCP 兜底会在时间线上露出裸名字，这里按动作归一成中文。
    if (toolName.startsWith("browser_")) {
      const action = toolTimelineText("actionBrowser");
      const summary = browserToolActionText(toolName);
      return {
        action,
        summary,
        text: formatFullText(action, summary),
      };
    }

    // 27. 外部 / MCP 工具：统一显示「链接到 {mcp工具名}」
    const action = toolTimelineText("actionConnectMcp");
    const target = toolName;
    const compactArg = toCompactValue(args);
    return {
      action,
      summary: target,
      extra: compactArg ? compactText(compactArg, 40) : undefined,
      text: formatFullText(action, target),
    };
  }

  // 浏览器工具名 → 具体动作的中文。后缀不认识时原样回显，不编名字。
  function browserToolActionText(toolName: string): string {
    const prefix = "browser_";
    const suffix = toolName.startsWith(prefix) ? toolName.slice(prefix.length) : toolName;
    switch (suffix) {
      case "operate":
        return toolTimelineText("actionBrowserOperate");
      case "snapshot":
        return toolTimelineText("actionBrowserSnapshot");
      case "inspect":
        return toolTimelineText("actionBrowserInspect");
      case "console_logs":
        return toolTimelineText("actionBrowserConsoleLogs");
      case "network":
        return toolTimelineText("actionBrowserNetwork");
      case "set_device":
        return toolTimelineText("actionBrowserSetDevice");
      case "pick_element":
        return toolTimelineText("actionBrowserPickElement");
      default:
        return suffix;
    }
  }

  function toolCallDisplayName(toolName: string): string {
    // 外置方言先在名字层归一：`Read D:\a\b.ts` 要按「阅读」显示，不能把路径当工具名。
    const raw = normalizeExternalToolName(String(toolName || "").trim()).name;
    if (!raw) return toolTimelineText("unknownTool");

    if (raw === "read" || raw === "read_file" || raw === "read_media") return toolTimelineText("actionRead");
    if (raw === "update") return toolTimelineText("actionUpdate");
    if (raw === "write" || raw === "write_file" || raw === "create_file" || raw === "append_text") return toolTimelineText("actionWrite");
    if (raw === "delete" || raw === "delete_file") return toolTimelineText("actionDelete");
    if (raw === "move" || raw === "move_file" || raw === "rename_file") return toolTimelineText("actionMove");
    if (raw === "apply_patch") return toolTimelineText("actionPatch");
    if (raw === "exec" || raw === "shell_exec") return toolTimelineText("actionExec");
    if (raw === "code_execution") return toolTimelineText("actionCodeExecution");
    if (raw === "config" || raw === "pai_config" || raw === "configure_pai" || raw === "app_config") return toolTimelineText("actionConfig");
    if (raw === "plan") return toolTimelineText("actionPlan");
    if (raw === "list_dir" || raw === "read_dir") return toolTimelineText("actionListDir");
    if (raw === "find" || raw === "search") return toolTimelineText("actionSearch");
    if (raw === "update_todo" || raw === "todo") return toolTimelineText("actionTodo");
    if (raw === "wrap_up") return toolTimelineText("actionWrapUp");
    if (raw === "mark_chapter") return toolTimelineText("actionMarkChapter");
    if (raw === "question") return toolTimelineText("actionQuestion");
    if (raw === "create_goal" || raw === "update_goal") return toolTimelineText("actionGoal");
    if (raw === "get_session") return toolTimelineText("actionGetSession");
    if (raw === "background") return toolTimelineText("actionBackground");
    if (raw === "inform_session") return toolTimelineText("actionInformSession");
    if (raw === "task") return toolTimelineText("actionTimer");
    if (raw === "deeprecall" || raw === "deeprecall_search" || raw === "deeprecall_context") return toolTimelineText("actionDeepRecall");
    if (raw === "delegate") return toolTimelineText("actionDelegate");
    if (raw === "contact_send_files") return toolTimelineText("actionContactSendFiles");
    if (raw === "meme") return toolTimelineText("actionMeme");
    if (raw === "image_generate") return toolTimelineText("actionImageGenerate");
    if (raw === "image_edit") return toolTimelineText("actionImageEdit");
    if (raw === "image_to_video") return toolTimelineText("actionImageToVideo");
    if (raw === "remember") return toolTimelineText("actionRemember");
    if (raw === "recall") return toolTimelineText("actionRecall");
    if (raw === "fetch") return toolTimelineText("actionFetch");
    if (raw === "websearch") return toolTimelineText("actionWebSearch");
    if (raw === "operate") return toolTimelineText("actionOperate");
    if (raw.startsWith("browser_")) return toolTimelineText("actionBrowser");
    if (raw === "windows") return toolTimelineText("actionWindows");
    if (raw === "get_tool") return toolTimelineText("actionGetTool");
    if (raw === "automation") return toolTimelineText("actionAutomation");
    if (raw === "kanban_list") return toolTimelineText("actionKanbanList");
    if (raw === "kanban_set_plan") return toolTimelineText("actionKanbanSetPlan");
    if (raw === "kanban_upsert") return toolTimelineText("actionKanban");
    if (raw === "contact_reply") return toolTimelineText("actionContactReply");
    if (raw === "contact_no_reply") return toolTimelineText("actionContactNoReply");
    if (raw === "wait") return toolTimelineText("actionWait");
    if (raw === "team_info") return toolTimelineText("actionTeamInfo");
    if (raw === "team_candidates") return toolTimelineText("actionTeamCandidates");
    if (raw === "team_recruit") return toolTimelineText("actionTeamRecruit");
    if (raw === "team_send") return toolTimelineText("actionTeamSend");
    if (raw === "team_read") return toolTimelineText("actionTeamRead");
    if (raw === "team_model") return toolTimelineText("actionTeamModel");
    if (raw === "team_report") return toolTimelineText("actionTeamReport");
    if (raw === "team_dismiss_member") return toolTimelineText("actionTeamDismissMember");

    // 外部 / MCP 工具：统一使用「链接到 {toolName}」
    return `${toolTimelineText("actionConnectMcp")} ${raw}`;
  }

  function toolCallSummaryText(toolCall: { name: string; argsText: string; status?: "doing" | "done" }): string {
    const semantic = toolCallSemanticPresentation(toolCall);
    return semantic.text;
  }

  return {
    compactText,
    countTextLines,
    extractFileExt,
    extractLineRange,
    internalToolNames,
    joinNonEmpty,
    normalizeToolCallArgs,
    toolCallDisplayName,
    toolCallSemanticPresentation,
    toolCallSummaryText,
    toolTimelineText,
  };
}

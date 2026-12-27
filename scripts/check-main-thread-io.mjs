#!/usr/bin/env node
// 主线程阻塞守卫：同步 #[tauri::command] 不允许在主线程（OS 消息循环线程）上做
// 磁盘 IO / SQLite / Tantivy / 长锁 / 阻塞等待（R11）。
//
// 判定分三层：
//   1. 直接命中：同步命令的函数体内出现阻塞标记。
//   2. 间接命中：命令体内调用的函数（同一份源码里能找到定义，典型是 `xxx_inner`）
//      直接命中，或沿调用链命中（深度上限 3）。形态 B「命令壳只调 _inner」靠这一层
//      才不会被漏掉。
//   3. 调用链只认裸名调用与 `Type::func(` 关联调用，**方法调用一律跳过**
//      （`.load(`、`.clone(`、`.iter(`），不做追链。原子读 `AtomicBool::load` 曾被
//      当成对同名函数 `load` 的调用沿链误报；`.lock(` 是唯一的例外，它本身就是阻塞标记，
//      由 BLOCKING_MARKERS 直接命中，不依赖调用链。
//
// **边界（必须知道）**：函数索引按文件逐份建立，调用链分析只在本文件内找同名定义，
// **追不到跨文件调用**。典型漏网点：命令体调了定义在别的文件的 `read_config`、
// `xxx_inner`，一步就断链，表现成「不命中」。跨文件的阻塞靠豁免表里的
// `# 人工确认` 标记登记——带该标记的条目即使不命中也不判死豁免。
//
// 由此每个豁免条目落在三种状态之一，守卫都能区分：
//   命中           → 真豁免；
//   人工确认 + 名字存在 → 人工豁免（守卫追不到，但这条确实存在）；
//   名字根本不存在  → 报错（key 拼错，会静默失效，必须拦）。
//
// 截取函数体用括号计数，跳过字符串、字符、raw 字符串与注释；字符串与注释在匹配前
// 统一抹成空格，避免文案里的 "tantivy" 之类误报。
//
// 用法：
//   node scripts/check-main-thread-io.mjs            # 校验，有未豁免违规即退出码 1
//   node scripts/check-main-thread-io.mjs --list     # 只打印清单，不因违规失败
//   node scripts/check-main-thread-io.mjs --self-test# 用内嵌样例反向验证解析器
import fs from "node:fs";
import path from "node:path";

const rootDir = process.cwd();
const scanRoot = path.join(rootDir, "src-tauri", "src", "features");
const exemptionFile = path.join(
  rootDir,
  "src-tauri",
  "src",
  "features",
  "system",
  "main_thread_sync_exemptions.txt",
);

// 函数体里出现即视为「在主线程做阻塞工作」。大小写敏感，避免把普通词误判成 crate 名。
const BLOCKING_MARKERS = [
  "std::fs",
  "fs::read",
  "fs::write",
  "read_to_string",
  "read_dir",
  "write_all",
  "rusqlite",
  "tantivy",
  "memory_store_",
  "timer_store_",
  "delegate_store_",
  "conversation_service_v2",
  "state_read_config_cached",
  "state_write_config_cached",
  "blocking_save_file",
  "blocking_pick_file",
  "std::process",
  ".lock()",
  "thread::sleep",
  "block_on",
  "block_in_place",
];

const MAX_CALL_DEPTH = 3;

// 豁免表条目里带这个标记，表示「人已确认此处确实阻塞，只是守卫追不到」。
// 这类条目即使当前不命中，也不判死豁免——跨文件调用是守卫的真实盲区。
const MANUAL_CONFIRM_MARK = "人工确认";
const listOnly = process.argv.includes("--list");
const emitExemptions = process.argv.includes("--emit-exemptions");
const selfTest = process.argv.includes("--self-test");

function walk(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === "target" || entry.name === "node_modules") continue;
      walk(full, out);
    } else if (entry.name.endsWith(".rs")) {
      out.push(full);
    }
  }
  return out;
}

function lineOf(src, index) {
  let line = 1;
  for (let i = 0; i < index && i < src.length; i++) {
    if (src[i] === "\n") line++;
  }
  return line;
}

// 跳过普通字符串（"..."，含转义）、raw 字符串（r"..." / r#"..."# / br#"..."#）。
function skipString(src, i) {
  const raw = /^b?r(#*)"/.exec(src.slice(i, i + 12));
  if (raw) {
    const hashes = raw[1];
    const openEnd = i + raw[0].length;
    const close = `"${hashes}`;
    const end = src.indexOf(close, openEnd);
    return end < 0 ? src.length : end + close.length;
  }
  let j = i + 1;
  while (j < src.length) {
    if (src[j] === "\\") {
      j += 2;
      continue;
    }
    if (src[j] === '"') return j + 1;
    j++;
  }
  return src.length;
}

// 跳过字符字面量（'x' / '\n' / '}'）；其余 ' 当作生命周期，只跳过自身。
function skipCharOrLifetime(src, i) {
  const next = src[i + 1];
  if (next === undefined) return i + 1;
  if (next === "\\") {
    const end = src.indexOf("'", i + 2);
    return end < 0 ? i + 1 : end + 1;
  }
  if (src[i + 2] === "'") return i + 3;
  return i + 1;
}

// 找到函数体起点（签名后的第一个 `{`），返回索引；找不到返回 -1。
function findBodyStart(src, fnIndex) {
  let i = fnIndex;
  while (i < src.length) {
    const ch = src[i];
    if (ch === '"') {
      i = skipString(src, i);
      continue;
    }
    if (ch === "'") {
      i = skipCharOrLifetime(src, i);
      continue;
    }
    if (ch === "/" && src[i + 1] === "/") {
      const nl = src.indexOf("\n", i);
      i = nl < 0 ? src.length : nl + 1;
      continue;
    }
    if (ch === "/" && src[i + 1] === "*") {
      const end = src.indexOf("*/", i + 2);
      i = end < 0 ? src.length : end + 2;
      continue;
    }
    if (ch === "{") return i;
    if (ch === ";" || ch === "}") return -1;
    i++;
  }
  return -1;
}

// 从函数体 `{` 起做括号计数，返回函数体文本；括号不配对返回 null。
function extractBody(src, bodyStart) {
  let i = bodyStart;
  let depth = 0;
  while (i < src.length) {
    const ch = src[i];
    if (ch === '"') {
      i = skipString(src, i);
      continue;
    }
    if (ch === "'") {
      i = skipCharOrLifetime(src, i);
      continue;
    }
    if (ch === "/" && src[i + 1] === "/") {
      const nl = src.indexOf("\n", i);
      i = nl < 0 ? src.length : nl + 1;
      continue;
    }
    if (ch === "/" && src[i + 1] === "*") {
      const end = src.indexOf("*/", i + 2);
      i = end < 0 ? src.length : end + 2;
      continue;
    }
    if (ch === "{") depth++;
    else if (ch === "}") {
      depth--;
      if (depth === 0) return src.slice(bodyStart, i + 1);
    }
    i++;
  }
  return null;
}

// 把字符串与注释内容替换为空格（保留长度与换行），用于标记匹配。
function maskNonCode(src) {
  const chars = src.split("");
  let i = 0;
  const blank = (from, to) => {
    for (let k = from; k < to && k < chars.length; k++) {
      if (chars[k] !== "\n") chars[k] = " ";
    }
  };
  while (i < src.length) {
    const ch = src[i];
    if (ch === '"') {
      const end = skipString(src, i);
      blank(i + 1, end - 1);
      i = end;
      continue;
    }
    if (ch === "'") {
      const end = skipCharOrLifetime(src, i);
      if (end > i + 1) blank(i + 1, end - 1);
      i = end;
      continue;
    }
    if (ch === "/" && src[i + 1] === "/") {
      const nl = src.indexOf("\n", i);
      const end = nl < 0 ? src.length : nl;
      blank(i, end);
      i = end;
      continue;
    }
    if (ch === "/" && src[i + 1] === "*") {
      const end = src.indexOf("*/", i + 2);
      const stop = end < 0 ? src.length : end + 2;
      blank(i, stop);
      i = stop;
      continue;
    }
    i++;
  }
  return chars.join("");
}

// ── 主线程回调（on_window_event / on_tray_icon_event / on_menu_event / setup）──
//
// 这些闭包不带 #[tauri::command]，但同样跑在消息循环线程上：在里面写一句 `fs::read`
// 或 `.lock()`，与同步命令里写是同一个病。判定沿用同一份 BLOCKING_MARKERS 与调用链。

// 关掉「交给别的线程跑」的闭包体：`std::thread::spawn(move || { … })`、
// `std::thread::Builder::new().name(..).spawn(move || { … })`。
// 这些体里的磁盘访问发生在那个线程上，不算主线程阻塞——托盘动作正是这么做的。
function blankThreadSpawnClosures(masked) {
  const chars = masked.split("");
  const blank = (from, to) => {
    for (let k = from; k < to && k < chars.length; k++) {
      if (chars[k] !== "\n") chars[k] = " ";
    }
  };
  const spawnRe = /\bspawn\s*\(/g;
  let match;
  while ((match = spawnRe.exec(masked)) !== null) {
    // 只认 std::thread 的 spawn：往前找最近的 Builder/spawn 起点（Builder::new()...spawn 也算）。
    const lookbackStart = Math.max(0, match.index - 400);
    const lookback = masked.slice(lookbackStart, match.index);
    const threadMarker = [...lookback.matchAll(/\b(?:std::)?thread::(?:Builder|spawn)\b/g)].pop();
    if (!threadMarker) continue;
    const receiverStart = lookbackStart + threadMarker.index;
    const open = masked.indexOf("(", match.index);
    const close = matchingDelimiter(masked, open, "(", ")");
    if (close < 0) continue;
    // 连 Builder 链一起抹掉：`.new()` / `.name()` 是通用短名，留着会被调用链
    // 当成对同名自由函数的调用，撞上别处的阻塞 `new` 造成误报。
    blank(receiverStart, open);
    for (let i = open; i < close; i++) {
      if (masked[i] !== "{") continue;
      const end = matchingDelimiter(masked, i, "{", "}");
      if (end < 0 || end > close) continue;
      blank(i + 1, end); // 保留花括号本身，括号计数才不会错位
      i = end;
    }
  }
  return chars.join("");
}

// 窗口原语：改窗口自身状态，不碰磁盘/数据库/长锁。
// 名字被抹掉后，即使将来某个方法名与某个读文件的自由函数重名，也不会被算成命中。
const WINDOW_PRIMITIVE_CALLS = new Set([
  "hide",
  "show",
  "set_visible",
  "set_focus",
  "set_size",
  "set_position",
  "set_min_size",
  "set_max_size",
  "set_resizable",
  "set_always_on_top",
  "set_skip_taskbar",
  "set_decorations",
  "set_shadow",
  "set_ignore_cursor_events",
  "set_title",
  "set_fullscreen",
  "is_fullscreen",
  "is_maximized",
  "is_minimized",
  "is_visible",
  "maximize",
  "minimize",
  "unminimize",
  "center",
  "start_dragging",
  "prevent_close",
  "inner_size",
  "outer_size",
  "outer_position",
  "inner_position",
  "scale_factor",
  "current_monitor",
  "primary_monitor",
  "available_monitors",
  "get_webview_window",
]);

function blankWindowPrimitives(masked) {
  const names = [...WINDOW_PRIMITIVE_CALLS].join("|");
  return masked.replace(new RegExp(`\\b(${names})\\s*\\(`, "g"), (full, name) =>
    " ".repeat(name.length) + full.slice(name.length),
  );
}

// 四类跑在消息循环线程上的回调注册点。
const CALLBACK_PATTERNS = [
  { kind: "on_window_event", re: /\.on_window_event\s*\(/g },
  { kind: "on_tray_icon_event", re: /\.on_tray_icon_event\s*\(/g },
  { kind: "on_menu_event", re: /\.on_menu_event\s*\(/g },
  { kind: "setup", re: /\.setup\s*\(/g },
];

// 找到与 openIndex 处定界符配对的那个（源码已 mask 过字符串与注释，直接数即可）。
function matchingDelimiter(src, openIndex, open, close) {
  if (openIndex < 0 || src[openIndex] !== open) return -1;
  let depth = 0;
  for (let i = openIndex; i < src.length; i++) {
    if (src[i] === open) depth++;
    else if (src[i] === close) {
      depth--;
      if (depth === 0) return i;
    }
  }
  return -1;
}

// 从注册点的 `(` 起找闭包体起点：第一个 `{` 就是闭包体
// （`.setup(move |app| {`、`.on_menu_event(|app, event| {`、`move |event| match event {`）。
function findClosureBodyStart(src, parenIndex) {
  let i = parenIndex;
  while (i < src.length) {
    const ch = src[i];
    if (ch === '"') {
      i = skipString(src, i);
      continue;
    }
    if (ch === "'") {
      i = skipCharOrLifetime(src, i);
      continue;
    }
    if (ch === "/" && src[i + 1] === "/") {
      const nl = src.indexOf("\n", i);
      i = nl < 0 ? src.length : nl + 1;
      continue;
    }
    if (ch === "/" && src[i + 1] === "*") {
      const end = src.indexOf("*/", i + 2);
      i = end < 0 ? src.length : end + 2;
      continue;
    }
    if (ch === "{") return i;
    if (ch === ")") return -1; // 参数列表都收尾了还没见到闭包体
    i++;
  }
  return -1;
}

// 解析一个文件里四类回调，返回 [{kind, seq, line, body}]。
// seq 是该文件里同类回调的序号（从 1 起），豁免 key 用它定位：`path:on_window_event@2`。
function scanMainThreadCallbacks(src) {
  const found = [];
  const counts = new Map();
  for (const { kind, re } of CALLBACK_PATTERNS) {
    re.lastIndex = 0;
    let match;
    while ((match = re.exec(src)) !== null) {
      const parenIndex = match.index + match[0].length - 1;
      const bodyStart = findClosureBodyStart(src, parenIndex);
      if (bodyStart < 0) continue;
      const body = extractBody(src, bodyStart);
      if (body === null) continue;
      const seq = (counts.get(kind) ?? 0) + 1;
      counts.set(kind, seq);
      found.push({ kind, seq, line: lineOf(src, match.index), body });
    }
  }
  return found;
}

const CALLBACK_HINTS = CALLBACK_PATTERNS.map(({ kind }) => `.${kind}(`);

// 解析一个文件里所有 fn（含 async），返回 [{name, line, isAsync, body}]。
function scanAllFunctions(src) {
  const functions = [];
  const fnRe = /(^|\n)\s*(?:pub(?:\([^)]*\))?\s+)?(async\s+)?(?:unsafe\s+)?fn\s+([A-Za-z0-9_]+)/g;
  let match;
  while ((match = fnRe.exec(src)) !== null) {
    const isAsync = Boolean(match[2]);
    const name = match[3];
    const fnIndex = match.index + match[0].indexOf("fn");
    const bodyStart = findBodyStart(src, fnIndex);
    if (bodyStart < 0) continue;
    const body = extractBody(src, bodyStart);
    if (body === null) continue;
    functions.push({ name, line: lineOf(src, fnIndex), isAsync, body });
  }
  return functions;
}

// 解析一个文件里所有同步 #[tauri::command]，返回 [{name, line, body}]。
function scanSyncCommands(src) {
  const commands = [];
  const attr = /#\[tauri::command\]/g;
  let match;
  while ((match = attr.exec(src)) !== null) {
    let cursor = match.index + match[0].length;
    let fnIndex = -1;
    let isAsync = false;
    const windowEnd = Math.min(src.length, cursor + 800);
    while (cursor < windowEnd) {
      while (cursor < windowEnd && /\s/.test(src[cursor])) cursor++;
      if (src.startsWith("async", cursor) && /\s/.test(src[cursor + 5] ?? " ")) {
        isAsync = true;
        cursor += 5;
        continue;
      }
      if (src.startsWith("fn", cursor) && /[\s(]/.test(src[cursor + 2] ?? " ")) {
        fnIndex = cursor;
        break;
      }
      if (src[cursor] === "#" && src[cursor + 1] === "[") {
        let depth = 0;
        while (cursor < windowEnd) {
          if (src[cursor] === "[") depth++;
          else if (src[cursor] === "]") {
            depth--;
            if (depth === 0) {
              cursor++;
              break;
            }
          }
          cursor++;
        }
        continue;
      }
      if (src[cursor] === "/" && src[cursor + 1] === "/") {
        const nl = src.indexOf("\n", cursor);
        cursor = nl < 0 ? windowEnd : nl + 1;
        continue;
      }
      break;
    }
    if (fnIndex < 0 || isAsync) continue;
    const nameMatch = /^fn\s+([A-Za-z0-9_]+)/.exec(src.slice(fnIndex, fnIndex + 200));
    if (!nameMatch) continue;
    const bodyStart = findBodyStart(src, fnIndex);
    if (bodyStart < 0) continue;
    const body = extractBody(src, bodyStart);
    if (body === null) continue;
    commands.push({ name: nameMatch[1], line: lineOf(src, fnIndex), body });
  }
  return commands;
}

// 通用日志设施：几乎每个命令都会调，内部只有一条极短的缓冲锁，不构成业务阻塞。
// 不放进调用链索引，否则「经=runtime_log_info」会把 .lock() 噪声扩散到所有命令。
const LIGHTWEIGHT_INFRA_FUNCTIONS = new Set([
  "runtime_log_info",
  "runtime_log_warn",
  "runtime_log_error",
  "runtime_log_debug",
  "runtime_log_switch_to_cli_file_logger",
]);

// 全库函数索引：name -> [{isAsync, masked}]
function buildFunctionIndex(files) {
  const index = new Map();
  // 另收一份「所有出现过的 fn 名字」，不排除轻量设施函数：
  // 人工确认条目的 key 存在性校验要用完整集合，否则日志函数之类的名字会被误判成打错字。
  const definedNames = new Set();
  for (const file of files) {
    const src = fs.readFileSync(file, "utf8");
    if (!src.includes("fn ")) continue;
    for (const fn of scanAllFunctions(src)) {
      definedNames.add(fn.name);
      if (LIGHTWEIGHT_INFRA_FUNCTIONS.has(fn.name)) continue;
      const masked = maskNonCode(fn.body);
      if (!index.has(fn.name)) index.set(fn.name, []);
      index.get(fn.name).push({
        isAsync: fn.isAsync,
        masked,
        // 回调扫描专用：把 std::thread::spawn 出去的闭包体抹掉，
        // 「命令只投递、真正干活在线程里」这类函数才不会沿链误报。
        maskedOffThread: blankThreadSpawnClosures(masked),
      });
    }
  }
  return { index, definedNames };
}

// 人类可读的「这个名字在源码里出现过吗」兜底：有定义最好，只有调用也算。
//
// 只做名字比对，不做类型解析：同名重载、trait 方法与同名自由函数都会被当成同一个名字，
// 这正是想要的宽松口径——这里要拦的是「key 拼错」，不是「名字有歧义」。
function nameAppearsInSource(files, name) {
  if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(name)) return false;
  const callRe = new RegExp(`(^|[^A-Za-z0-9_])${name}\\s*\\(`);
  for (const file of files) {
    const src = fs.readFileSync(file, "utf8");
    if (callRe.test(src)) return true;
  }
  return false;
}

function directMarkers(masked) {
  return BLOCKING_MARKERS.filter((marker) => masked.includes(marker));
}

// 沿调用链判断：命令体直接命中，或它调用的同步函数命中（深度上限）。
// bodyKey 让调用方选择用哪一版函数体：命令扫描用 `masked`，
// 回调扫描用 `maskedOffThread`（std::thread::spawn 出去的闭包体已抹掉）。
function resolveBlocking(masked, index, depth, visited, bodyKey = "masked") {
  const own = directMarkers(masked);
  if (own.length > 0) return { markers: own, via: [] };
  if (depth <= 0) return { markers: [], via: [] };
  // 只认裸名调用与 `Type::func(`：前缀排除 `.`，方法调用不进调用链。
  // `.lock(` 不受影响——它本身就是 BLOCKING_MARKERS 里的一条，直接命中即可。
  const callRe = /(^|[^A-Za-z0-9_.])([A-Za-z_][A-Za-z0-9_]*)\s*\(/g;
  let match;
  const via = new Set();
  const markers = new Set();
  while ((match = callRe.exec(masked)) !== null) {
    const callee = match[2];
    if (visited.has(callee)) continue;
    const defs = index.get(callee);
    if (!defs) continue;
    visited.add(callee);
    for (const def of defs) {
      if (def.isAsync) continue; // 调用异步函数不构成主线程阻塞
      const result = resolveBlocking(def[bodyKey], index, depth - 1, visited, bodyKey);
      if (result.markers.length > 0) {
        result.markers.forEach((m) => markers.add(m));
        via.add(callee);
      }
    }
  }
  return { markers: [...markers], via: [...via] };
}

function loadExemptions() {
  const map = new Map();
  if (!fs.existsSync(exemptionFile)) return map;
  const lines = fs.readFileSync(exemptionFile, "utf8").split(/\r?\n/);
  for (const raw of lines) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const hashIndex = line.indexOf("#");
    const key = (hashIndex < 0 ? line : line.slice(0, hashIndex)).trim();
    if (!key) continue;
    const comment = hashIndex < 0 ? "" : line.slice(hashIndex + 1);
    // 人工确认的条目由人担保「确实阻塞，只是守卫追不到」，不参与死豁免判定。
    map.set(key, { manual: comment.includes(MANUAL_CONFIRM_MARK) });
  }
  return map;
}

function relativeKey(file, fnName) {
  return `${path.relative(rootDir, file).replace(/\\/g, "/")}:${fnName}`;
}

function checkSource(file, src, index) {
  const hits = [];
  for (const command of scanSyncCommands(src)) {
    const masked = maskNonCode(command.body);
    const { markers, via } = resolveBlocking(masked, index, MAX_CALL_DEPTH, new Set());
    if (markers.length === 0) continue;
    hits.push({
      key: relativeKey(file, command.name),
      file: path.relative(rootDir, file).replace(/\\/g, "/"),
      line: command.line,
      name: command.name,
      markers,
      via,
    });
  }
  return hits;
}

// 回调扫描：同一套标记与调用链，但函数体用「已抹掉 spawn 闭包」的那一版，
// 并把窗口原语的名字抹掉（改窗口状态不是阻塞）。
function checkCallbacks(file, src, index) {
  const hits = [];
  for (const cb of scanMainThreadCallbacks(src)) {
    const masked = blankWindowPrimitives(blankThreadSpawnClosures(maskNonCode(cb.body)));
    const { markers, via } = resolveBlocking(
      masked,
      index,
      MAX_CALL_DEPTH,
      new Set(),
      "maskedOffThread",
    );
    if (markers.length === 0) continue;
    hits.push({
      key: relativeKey(file, `${cb.kind}@${cb.seq}`),
      file: path.relative(rootDir, file).replace(/\\/g, "/"),
      line: cb.line,
      name: `${cb.kind}@${cb.seq}`,
      markers,
      via,
      callback: true,
    });
  }
  return hits;
}

function selfTestRun() {
  const sample = `
#[tauri::command]
fn leaky(state: State<'_, AppState>) -> Result<String, String> {
    let text = "{ 不是函数结束 }";
    let _ = std::fs::read_to_string("/tmp/x").unwrap();
    Ok(text.to_string())
}

fn helper_inner(state: &AppState) -> Result<Vec<String>, String> {
    memory_store_list_memories(&state.data_path)
}

#[tauri::command]
fn shell_only(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    helper_inner(state.inner())
}

#[tauri::command]
async fn good(state: State<'_, AppState>) -> Result<String, String> {
    let app_state = state.inner().clone();
    offload_blocking("good", move || Ok("ok".to_string())).await
}

#[tauri::command]
fn pure_getter() -> String {
    // 注释里提到 tantivy 不该算命中
    "tantivy".to_string()
}

// 方法调用不该进调用链：这里有个同名函数 load，它读文件。
// 若解析器把 probe.load( 当成调用，atomic_getter 会被误报成经 load 命中 std::fs。
fn load() -> String {
    std::fs::read_to_string("/tmp/atomic").unwrap()
}

#[tauri::command]
fn atomic_getter(probe: &AtomicProbe) -> bool {
    probe.load(Ordering::Acquire)
}
`;
  const index = new Map();
  for (const fn of scanAllFunctions(sample)) {
    if (!index.has(fn.name)) index.set(fn.name, []);
    index.get(fn.name).push({
      isAsync: fn.isAsync,
      masked: maskNonCode(fn.body),
      maskedOffThread: blankThreadSpawnClosures(maskNonCode(fn.body)),
    });
  }
  const hits = checkSource(
    path.join(rootDir, "src-tauri", "src", "features", "__selftest__.rs"),
    sample,
    index,
  );
  const leaky = hits.find((h) => h.name === "leaky");
  const shell = hits.find((h) => h.name === "shell_only");
  const ok =
    hits.length === 2 &&
    leaky?.markers.includes("std::fs") &&
    shell?.via.includes("helper_inner") &&
    !hits.some((h) => h.name === "good" || h.name === "pure_getter") &&
    // 方法调用不进调用链：`.load(` 不能被当成对同名函数 `load` 的调用。
    !hits.some((h) => h.name === "atomic_getter");

  // 主线程回调样例：菜单回调里读文件必须报红；托盘经 std::thread 投递、
  // 窗口回调只用窗口原语、setup 只显示窗口，都不许报。
  const callbackSample = `
fn mark_dirty(label: &str) {
    let _ = label;
}

// 同名自由函数：std::thread::Builder::new() 不得撞到它。
fn new() -> String {
    std::fs::read_to_string("/tmp/decoy").unwrap()
}

fn dispatch_off_thread(action: &str) {
    let _ = std::thread::Builder::new()
        .name("tray".to_string())
        .spawn(move || {
            let _ = std::fs::read_to_string("/tmp/tray").unwrap();
        });
}

fn attach(window: &tauri::WebviewWindow) {
    let _ = window.on_window_event(move |event| match event {
        tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_) => {
            mark_dirty(window.label());
        }
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = window.hide();
        }
        _ => {}
    });
}

fn build_tray() {
    TrayIconBuilder::with_id("main")
        .on_tray_icon_event(|tray, event| {
            let _ = event;
            dispatch_off_thread("left_click");
        })
        .on_menu_event(|app, event| {
            let _ = app;
            let _ = std::fs::read_to_string("/tmp/menu").unwrap();
        });
}

fn bootstrap() {
    tauri::Builder::default()
        .setup(move |app| {
            let _ = app.get_webview_window("main").map(|window| {
                let _ = window.show();
            });
            Ok(())
        });
}
`;
  const callbackIndex = new Map();
  for (const fn of scanAllFunctions(callbackSample)) {
    if (!callbackIndex.has(fn.name)) callbackIndex.set(fn.name, []);
    callbackIndex.get(fn.name).push({
      isAsync: fn.isAsync,
      masked: maskNonCode(fn.body),
      maskedOffThread: blankThreadSpawnClosures(maskNonCode(fn.body)),
    });
  }
  const callbackHits = checkCallbacks(
    path.join(rootDir, "src-tauri", "src", "features", "__selftest_callbacks__.rs"),
    callbackSample,
    callbackIndex,
  );
  const callbackNames = callbackHits.map((h) => h.name).sort();
  const callbacksOk =
    callbackNames.length === 1 && callbackNames[0] === "on_menu_event@1";

  if (!ok || !callbacksOk) {
    console.error(
      "[main-thread-guard] self-test 失败，解析器或标记表不可信：",
      { commandHits: hits, callbackHits },
    );
    process.exit(1);
  }
  console.log(
    "[main-thread-guard] self-test 通过：直接命中 1 处（leaky）、经 _inner 间接命中 1 处（shell_only）；async 命令、字符串与注释、方法调用（.load）均未误报。回调侧：菜单回调读文件被抓（on_menu_event@1），托盘经 std::thread 投递、窗口原语、setup 显示窗口均未误报",
  );
}

function main() {
  if (selfTest) {
    selfTestRun();
    return;
  }
  if (!fs.existsSync(scanRoot)) {
    console.error(`[main-thread-guard] 扫描目录不存在：${scanRoot}`);
    process.exit(2);
  }
  const exemptions = loadExemptions();
  const files = walk(scanRoot);
  const { index, definedNames } = buildFunctionIndex(files);
  const allHits = [];
  for (const file of files) {
    const src = fs.readFileSync(file, "utf8");
    if (src.includes("#[tauri::command]")) {
      allHits.push(...checkSource(file, src, index));
    }
    if (CALLBACK_HINTS.some((hint) => src.includes(hint))) {
      allHits.push(...checkCallbacks(file, src, index));
    }
  }

  const commandHits = allHits.filter((hit) => !hit.callback);
  const callbackHits = allHits.filter((hit) => hit.callback);
  const violations = allHits.filter((hit) => !exemptions.has(hit.key));

  if (emitExemptions) {
    const sorted = [...allHits].sort(
      (a, b) => a.file.localeCompare(b.file) || a.line - b.line,
    );
    for (const hit of sorted) {
      const via = hit.via.length > 0 ? ` 经=${hit.via.join(",")}` : "";
      console.log(`${hit.key}  # 待迁移（尚未撤出主线程）：命中=${hit.markers.join(",")}${via}`);
    }
    return;
  }
  const hitKeys = new Set(allHits.map((hit) => hit.key));
  // 人工确认的条目不算死豁免：它们代表「跨文件调用守卫追不到」，而不是「已经不需要了」。
  const deadExemptions = [...exemptions.entries()]
    .filter(([key, meta]) => !hitKeys.has(key) && !meta.manual)
    .map(([key]) => key);
  const manualExemptions = [...exemptions.entries()].filter(([, meta]) => meta.manual);

  // 人工确认条目的 key 存在性校验：函数名在源码里既无定义、也无调用，说明 key 拼错了。
  // 这类条目既不命中、又不判死豁免，不校验就等于静默失效。
  const unresolvedManual = manualExemptions
    .map(([key]) => key)
    .filter((key) => {
      const name = key.slice(key.lastIndexOf(":") + 1).trim();
      return !definedNames.has(name) && !nameAppearsInSource(files, name);
    });

  const byFile = new Map();
  for (const hit of violations) {
    byFile.set(hit.file, (byFile.get(hit.file) ?? 0) + 1);
  }

  console.log(
    `[main-thread-guard] 扫描 ${files.length} 个文件；同步 #[tauri::command] 违规 ${violations.filter((hit) => !hit.callback).length} 处（已豁免 ${commandHits.filter((hit) => exemptions.has(hit.key)).length} 条，其中人工确认 ${manualExemptions.length} 条，死豁免 ${deadExemptions.length} 条）；主线程回调（on_window_event / on_tray_icon_event / on_menu_event / setup）${callbackHits.length} 处命中，未豁免 ${violations.filter((hit) => hit.callback).length} 处`,
  );
  if (byFile.size > 0) {
    console.log("按文件：");
    for (const [file, count] of [...byFile.entries()].sort((a, b) => b[1] - a[1])) {
      console.log(`  ${count.toString().padStart(3)}  ${file}`);
    }
    console.log("明细（未豁免）：");
    for (const hit of violations.sort((a, b) => a.file.localeCompare(b.file) || a.line - b.line)) {
      const via = hit.via.length > 0 ? `  经=${hit.via.join(",")}` : "";
      console.log(`  ${hit.file}:${hit.line} ${hit.name}  命中=${hit.markers.join(",")}${via}`);
    }
  }
  if (deadExemptions.length > 0) {
    console.log("死豁免（豁免表里有、当前已不命中，请删除）：");
    for (const key of deadExemptions) console.log(`  ${key}`);
  }
  if (unresolvedManual.length > 0) {
    console.log("人工确认条目对不上（函数名在源码里既无定义也无调用，疑似 key 打错后静默失效）：");
    for (const key of unresolvedManual) console.log(`  ${key}`);
  }

  const failed =
    violations.length > 0 || deadExemptions.length > 0 || unresolvedManual.length > 0;
  if (failed && !listOnly) process.exit(1);
}

main();

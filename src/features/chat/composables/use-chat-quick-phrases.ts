import { computed, ref } from "vue";
import { invokeTauri } from "../../../services/tauri-api";

/**
 * 快捷短语：输入框里按 Tab 弹出的候选，选中后把 `prompt` 拼进输入框。
 *
 * 数据存在 `state.sqlite` 的 `runtime_state` 表、键 `instruction_presets`
 * ——这是该功能被删除前就在用的键，历史短语因此不需要迁移。
 * 写入一律整表覆盖：增删改都在这里算完最终数组，后端只负责存取。
 */
export type QuickPhrase = {
  id: string;
  name: string;
  prompt: string;
};

/** 一条短语的可见文本：名称只是给人认的标签，真正拼进输入框的是 `prompt`。 */
export type QuickPhraseDraft = {
  name: string;
  prompt: string;
};

/** 存取抽象：默认走 Tauri 命令，测试与 Web 宿主可以换成别的实现。 */
export type QuickPhraseStore = {
  read: () => Promise<QuickPhrase[]>;
  write: (phrases: QuickPhrase[]) => Promise<void>;
};

const QUICK_PHRASE_ID_PREFIX = "instruction-";

/** id 沿用删除前的格式 `instruction-<base36 时间戳>-<base36 随机>`，不与历史条目撞键。 */
export function createQuickPhraseId(now: number = Date.now(), random: () => number = Math.random): string {
  const stamp = Math.max(0, Math.floor(now)).toString(36);
  const salt = Math.floor(random() * 36 ** 6)
    .toString(36)
    .padStart(4, "0");
  return `${QUICK_PHRASE_ID_PREFIX}${stamp}-${salt}`;
}

/** 读回来的数据一律当外部输入：缺字段给空串、没正文的条目直接丢。 */
export function normalizeQuickPhrases(raw: unknown): QuickPhrase[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const out: QuickPhrase[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const record = item as Record<string, unknown>;
    const id = String(record.id ?? "").trim();
    const name = String(record.name ?? "").trim();
    const prompt = String(record.prompt ?? "").trim();
    if (!prompt) continue;
    const key = id || createQuickPhraseId();
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ id: key, name, prompt });
  }
  return out;
}

/**
 * 选中一条短语后要写进输入框的文本。
 *
 * 输入框里已经有字时用空行拼接——旧版就是这个语义，拼出来的是一段新段落而不是续写。
 */
export function buildQuickPhraseInput(currentText: string, prompt: string): string {
  const current = String(currentText ?? "");
  const next = String(prompt ?? "").trim();
  if (!next) return current;
  if (!current) return next;
  return `${current}\n\n${next}`;
}

const defaultStore: QuickPhraseStore = {
  // 宿主差异交给 tauri-api 适配层判断：Web 宿主没有这条命令，会由它直接拒绝，
  // 业务代码不自己探测运行平台（传输边界守卫盯着这一条）。
  read: async () => normalizeQuickPhrases(await invokeTauri<unknown>("get_quick_phrases")),
  write: async (phrases: QuickPhrase[]) => {
    await invokeTauri("save_quick_phrases", { phrases });
  },
};

export function useChatQuickPhrases(store: QuickPhraseStore = defaultStore) {
  const phrases = ref<QuickPhrase[]>([]);
  const loading = ref(false);
  const saving = ref(false);
  const lastError = ref("");

  const isEmpty = computed(() => phrases.value.length === 0);

  async function load(): Promise<void> {
    if (loading.value) return;
    loading.value = true;
    lastError.value = "";
    try {
      phrases.value = normalizeQuickPhrases(await store.read());
    } catch (error) {
      // 读失败按空列表处理：快捷短语是输入框的辅助，坏掉不能连累打字。
      phrases.value = [];
      lastError.value = error instanceof Error ? error.message : String(error);
    } finally {
      loading.value = false;
    }
  }

  /** 先改内存态再写盘：写失败时把列表回滚，避免界面显示的和存下来的不一样。 */
  async function commit(next: QuickPhrase[]): Promise<boolean> {
    const previous = phrases.value;
    phrases.value = next;
    saving.value = true;
    lastError.value = "";
    try {
      await store.write(next);
      return true;
    } catch (error) {
      phrases.value = previous;
      lastError.value = error instanceof Error ? error.message : String(error);
      return false;
    } finally {
      saving.value = false;
    }
  }

  async function add(draft: QuickPhraseDraft): Promise<boolean> {
    const prompt = String(draft.prompt ?? "").trim();
    if (!prompt) return false;
    const item: QuickPhrase = {
      id: createQuickPhraseId(),
      name: String(draft.name ?? "").trim(),
      prompt,
    };
    return commit([...phrases.value, item]);
  }

  async function update(id: string, draft: QuickPhraseDraft): Promise<boolean> {
    const target = String(id ?? "").trim();
    const prompt = String(draft.prompt ?? "").trim();
    if (!target || !prompt) return false;
    if (!phrases.value.some((item) => item.id === target)) return false;
    return commit(
      phrases.value.map((item) =>
        item.id === target
          ? { ...item, name: String(draft.name ?? "").trim(), prompt }
          : item,
      ),
    );
  }

  async function remove(id: string): Promise<boolean> {
    const target = String(id ?? "").trim();
    if (!target) return false;
    const next = phrases.value.filter((item) => item.id !== target);
    if (next.length === phrases.value.length) return false;
    return commit(next);
  }

  return {
    phrases,
    loading,
    saving,
    lastError,
    isEmpty,
    load,
    add,
    update,
    remove,
  };
}

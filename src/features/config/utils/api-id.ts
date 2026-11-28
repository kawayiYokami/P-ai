/**
 * 新增供应商 / 模型时的 id 尾巴。
 *
 * 原来直接用 `Date.now()`：一次保存的循环在同一毫秒内跑完，多个新模型必然拿到同一个 id，
 * 写盘按 id 对齐时会把几条模型塌成一条——用户真实配置里已经出现过 7 条共用一个 id 的情况。
 *
 * 这里给时间戳补三位自增序号：同一毫秒内连续调用不重复，跨毫秒也保持单调递增；
 * 序号满 1000 就把时间戳本身往后推一格，保证「(时间戳, 序号) 组合唯一」始终成立。
 * 输出是纯数字，不带分隔符，id 长度只比原来多三位，进会话引用也还看得清。
 */
const SEQUENCE_LIMIT = 1000;

let lastStamp = 0;
let lastSequence = -1;

export function nextApiIdSeed(now: number = Date.now()): string {
  if (now <= lastStamp) {
    lastSequence += 1;
    if (lastSequence >= SEQUENCE_LIMIT) {
      lastStamp += 1;
      lastSequence = 0;
    }
  } else {
    lastStamp = now;
    lastSequence = 0;
  }
  return `${lastStamp}${String(lastSequence).padStart(3, "0")}`;
}

/** 测试用：把生成器复位，避免用例之间互相影响。 */
export function resetApiIdSeedForTests(): void {
  lastStamp = 0;
  lastSequence = -1;
}

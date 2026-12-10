const DELEGATE_DB_FILE_NAME: &str = "delegate_store.db";
const DELEGATE_STATUS_RUNNING: &str = "running";
const DELEGATE_STATUS_DELIVERED: &str = "delivered";
const DELEGATE_STATUS_COMPLETED: &str = "completed";
const DELEGATE_STATUS_FAILED: &str = "failed";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DelegateEntry {
    delegate_id: String,
    kind: String,
    conversation_id: String,
    #[serde(default)]
    parent_delegate_id: Option<String>,
    source_agent_id: String,
    target_agent_id: String,
    title: String,
    #[serde(default)]
    why: String,
    #[serde(default)]
    goal: String,
    #[serde(default)]
    todo: String,
    /// 委托正文：模型写好的 prompt 原样落这一列。
    /// 旧行（本列还不存在时建的）由 store 层用 `goal` 回填，上层只认本字段。
    #[serde(default)]
    prompt: String,
    notify_assistant_when_done: bool,
    call_stack: Vec<String>,
    status: String,
    created_at: String,
    updated_at: String,
    #[serde(default)]
    delivered_at: Option<String>,
    #[serde(default)]
    completed_at: Option<String>,
}

#[derive(Debug, Clone)]
struct DelegateCreateInput {
    kind: String,
    conversation_id: String,
    parent_delegate_id: Option<String>,
    source_agent_id: String,
    target_agent_id: String,
    title: String,
    why: String,
    goal: String,
    todo: String,
    /// 模型链写这里；用户链（写 why / goal / todo 的那六处）留空，靠读层用 `goal` 回填。
    prompt: String,
    notify_assistant_when_done: bool,
    call_stack: Vec<String>,
}

/// 内部入口把正文写进 `prompt`：按给定顺序拼接非空段，段间空一行。
///
/// 任务书只读 `prompt`，读层回填（`prompt` 空时取 `goal`）只服务历史遗留行；
/// 内部入口自己知道正文是几段什么内容，直接拼成成品正文，不再依赖回填。
fn delegate_prompt_from_parts(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

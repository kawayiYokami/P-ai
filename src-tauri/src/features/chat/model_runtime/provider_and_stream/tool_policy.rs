// ==================== 内置工具统一策略表 ====================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuiltinToolPermissionClass {
    PermissionControlled,
    SystemExempt,
    LocalConversationExempt,
    ContactCapabilityExempt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuiltinToolRuntimeScope {
    Any,
    LocalConversation,
    /// 最严一档：仅 `chat` 主会话，连追问会话（side_chat）与队员会话都不放行。
    /// 本函数只拿到 `local_conversation` 布尔值，判不了 kind 本身，
    /// 因此这一档在这里一律放行，真正的严判在 `RuntimeToolPolicy::tool_unavailable_reason`。
    LocalMainChatOnly,
    DeepRecallDelegate,
    ResolvedTimerConversation,
    BoundQqContact,
    BoundContactWithFileSending,
    NotRemoteGroup,
    NeverAttach,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RuntimeToolOriginScope {
    Local,
    RemotePrivate,
    RemoteGroup,
    RemoteUnknown,
    Unknown,
}

impl Default for RuntimeToolOriginScope {
    fn default() -> Self {
        Self::Unknown
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BuiltinToolPolicy {
    id: &'static str,
    permission_class: BuiltinToolPermissionClass,
    runtime_scope: BuiltinToolRuntimeScope,
    prompt_rule_id: Option<&'static str>,
    visible_in_permission_lists: bool,
}

const DEFAULT_BUILTIN_TOOL_POLICY: BuiltinToolPolicy = BuiltinToolPolicy {
    id: "",
    permission_class: BuiltinToolPermissionClass::PermissionControlled,
    runtime_scope: BuiltinToolRuntimeScope::Any,
    prompt_rule_id: None,
    visible_in_permission_lists: true,
};

const BUILTIN_TOOL_POLICY_TABLE: &[BuiltinToolPolicy] = &[
    BuiltinToolPolicy {
        id: "fetch",
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "websearch",
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "operate",
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "windows",
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "read",
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "read_file",
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "read_media",
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "exec",
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: Some("exec"),
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    // background 是 exec 的伴生工具（同会话作用域）：与 exec 共用 prompt rule 与 origin 门槛，
    // 强制挂载档（SystemExempt 跳过人格权限检查），不允许人格禁用
    BuiltinToolPolicy {
        id: "background",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: Some("exec"),
        visible_in_permission_lists: false,
    },
    // server 内部走后台 shell，但它是独立工具面（不是 exec 的参数），
    // 因此与 exec 同样受人格权限控制，并使用自己的规则块讲清「起服务用 server、一次性命令用 exec」。
    BuiltinToolPolicy {
        id: "server",
        prompt_rule_id: Some("server"),
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    // 程序化工具调用：在 Python 子进程里批量组合调用本会话已装配的兄弟工具。
    // 只给本地主会话（LocalMainChatOnly），与 exec 同级受人格权限控制，不加入串行名单。
    BuiltinToolPolicy {
        id: "code_execution",
        runtime_scope: BuiltinToolRuntimeScope::LocalMainChatOnly,
        prompt_rule_id: Some("code_execution"),
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "config",
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "write",
        prompt_rule_id: Some("file_edit"),
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "delete",
        prompt_rule_id: Some("file_edit"),
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "update",
        prompt_rule_id: Some("file_edit"),
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "move",
        prompt_rule_id: Some("file_edit"),
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "delegate",
        prompt_rule_id: Some("delegate"),
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "deeprecall",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::LocalConversation,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "deeprecall_search",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::DeepRecallDelegate,
        prompt_rule_id: Some("deeprecall"),
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "deeprecall_context",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::DeepRecallDelegate,
        prompt_rule_id: Some("deeprecall"),
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "meme",
        prompt_rule_id: Some("meme"),
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "image_generate",
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "image_edit",
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "image_to_video",
        ..DEFAULT_BUILTIN_TOOL_POLICY
    },
    BuiltinToolPolicy {
        id: "remember",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "recall",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "update_todo",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: Some("update_todo"),
        visible_in_permission_lists: false,
    },
    // 队伍议题看板：队长专属，编译期不可关；挂载与否由装配期的队伍角色二次筛选
    // （见 team_session_allows_kanban），权限层不再单独控制。
    // 查询与写入两个工具共用同一份规则块（prompt_rule_id 相同），规则只装载一次。
    BuiltinToolPolicy {
        id: "kanban_list",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: Some("kanban"),
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "kanban_upsert",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: Some("kanban"),
        visible_in_permission_lists: false,
    },
    // 议题设置计划文件：与看板共用同一份规则（prompt_rule_id 相同），
    // 规则块只按 "kanban" 装载一次，不会因为两个工具而重复注入。
    BuiltinToolPolicy {
        id: "kanban_set_plan",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: Some("kanban"),
        visible_in_permission_lists: false,
    },
    // 会话提问工具：只给本地主会话（chat），追问、队员、委托、远程一律不可见。
    // 使用说明写在工具描述里，不注入系统提示词。
    BuiltinToolPolicy {
        id: "question",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::LocalMainChatOnly,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    // 回合收尾工具：只给本地主会话（chat），与 update_todo 配合完成闭环并渲染下一步卡片。
    BuiltinToolPolicy {
        id: "wrap_up",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::LocalMainChatOnly,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    // 章节标记工具：只给本地主会话（chat），在转录插入分隔条并写入会话元数据供时间线跳转。
    BuiltinToolPolicy {
        id: "mark_chapter",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::LocalMainChatOnly,
        prompt_rule_id: Some("mark_chapter"),
        visible_in_permission_lists: false,
    },
    // MCP 展开参数的拿取入口：属于运行时机制工具，不受权限白名单影响，也不进权限列表。
    // 使用说明写在工具描述与 MCP 目录里，不注入系统提示词。
    BuiltinToolPolicy {
        id: "get_tool",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "timer",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::ResolvedTimerConversation,
        prompt_rule_id: Some("timer"),
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "create_goal",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::NotRemoteGroup,
        prompt_rule_id: Some("goal"),
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "update_goal",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::NotRemoteGroup,
        prompt_rule_id: Some("goal"),
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "get_session",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: Some("session"),
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "inform_session",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: Some("session"),
        visible_in_permission_lists: false,
    },
    // 会话自动化入口：使用说明只在回执的 guide 里，不注入系统提示词。
    BuiltinToolPolicy {
        id: "automation",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    // 队伍工具：挂在会话上按「是不是队长／队员」二次筛选，权限层不再单独控制。
    // 使用说明只写在各自的工具描述里，不注入系统提示词。
    BuiltinToolPolicy {
        id: "team_info",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "team_candidates",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "team_recruit",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "team_send",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "team_dismiss_member",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "team_report",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "submit_discussion",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "team_model",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "team_read",
        permission_class: BuiltinToolPermissionClass::SystemExempt,
        runtime_scope: BuiltinToolRuntimeScope::Any,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "plan",
        permission_class: BuiltinToolPermissionClass::LocalConversationExempt,
        runtime_scope: BuiltinToolRuntimeScope::LocalConversation,
        prompt_rule_id: Some("plan"),
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "qq_group",
        permission_class: BuiltinToolPermissionClass::ContactCapabilityExempt,
        runtime_scope: BuiltinToolRuntimeScope::BoundQqContact,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "qq_channel",
        permission_class: BuiltinToolPermissionClass::ContactCapabilityExempt,
        runtime_scope: BuiltinToolRuntimeScope::BoundQqContact,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "contact_send_files",
        permission_class: BuiltinToolPermissionClass::ContactCapabilityExempt,
        runtime_scope: BuiltinToolRuntimeScope::BoundContactWithFileSending,
        prompt_rule_id: Some("contact_tools"),
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "contact_reply",
        permission_class: BuiltinToolPermissionClass::ContactCapabilityExempt,
        runtime_scope: BuiltinToolRuntimeScope::NeverAttach,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    BuiltinToolPolicy {
        id: "contact_no_reply",
        permission_class: BuiltinToolPermissionClass::ContactCapabilityExempt,
        runtime_scope: BuiltinToolRuntimeScope::NeverAttach,
        prompt_rule_id: None,
        visible_in_permission_lists: false,
    },
    // 内置浏览器工具面（9 条）：本地会话档，SystemExempt 不进人格权限名单；
    // 跨工具的选型/uid 生命周期/串行不变量共用一份 browser 规则块。
    // 远程联系人/委托/系统通知会话由 LocalConversation 档统一挡住。
    BuiltinToolPolicy { id: "browser_operate", permission_class: BuiltinToolPermissionClass::SystemExempt, runtime_scope: BuiltinToolRuntimeScope::LocalConversation, prompt_rule_id: Some("browser"), visible_in_permission_lists: false },
    BuiltinToolPolicy { id: "browser_snapshot", permission_class: BuiltinToolPermissionClass::SystemExempt, runtime_scope: BuiltinToolRuntimeScope::LocalConversation, prompt_rule_id: Some("browser"), visible_in_permission_lists: false },
    BuiltinToolPolicy { id: "browser_inspect", permission_class: BuiltinToolPermissionClass::SystemExempt, runtime_scope: BuiltinToolRuntimeScope::LocalConversation, prompt_rule_id: Some("browser"), visible_in_permission_lists: false },
    BuiltinToolPolicy { id: "browser_console_logs", permission_class: BuiltinToolPermissionClass::SystemExempt, runtime_scope: BuiltinToolRuntimeScope::LocalConversation, prompt_rule_id: Some("browser"), visible_in_permission_lists: false },
    BuiltinToolPolicy { id: "browser_network", permission_class: BuiltinToolPermissionClass::SystemExempt, runtime_scope: BuiltinToolRuntimeScope::LocalConversation, prompt_rule_id: Some("browser"), visible_in_permission_lists: false },
    BuiltinToolPolicy { id: "browser_set_device", permission_class: BuiltinToolPermissionClass::SystemExempt, runtime_scope: BuiltinToolRuntimeScope::LocalConversation, prompt_rule_id: Some("browser"), visible_in_permission_lists: false },
    BuiltinToolPolicy { id: "browser_pick_element", permission_class: BuiltinToolPermissionClass::SystemExempt, runtime_scope: BuiltinToolRuntimeScope::LocalConversation, prompt_rule_id: Some("browser"), visible_in_permission_lists: false },
    BuiltinToolPolicy { id: "browser_gif_start", permission_class: BuiltinToolPermissionClass::SystemExempt, runtime_scope: BuiltinToolRuntimeScope::LocalConversation, prompt_rule_id: Some("browser"), visible_in_permission_lists: false },
    BuiltinToolPolicy { id: "browser_gif_stop", permission_class: BuiltinToolPermissionClass::SystemExempt, runtime_scope: BuiltinToolRuntimeScope::LocalConversation, prompt_rule_id: Some("browser"), visible_in_permission_lists: false },
];

fn builtin_tool_policy(tool_id: &str) -> BuiltinToolPolicy {
    let normalized = tool_id.trim();
    BUILTIN_TOOL_POLICY_TABLE
        .iter()
        .copied()
        .find(|policy| policy.id == normalized)
        .unwrap_or(DEFAULT_BUILTIN_TOOL_POLICY)
}

#[cfg(test)]
fn builtin_tool_policy_is_explicit(tool_id: &str) -> bool {
    let normalized = tool_id.trim();
    !normalized.is_empty()
        && BUILTIN_TOOL_POLICY_TABLE
            .iter()
            .any(|policy| policy.id == normalized)
}

fn builtin_tool_is_fixed_system_from_policy(tool_id: &str) -> bool {
    builtin_tool_policy(tool_id).permission_class == BuiltinToolPermissionClass::SystemExempt
}

fn builtin_tool_is_local_conversation_fixed_from_policy(tool_id: &str) -> bool {
    builtin_tool_policy(tool_id).permission_class
        == BuiltinToolPermissionClass::LocalConversationExempt
}

fn builtin_tool_is_contact_only_hidden_from_policy(tool_id: &str) -> bool {
    builtin_tool_policy(tool_id).permission_class
        == BuiltinToolPermissionClass::ContactCapabilityExempt
}

fn builtin_tool_is_permission_controlled_from_policy(tool_id: &str) -> bool {
    !tool_id.trim().is_empty()
        && builtin_tool_policy(tool_id).permission_class
            == BuiltinToolPermissionClass::PermissionControlled
}

fn builtin_tool_visible_in_permission_lists_from_policy(tool_id: &str) -> bool {
    builtin_tool_policy(tool_id).visible_in_permission_lists
}

fn runtime_tool_origin_scope_from_contact_type(contact_type: &str) -> RuntimeToolOriginScope {
    match contact_type.trim().to_ascii_lowercase().as_str() {
        "group" | "channel" | "guild" => RuntimeToolOriginScope::RemoteGroup,
        "private" | "direct" | "single" => RuntimeToolOriginScope::RemotePrivate,
        _ => RuntimeToolOriginScope::Unknown,
    }
}

fn runtime_tool_origin_scope_from_activation_sources(
    sources: &[RemoteImActivationSource],
) -> Option<RuntimeToolOriginScope> {
    resolve_bound_remote_im_activation_source(sources)
        .map(|source| runtime_tool_origin_scope_from_contact_type(&source.remote_contact_type))
}

fn builtin_tool_runtime_unavailable_reason(
    tool_id: &str,
    origin_scope: RuntimeToolOriginScope,
    conversation_resolved: bool,
    local_conversation: bool,
    delegate_conversation: bool,
    remote_reply_delegate: bool,
    contact_send_files_allowed: bool,
    deep_recall_delegate: bool,
) -> Option<String> {
    // 委托会话没有浏览器实例归属（实例键只认主会话与队员会话），工具面直接不给。
    if delegate_conversation && BROWSER_TOOL_NAMES.contains(&tool_id) {
        return Some("委托会话不可使用浏览器工具".to_string());
    }
    let policy = builtin_tool_policy(tool_id);
    match policy.runtime_scope {
        BuiltinToolRuntimeScope::Any => None,
        BuiltinToolRuntimeScope::LocalConversation if local_conversation => None,
        BuiltinToolRuntimeScope::LocalConversation => {
            Some("plan 仅在本地会话中可用".to_string())
        }
        // 本档位在这里一律放行：更严的「仅 chat 主会话」判定由
        // `RuntimeToolPolicy::tool_unavailable_reason` 补齐（那里拿得到会话 kind）。
        BuiltinToolRuntimeScope::LocalMainChatOnly => None,
        BuiltinToolRuntimeScope::DeepRecallDelegate if deep_recall_delegate => None,
        BuiltinToolRuntimeScope::DeepRecallDelegate => {
            Some("深度回忆检索工具仅在深度回忆委托会话中可用".to_string())
        }
        BuiltinToolRuntimeScope::ResolvedTimerConversation if !conversation_resolved => {
            Some("无法确认当前会话类型，定时器工具已安全跳过".to_string())
        }
        BuiltinToolRuntimeScope::ResolvedTimerConversation
            if delegate_conversation && !remote_reply_delegate =>
        {
            Some("委托会话禁止增删定时器".to_string())
        }
        BuiltinToolRuntimeScope::ResolvedTimerConversation => None,
        // 具体工具还须通过 RuntimeToolPolicy.qq_tool 的本轮来源与对象授权校验。
        BuiltinToolRuntimeScope::BoundQqContact => None,
        BuiltinToolRuntimeScope::BoundContactWithFileSending if contact_send_files_allowed => None,
        BuiltinToolRuntimeScope::BoundContactWithFileSending => {
            Some("本轮没有可发送文件的有效联系人绑定".to_string())
        }
        BuiltinToolRuntimeScope::NotRemoteGroup
            if origin_scope == RuntimeToolOriginScope::RemoteGroup => {
            Some("远程群聊的应答委托禁止使用 Goal 工具".to_string())
        }
        BuiltinToolRuntimeScope::NotRemoteGroup
            if origin_scope == RuntimeToolOriginScope::RemoteUnknown =>
        {
            Some("远程会话来源无法确认，已安全跳过 Goal 工具".to_string())
        }
        BuiltinToolRuntimeScope::NotRemoteGroup => None,
        BuiltinToolRuntimeScope::NeverAttach => {
            Some("当前运行时不挂载该联系人内部工具".to_string())
        }
    }
}

fn builtin_tool_prompt_rule_allowed_in_origin(
    prompt_rule_id: &str,
    origin_scope: RuntimeToolOriginScope,
) -> bool {
    builtin_tool_prompt_rule_allowed_in_runtime(
        prompt_rule_id,
        origin_scope,
        true,
        true,
        false,
        false,
        true,
        false,
    )
}

fn builtin_tool_prompt_rule_allowed_in_runtime(
    prompt_rule_id: &str,
    origin_scope: RuntimeToolOriginScope,
    conversation_resolved: bool,
    local_conversation: bool,
    delegate_conversation: bool,
    remote_reply_delegate: bool,
    contact_send_files_allowed: bool,
    deep_recall_delegate: bool,
) -> bool {
    BUILTIN_TOOL_POLICY_TABLE.iter().any(|policy| {
        policy.prompt_rule_id == Some(prompt_rule_id)
            && builtin_tool_runtime_unavailable_reason(
                policy.id,
                origin_scope,
                conversation_resolved,
                local_conversation,
                delegate_conversation,
                remote_reply_delegate,
                contact_send_files_allowed,
                deep_recall_delegate,
            )
            .is_none()
    })
}

fn builtin_tool_ids_for_prompt_rule(prompt_rule_id: &str) -> Vec<&'static str> {
    BUILTIN_TOOL_POLICY_TABLE
        .iter()
        .filter(|policy| policy.prompt_rule_id == Some(prompt_rule_id))
        .map(|policy| policy.id)
        .collect()
}

fn builtin_tool_requires_execution_reauthorization(tool_id: &str) -> bool {
    builtin_tool_is_permission_controlled_from_policy(tool_id)
        || !matches!(
            builtin_tool_policy(tool_id).runtime_scope,
            BuiltinToolRuntimeScope::Any | BuiltinToolRuntimeScope::NeverAttach
        )
}

#[cfg(test)]
mod builtin_tool_policy_tests {
    use super::*;

    #[test]
    fn fixed_tools_should_not_participate_in_permission_lists() {
        assert!(!builtin_tool_is_permission_controlled_from_policy("timer"));
        assert!(!builtin_tool_is_permission_controlled_from_policy("contact_send_files"));
        assert!(!builtin_tool_is_permission_controlled_from_policy("create_goal"));
        assert!(builtin_tool_is_permission_controlled_from_policy("delegate"));
    }

    #[test]
    fn goal_rule_should_be_disabled_only_for_remote_groups() {
        assert!(builtin_tool_prompt_rule_allowed_in_origin(
            "goal",
            RuntimeToolOriginScope::Local
        ));
        assert!(builtin_tool_prompt_rule_allowed_in_origin(
            "goal",
            RuntimeToolOriginScope::RemotePrivate
        ));
        assert!(!builtin_tool_prompt_rule_allowed_in_origin(
            "goal",
            RuntimeToolOriginScope::RemoteGroup
        ));
        assert!(!builtin_tool_prompt_rule_allowed_in_origin(
            "goal",
            RuntimeToolOriginScope::RemoteUnknown
        ));
    }

    #[test]
    fn server_tool_should_be_registered_with_own_prompt_rule() {
        // server 是独立工具面：策略表里必须有显式条目，规则块与权限清单都要能取到它。
        assert!(
            builtin_tool_policy_is_explicit("server"),
            "server 缺少策略表条目，装配阶段会被当成未知工具"
        );
        assert_eq!(
            builtin_tool_ids_for_prompt_rule("server"),
            vec!["server"],
            "server 规则块应且只应挂 server 自己"
        );
        assert!(
            builtin_tool_visible_in_permission_lists_from_policy("server"),
            "server 会起后台进程，必须出现在人格权限清单里"
        );
        assert!(
            builtin_tool_is_permission_controlled_from_policy("server"),
            "server 与 exec 一样受人格权限控制"
        );
    }

    #[test]
    fn code_execution_tool_should_be_registered_for_main_chat_only() {
        assert!(
            builtin_tool_policy_is_explicit("code_execution"),
            "code_execution 缺少策略表条目"
        );
        assert_eq!(
            builtin_tool_ids_for_prompt_rule("code_execution"),
            vec!["code_execution"]
        );
        assert!(builtin_tool_visible_in_permission_lists_from_policy("code_execution"));
        assert!(builtin_tool_is_permission_controlled_from_policy("code_execution"));
        assert_eq!(
            builtin_tool_policy("code_execution").runtime_scope,
            BuiltinToolRuntimeScope::LocalMainChatOnly
        );
    }

    #[test]
    fn browser_tools_should_share_one_prompt_rule() {
        // 浏览器工具共用同一份跨工具规则块；漏挂一条就会让那条工具在提示词里失声。
        let ids = builtin_tool_ids_for_prompt_rule("browser");
        assert_eq!(
            ids.len(),
            BROWSER_TOOL_NAMES.len(),
            "browser 规则块应覆盖全部浏览器工具：{ids:?}"
        );
        assert!(ids.iter().all(|id| id.starts_with("browser_")), "{ids:?}");
        for name in BROWSER_TOOL_NAMES {
            assert!(
                ids.iter().any(|id| id == name),
                "{name} 必须挂 browser 规则块：{ids:?}"
            );
        }
    }
}

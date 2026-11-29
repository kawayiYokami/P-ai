// 能力商店的 config 工具命令面：store ls / store search / store install。
// 已从工具面下掉（config 工具只剩 help / check / reload），执行入口 `run_store_command`
// 连同它专用的返回视图、描述截断、分页与用法文案一并删除——那条链从下掉工具起就没有调用方。
// 剩下的参数解析与来源分组按「实现先保留」的口径留着，目前只由单元测试覆盖。

/// 搜索默认落在 Skill 商店；查 MCP 时显式给 --kind mcp。
const STORE_DEFAULT_KIND: &str = CATALOG_KIND_SKILL;

/// store 命令的只读判定：列来源与搜索不改动本地状态。
#[cfg_attr(not(test), expect(dead_code, reason = "只在测试里使用"))]
fn store_command_is_readonly(args: &[String]) -> bool {
    matches!(
        args.first().map(String::as_str),
        None | Some("ls") | Some("list") | Some("search")
    )
}

struct StoreArgs {
    positional: Vec<String>,
    flags: std::collections::HashMap<String, String>,
}

impl StoreArgs {
    #[cfg_attr(not(test), expect(dead_code, reason = "只在测试里使用"))]
    fn flag(&self, name: &str) -> Option<&str> {
        self.flags
            .get(name)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
    }

    #[cfg_attr(not(test), expect(dead_code, reason = "只在测试里使用"))]
    fn positional_at(&self, index: usize) -> Option<&str> {
        self.positional.get(index).map(|value| value.trim())
    }
}

/// 解析 store 的参数：`--name value` 形式进 flags，其余按顺序进 positional（第 0 位是子命令）。
#[cfg_attr(not(test), expect(dead_code, reason = "只在测试里使用"))]
fn parse_store_args(args: &[String]) -> StoreArgs {
    let mut positional = Vec::<String>::new();
    let mut flags = std::collections::HashMap::<String, String>::new();
    let mut iter = args.iter().peekable();
    while let Some(item) = iter.next() {
        let trimmed = item.trim();
        if let Some(name) = trimmed.strip_prefix("--") {
            let mut value = String::new();
            if let Some(next) = iter.peek() {
                if !next.trim().starts_with("--") {
                    value = next.trim().to_string();
                    let _ = iter.next();
                }
            }
            flags.insert(name.to_ascii_lowercase(), value);
        } else if !trimmed.is_empty() {
            positional.push(trimmed.to_string());
        }
    }
    StoreArgs { positional, flags }
}

#[cfg_attr(not(test), expect(dead_code, reason = "只在测试里使用"))]
fn store_sources_for_kind(kind: Option<&str>) -> Result<Vec<CatalogSourceInfo>, String> {
    match kind {
        None => {
            let mut all = catalog_sources_for_kind(CATALOG_KIND_SKILL);
            all.extend(catalog_sources_for_kind(CATALOG_KIND_MCP));
            Ok(all)
        }
        Some(CATALOG_KIND_SKILL) => Ok(catalog_sources_for_kind(CATALOG_KIND_SKILL)),
        Some(CATALOG_KIND_MCP) => Ok(catalog_sources_for_kind(CATALOG_KIND_MCP)),
        Some(other) => Err(format!("未知的商店类型: {other}（可用 skill / mcp）")),
    }
}

#[cfg_attr(not(test), expect(dead_code, reason = "只在测试里使用"))]
fn store_default_source(kind: Option<&str>) -> Result<String, String> {
    let kind = match kind {
        None => STORE_DEFAULT_KIND,
        Some(value) if value == CATALOG_KIND_SKILL || value == CATALOG_KIND_MCP => value,
        Some(other) => return Err(format!("未知的商店类型: {other}（可用 skill / mcp）")),
    };
    catalog_sources_for_kind(kind)
        .first()
        .map(|item| item.id.clone())
        .ok_or_else(|| "没有可用的商店来源。".to_string())
}

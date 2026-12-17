//! JSON Schema → Python 异步包装函数生成。
//!
//! 每个宿主工具生成一个同名（清洗后）的 `async def <name>(...) -> str` 包装：带类型提示、
//! docstring 与 `_rpc_call("<原名>", _params)`；另出 `AVAILABLE_TOOLS`、`TOOL_NAME_MAP`
//! 与通用兜底 `call_tool(tool, params)`，用于 schema 无法固化生成包装的 MCP 工具。
//!
//! 与 pi-ptc 的差异（要修的原缺陷）：工具名与参数名做 Python 标识符清洗并保留原名映射；
//! 可选参数为 `None` 时不放进 payload（避免把 null 发给强类型宿主参数）；所有字符串
//! 字面量与 docstring 都按 Python 语法转义。

use std::collections::HashSet;

use serde_json::Value;

use crate::{PtcError, PtcTool};

/// 预留给运行时与兜底入口的标识符；工具/参数名撞上时自动追加后缀。
const RESERVED_IDENTIFIERS: &[&str] = &[
    "_params",
    "_rpc_call",
    "call_tool",
    "AVAILABLE_TOOLS",
    "TOOL_NAME_MAP",
    "ToolError",
];

const PYTHON_KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

/// 生成结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedWrappers {
    /// Python 包装函数 + `AVAILABLE_TOOLS` / `TOOL_NAME_MAP` / `call_tool` 的完整源码。
    pub source: String,
    /// 原始工具名 → 清洗后的 Python 函数名（按输入顺序）。
    pub python_names: Vec<(String, String)>,
}

struct ParameterSpec {
    original: String,
    python: String,
    required: bool,
    type_hint: String,
    description: String,
}

/// 为一批工具生成 Python 包装源码。
pub fn generate_wrappers(tools: &[PtcTool]) -> Result<GeneratedWrappers, PtcError> {
    let mut used_names: HashSet<String> =
        RESERVED_IDENTIFIERS.iter().map(|name| (*name).to_string()).collect();
    let mut blocks = Vec::with_capacity(tools.len());
    let mut mapping: Vec<(String, String)> = Vec::with_capacity(tools.len());

    for tool in tools {
        let original = tool.name.trim();
        if original.is_empty() {
            return Err(PtcError::Wrapper {
                tool: tool.name.clone(),
                reason: "工具名为空".to_string(),
            });
        }
        let python_name =
            allocate_identifier(sanitize_identifier(original, "tool"), &mut used_names);
        blocks.push(generate_one(tool, original, &python_name)?);
        mapping.push((original.to_string(), python_name));
    }

    let mut source = String::new();
    source.push_str("# --- generated tool wrappers ---\n");
    source.push_str("from typing import Any, Dict, List, Optional\n\n");
    source.push_str("AVAILABLE_TOOLS = (");
    for (index, (original, _)) in mapping.iter().enumerate() {
        if index > 0 {
            source.push_str(", ");
        }
        source.push_str(&py_string_literal(original));
    }
    if !mapping.is_empty() {
        source.push(',');
    }
    source.push_str(")\n");
    source.push_str("TOOL_NAME_MAP: Dict[str, str] = {\n");
    for (original, python_name) in &mapping {
        source.push_str(&format!(
            "    {}: {},\n",
            py_string_literal(original),
            py_string_literal(python_name)
        ));
    }
    source.push_str("}\n\n");
    for block in blocks {
        source.push_str(&block);
        source.push('\n');
    }
    source.push_str(FALLBACK_SOURCE);
    Ok(GeneratedWrappers {
        source,
        python_names: mapping,
    })
}

fn generate_one(
    tool: &PtcTool,
    original_name: &str,
    python_name: &str,
) -> Result<String, PtcError> {
    let parameters = normalize_parameters(&tool.parameters, original_name)?;
    let properties = parameters
        .get("properties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let required_set: HashSet<String> = parameters
        .get("required")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let mut used_param_names: HashSet<String> =
        RESERVED_IDENTIFIERS.iter().map(|name| (*name).to_string()).collect();
    let mut specs = Vec::with_capacity(properties.len());
    for (param_name, schema) in &properties {
        let allows_none = schema_allows_null(schema);
        let required = required_set.contains(param_name) && !allows_none;
        let base_schema = strip_nullable(schema);
        let base_type = schema_type_name(&base_schema);
        let type_hint = if required {
            base_type
        } else {
            format!("Optional[{base_type}]")
        };
        let python =
            allocate_identifier(sanitize_identifier(param_name, "arg"), &mut used_param_names);
        let description = schema
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        specs.push(ParameterSpec {
            original: param_name.clone(),
            python,
            required,
            type_hint,
            description,
        });
    }

    let required_specs: Vec<&ParameterSpec> = specs.iter().filter(|spec| spec.required).collect();
    let optional_specs: Vec<&ParameterSpec> = specs.iter().filter(|spec| !spec.required).collect();

    let signature = if specs.is_empty() {
        format!("async def {python_name}() -> str:")
    } else {
        let mut lines: Vec<String> = Vec::new();
        for spec in &required_specs {
            lines.push(format!("    {}: {}", spec.python, spec.type_hint));
        }
        if !optional_specs.is_empty() {
            lines.push("    *".to_string());
            for spec in &optional_specs {
                lines.push(format!("    {}: {} = None", spec.python, spec.type_hint));
            }
        }
        format!("async def {python_name}(\n{}\n) -> str:", lines.join(",\n"))
    };

    let summary = if tool.description.trim().is_empty() {
        format!("调用宿主工具 {original_name}")
    } else {
        tool.description.trim().to_string()
    };
    let mut docstring = String::new();
    docstring.push_str("    \"\"\"\n    ");
    docstring.push_str(&escape_docstring(&summary).replace('\n', "\n    "));
    docstring.push('\n');
    if !specs.is_empty() {
        docstring.push_str("\n    Args:\n");
        for spec in &specs {
            let description = single_line(&escape_docstring(&spec.description));
            if description.is_empty() {
                docstring.push_str(&format!("        {}\n", spec.python));
            } else {
                docstring.push_str(&format!("        {}: {}\n", spec.python, description));
            }
        }
    }
    docstring.push_str(
        "\n    Returns:\n        The tool result as a string.\n    \"\"\"\n",
    );

    let mut body = String::new();
    if specs.is_empty() {
        body.push_str(&format!(
            "    return await _rpc_call({}, {{}})\n",
            py_string_literal(original_name)
        ));
    } else {
        body.push_str("    _params: Dict[str, Any] = {\n");
        for spec in &required_specs {
            body.push_str(&format!(
                "        {}: {},\n",
                py_string_literal(&spec.original),
                spec.python
            ));
        }
        body.push_str("    }\n");
        for spec in &optional_specs {
            body.push_str(&format!(
                "    if {} is not None:\n        _params[{}] = {}\n",
                spec.python,
                py_string_literal(&spec.original),
                spec.python
            ));
        }
        body.push_str(&format!(
            "    return await _rpc_call({}, _params)\n",
            py_string_literal(original_name)
        ));
    }

    Ok(format!("{signature}\n{docstring}{body}"))
}

fn normalize_parameters(
    parameters: &Value,
    tool_name: &str,
) -> Result<serde_json::Map<String, Value>, PtcError> {
    match parameters {
        Value::Null => Ok(serde_json::Map::new()),
        Value::Object(map) => {
            if let Some(properties) = map.get("properties") {
                if !properties.is_object() {
                    return Err(PtcError::Wrapper {
                        tool: tool_name.to_string(),
                        reason: "parameters.properties 必须是对象".to_string(),
                    });
                }
            }
            if let Some(required) = map.get("required") {
                if !required.is_array() {
                    return Err(PtcError::Wrapper {
                        tool: tool_name.to_string(),
                        reason: "parameters.required 必须是数组".to_string(),
                    });
                }
            }
            Ok(map.clone())
        }
        _ => Err(PtcError::Wrapper {
            tool: tool_name.to_string(),
            reason: "parameters 必须是 JSON 对象".to_string(),
        }),
    }
}

fn allocate_identifier(base: String, used: &mut HashSet<String>) -> String {
    if used.insert(base.clone()) {
        return base;
    }
    let mut index = 2usize;
    loop {
        let candidate = format!("{base}_{index}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        index += 1;
    }
}

fn sanitize_identifier(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    let mut result = String::with_capacity(trimmed.len());
    for (index, ch) in trimmed.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if index == 0 && ch.is_ascii_digit() {
                result.push('_');
            }
            result.push(ch);
        } else {
            result.push('_');
        }
    }
    if result.is_empty() {
        return fallback.to_string();
    }
    if PYTHON_KEYWORDS.contains(&result.as_str()) {
        result.push('_');
    }
    result
}

fn schema_allows_null(schema: &Value) -> bool {
    if schema.get("type").and_then(Value::as_str) == Some("null") {
        return true;
    }
    if let Some(types) = schema.get("type").and_then(Value::as_array) {
        if types.iter().any(|kind| kind.as_str() == Some("null")) {
            return true;
        }
    }
    schema
        .get("anyOf")
        .or_else(|| schema.get("oneOf"))
        .and_then(Value::as_array)
        .map(|branches| {
            branches
                .iter()
                .any(|branch| branch.get("type").and_then(Value::as_str) == Some("null"))
        })
        .unwrap_or(false)
}

fn strip_nullable(schema: &Value) -> Value {
    if let Some(branches) = schema
        .get("anyOf")
        .or_else(|| schema.get("oneOf"))
        .and_then(Value::as_array)
    {
        for branch in branches {
            if branch.get("type").and_then(Value::as_str) != Some("null") {
                return branch.clone();
            }
        }
    }
    if let Some(types) = schema.get("type").and_then(Value::as_array) {
        if let Some(first_non_null) = types
            .iter()
            .find(|kind| kind.as_str() != Some("null"))
        {
            let mut clone = schema.clone();
            if let Some(map) = clone.as_object_mut() {
                map.insert("type".to_string(), first_non_null.clone());
            }
            return clone;
        }
    }
    schema.clone()
}

fn schema_type_name(schema: &Value) -> String {
    let kind = schema
        .get("type")
        .and_then(Value::as_str)
        .or_else(|| {
            schema
                .get("type")
                .and_then(Value::as_array)
                .and_then(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .find(|kind| *kind != "null")
                })
        });
    match kind {
        Some("string") => "str".to_string(),
        Some("number") => "float".to_string(),
        Some("integer") => "int".to_string(),
        Some("boolean") => "bool".to_string(),
        Some("array") => {
            let item = schema
                .get("items")
                .map(schema_type_name)
                .unwrap_or_else(|| "Any".to_string());
            format!("List[{item}]")
        }
        Some("object") => "Dict[str, Any]".to_string(),
        Some("null") => "None".to_string(),
        _ => "Any".to_string(),
    }
}

fn py_string_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch.is_control() => {
                let code = ch as u32;
                if code <= 0xFFFF {
                    out.push_str(&format!("\\u{code:04x}"));
                } else {
                    out.push_str(&format!("\\U{code:08x}"));
                }
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn escape_docstring(text: &str) -> String {
    text.replace('\\', "\\\\").replace("\"\"\"", "\\\"\\\"\\\"")
}

fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

const FALLBACK_SOURCE: &str = r#"async def call_tool(tool: str, params: Optional[Dict[str, Any]] = None) -> str:
    """通用兜底入口：schema 无法固化生成包装的工具按原名调用。"""
    _payload: Dict[str, Any] = dict(params) if params else {}
    return await _rpc_call(str(tool), _payload)
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tool(name: &str, description: &str, parameters: Value) -> PtcTool {
        PtcTool::new(name, description, parameters)
    }

    #[test]
    fn wrapper_should_generate_required_and_optional_parameters() {
        let generated = generate_wrappers(&[tool(
            "read",
            "读取工作区文件",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "文件路径"},
                    "limit": {"type": "integer", "description": "最多读取行数"}
                },
                "required": ["path"]
            }),
        )])
        .expect("generate wrapper");

        let source = &generated.source;
        assert!(source.contains("async def read(\n"));
        assert!(source.contains("    path: str,\n"));
        assert!(source.contains("    *,\n"));
        assert!(source.contains("    limit: Optional[int] = None\n"));
        assert!(source.contains("读取工作区文件"));
        assert!(source.contains("path: 文件路径"));
        assert!(source.contains("limit: 最多读取行数"));
        assert!(source.contains("        \"path\": path,\n"));
        assert!(source.contains("    if limit is not None:\n        _params[\"limit\"] = limit\n"));
        assert!(source.contains("return await _rpc_call(\"read\", _params)"));
        assert_eq!(
            generated.python_names,
            vec![("read".to_string(), "read".to_string())]
        );
    }

    #[test]
    fn wrapper_should_sanitize_identifiers_and_keep_original_names() {
        let generated = generate_wrappers(&[
            tool(
                "a-b",
                "",
                json!({
                    "type": "object",
                    "properties": {
                        "foo-bar": {"type": "string"},
                        "from": {"type": "string"},
                        "2nd": {"type": "string"}
                    },
                    "required": ["foo-bar", "from", "2nd"]
                }),
            ),
            tool("a.b", "", json!({"type": "object", "properties": {}})),
            tool("class", "", json!({"type": "object"})),
            tool("1st", "", json!({"type": "object"})),
        ])
        .expect("generate wrappers");

        assert_eq!(
            generated.python_names,
            vec![
                ("a-b".to_string(), "a_b".to_string()),
                ("a.b".to_string(), "a_b_2".to_string()),
                ("class".to_string(), "class_".to_string()),
                ("1st".to_string(), "_1st".to_string()),
            ]
        );
        let source = &generated.source;
        assert!(source.contains("async def a_b("));
        assert!(source.contains("async def a_b_2("));
        assert!(source.contains("async def class_("));
        assert!(source.contains("async def _1st("));
        // 清洗只影响 Python 标识符，RPC 仍发原名与原始参数键
        assert!(source.contains("\"foo-bar\": foo_bar,"));
        assert!(source.contains("\"from\": from_,"));
        assert!(source.contains("\"2nd\": _2nd,"));
        assert!(source.contains("    _2nd: str,\n"));
        assert!(source.contains("    foo_bar: str,\n"));
        assert!(source.contains("    from_: str\n"));
        assert!(source.contains("return await _rpc_call(\"a-b\", _params)"));
        assert!(source.contains("\"a-b\": \"a_b\""));
    }

    #[test]
    fn wrapper_should_handle_nullable_any_of_and_type_arrays() {
        let generated = generate_wrappers(&[tool(
            "search",
            "",
            json!({
                "type": "object",
                "properties": {
                    "query": {"type": "string"},
                    "cursor": {"anyOf": [{"type": "string"}, {"type": "null"}]},
                    "filter": {"type": ["object", "null"]}
                },
                "required": ["query", "filter"]
            }),
        )])
        .expect("generate wrapper");

        let source = &generated.source;
        assert!(source.contains("    query: str,\n"));
        assert!(source.contains("    cursor: Optional[str] = None,\n"));
        assert!(source.contains("    filter: Optional[Dict[str, Any]] = None\n"));
        assert!(source.contains("    if cursor is not None:\n"));
        assert!(source.contains("    if filter is not None:\n"));
        // 必填但允许 null 的参数不放进必填 payload 字典
        assert!(!source.contains("\"filter\": filter,"));
    }

    #[test]
    fn wrapper_should_escape_docstring_and_payload_literals() {
        let generated = generate_wrappers(&[tool(
            "odd-name",
            "说明含 \"\"\" 三引号\\与\n换行",
            json!({
                "type": "object",
                "properties": {
                    "x": {"type": "string", "description": "第一行\n第二行"}
                },
                "required": ["x"]
            }),
        )])
        .expect("generate wrapper");

        let source = &generated.source;
        assert!(source.contains("\\\"\\\"\\\" 三引号"));
        assert!(source.contains("三引号\\\\与"));
        assert!(source.contains("第一行 第二行"));
        assert!(source.contains("_rpc_call(\"odd-name\", _params)"));
        assert!(source.contains("async def odd_name("));
    }

    #[test]
    fn wrapper_should_emit_catalog_map_and_generic_fallback() {
        let generated = generate_wrappers(&[
            tool("read", "读文件", json!({"type": "object", "properties": {}})),
            tool("mcp.search", "搜索", json!({"type": "object", "properties": {}})),
        ])
        .expect("generate wrappers");

        let source = &generated.source;
        assert!(source.contains("AVAILABLE_TOOLS = (\"read\", \"mcp.search\",)"));
        assert!(source.contains("    \"read\": \"read\","));
        assert!(source.contains("    \"mcp.search\": \"mcp_search\","));
        assert!(source.contains("async def call_tool(tool: str, params: Optional[Dict[str, Any]] = None) -> str:"));
        assert!(source.contains("return await _rpc_call(str(tool), _payload)"));
        assert!(source.contains("from typing import Any, Dict, List, Optional"));
    }

    #[test]
    fn wrapper_should_support_tools_without_parameters() {
        let generated = generate_wrappers(&[
            tool("recall", "回忆", json!({"type": "object"})),
            tool("ping", "", Value::Null),
        ])
        .expect("generate wrappers");

        let source = &generated.source;
        assert!(source.contains("async def recall() -> str:"));
        assert!(source.contains("return await _rpc_call(\"recall\", {})"));
        assert!(source.contains("async def ping() -> str:"));
        assert!(source.contains("return await _rpc_call(\"ping\", {})"));
    }

    #[test]
    fn wrapper_should_reject_invalid_tool_name_or_schema() {
        let empty_name = generate_wrappers(&[tool("  ", "", json!({"type": "object"}))]);
        assert!(matches!(empty_name, Err(PtcError::Wrapper { .. })));

        let bad_properties = generate_wrappers(&[tool(
            "broken",
            "",
            json!({"type": "object", "properties": 5}),
        )]);
        assert!(matches!(bad_properties, Err(PtcError::Wrapper { .. })));

        let not_object = generate_wrappers(&[tool("broken", "", json!([1, 2]))]);
        assert!(matches!(not_object, Err(PtcError::Wrapper { .. })));
    }

    #[test]
    fn wrapper_should_reserve_runtime_identifiers() {
        let generated = generate_wrappers(&[
            tool("call_tool", "", json!({"type": "object"})),
            tool(
                "same",
                "",
                json!({
                    "type": "object",
                    "properties": {"_params": {"type": "string"}},
                    "required": ["_params"]
                }),
            ),
        ])
        .expect("generate wrappers");

        assert_eq!(
            generated.python_names[0].1,
            "call_tool_2",
            "工具名撞兜底函数名必须换名"
        );
        let source = &generated.source;
        assert!(source.contains("\"_params\": _params_2,"));
        assert!(source.contains("    _params_2: str\n"));
    }
}

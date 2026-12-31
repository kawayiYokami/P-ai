//! 本机聊天文本脱敏。一个 Session 只用于一次请求，不能跨请求共享映射。
mod rules;
use ring::{hmac, rand};
use rules::Rule;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::fmt::Write;
use std::ops::Bound::{Included, Unbounded};
use std::sync::Arc;

/// 缺省不启用任何规则。
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 已勾选的内置规则 ID。
    pub builtins: Vec<String>,
    /// 保留设置页顺序，包括停用项。
    pub custom: Vec<CustomRule>,
}
/// 用户自定义的整段替换规则。
#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomRule {
    /// 停用项不参与编译。
    #[serde(default)]
    pub enabled: bool,
    /// 匹配方式。
    pub kind: Kind,
    /// 原始文本或表达式，不做 trim。
    pub pattern: String,
    /// 模型可见的类型名，旧配置省略时使用 CUSTOM。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}
impl fmt::Debug for CustomRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CustomRule")
            .field("enabled", &self.enabled)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}
/// 自定义规则语法。
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Literal,
    Regex,
}
/// 规则编号从 1 开始；错误不保存用户输入或解析器的原始诊断。
#[derive(Debug, PartialEq)]
pub enum Error {
    RandomSource,
    Builtin(usize),
    Invalid(usize),
    Label(usize),
    Empty(usize),
    Limit(usize),
}
impl std::error::Error for Error {}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RandomSource => f.write_str("无法生成脱敏密钥，请重试"),
            Self::Builtin(i) => write!(f, "第 {i} 条内置脱敏规则不可用，请重新选择"),
            Self::Label(i) => write!(f,"第 {i} 条自定义脱敏规则的标签须以英文字母开头，只能包含英文字母、数字和下划线，最多 32 个字符"),
            Self::Invalid(i) => write!(f, "第 {i} 条自定义脱敏规则的正则表达式无效，请检查语法"),
            Self::Empty(i) => write!(f, "第 {i} 条自定义脱敏规则可匹配空文本，请修改规则"),
            Self::Limit(i) => write!(
                f,
                "第 {i} 条自定义脱敏规则超出限制，请简化规则或减少启用数量"
            ),
        }
    }
}
/// 可共享的编译结果，不持有请求数据。
#[derive(Clone)]
pub struct Engine {
    rules: Arc<[Rule]>,
    key: Option<Arc<hmac::Key>>,
}
impl Config {
    /// 校验并编译所有启用项；失败时调用方须中止发送。
    pub fn compile(&self) -> Result<Engine, Error> {
        let rules: Arc<[Rule]> = rules::compile(self)?.into();
        if rules.is_empty() {
            return Ok(Engine { rules, key: None });
        }
        let key = hmac::Key::generate(hmac::HMAC_SHA256, &rand::SystemRandom::new())
            .map_err(|_| Error::RandomSource)?;
        Ok(Engine {
            rules,
            key: Some(Arc::new(key)),
        })
    }
}
impl Engine {
    /// 创建独立的请求映射与流式缓冲。
    pub fn session(&self) -> Session {
        Session {
            engine: self.clone(),
            reverse: BTreeMap::new(),
            pending: String::new(),
        }
    }
}
/// 仅保存在内存中；不实现 Debug 或序列化。
pub struct Session {
    engine: Engine,
    reverse: BTreeMap<String, String>,
    pending: String,
}

impl Session {
    /// 是否至少有一项已启用且编译成功的规则。
    pub fn is_enabled(&self) -> bool {
        self.engine.key.is_some()
    }

    /// 在原文上取命中区间的并集，避免短规则切断更长的敏感内容。
    pub fn mask(&mut self, text: &str) -> String {
        let Some(key) = self.engine.key.as_ref() else {
            return text.to_owned();
        };
        let mut ranges = Vec::new();
        for (index, rule) in self.engine.rules.iter().enumerate() {
            ranges.extend(
                rule.regex
                    .find_iter(text)
                    .map(|m| (m.start(), m.end(), index)),
            );
        }
        // 最左命中决定标签；同起点优先最长，再按配置顺序。覆盖范围始终取并集。
        ranges.sort_unstable_by_key(|&(start, end, index)| (start, std::cmp::Reverse(end), index));
        let mut ranges = ranges.into_iter().peekable();
        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;
        while let Some((start, mut end, index)) = ranges.next() {
            while let Some((_, next, _)) = ranges.next_if(|&(s, _, _)| s < end) {
                end = end.max(next);
            }
            out.push_str(&text[cursor..start]);
            let raw = &text[start..end];
            let label = &self.engine.rules[index].label;
            let tag = hmac::sign(key, raw.as_bytes());
            let mut token = format!("{{{{{label}_");
            for b in &tag.as_ref()[..16] {
                write!(token, "{b:02x}").expect("写入 String 不会失败");
            }
            token.push_str("}}");
            out.push_str(&token);
            self.reverse.entry(token).or_insert_with(|| raw.to_owned());
            cursor = end;
        }
        out.push_str(&text[cursor..]);
        out
    }
    /// 仅对回复正文调用。单遍扫描，不递归展开原文中的占位符。
    pub fn restore(&self, text: &str) -> String {
        if self.reverse.is_empty() {
            return text.to_owned();
        }
        self.decode(text).0
    }
    fn decode(&self, mut text: &str) -> (String, usize) {
        let mut out = String::with_capacity(text.len());
        while let Some(i) = text.find('{') {
            out.push_str(&text[..i]);
            text = &text[i..];
            // 完整占位符互不为前缀，因此若开头已命中，一定是字典序中不大于 text 的最后一项。
            if let Some((token, raw)) = self
                .reverse
                .range::<str, _>((Unbounded, Included(text)))
                .next_back()
            {
                if let Some(rest) = text.strip_prefix(token.as_str()) {
                    out.push_str(raw);
                    text = rest;
                    continue;
                }
            }
            // 只保留本次请求已发送占位符的真前缀；未知、畸形和相邻花括号不吞字。
            if self
                .reverse
                .range::<str, _>((Included(text), Unbounded))
                .next()
                .is_some_and(|(token, _)| token.starts_with(text))
            {
                out.push_str(text);
                return (out, text.len());
            }
            out.push('{');
            text = &text[1..];
        }
        out.push_str(text);
        (out, 0)
    }
    /// 只暂存末尾尚可能组成占位符的片段。
    pub fn push(&mut self, chunk: &str) -> String {
        if self.reverse.is_empty() {
            return chunk.to_owned();
        }
        self.pending.push_str(chunk);
        let (mut out, n) = self.decode(&self.pending);
        self.pending = out.split_off(out.len() - n);
        out
    }
    /// 流结束时原样吐出不完整的占位符。
    pub fn finish(&mut self) -> String {
        std::mem::take(&mut self.pending)
    }
}

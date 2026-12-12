//! 脚本语法：一行一动作，缩进与空行忽略，行首 `#` 为注释。
//!
//! 参数用双引号包裹（支持 `\"` `\\` `\n` 转义），也可直接写不带空格的裸词。
//! 解析器只做语法与参数形状校验，不认识页面状态；运行期错误由执行器回写行号。

use llm_browser::DeviceProfile;

/// 一次脚本解析错误：行号 / 列号 / 原因。列号按字符计、1 起。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl ParseError {
    fn new(line: usize, column: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            column,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "第 {} 行第 {} 列：{}", self.line, self.column, self.message)
    }
}

impl std::error::Error for ParseError {}

/// 脚本内元素寻址：CSS 选择器、`@uid`（snapshot 返回值）或 `text=可见文本`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetRef {
    Selector(String),
    Uid(String),
    Text(String),
}

impl TargetRef {
    pub fn selector(&self) -> Option<&str> {
        match self {
            Self::Selector(selector) => Some(selector),
            Self::Uid(_) | Self::Text(_) => None,
        }
    }

    pub fn uid(&self) -> Option<&str> {
        match self {
            Self::Uid(uid) => Some(uid),
            Self::Selector(_) | Self::Text(_) => None,
        }
    }

    /// 回执里展示目标：选择器原样，uid 加 `@` 前缀，文本带 `text=`。
    pub fn label(&self) -> String {
        match self {
            Self::Selector(selector) => selector.clone(),
            Self::Uid(uid) => format!("@{uid}"),
            Self::Text(text) => format!("text={text}"),
        }
    }
}

/// 单个脚本动作。
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Navigate(String),
    Back,
    Forward,
    Reload,
    Click(TargetRef),
    Fill(TargetRef, String),
    Hover(TargetRef),
    Drag(TargetRef, TargetRef),
    Press {
        key: String,
        target: Option<TargetRef>,
    },
    Type {
        text: String,
        delay_ms: Option<u64>,
    },
    Check(TargetRef),
    Uncheck(TargetRef),
    Wait {
        ms: u64,
    },
    Scroll {
        target: Option<TargetRef>,
        delta: i64,
    },
    WaitFor {
        target: TargetRef,
        timeout_ms: Option<u64>,
    },
    Screenshot {
        name: Option<String>,
    },
    Eval(String),
    Upload {
        target: TargetRef,
        path: String,
    },
    Dialog {
        accept: bool,
    },
    SetDevice(DeviceProfile),
    ProfileStart,
    ProfileStop {
        name: Option<String>,
    },
    InitScript(String),
    ClearInitScripts,
    /// 关闭内置浏览器；由模型显式收尾，必须是脚本最后一行。
    Close,
}

impl Action {
    /// 回执步骤里显示的动作名。
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Navigate(_) => "navigate",
            Self::Back => "back",
            Self::Forward => "forward",
            Self::Reload => "reload",
            Self::Click(_) => "click",
            Self::Fill(_, _) => "fill",
            Self::Hover(_) => "hover",
            Self::Drag(_, _) => "drag",
            Self::Press { .. } => "press",
            Self::Type { .. } => "type",
            Self::Check(_) => "check",
            Self::Uncheck(_) => "uncheck",
            Self::Wait { .. } => "wait",
            Self::Scroll { .. } => "scroll",
            Self::WaitFor { .. } => "wait_for",
            Self::Screenshot { .. } => "screenshot",
            Self::Eval(_) => "eval",
            Self::Upload { .. } => "upload",
            Self::Dialog { .. } => "dialog",
            Self::SetDevice(_) => "set_device",
            Self::ProfileStart => "profile_start",
            Self::ProfileStop { .. } => "profile_stop",
            Self::InitScript(_) => "init_script",
            Self::ClearInitScripts => "clear_init_scripts",
            Self::Close => "close",
        }
    }
}

/// 一条带物理行号的脚本步骤。
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptStep {
    pub line: usize,
    pub action: Action,
}

/// 解析结果。
#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    pub steps: Vec<ScriptStep>,
}

#[derive(Debug)]
struct Token {
    text: String,
    column: usize,
}

/// 解析整段脚本。空脚本（只有注释/空行）按错误处理：没有动作就没有意义。
pub fn parse_script(source: &str) -> Result<Script, ParseError> {
    let mut steps = Vec::new();
    let mut last_line = 1;
    for (index, raw_line) in source.lines().enumerate() {
        let line_no = index + 1;
        last_line = line_no;
        let trimmed = raw_line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let tokens = tokenize(raw_line, line_no)?;
        if tokens.is_empty() {
            continue;
        }
        let action = parse_action(&tokens, line_no)?;
        steps.push(ScriptStep {
            line: line_no,
            action,
        });
    }
    if steps.is_empty() {
        return Err(ParseError::new(last_line, 1, "脚本没有任何动作"));
    }
    // close 之后没有可执行的页面动作：放进中间只会让后续行永远走不到。
    if let Some(index) = steps
        .iter()
        .position(|step| step.action == Action::Close)
    {
        if index + 1 != steps.len() {
            return Err(ParseError::new(
                steps[index].line,
                1,
                "close 必须是脚本最后一行",
            ));
        }
    }
    Ok(Script { steps })
}

fn tokenize(line: &str, line_no: usize) -> Result<Vec<Token>, ParseError> {
    let chars: Vec<char> = line.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let current = chars[i];
        if current.is_whitespace() {
            i += 1;
            continue;
        }
        let column = i + 1;
        if current == '"' {
            let mut text = String::new();
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch == '\\' {
                    let Some(&next) = chars.get(i + 1) else {
                        return Err(ParseError::new(line_no, column, "引号未闭合"));
                    };
                    match next {
                        '"' => text.push('"'),
                        '\\' => text.push('\\'),
                        'n' => text.push('\n'),
                        other => {
                            text.push('\\');
                            text.push(other);
                        }
                    }
                    i += 2;
                    continue;
                }
                if ch == '"' {
                    closed = true;
                    i += 1;
                    break;
                }
                text.push(ch);
                i += 1;
            }
            if !closed {
                return Err(ParseError::new(line_no, column, "引号未闭合"));
            }
            tokens.push(Token {
                text,
                column,
            });
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            tokens.push(Token {
                text,
                column,
            });
        }
    }
    Ok(tokens)
}

fn parse_action(tokens: &[Token], line: usize) -> Result<Action, ParseError> {
    let verb = tokens[0].text.to_ascii_lowercase();
    let verb_column = tokens[0].column;
    let args = &tokens[1..];
    let unknown = || {
        ParseError::new(
            line,
            verb_column,
            format!("未知动作：{}", tokens[0].text),
        )
    };
    match verb.as_str() {
        "navigate" => {
            expect_count(args, 1, 1, &verb, line, verb_column, "navigate <url>")?;
            Ok(Action::Navigate(args[0].text.clone()))
        }
        "back" => {
            expect_count(args, 0, 0, &verb, line, verb_column, "back")?;
            Ok(Action::Back)
        }
        "forward" => {
            expect_count(args, 0, 0, &verb, line, verb_column, "forward")?;
            Ok(Action::Forward)
        }
        "reload" => {
            expect_count(args, 0, 0, &verb, line, verb_column, "reload")?;
            Ok(Action::Reload)
        }
        "click" => {
            expect_count(args, 1, 1, &verb, line, verb_column, "click <sel|@uid>")?;
            Ok(Action::Click(parse_target(&args[0], line)?))
        }
        "fill" => {
            expect_count(args, 2, 2, &verb, line, verb_column, "fill <sel|@uid> \"<value>\"")?;
            Ok(Action::Fill(parse_target(&args[0], line)?, args[1].text.clone()))
        }
        "hover" => {
            expect_count(args, 1, 1, &verb, line, verb_column, "hover <sel|@uid>")?;
            Ok(Action::Hover(parse_target(&args[0], line)?))
        }
        "drag" => {
            expect_count(args, 2, 2, &verb, line, verb_column, "drag <sel|@uid> <sel|@uid>")?;
            Ok(Action::Drag(
                parse_target(&args[0], line)?,
                parse_target(&args[1], line)?,
            ))
        }
        "press" => {
            expect_count(args, 1, 2, &verb, line, verb_column, "press <key> [<sel|@uid>]")?;
            let target = match args.get(1) {
                Some(token) => Some(parse_target(token, line)?),
                None => None,
            };
            Ok(Action::Press {
                key: args[0].text.clone(),
                target,
            })
        }
        "type" => {
            if args.is_empty() {
                return Err(missing_args(&verb, line, verb_column, "type \"<text>\" [delay <ms>]"));
            }
            let text = args[0].text.clone();
            let delay_ms = match args.len() {
                1 => None,
                // 兼容实测最常见的裸毫秒写法：type "钟离" 120。
                2 => Some(parse_u64(&args[1], &verb, line)?),
                3 if args[1].text.eq_ignore_ascii_case("delay") => {
                    Some(parse_u64(&args[2], &verb, line)?)
                }
                _ => {
                    return Err(ParseError::new(
                        line,
                        verb_column,
                        "type 的写法是 type \"<text>\" [delay <ms>]",
                    ))
                }
            };
            Ok(Action::Type { text, delay_ms })
        }
        "check" => {
            expect_count(args, 1, 1, &verb, line, verb_column, "check <sel|@uid>")?;
            Ok(Action::Check(parse_target(&args[0], line)?))
        }
        "uncheck" => {
            expect_count(args, 1, 1, &verb, line, verb_column, "uncheck <sel|@uid>")?;
            Ok(Action::Uncheck(parse_target(&args[0], line)?))
        }
        "wait" => {
            expect_count(args, 1, 1, &verb, line, verb_column, "wait <ms>")?;
            Ok(Action::Wait {
                ms: parse_u64(&args[0], &verb, line)?,
            })
        }
        "scroll" => {
            expect_count(
                args,
                1,
                2,
                &verb,
                line,
                verb_column,
                "scroll [<sel|@uid|text=文本>] <像素>",
            )?;
            let (target, delta_token) = if args.len() == 1 {
                (None, &args[0])
            } else {
                (Some(parse_target(&args[0], line)?), &args[1])
            };
            Ok(Action::Scroll {
                target,
                delta: parse_i64(delta_token, &verb, line)?,
            })
        }
        "wait_for" => {
            expect_count(args, 1, 2, &verb, line, verb_column, "wait_for <sel> [<ms>]")?;
            let timeout_ms = match args.get(1) {
                Some(token) => Some(parse_u64(token, &verb, line)?),
                None => None,
            };
            Ok(Action::WaitFor {
                target: parse_target(&args[0], line)?,
                timeout_ms,
            })
        }
        "screenshot" => {
            expect_count(args, 0, 1, &verb, line, verb_column, "screenshot [name]")?;
            let name = args.first().map(|token| token.text.clone());
            Ok(Action::Screenshot { name })
        }
        "eval" => {
            expect_count(args, 1, 1, &verb, line, verb_column, "eval \"<js>\"")?;
            Ok(Action::Eval(args[0].text.clone()))
        }
        "upload" => {
            expect_count(args, 2, 2, &verb, line, verb_column, "upload <sel|@uid> \"<path>\"")?;
            Ok(Action::Upload {
                target: parse_target(&args[0], line)?,
                path: args[1].text.clone(),
            })
        }
        "dialog" => {
            expect_count(args, 1, 1, &verb, line, verb_column, "dialog accept|dismiss")?;
            let accept = match args[0].text.to_ascii_lowercase().as_str() {
                "accept" => true,
                "dismiss" => false,
                other => {
                    return Err(ParseError::new(
                        line,
                        args[0].column,
                        format!("dialog 的参数只能是 accept 或 dismiss，收到 {other}"),
                    ))
                }
            };
            Ok(Action::Dialog { accept })
        }
        "set_device" => {
            expect_count(args, 1, 1, &verb, line, verb_column, "set_device <desktop|phone|tablet>")?;
            let device = match args[0].text.to_ascii_lowercase().as_str() {
                "desktop" => DeviceProfile::Desktop,
                "phone" => DeviceProfile::Phone,
                "tablet" => DeviceProfile::Tablet,
                other => {
                    return Err(ParseError::new(
                        line,
                        args[0].column,
                        format!("set_device 的参数只能是 desktop/phone/tablet，收到 {other}"),
                    ))
                }
            };
            Ok(Action::SetDevice(device))
        }
        "profile" => {
            if args.is_empty() {
                return Err(missing_args(
                    &verb,
                    line,
                    verb_column,
                    "profile start | profile stop [文件名]",
                ));
            }
            match args[0].text.to_ascii_lowercase().as_str() {
                "start" => {
                    expect_count(
                        &args[1..],
                        0,
                        0,
                        "profile start",
                        line,
                        verb_column,
                        "profile start",
                    )?;
                    Ok(Action::ProfileStart)
                }
                "stop" => {
                    expect_count(
                        &args[1..],
                        0,
                        1,
                        "profile stop",
                        line,
                        verb_column,
                        "profile stop [文件名]",
                    )?;
                    let name = match args.get(1) {
                        Some(token) => {
                            if token.text.trim().is_empty() {
                                return Err(ParseError::new(
                                    line,
                                    token.column,
                                    "profile stop 的文件名不能为空",
                                ));
                            }
                            Some(token.text.clone())
                        }
                        None => None,
                    };
                    Ok(Action::ProfileStop { name })
                }
                other => Err(ParseError::new(
                    line,
                    args[0].column,
                    format!("profile 的子动作只能是 start 或 stop，收到 {other}"),
                )),
            }
        }
        "init_script" => {
            expect_count(args, 1, 1, &verb, line, verb_column, "init_script \"<JS>\"")?;
            if args[0].text.trim().is_empty() {
                return Err(ParseError::new(
                    line,
                    args[0].column,
                    "init_script 的脚本不能为空",
                ));
            }
            Ok(Action::InitScript(args[0].text.clone()))
        }
        "clear_init_scripts" => {
            expect_count(args, 0, 0, &verb, line, verb_column, "clear_init_scripts")?;
            Ok(Action::ClearInitScripts)
        }
        "close" => {
            expect_count(args, 0, 0, &verb, line, verb_column, "close")?;
            Ok(Action::Close)
        }
        _ => Err(unknown()),
    }
}

fn expect_count(
    args: &[Token],
    min: usize,
    max: usize,
    verb: &str,
    line: usize,
    column: usize,
    hint: &str,
) -> Result<(), ParseError> {
    if args.len() < min {
        return Err(missing_args(verb, line, column, hint));
    }
    if args.len() > max {
        return Err(ParseError::new(
            line,
            column,
            format!("动作 {verb} 参数过多；写法：{hint}"),
        ));
    }
    Ok(())
}

fn missing_args(verb: &str, line: usize, column: usize, hint: &str) -> ParseError {
    ParseError::new(
        line,
        column,
        format!("动作 {verb} 缺少参数；写法：{hint}"),
    )
}

fn parse_target(token: &Token, line: usize) -> Result<TargetRef, ParseError> {
    if let Some(uid) = token.text.strip_prefix('@') {
        if uid.is_empty() {
            return Err(ParseError::new(
                line,
                token.column,
                "@ 后面必须跟 snapshot 的 uid，如 @n12",
            ));
        }
        return Ok(TargetRef::Uid(uid.to_string()));
    }
    if let Some(text) = token.text.strip_prefix("text=") {
        if text.is_empty() {
            return Err(ParseError::new(
                line,
                token.column,
                "text= 后面必须跟要匹配的可见文本",
            ));
        }
        return Ok(TargetRef::Text(text.to_string()));
    }
    // `xpath=…`、`role=…` 这类定位写法不是 CSS，必须当场拒绝，别把 CDP 的查询错误漏给模型。
    if looks_like_unsupported_locator(&token.text) {
        return Err(ParseError::new(
            line,
            token.column,
            "目标只支持 CSS 选择器、@uid、text=",
        ));
    }
    if token.text.is_empty() {
        return Err(ParseError::new(line, token.column, "目标不能是空字符串"));
    }
    Ok(TargetRef::Selector(token.text.clone()))
}

/// 形如 `xpath=/…`、`role=button` 的「标识符=」前缀；CSS 属性选择器以 `[` 开头，不受影响。
fn looks_like_unsupported_locator(text: &str) -> bool {
    let Some((head, _)) = text.split_once('=') else {
        return false;
    };
    let mut chars = head.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_' || first == '-')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

fn parse_u64(token: &Token, verb: &str, line: usize) -> Result<u64, ParseError> {
    token.text.parse::<u64>().map_err(|_| {
        ParseError::new(
            line,
            token.column,
            format!("动作 {verb} 的参数必须是正整数，收到 {}", token.text),
        )
    })
}

fn parse_i64(token: &Token, verb: &str, line: usize) -> Result<i64, ParseError> {
    token.text.parse::<i64>().map_err(|_| {
        ParseError::new(
            line,
            token.column,
            format!("动作 {verb} 的参数必须是整数，收到 {}", token.text),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_ok(source: &str) -> Script {
        parse_script(source).expect("脚本应解析成功")
    }

    #[test]
    fn parses_each_action_at_least_once() {
        let source = r##"
# 全动作样例
navigate "https://example.com/login"
back
forward
reload
click "#username"
click "text=知道了"
fill "#username" "user@example.com"
hover "#menu"
drag "#slider" "@n12"
press Enter "#username"
press Control+a
type "hello" delay 50
type "钟离" 120
check "#remember"
uncheck "#remember"
wait 800
scroll 500
scroll "#list" -200
wait_for "#result" 5000
screenshot "step1"
eval "document.title"
upload "#file" "C:\\tmp\\a.txt"
dialog accept
set_device phone
init_script "window.__marks = [];\nwindow.__tag = \"first\";"
profile start
profile stop "search-submit"
clear_init_scripts
close
"##;
        let script = parse_ok(source);
        assert_eq!(script.steps.len(), 29);
        assert!(matches!(script.steps[0].action, Action::Navigate(_)));
        assert!(matches!(script.steps[1].action, Action::Back));
        assert!(matches!(script.steps[2].action, Action::Forward));
        assert!(matches!(script.steps[3].action, Action::Reload));
        assert!(matches!(script.steps[4].action, Action::Click(TargetRef::Selector(_))));
        assert_eq!(
            script.steps[5].action,
            Action::Click(TargetRef::Text("知道了".to_string()))
        );
        assert!(matches!(script.steps[6].action, Action::Fill(_, _)));
        assert!(matches!(script.steps[7].action, Action::Hover(_)));
        assert!(matches!(script.steps[8].action, Action::Drag(_, TargetRef::Uid(_))));
        assert!(matches!(
            script.steps[9].action,
            Action::Press { target: Some(_), .. }
        ));
        assert!(matches!(
            script.steps[10].action,
            Action::Press { target: None, .. }
        ));
        assert!(matches!(
            script.steps[11].action,
            Action::Type { delay_ms: Some(50), .. }
        ));
        assert!(matches!(
            script.steps[12].action,
            Action::Type { delay_ms: Some(120), .. }
        ));
        assert!(matches!(script.steps[13].action, Action::Check(_)));
        assert!(matches!(script.steps[14].action, Action::Uncheck(_)));
        assert!(matches!(script.steps[15].action, Action::Wait { ms: 800 }));
        assert_eq!(
            script.steps[16].action,
            Action::Scroll { target: None, delta: 500 }
        );
        assert_eq!(
            script.steps[17].action,
            Action::Scroll {
                target: Some(TargetRef::Selector("#list".to_string())),
                delta: -200
            }
        );
        assert!(matches!(
            script.steps[18].action,
            Action::WaitFor { timeout_ms: Some(5000), .. }
        ));
        assert!(matches!(
            script.steps[19].action,
            Action::Screenshot { name: Some(_) }
        ));
        assert!(matches!(script.steps[20].action, Action::Eval(_)));
        assert!(matches!(script.steps[21].action, Action::Upload { .. }));
        assert!(matches!(script.steps[22].action, Action::Dialog { accept: true }));
        assert!(matches!(
            script.steps[23].action,
            Action::SetDevice(DeviceProfile::Phone)
        ));
        assert_eq!(
            script.steps[24].action,
            Action::InitScript("window.__marks = [];\nwindow.__tag = \"first\";".to_string())
        );
        assert_eq!(script.steps[25].action, Action::ProfileStart);
        assert_eq!(
            script.steps[26].action,
            Action::ProfileStop {
                name: Some("search-submit".to_string())
            }
        );
        assert_eq!(script.steps[27].action, Action::ClearInitScripts);
        assert_eq!(script.steps[28].action, Action::Close);
        // 第 1 行空行、第 2 行是注释，第一个动作落物理第 3 行。
        assert_eq!(script.steps[0].line, 3);
    }

    #[test]
    fn profile_and_init_script_parse_and_reject_bad_args_with_line_column() {
        let stop_bare = parse_ok("profile stop");
        assert_eq!(stop_bare.steps[0].action, Action::ProfileStop { name: None });

        let err = parse_script("profile\n").unwrap_err();
        assert_eq!((err.line, err.column), (1, 1));
        assert!(err.message.contains("缺少参数"), "{err}");

        let err = parse_script("profile pause\n").unwrap_err();
        assert_eq!((err.line, err.column), (1, 9));
        assert!(err.message.contains("start 或 stop"), "{err}");

        let err = parse_script("profile start extra\n").unwrap_err();
        assert_eq!((err.line, err.column), (1, 1));
        assert!(err.message.contains("参数过多"), "{err}");

        let err = parse_script("profile stop \"\"\n").unwrap_err();
        assert_eq!((err.line, err.column), (1, 14));
        assert!(err.message.contains("不能为空"), "{err}");

        let err = parse_script("profile stop a b\n").unwrap_err();
        assert_eq!((err.line, err.column), (1, 1));
        assert!(err.message.contains("参数过多"), "{err}");

        let err = parse_script("init_script\n").unwrap_err();
        assert_eq!((err.line, err.column), (1, 1));
        assert!(err.message.contains("缺少参数"), "{err}");

        let err = parse_script("init_script \"   \"\n").unwrap_err();
        assert_eq!((err.line, err.column), (1, 13));
        assert!(err.message.contains("不能为空"), "{err}");

        let err = parse_script("init_script \"a\" \"b\"\n").unwrap_err();
        assert_eq!((err.line, err.column), (1, 1));
        assert!(err.message.contains("参数过多"), "{err}");

        let err = parse_script("init_script \"window.__a = 1;\nwindow.__b = 2;\"\n").unwrap_err();
        assert_eq!((err.line, err.column), (1, 13));
        assert!(err.message.contains("引号未闭合"), "{err}");

        let err = parse_script("clear_init_scripts extra\n").unwrap_err();
        assert_eq!((err.line, err.column), (1, 1));
        assert!(err.message.contains("参数过多"), "{err}");
    }

    #[test]
    fn close_must_be_the_last_line() {
        let err = parse_script("close\nclick \"#after\"\n").unwrap_err();
        assert_eq!(err.line, 1, "close 不在末尾要报它自己的行号：{err}");
        assert!(err.message.contains("最后一行"), "{err}");
    }

    #[test]
    fn unsupported_locator_should_fail_at_parse_time() {
        for source in ["click \"xpath=//div\"\n", "click \"role=button\"\n"] {
            let err = parse_script(source).unwrap_err();
            assert_eq!(err.line, 1, "{err}");
            assert!(
                err.to_string()
                    .contains("目标只支持 CSS 选择器、@uid、text="),
                "{err}"
            );
        }
    }

    #[test]
    fn text_target_should_parse_and_reject_empty_text() {
        let script = parse_ok("click \"text=知道了\"");
        assert_eq!(
            script.steps[0].action,
            Action::Click(TargetRef::Text("知道了".to_string()))
        );
        let err = parse_script("click \"text=\"\n").unwrap_err();
        assert!(err.message.contains("text= 后面必须跟"), "{err}");
    }

    #[test]
    fn quoted_escape_is_unescaped() {
        let script = parse_ok("eval \"a\\\"b\"");
        assert_eq!(
            script.steps[0].action,
            Action::Eval("a\"b".to_string())
        );
    }

    #[test]
    fn missing_arguments_reports_line() {
        let err = parse_script("navigate\nclick\n").unwrap_err();
        assert_eq!(err.line, 1, "缺参数要报行号：{err}");
        assert!(err.message.contains("缺少参数"), "{err}");
    }

    #[test]
    fn unterminated_quote_reports_line() {
        let err = parse_script("navigate \"https://example.com\n").unwrap_err();
        assert_eq!(err.line, 1, "引号未闭合要报行号：{err}");
        assert!(err.message.contains("引号未闭合"), "{err}");
    }

    #[test]
    fn unknown_action_reports_line() {
        let err = parse_script("navigate \"https://a\"\nfrobnicate x\n").unwrap_err();
        assert_eq!(err.line, 2, "未知动作要报行号：{err}");
        assert!(err.message.contains("未知动作"), "{err}");
    }

    #[test]
    fn unknown_select_reports_line() {
        // `select` 不是支持的动作用词（下拉框用 fill），必须当未知动作报出来。
        let err = parse_script("select \"#dropdown\"\n").unwrap_err();
        assert_eq!(err.line, 1, "未知 select 要报行号：{err}");
        assert!(err.message.contains("未知动作"), "{err}");
    }

    #[test]
    fn invalid_number_reports_line() {
        let err = parse_script("wait abc\n").unwrap_err();
        assert_eq!(err.line, 1);
        assert!(err.message.contains("正整数"), "{err}");
    }

    #[test]
    fn invalid_device_reports_line() {
        let err = parse_script("set_device watch\n").unwrap_err();
        assert_eq!(err.line, 1);
        assert!(err.message.contains("desktop/phone/tablet"), "{err}");
    }

    #[test]
    fn blank_script_is_error() {
        let err = parse_script("\n# only a comment\n   \n").unwrap_err();
        assert!(err.message.contains("没有任何动作"), "{err}");
    }
}

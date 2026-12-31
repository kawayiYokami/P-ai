use crate::{Config, Error, Kind};
use regex::{Regex, RegexBuilder};
use std::collections::HashSet;

const VALUE: &str = r#"["']?\s*[:=：]\s*(?:"(?:\\.|[^"\\])+"|'(?:\\.|[^'\\])+'|[^\s,;，；。"'&]+)"#;
pub(super) struct Rule {
    pub regex: Regex,
    pub label: String,
}
fn builtin(id: &str) -> Option<(&'static str, String)> {
    let (label,pattern) = match id {
        "apiKey" => ("API_KEY",format!(
                r"(?i)(?:api[-_ ]?key|api密钥){VALUE}|(?:sk-|AIza|AKIA)[a-z0-9_-]{{8,}}"
            )),
        "token" => ("TOKEN",format!(
                r"(?i)(?:token|令牌)\s*[:=：]\s*bearer\s+[a-z0-9._~+/=-]+|(?:token|令牌){VALUE}|bearer\s+[a-z0-9._~+/=-]+|(?:gh[pousr]_|github_pat_|xox[baprs]-)[a-z0-9_-]{{8,}}|eyJ[a-z0-9_-]+\.[a-z0-9_-]+\.[a-z0-9_-]+"
            )),
        "password" => ("PASSWORD",format!(r"(?i)(?:password|passwd|pwd|密码){VALUE}")),
        "privateKey" => ("PRIVATE_KEY",r"(?s)-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY(?: BLOCK)?-----.*?-----END (?:[A-Z0-9 ]+ )?PRIVATE KEY(?: BLOCK)?-----".into()),
        "email" => ("EMAIL",r"[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}".into()),
        "phone" => ("PHONE",r"(?:\+?86[- ]?)?1[3-9][0-9][- ]?[0-9]{4}[- ]?[0-9]{4}".into()),
        "idCard" => ("ID_CARD",r"[1-9][0-9]{5}(?:18|19|20)[0-9]{9}[0-9Xx]".into()),
        "bankCard" => ("BANK_CARD",r"[0-9](?:[- ]?[0-9]){12,18}".into()),
        "home" => ("HOME_DIR",r#"(?i)(?:[a-z]:[\\/]+users[\\/]+|/(?:users|home)/)[^\\/\r\n"'<>，。]+|/root"#.into()),
        "ip" => ("IP",r"(?i)(?:(?:25[0-5]|2[0-4][0-9]|1?[0-9]?[0-9])\.){3}(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[0-9]{1,2})|(?:[0-9a-f]{1,4}:){1,7}:[0-9a-f:]*|::[0-9a-f:]+|(?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}".into()),
        "mac" => ("MAC",r"(?i)[0-9a-f]{2}(?:[:-][0-9a-f]{2}){5}".into()),
        _ => return None,
    };
    Some((label, pattern))
}

pub(super) fn compile(config: &Config) -> Result<Vec<Rule>, Error> {
    let mut rules = Vec::new();
    let mut seen = HashSet::new();
    for (index, id) in config.builtins.iter().enumerate() {
        if !seen.insert(id) {
            continue;
        }
        let (label, pattern) = builtin(id).ok_or(Error::Builtin(index + 1))?;
        rules.push(Rule {
            regex: Regex::new(&pattern).map_err(|_| Error::Builtin(index + 1))?,
            label: label.into(),
        });
    }
    let mut count = 0;
    for (index, rule) in config.custom.iter().enumerate() {
        if !rule.enabled {
            continue;
        }
        count += 1;
        let i = index + 1;
        if count > 64 || rule.pattern.len() > 4096 {
            return Err(Error::Limit(i));
        }
        let label = rule.label.trim();
        let label = if label.is_empty() {
            "CUSTOM".to_owned()
        } else if label.len() <= 32
            && label.as_bytes()[0].is_ascii_alphabetic()
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            label.to_ascii_uppercase()
        } else {
            return Err(Error::Label(i));
        };
        let pattern = match rule.kind {
            Kind::Literal => regex::escape(&rule.pattern),
            Kind::Regex => rule.pattern.clone(),
        };
        let hir = regex_syntax::parse(&pattern).map_err(|_| Error::Invalid(i))?;
        if hir.properties().minimum_len() == Some(0) {
            return Err(Error::Empty(i));
        }
        let regex = RegexBuilder::new(&pattern)
            .size_limit(512 * 1024)
            .dfa_size_limit(256 * 1024)
            .build()
            .map_err(|_| Error::Limit(i))?;
        rules.push(Rule { regex, label });
    }
    Ok(rules)
}

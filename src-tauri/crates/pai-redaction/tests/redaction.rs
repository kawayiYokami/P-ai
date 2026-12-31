use pai_redaction::{Config, Error, Session};
use serde_json::json;
fn session(config: serde_json::Value) -> Session {
    serde_json::from_value::<Config>(config)
        .unwrap()
        .compile()
        .unwrap()
        .session()
}
#[test]
fn defaults_and_explicit_off() {
    let defaults: Config = serde_json::from_str("{}").unwrap();
    assert_eq!(
        serde_json::to_value(defaults).unwrap(),
        json!({"builtins":[],"custom":[]})
    );
    let plain = "password=example api_key=example Bearer abc {{PASSWORD_";
    for mut s in [
        Config::default().compile().unwrap().session(),
        session(json!({"custom":[{"kind":"regex","pattern":"["}]})),
    ] {
        assert!(!s.is_enabled());
        assert_eq!(s.mask(plain), plain);
        assert_eq!(s.restore(plain), plain);
        assert_eq!(s.push(plain), plain);
        assert_eq!(s.finish(), "");
    }
    assert!(session(json!({"builtins":["email"]})).is_enabled());
    assert!(
        session(json!({"custom":[{"enabled":true,"kind":"literal","pattern":"demo"}]}))
            .is_enabled()
    );
    assert_eq!(session(json!({"builtins":[]})).mask(plain), plain);
    assert_eq!(session(json!({})).mask("a@example.org"), "a@example.org");
}
#[test]
fn individual_builtins_mask_complete_values() {
    for (id, label, raw) in [
        ("apiKey", "API_KEY", "sk-demo0123456789"),
        ("apiKey", "API_KEY", "api_key=example"),
        ("token", "TOKEN", "Bearer abc.xyz"),
        ("token", "TOKEN", "token=Bearer abc.xyz"),
        (
            "privateKey",
            "PRIVATE_KEY",
            "-----BEGIN RSA PRIVATE KEY-----\r\ndemo\n-----END RSA PRIVATE KEY-----",
        ),
        ("password", "PASSWORD", r#"password="two words""#),
        ("email", "EMAIL", "test+demo@example.org"),
        ("phone", "PHONE", "+86 13800138000"),
        ("idCard", "ID_CARD", "11010119900101001X"),
        ("bankCard", "BANK_CARD", "4111 1111 1111 1111"),
        ("home", "HOME_DIR", r"Z:\Users\Sample User"),
        ("ip", "IP", "192.0.2.123"),
        ("ip", "IP", "2001:db8::1"),
        ("ip", "IP", "2001:db8::"),
        ("mac", "MAC", "02:00:00:00:00:01"),
    ] {
        let mut s = session(json!({"builtins":[id]}));
        let value = format!("前{raw}，后");
        let masked = s.mask(&value);
        assert_token(
            masked
                .strip_prefix("前")
                .unwrap()
                .strip_suffix("，后")
                .unwrap(),
            label,
        );
        assert_eq!(s.restore(&masked), value);
    }
}
#[test]
fn custom_literal_and_regex_union() {
    let mut s = session(
        json!({"builtins":[],"custom":[{"enabled":true,"kind":"literal","pattern":"a.b"},{"enabled":true,"kind":"regex","pattern":"b[0-9]+"},{"enabled":false,"kind":"regex","pattern":"["}]}),
    );
    let key = s.mask("a.b123");
    assert_token(&key, "CUSTOM");
    assert_eq!(s.mask("中文a.b123 axb"), format!("中文{key} axb"));
    assert_eq!(s.restore(&key), "a.b123");
}
#[test]
fn reject_sensitive_invalid_zero_width_and_oversize() {
    for pattern in [
        "SECRET[",
        "SECRET*|",
        "SECRET|\\b",
        "",
        &"x".repeat(4097),
        "a{10000000}",
    ] {
        let config:Config=serde_json::from_value(json!({"custom":[{"kind":"literal","enabled":false,"pattern":"SECRET"},{"kind":"regex","enabled":true,"pattern":pattern}]})).unwrap();
        let err = config.compile().err().unwrap();
        assert!(err.to_string().contains("第 2 条"));
        assert!(!format!("{err:?}{err}{config:?}").contains("SECRET"));
    }
    let config: Config = serde_json::from_value(json!({"builtins":["unknown"]})).unwrap();
    assert_eq!(config.compile().err(), Some(Error::Builtin(1)));
}
#[test]
fn stream_all_cuts_and_isolation() {
    let engine = Config {
        builtins: vec!["password".into()],
        ..Default::default()
    }
    .compile()
    .unwrap();
    let mut s = engine.session();
    let mut other = engine.session();
    let raw = "password=example";
    let key = s.mask(raw);
    assert_ne!(key, other.mask("password=different"));
    assert_eq!(other.restore(&key), key);
    assert_eq!(other.push(&key), key);
    assert_eq!(other.mask(raw), key);
    assert_eq!(other.restore(&key), raw);
    let wire = [
        "前{中{",
        &key,
        &key,
        "{{PASSWORD_00000000000000000000000000000000}}尾{{PASSWORD_ab",
    ]
    .concat();
    let expected = wire.replace(&key, raw);
    assert_eq!(s.restore(&wire), expected);
    for (i, _) in wire.char_indices() {
        let out = s.push(&wire[..i]) + &s.push(&wire[i..]) + &s.finish();
        assert_eq!(out, expected);
    }
    let mut out = String::new();
    for c in wire.chars() {
        out += &s.push(&c.to_string());
    }
    assert_eq!(out + &s.finish(), expected);
    assert_eq!(s.push("正常正文"), "正常正文");
    assert_eq!(s.finish(), "");
}

fn assert_token(token: &str, label: &str) {
    let hex = token
        .strip_prefix("{{")
        .unwrap()
        .strip_prefix(label)
        .unwrap()
        .strip_prefix('_')
        .unwrap()
        .strip_suffix("}}")
        .unwrap();
    assert_eq!(hex.len(), 32);
    assert!(hex
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
}
#[test]
fn label_validation_and_old_config() {
    let old = json!({"builtins":[],"custom":[{"enabled":true,"kind":"literal","pattern":"demo"}]});
    let mut config: Config = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(serde_json::to_value(&config).unwrap(), old);
    for (label, expected) in [("  ", "CUSTOM"), ("  ref_7  ", "REF_7"), ("a", "A")] {
        config.custom[0].label = label.into();
        assert_token(&config.compile().unwrap().session().mask("demo"), expected);
    }
    for label in [
        "_secret",
        "1secret",
        "é",
        "x y",
        "x-",
        "x}",
        &"a".repeat(33),
    ] {
        config.custom[0].label = label.into();
        let err = config.compile().err().unwrap();
        assert_eq!(err, Error::Label(1));
        assert!(!err.to_string().contains(label));
    }
}
#[test]
fn mixed_width_and_overlapping_labels() {
    let long = "a".repeat(32);
    let mut s = session(json!({"custom":[
        {"enabled":true,"kind":"literal","pattern":"ab","label":"short"},
        {"enabled":true,"kind":"literal","pattern":"abc","label":"x"},
        {"enabled":true,"kind":"literal","pattern":"cde","label":"tail"},
        {"enabled":true,"kind":"literal","pattern":"efg","label":"end"},
        {"enabled":true,"kind":"literal","pattern":"人","label":long}
    ]}));
    let short = s.mask("abcdefg");
    let wide = s.mask("人");
    assert_token(&short, "X");
    assert_token(&wide, &long.to_ascii_uppercase());
    let wrong = short.replace("{{X_", "{{Y_");
    let wire = [
        "{",
        &wide,
        &short,
        &wrong,
        "中",
        &wide,
        &wide[..wide.len() - 1],
    ]
    .concat();
    let expected = ["{人abcdefg", &wrong, "中人", &wide[..wide.len() - 1]].concat();
    assert_eq!(s.restore(&wire), expected);
    for (cut, _) in wire.char_indices() {
        assert_eq!(
            s.push(&wire[..cut]) + &s.push(&wire[cut..]) + &s.finish(),
            expected
        );
    }
    for token in [&short, &wide] {
        for c in token[..token.len() - 1].chars() {
            assert_eq!(s.push(&c.to_string()), "");
        }
        assert_eq!(s.push("}"), s.restore(token));
    }
}

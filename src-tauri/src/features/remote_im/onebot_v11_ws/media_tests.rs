// ==================== file 段取源：照 AstrBot 的 url 判据 ====================
//
// 判据只有一条：file 段里有 http url → Lagrange，直接用 url；没有 → NapCat，用 file_id 问接口。
// record / video 段不套这条判据（AstrBot 不处理这两种段），保持改动前的顺序，
// 并且保留「段内读不到就回退到接口」这条路——NapCat 常给相对文件名，没有回退语音视频就全丢。

#[cfg(test)]
mod inbound_file_segment_source_tests {
    use super::*;
    use httpmock::prelude::*;
    use std::sync::Arc;
    use tokio::sync::{broadcast, oneshot};

    fn onebot_test_file_ref(
        segment: OnebotMediaSegmentKind,
        file_ref: &str,
        file_id: Option<&str>,
        file_name: Option<&str>,
        napcat_file_name: Option<&str>,
    ) -> OnebotInboundMediaRef {
        OnebotInboundMediaRef {
            kind: OnebotInboundMediaKind::File,
            segment,
            file_ref: file_ref.to_string(),
            file_id: file_id.map(ToOwned::to_owned),
            file_name: file_name.map(ToOwned::to_owned),
            napcat_file_name: napcat_file_name.map(ToOwned::to_owned),
            mime_hint: None,
        }
    }

    fn onebot_test_attachment(parts: &[ChatIngressPart]) -> (&str, &str, Vec<u8>) {
        let part = parts
            .first()
            .unwrap_or_else(|| panic!("必须产出一个附件，实际 parts={parts:?}"));
        match part {
            ChatIngressPart::Attachment {
                bytes_base64,
                mime,
                name,
                ..
            } => {
                let raw = B64
                    .decode(bytes_base64.as_deref().unwrap_or_default())
                    .expect("decode attachment bytes");
                (name.as_str(), mime.as_str(), raw)
            }
            other => panic!("必须产出附件，实际={other:?}"),
        }
    }

    type FakePending =
        Arc<tokio::sync::RwLock<std::collections::HashMap<String, oneshot::Sender<OneBotApiResponse>>>>;

    /// 给 manager 装一个假对端连接，返回「请求流出端」与「响应注入表」。
    async fn onebot_test_peer(
        manager: &OnebotV11WsManager,
        channel_id: &str,
    ) -> (broadcast::Receiver<String>, FakePending) {
        let (tx, rx) = broadcast::channel::<String>(8);
        let pending: FakePending =
            Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::new()));
        manager.connections.write().await.insert(
            channel_id.to_string(),
            WsConnection {
                tx,
                pending_responses: pending.clone(),
                peer_addr: None,
                connected_at: None,
            },
        );
        (rx, pending)
    }

    /// 假对端：收到第一个请求就用同一个 echo 回一条响应，返回收到的 action。
    fn onebot_test_spawn_responder(
        mut rx: broadcast::Receiver<String>,
        pending: FakePending,
        data: serde_json::Value,
    ) -> tokio::task::JoinHandle<String> {
        tokio::spawn(async move {
            let payload = rx.recv().await.expect("必须收到一次接口请求");
            let request: serde_json::Value =
                serde_json::from_str(&payload).expect("接口请求必须是 JSON");
            let action = request
                .get("action")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            let echo = request
                .get("echo")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string();
            let sender = loop {
                if let Some(sender) = pending.write().await.remove(&echo) {
                    break sender;
                }
                tokio::task::yield_now().await;
            };
            sender
                .send(OneBotApiResponse {
                    status: "ok".to_string(),
                    retcode: 0,
                    data,
                    echo: None,
                })
                .expect("响应必须送得进去");
            action
        })
    }

    /// 收集一段时间内对端收到的全部 action（用来断言「一个请求都没发」）。
    fn onebot_test_spawn_action_collector(
        mut rx: broadcast::Receiver<String>,
    ) -> tokio::task::JoinHandle<Vec<String>> {
        tokio::spawn(async move {
            let mut actions = Vec::new();
            while let Ok(Ok(payload)) =
                tokio::time::timeout(std::time::Duration::from_millis(200), rx.recv()).await
            {
                let action = serde_json::from_str::<serde_json::Value>(&payload)
                    .ok()
                    .and_then(|request| {
                        request
                            .get("action")
                            .and_then(serde_json::Value::as_str)
                            .map(ToOwned::to_owned)
                    })
                    .unwrap_or_default();
                actions.push(action);
            }
            actions
        })
    }

    /// Lagrange：file 段的 http url 就是文件本身。即使同一段里还带着 file_id，
    /// 也只认 url——这里故意不给 manager 建任何连接，一旦走接口就会失败。
    #[tokio::test]
    async fn lagrange_segment_url_should_win_even_when_file_id_present() {
        let server = MockServer::start();
        let file_mock = server.mock(|when, then| {
            when.method(GET).path("/lagrange-file");
            then.status(200)
                .header("content-type", "application/octet-stream")
                .body("LAGRANGE-FILE-BYTES");
        });
        let url = format!("{}/lagrange-file", server.base_url());

        let manager = OnebotV11WsManager::new();
        let items = vec![onebot_test_file_ref(
            OnebotMediaSegmentKind::File,
            &url,
            Some("file-id-should-be-ignored"),
            Some("季度报表.zip"),
            None,
        )];
        let (parts, notices) =
            onebot_resolve_inbound_media(&manager, "channel-lagrange", Some(123), Some(456), &items)
                .await;

        assert!(notices.is_empty(), "不该产生附件不可用提示，实际={notices:?}");
        let (name, _mime, raw) = onebot_test_attachment(&parts);
        assert_eq!(name, "季度报表.zip", "段内文件名必须原样保留");
        assert_eq!(raw, b"LAGRANGE-FILE-BYTES".to_vec(), "必须取段内 url 的内容");
        assert_eq!(file_mock.calls(), 1, "段内 url 必须被真的请求过一次");
    }

    /// NapCat：file 段没有段内地址，只有 file_id。名字取接口返回的 file_name。
    #[tokio::test]
    async fn napcat_without_segment_url_should_use_interface_url_and_name() {
        let server = MockServer::start();
        let file_mock = server.mock(|when, then| {
            when.method(GET).path("/napcat-file");
            then.status(200)
                .header("content-type", "application/octet-stream")
                .body("NAPCAT-REAL-FILE-BYTES");
        });
        let file_url = format!("{}/napcat-file", server.base_url());

        let manager = OnebotV11WsManager::new();
        let (rx, pending) = onebot_test_peer(&manager, "channel-napcat").await;
        let responder = onebot_test_spawn_responder(
            rx,
            pending,
            serde_json::json!({ "url": file_url, "file_name": "接口给的名字.zip" }),
        );

        let items = vec![onebot_test_file_ref(
            OnebotMediaSegmentKind::File,
            "",
            Some("napcat-file-id"),
            None,
            Some("段内兜底名.zip"),
        )];
        let (parts, notices) =
            onebot_resolve_inbound_media(&manager, "channel-napcat", Some(123), Some(456), &items)
                .await;

        let action = responder.await.expect("假对端任务不能 panic");
        assert_eq!(action, "get_group_file_url", "群聊必须走群文件接口");
        assert!(notices.is_empty(), "不该产生附件不可用提示，实际={notices:?}");
        let (name, _mime, raw) = onebot_test_attachment(&parts);
        assert_eq!(name, "接口给的名字.zip", "文件名优先取接口返回的 file_name");
        assert_eq!(raw, b"NAPCAT-REAL-FILE-BYTES".to_vec());
        assert_eq!(file_mock.calls(), 1, "必须真的下载接口给的地址一次");
    }

    /// 原始 bug 的形态：file 段同时给「预览图地址」与 file_id。
    /// 段内地址能下载成功（HTTP 200），所以**不回退**——一旦回退，就会用预览图冒充真文件。
    #[tokio::test]
    async fn file_segment_should_never_fall_back_to_interface() {
        let server = MockServer::start();
        let preview_mock = server.mock(|when, then| {
            when.method(GET).path("/thumb.png");
            then.status(200)
                .header("content-type", "image/png")
                .body("PREVIEW-IMAGE-BYTES");
        });
        let preview_url = format!("{}/thumb.png", server.base_url());

        let manager = OnebotV11WsManager::new();
        let (rx, _pending) = onebot_test_peer(&manager, "channel-file-no-fallback").await;
        let collector = onebot_test_spawn_action_collector(rx);

        let items = vec![onebot_test_file_ref(
            OnebotMediaSegmentKind::File,
            &preview_url,
            Some("real-file-id"),
            Some("年度报表.zip"),
            None,
        )];
        let (parts, notices) = onebot_resolve_inbound_media(
            &manager,
            "channel-file-no-fallback",
            Some(123),
            Some(456),
            &items,
        )
        .await;

        let actions = collector.await.expect("收集任务不能 panic");
        assert!(
            actions.is_empty(),
            "file 段读到了段内地址就绝不回退，实际发出的接口调用={actions:?}"
        );
        assert!(notices.is_empty(), "段内地址可用时不该报附件不可用");
        assert_eq!(preview_mock.calls(), 1, "必须真的用了段内地址");
        let (name, _mime, raw) = onebot_test_attachment(&parts);
        assert_eq!(name, "年度报表.zip");
        assert_eq!(
            raw, b"PREVIEW-IMAGE-BYTES".to_vec(),
            "段内地址能读到时就用它，不再另找来源"
        );
    }

    /// record 段：NapCat 给的 `file` 是相对文件名，段内读不到。
    /// record/video 不套 file 段的 AstrBot 判据，走改动前的路径：段内读不到就用 `file_id` 问 `get_file` 系列。
    #[tokio::test]
    async fn record_segment_should_fall_back_to_interface_when_segment_ref_unreadable() {
        let server = MockServer::start();
        let file_mock = server.mock(|when, then| {
            when.method(GET).path("/voice.amr");
            then.status(200)
                .header("content-type", "audio/amr")
                .body("VOICE-REAL-BYTES");
        });
        let file_url = format!("{}/voice.amr", server.base_url());

        let manager = OnebotV11WsManager::new();
        let (rx, pending) = onebot_test_peer(&manager, "channel-record").await;
        let responder =
            onebot_test_spawn_responder(rx, pending, serde_json::json!({ "url": file_url }));

        let items = vec![onebot_test_file_ref(
            OnebotMediaSegmentKind::Record,
            "abc.amr",
            Some("voice-id"),
            Some("语音.amr"),
            None,
        )];
        let (parts, notices) =
            onebot_resolve_inbound_media(&manager, "channel-record", Some(123), Some(456), &items)
                .await;

        let action = responder.await.expect("假对端任务不能 panic");
        assert_eq!(
            action, "get_file",
            "record 段走改动前的路径：相对文件名读不到就用 file_id 问 get_file 系列"
        );
        assert!(notices.is_empty(), "回退成功后不该报附件不可用，实际={notices:?}");
        let (name, _mime, raw) = onebot_test_attachment(&parts);
        assert_eq!(name, "语音.amr", "接口没给名字时退回段内文件名");
        assert_eq!(raw, b"VOICE-REAL-BYTES".to_vec());
        assert_eq!(file_mock.calls(), 1, "必须真的下载接口给的地址一次");
    }

    /// 两者都没有：不许静默，必须产出「附件不可用」提示。
    #[tokio::test]
    async fn file_segment_without_url_and_file_id_should_report_unavailable() {
        let manager = OnebotV11WsManager::new();
        let items = vec![onebot_test_file_ref(
            OnebotMediaSegmentKind::File,
            "",
            None,
            Some("无名文件.zip"),
            None,
        )];
        let (parts, notices) =
            onebot_resolve_inbound_media(&manager, "channel-empty", Some(123), Some(456), &items)
                .await;

        assert!(parts.is_empty(), "取不到内容时不该产出附件，实际={parts:?}");
        assert_eq!(notices.len(), 1, "必须且只产出一条提示，实际={notices:?}");
        assert!(
            notices[0].contains("附件不可用"),
            "提示必须明说附件不可用，实际={notices:?}"
        );
    }

    /// 同一条 http 地址：放在 `url` 里且 `type=file` → 进段内地址（AstrBot 的 Lagrange 分支）；
    /// 放在 `file` 里且 `type=record` → 同样是段内地址（record 不套 AstrBot 判据，保持旧行为）。
    #[test]
    fn http_url_should_count_as_segment_source_for_file_and_for_record() {
        let payload = serde_json::json!([
            { "type": "file", "data": { "url": "https://example.com/年度报表.zip" } },
            { "type": "record", "data": { "file": "https://example.com/a.mp3" } }
        ]);
        let (_text, media_refs, _embedded) =
            parse_onebot_message_array(payload.as_array().expect("array"));

        assert_eq!(media_refs.len(), 2);
        assert!(matches!(media_refs[0].kind, OnebotInboundMediaKind::File));
        assert!(
            matches!(media_refs[0].segment, OnebotMediaSegmentKind::File),
            "段类型必须带下来，取源处靠它分派"
        );
        assert_eq!(
            media_refs[0].file_ref, "https://example.com/年度报表.zip",
            "file 段的 http url 必须留在段内地址上"
        );
        assert!(matches!(media_refs[1].kind, OnebotInboundMediaKind::File));
        assert!(
            matches!(media_refs[1].segment, OnebotMediaSegmentKind::Record),
            "record 段必须被认成 Record，才能走改动前的取源路径"
        );
        assert_eq!(
            media_refs[1].file_ref, "https://example.com/a.mp3",
            "record 段的 file 字段就是段内地址，不套 file 段的 http 判据"
        );
        assert_eq!(media_refs[1].mime_hint.as_deref(), Some("audio/x-silk"));
    }

    /// 入站不下载字节：图片段只把段内 url 记成 `@remote:` 引用，一个请求都不发。
    #[tokio::test]
    async fn inbound_image_segment_should_keep_url_without_downloading() {
        let server = MockServer::start();
        let file_mock = server.mock(|when, then| {
            when.method(GET).path("/image.png");
            then.status(200)
                .header("content-type", "image/png")
                .body("IMAGE-BYTES");
        });
        let url = format!("{}/image.png", server.base_url());

        let manager = OnebotV11WsManager::new();
        let (rx, _pending) = onebot_test_peer(&manager, "channel-inbound-image").await;
        let collector = onebot_test_spawn_action_collector(rx);
        let media_ref = OnebotInboundMediaRef {
            kind: OnebotInboundMediaKind::Image,
            segment: OnebotMediaSegmentKind::Image,
            file_ref: url.clone(),
            file_id: None,
            file_name: Some("照片.png".to_string()),
            napcat_file_name: None,
            mime_hint: Some("image/png".to_string()),
        };
        let (parts, notices) = onebot_unmaterialized_media_parts(
            &manager,
            "channel-inbound-image",
            Some(123),
            Some(456),
            &[media_ref],
        )
        .await;

        let actions = collector.await.expect("收集任务不能 panic");
        assert!(actions.is_empty(), "入站不该问接口，实际={actions:?}");
        assert!(notices.is_empty(), "不该产生附件不可用提示，实际={notices:?}");
        assert_eq!(file_mock.calls(), 0, "入站绝不允许下载字节");
        match parts.first().expect("必须产出一个内容项") {
            ChatIngressPart::Attachment {
                path,
                bytes_base64,
                mime,
                name,
            } => {
                assert!(path.is_none(), "未物化内容项不该带本地路径");
                assert_eq!(
                    bytes_base64.as_deref(),
                    Some(format!("@remote:{url}").as_str()),
                    "图片段必须只留地址"
                );
                assert_eq!(mime, "image/png");
                assert_eq!(name, "照片.png");
            }
            other => panic!("图片段必须产出附件引用，实际={other:?}"),
        }
    }

    /// 文件段有段内地址：只给一行链接文本，不下载。
    #[tokio::test]
    async fn inbound_file_segment_should_expose_link_without_downloading() {
        let server = MockServer::start();
        let file_mock = server.mock(|when, then| {
            when.method(GET).path("/report.zip");
            then.status(200).body("ZIP-BYTES");
        });
        let url = format!("{}/report.zip", server.base_url());

        let manager = OnebotV11WsManager::new();
        let media_ref = OnebotInboundMediaRef {
            kind: OnebotInboundMediaKind::File,
            segment: OnebotMediaSegmentKind::File,
            file_ref: url.clone(),
            file_id: None,
            file_name: Some("季度报表.zip".to_string()),
            napcat_file_name: None,
            mime_hint: None,
        };
        let (parts, notices) = onebot_unmaterialized_media_parts(
            &manager,
            "channel-inbound-file",
            Some(123),
            Some(456),
            &[media_ref],
        )
        .await;

        assert!(notices.is_empty(), "不该产生附件不可用提示，实际={notices:?}");
        assert_eq!(file_mock.calls(), 0, "文件段入站不该下载字节");
        match parts.first().expect("必须产出一个内容项") {
            ChatIngressPart::Text { text } => {
                assert!(text.contains("[附件]"), "必须是附件链接行，实际={text}");
                assert!(text.contains("季度报表.zip"), "必须带文件名，实际={text}");
                assert!(text.contains(&url), "必须带下载地址，实际={text}");
            }
            other => panic!("文件段必须产出链接文本，实际={other:?}"),
        }
    }

    /// 文件段没有段内地址：入站问一次 `get_*_file_url` 只取链接，仍然不下载。
    #[tokio::test]
    async fn inbound_file_without_segment_url_should_ask_interface_for_link_only() {
        let server = MockServer::start();
        let file_mock = server.mock(|when, then| {
            when.method(GET).path("/napcat-report.zip");
            then.status(200).body("ZIP-BYTES");
        });
        let file_url = format!("{}/napcat-report.zip", server.base_url());

        let manager = OnebotV11WsManager::new();
        let (rx, pending) = onebot_test_peer(&manager, "channel-inbound-file-api").await;
        let responder =
            onebot_test_spawn_responder(rx, pending, serde_json::json!({ "url": file_url }));
        let media_ref = OnebotInboundMediaRef {
            kind: OnebotInboundMediaKind::File,
            segment: OnebotMediaSegmentKind::File,
            file_ref: String::new(),
            file_id: Some("napcat-report-id".to_string()),
            file_name: Some("报表.zip".to_string()),
            napcat_file_name: None,
            mime_hint: None,
        };
        let (parts, notices) = onebot_unmaterialized_media_parts(
            &manager,
            "channel-inbound-file-api",
            Some(123),
            Some(456),
            &[media_ref],
        )
        .await;

        let action = responder.await.expect("假对端任务不能 panic");
        assert_eq!(action, "get_group_file_url", "群文件必须走群文件地址接口");
        assert!(notices.is_empty(), "不该产生附件不可用提示，实际={notices:?}");
        assert_eq!(file_mock.calls(), 0, "只取地址，不许下载字节");
        match parts.first().expect("必须产出一个内容项") {
            ChatIngressPart::Text { text } => {
                assert!(
                    text.contains(&file_url),
                    "链接文本必须带接口给的地址，实际={text}"
                );
            }
            other => panic!("文件段必须产出链接文本，实际={other:?}"),
        }
    }

    /// 语音段只有相对文件名：入站用 `get_file` 的 url 形态换一个地址，同样不下载。
    #[tokio::test]
    async fn inbound_record_without_segment_url_should_ask_get_file_for_link_only() {
        let server = MockServer::start();
        let file_mock = server.mock(|when, then| {
            when.method(GET).path("/voice.amr");
            then.status(200).body("VOICE-BYTES");
        });
        let file_url = format!("{}/voice.amr", server.base_url());

        let manager = OnebotV11WsManager::new();
        let (rx, pending) = onebot_test_peer(&manager, "channel-inbound-record").await;
        let responder =
            onebot_test_spawn_responder(rx, pending, serde_json::json!({ "url": file_url }));
        let media_ref = OnebotInboundMediaRef {
            kind: OnebotInboundMediaKind::File,
            segment: OnebotMediaSegmentKind::Record,
            file_ref: "abc.amr".to_string(),
            file_id: Some("voice-id".to_string()),
            file_name: Some("语音.amr".to_string()),
            napcat_file_name: None,
            mime_hint: Some("audio/x-silk".to_string()),
        };
        let (parts, notices) = onebot_unmaterialized_media_parts(
            &manager,
            "channel-inbound-record",
            Some(123),
            Some(456),
            &[media_ref],
        )
        .await;

        let action = responder.await.expect("假对端任务不能 panic");
        assert_eq!(action, "get_file", "语音段用 get_file 的 url 形态换地址");
        assert!(notices.is_empty(), "不该产生附件不可用提示，实际={notices:?}");
        assert_eq!(file_mock.calls(), 0, "只取地址，不许下载字节");
        match parts.first().expect("必须产出一个内容项") {
            ChatIngressPart::Attachment {
                path,
                bytes_base64,
                ..
            } => {
                assert!(path.is_none());
                assert_eq!(
                    bytes_base64.as_deref(),
                    Some(format!("@remote:{file_url}").as_str())
                );
            }
            other => panic!("语音段必须产出附件引用，实际={other:?}"),
        }
    }
}

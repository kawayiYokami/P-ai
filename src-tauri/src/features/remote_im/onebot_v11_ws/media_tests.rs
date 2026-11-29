// ==================== 入站取地址：只留地址，不下载字节 ====================
//
// 入站只做一件事：把每一段的取用地址带进内容项。
// - 图片 / 语音段 → `@remote:<地址>` 附件项。
// - 文件 / 视频段 → 一行链接文本，由模型或用户自行决定是否下载。
// 段内已经有 http url 就一个请求都不发；没有才问一次接口要地址（仍然不下字节）。

#[cfg(test)]
mod inbound_file_segment_source_tests {
    use super::*;
    use httpmock::prelude::*;
    use std::sync::Arc;
    use tokio::sync::{broadcast, oneshot};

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

    fn test_media_ref(
        kind: OnebotInboundMediaKind,
        segment: OnebotMediaSegmentKind,
        file_ref: &str,
        file_id: Option<&str>,
        file_name: Option<&str>,
        mime_hint: Option<&str>,
    ) -> OnebotInboundMediaRef {
        OnebotInboundMediaRef {
            kind,
            segment,
            file_ref: file_ref.to_string(),
            file_id: file_id.map(ToOwned::to_owned),
            file_name: file_name.map(ToOwned::to_owned),
            mime_hint: mime_hint.map(ToOwned::to_owned),
        }
    }

    fn assert_remote_attachment(parts: &[ChatIngressPart], expected_ref: &str) {
        match parts.first().expect("必须产出一个内容项") {
            ChatIngressPart::Attachment {
                path,
                bytes_base64,
                ..
            } => {
                assert!(path.is_none(), "未物化内容项不该带本地路径");
                assert_eq!(
                    bytes_base64.as_deref(),
                    Some(format!("@remote:{expected_ref}").as_str()),
                    "必须只留地址"
                );
            }
            other => panic!("该段必须产出附件引用，实际={other:?}"),
        }
    }

    fn assert_attachment_link_text(parts: &[ChatIngressPart], expected_url: &str) {
        match parts.first().expect("必须产出一个内容项") {
            ChatIngressPart::Text { text } => {
                assert!(text.contains("[附件]"), "必须是附件链接行，实际={text}");
                assert!(
                    text.contains(expected_url),
                    "链接文本必须带下载地址，实际={text}"
                );
            }
            other => panic!("该段必须产出链接文本，实际={other:?}"),
        }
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
        let media_ref = test_media_ref(
            OnebotInboundMediaKind::Image,
            OnebotMediaSegmentKind::Image,
            &url,
            None,
            Some("照片.png"),
            Some("image/png"),
        );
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
        assert_remote_attachment(&parts, &url);
        match parts.first().expect("必须产出一个内容项") {
            ChatIngressPart::Attachment { mime, name, .. } => {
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
        let media_ref = test_media_ref(
            OnebotInboundMediaKind::File,
            OnebotMediaSegmentKind::File,
            &url,
            None,
            Some("季度报表.zip"),
            None,
        );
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
        assert_attachment_link_text(&parts, &url);
        match parts.first().expect("必须产出一个内容项") {
            ChatIngressPart::Text { text } => {
                assert!(text.contains("季度报表.zip"), "必须带文件名，实际={text}");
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
        let media_ref = test_media_ref(
            OnebotInboundMediaKind::File,
            OnebotMediaSegmentKind::File,
            "",
            Some("napcat-report-id"),
            Some("报表.zip"),
            None,
        );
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
        assert_attachment_link_text(&parts, &file_url);
    }

    /// 语音段有段内地址：记进 `@remote:` 引用，不发请求。
    #[tokio::test]
    async fn inbound_record_with_segment_url_should_keep_url_without_downloading() {
        let server = MockServer::start();
        let file_mock = server.mock(|when, then| {
            when.method(GET).path("/voice.amr");
            then.status(200).body("VOICE-BYTES");
        });
        let url = format!("{}/voice.amr", server.base_url());

        let manager = OnebotV11WsManager::new();
        let (rx, _pending) = onebot_test_peer(&manager, "channel-inbound-record-url").await;
        let collector = onebot_test_spawn_action_collector(rx);
        let media_ref = test_media_ref(
            OnebotInboundMediaKind::File,
            OnebotMediaSegmentKind::Record,
            &url,
            Some("voice-id-should-be-ignored"),
            Some("语音.amr"),
            Some("audio/x-silk"),
        );
        let (parts, notices) = onebot_unmaterialized_media_parts(
            &manager,
            "channel-inbound-record-url",
            Some(123),
            Some(456),
            &[media_ref],
        )
        .await;

        let actions = collector.await.expect("收集任务不能 panic");
        assert!(actions.is_empty(), "段内有地址就不该问接口，实际={actions:?}");
        assert!(notices.is_empty(), "不该产生附件不可用提示，实际={notices:?}");
        assert_eq!(file_mock.calls(), 0, "语音段入站不该下载字节");
        assert_remote_attachment(&parts, &url);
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
        let media_ref = test_media_ref(
            OnebotInboundMediaKind::File,
            OnebotMediaSegmentKind::Record,
            "abc.amr",
            Some("voice-id"),
            Some("语音.amr"),
            Some("audio/x-silk"),
        );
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
        assert_remote_attachment(&parts, &file_url);
    }

    /// 视频段有段内地址：按文件处理，只给链接文本，不下载。
    #[tokio::test]
    async fn inbound_video_with_segment_url_should_expose_link_without_downloading() {
        let server = MockServer::start();
        let file_mock = server.mock(|when, then| {
            when.method(GET).path("/clip.mp4");
            then.status(200).body("VIDEO-BYTES");
        });
        let url = format!("{}/clip.mp4", server.base_url());

        let manager = OnebotV11WsManager::new();
        let (rx, _pending) = onebot_test_peer(&manager, "channel-inbound-video-url").await;
        let collector = onebot_test_spawn_action_collector(rx);
        let media_ref = test_media_ref(
            OnebotInboundMediaKind::File,
            OnebotMediaSegmentKind::Video,
            &url,
            None,
            Some("片段.mp4"),
            Some("video/mp4"),
        );
        let (parts, notices) = onebot_unmaterialized_media_parts(
            &manager,
            "channel-inbound-video-url",
            Some(123),
            Some(456),
            &[media_ref],
        )
        .await;

        let actions = collector.await.expect("收集任务不能 panic");
        assert!(actions.is_empty(), "段内有地址就不该问接口，实际={actions:?}");
        assert!(notices.is_empty(), "不该产生附件不可用提示，实际={notices:?}");
        assert_eq!(file_mock.calls(), 0, "视频段入站不该下载字节");
        assert_attachment_link_text(&parts, &url);
    }

    /// 视频段没有段内地址：入站问一次 `get_file` 只取链接，仍然不下载。
    #[tokio::test]
    async fn inbound_video_without_segment_url_should_ask_get_file_for_link_only() {
        let server = MockServer::start();
        let file_mock = server.mock(|when, then| {
            when.method(GET).path("/clip.mp4");
            then.status(200).body("VIDEO-BYTES");
        });
        let file_url = format!("{}/clip.mp4", server.base_url());

        let manager = OnebotV11WsManager::new();
        let (rx, pending) = onebot_test_peer(&manager, "channel-inbound-video").await;
        let responder =
            onebot_test_spawn_responder(rx, pending, serde_json::json!({ "url": file_url }));
        let media_ref = test_media_ref(
            OnebotInboundMediaKind::File,
            OnebotMediaSegmentKind::Video,
            "clip.mp4",
            Some("video-id"),
            Some("片段.mp4"),
            Some("video/mp4"),
        );
        let (parts, notices) = onebot_unmaterialized_media_parts(
            &manager,
            "channel-inbound-video",
            Some(123),
            Some(456),
            &[media_ref],
        )
        .await;

        let action = responder.await.expect("假对端任务不能 panic");
        assert_eq!(action, "get_file", "视频段用 get_file 的 url 形态换地址");
        assert!(notices.is_empty(), "不该产生附件不可用提示，实际={notices:?}");
        assert_eq!(file_mock.calls(), 0, "只取地址，不许下载字节");
        assert_attachment_link_text(&parts, &file_url);
    }

    /// 两者都没有：不许静默，必须产出「附件不可用」提示。
    #[tokio::test]
    async fn inbound_media_without_url_and_file_id_should_report_unavailable() {
        let manager = OnebotV11WsManager::new();
        let media_ref = test_media_ref(
            OnebotInboundMediaKind::File,
            OnebotMediaSegmentKind::File,
            "",
            None,
            Some("无名文件.zip"),
            None,
        );
        let (parts, notices) = onebot_unmaterialized_media_parts(
            &manager,
            "channel-empty",
            Some(123),
            Some(456),
            &[media_ref],
        )
        .await;

        assert!(parts.is_empty(), "取不到地址时不该产出内容项，实际={parts:?}");
        assert_eq!(notices.len(), 1, "必须且只产出一条提示，实际={notices:?}");
        assert!(
            notices[0].contains("附件不可用"),
            "提示必须明说附件不可用，实际={notices:?}"
        );
    }

    /// 同一条 http 地址：放在 `url` 里且 `type=file` → 进段内地址（AstrBot 的 Lagrange 分支）；
    /// 放在 `file` 里且 `type=record` → 同样是段内地址（record 不套 file 段的 http 判据）。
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
            "record 段必须被认成 Record，才能按语音段处理"
        );
        assert_eq!(
            media_refs[1].file_ref, "https://example.com/a.mp3",
            "record 段的 file 字段就是段内地址，不套 file 段的 http 判据"
        );
        assert_eq!(media_refs[1].mime_hint.as_deref(), Some("audio/x-silk"));
    }
    /// 图片段没有可识别后缀时，仍然产出 `@remote:` 图片项，不许整张图变成一行文本。
    ///
    /// 事故形态：`mime` 全靠文件名后缀推断，推不出就是 `application/octet-stream`，
    /// 投影层据此判成「既不是图片也不是语音」→ 内容项为空，草稿与下载入口一起消失。
    /// 段类型本来就说明它是图片，`mime` 只该是提示。
    #[tokio::test]
    async fn inbound_image_without_extension_should_still_project_remote_image() {
        let manager = OnebotV11WsManager::new();
        let (rx, _pending) = onebot_test_peer(&manager, "channel-inbound-noext").await;
        let collector = onebot_test_spawn_action_collector(rx);
        let url = "https://example.com/raw?file=abc".to_string();
        let media_ref = test_media_ref(
            OnebotInboundMediaKind::Image,
            OnebotMediaSegmentKind::Image,
            &url,
            None,
            // 名字没有后缀，段里也没带 mime：只能靠段类型判断。
            Some("照片"),
            None,
        );
        let (parts, notices) = onebot_unmaterialized_media_parts(
            &manager,
            "channel-inbound-noext",
            Some(123),
            Some(456),
            &[media_ref],
        )
        .await;

        let actions = collector.await.expect("收集任务不能 panic");
        assert!(actions.is_empty(), "段内有地址就不该问接口，实际={actions:?}");
        assert!(notices.is_empty(), "不该产生附件不可用提示，实际={notices:?}");
        assert_remote_attachment(&parts, &url);
        let ingress_part = parts.first().expect("必须产出一个内容项").clone();
        match &ingress_part {
            ChatIngressPart::Attachment { mime, name, .. } => {
                assert!(
                    mime.starts_with("image/"),
                    "图片段的 mime 必须落在 image/ 下，实际={mime}"
                );
                assert_eq!(name, "照片");
            }
            other => panic!("图片段必须产出附件引用，实际={other:?}"),
        }

        // 走到投影层：内容项必须还是图片，引用原样留着。
        let state = crate::tests::test_chat_runtime_state();
        let ChatIngressPart::Attachment {
            path,
            bytes_base64,
            mime,
            name,
        } = ingress_part
        else {
            unreachable!("上面已经确认是附件");
        };
        let outcome = normalize_attachment_ingress(
            &state,
            AttachmentIngressInput {
                path,
                bytes_base64,
                mime,
                name,
                storage_subdir: Some("contacts/c/group/g/downloads".to_string()),
            },
        );
        assert!(
            outcome.warnings.is_empty(),
            "无后缀图片不该产生告警，实际={:?}",
            outcome.warnings
        );
        match outcome.part.expect("图片必须投影出内容项") {
            MessagePart::Image { bytes_base64, .. } => {
                assert_eq!(bytes_base64, format!("@remote:{url}"))
            }
            other => panic!("无后缀图片必须投影成 Image，实际={other:?}"),
        }
    }

}

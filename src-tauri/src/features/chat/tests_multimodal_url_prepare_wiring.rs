// ==================== 百炼多模态 URL 预处理不许再走丢 ====================
//
// 旧链在「每个候选模型发出请求之前」调一次
// `maybe_prepare_aliyun_multimodal_urls_for_candidate`：把图片 / 音频换成
// dashscope 的 OSS URL，并给 resolved_api 补上 `X-DashScope-OssResourceResolve` 头。
// 调度降级重构把旧链整条删掉时，这个调用一起没了，带附件的百炼请求会被上游拒掉。
//
// 这里用源码扫描把「调用点存在且位置正确」钉住——扫描只能防「代码被删掉」，
// 防不住语义漂移；真正的行为验证依赖 dashscope 域名，本机做不到端到端。

/// 调度执行器源文件（构造状态 5 运行时的唯一落点）。
fn dispatch_exec_source() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("features")
        .join("system")
        .join("commands")
        .join("chat_and_runtime")
        .join("core_send_inner")
        .join("dispatch_exec.rs");
    std::fs::read_to_string(&path).expect("read dispatch exec source")
}

/// 候选请求发出前必须做百炼多模态 URL 预处理，且只做一次。
#[test]
fn start_stream_should_prepare_aliyun_multimodal_urls_before_request() {
    let source = dispatch_exec_source();
    let call = "maybe_prepare_aliyun_multimodal_urls_for_candidate(";
    assert_eq!(
        source.matches(call).count(),
        1,
        "状态 5 构造运行时必须且只能做一次百炼多模态 URL 预处理：多一份会重复上传，少一份带附件的请求会被上游拒掉"
    );

    let call_at = source.find(call).expect("预处理调用点存在");
    let attach_at = source
        .find("attach_genai_tool_loop_runtime(")
        .expect("运行时构造点存在");
    assert!(
        call_at < attach_at,
        "预处理必须发生在运行时构造之前：它改写的是这一轮真正要发出去的 prepared 提示词"
    );

    // persist_cache = true：缓存写进会话元数据，下一轮才能命中而不重复上传。
    let call_block_end = source[call_at..]
        .find(")\n")
        .map(|offset| call_at + offset)
        .unwrap_or(source.len());
    let call_block = &source[call_at..call_block_end];
    assert!(
        call_block.trim_end().ends_with("true,"),
        "预处理必须带 persist_cache=true，否则缓存不落盘、每次请求都重传附件：实际={call_block}"
    );
}

/// 别的发送路径不许再各写一份预处理：一份实现、一个落点。
#[test]
fn only_dispatch_exec_should_call_aliyun_multimodal_prepare() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("features")
        .join("system")
        .join("commands")
        .join("chat_and_runtime")
        .join("core_send_inner");
    let mut callers = Vec::<String>::new();
    for entry in std::fs::read_dir(&dir).expect("read core_send_inner dir") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("rs") {
            continue;
        }
        let content = std::fs::read_to_string(&path).expect("read source file");
        if content.contains("maybe_prepare_aliyun_multimodal_urls_for_candidate(") {
            callers.push(
                path.file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or_default()
                    .to_string(),
            );
        }
    }
    assert_eq!(
        callers,
        vec!["dispatch_exec.rs".to_string()],
        "百炼多模态 URL 预处理只允许在状态 5 的运行时构造处调用一次，实际={callers:?}"
    );
}

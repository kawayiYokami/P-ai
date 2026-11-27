// ==================== 模型健康度落盘桶 ====================
//
// 只服务 7 天兜底查询：内存态是 24 小时窗口的实时源，这里是它的快照。
// 写入一律是「增量累加」（UPSERT 加法），内存水位由调用方维护，这里不做反向覆盖。

/// 一行桶数据。计数按下标存，顺序由 `MODEL_HEALTH_STORE_FIELD_COUNT` 这段注释钉死，
/// 不跟着内存态的字段改序——两边各是一套独立布局，转换在 `model_health.rs` 里做。
///
/// 下标：0 请求次数、1 成功、2 鉴权、3 参数、4 上下文超长、5 限流、6 网络、7 超时、8 其它。
pub(super) const MODEL_HEALTH_STORE_FIELD_COUNT: usize = 9;

#[derive(Debug, Clone)]
pub(super) struct ModelHealthStoreRow {
    pub hour_index: i64,
    pub provider_key: String,
    pub model_name: String,
    pub counters: [u64; MODEL_HEALTH_STORE_FIELD_COUNT],
}

/// 累加一次增量到指定小时桶。
pub(super) fn model_health_bucket_upsert(
    data_path: &PathBuf,
    hour_index: i64,
    provider_key: &str,
    model_name: &str,
    counters: &[u64; MODEL_HEALTH_STORE_FIELD_COUNT],
) -> Result<(), String> {
    let provider_key = provider_key.trim();
    let model_name = model_name.trim();
    if provider_key.is_empty() || model_name.is_empty() {
        return Ok(());
    }
    chat_metadata_store_with_library_read(data_path, || {
        let conn = chat_metadata_store_open(data_path)?;
        conn.execute(
            "INSERT INTO model_health_bucket (
               hour_index, provider_key, model_name, request_count, success_count,
               auth_fail, param_fail, context_overflow_fail, rate_limit_fail,
               network_fail, timeout_fail, other_fail, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(hour_index, provider_key, model_name) DO UPDATE SET
               request_count=request_count+excluded.request_count,
               success_count=success_count+excluded.success_count,
               auth_fail=auth_fail+excluded.auth_fail,
               param_fail=param_fail+excluded.param_fail,
               context_overflow_fail=context_overflow_fail+excluded.context_overflow_fail,
               rate_limit_fail=rate_limit_fail+excluded.rate_limit_fail,
               network_fail=network_fail+excluded.network_fail,
               timeout_fail=timeout_fail+excluded.timeout_fail,
               other_fail=other_fail+excluded.other_fail,
               updated_at=excluded.updated_at",
            rusqlite::params![
                hour_index,
                provider_key,
                model_name,
                counters[0] as i64,
                counters[1] as i64,
                counters[2] as i64,
                counters[3] as i64,
                counters[4] as i64,
                counters[5] as i64,
                counters[6] as i64,
                counters[7] as i64,
                counters[8] as i64,
                now_iso(),
            ],
        )
        .map_err(|err| {
            format!("写入模型健康度桶失败，provider_key={provider_key}，model_name={model_name}，error={err}")
        })?;
        Ok(())
    })
}

/// 读 `since_hour`（含）之后的所有桶，按 `provider_key + model_name` 聚合。
/// 返回顺序不保证，排序交给调用方。
pub(super) fn model_health_bucket_totals(
    data_path: &PathBuf,
    since_hour: i64,
) -> Result<Vec<ModelHealthStoreRow>, String> {
    chat_metadata_store_with_library_read(data_path, || {
        let conn = chat_metadata_store_open(data_path)?;
        let mut statement = conn
            .prepare(
                "SELECT provider_key, model_name,
                   SUM(request_count), SUM(success_count), SUM(auth_fail), SUM(param_fail),
                   SUM(context_overflow_fail), SUM(rate_limit_fail), SUM(network_fail),
                   SUM(timeout_fail), SUM(other_fail)
                 FROM model_health_bucket
                 WHERE hour_index >= ?1
                 GROUP BY provider_key, model_name",
            )
            .map_err(|err| format!("准备读取模型健康度桶失败: {err}"))?;
        let rows = statement
            .query_map(rusqlite::params![since_hour], |row| {
                Ok(ModelHealthStoreRow {
                    hour_index: since_hour,
                    provider_key: row.get(0)?,
                    model_name: row.get(1)?,
                    counters: [
                        row.get::<_, i64>(2)? as u64,
                        row.get::<_, i64>(3)? as u64,
                        row.get::<_, i64>(4)? as u64,
                        row.get::<_, i64>(5)? as u64,
                        row.get::<_, i64>(6)? as u64,
                        row.get::<_, i64>(7)? as u64,
                        row.get::<_, i64>(8)? as u64,
                        row.get::<_, i64>(9)? as u64,
                        row.get::<_, i64>(10)? as u64,
                    ],
                })
            })
            .map_err(|err| format!("读取模型健康度桶失败: {err}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|err| format!("解析模型健康度桶失败: {err}"))?);
        }
        Ok(out)
    })
}

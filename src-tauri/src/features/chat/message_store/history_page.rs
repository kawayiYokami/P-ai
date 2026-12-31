// 只读流水没有上下文压缩，可能多年都在同一个物理块。按从零开始的连续 sequence
// 划分展示块，追加不会改变旧消息所在的页；不向流水插入伪造的压缩分隔消息。
const HISTORY_PAGE_SIZE: i64 = 100;

/// 跨页定位仅查本会话的本地消息 ID。摘要只取每页首尾索引，正文仅组装选中页。
pub(super) fn chat_store_read_history_page(
    paths: &MessageStorePaths,
    requested_block_id: Option<u32>,
    anchor_message_id: Option<&str>,
) -> Result<Option<MessageStoreBlockPage>, String> {
    chat_metadata_store_with_read_snapshot(paths, || {
        let conn = chat_metadata_store_open(&paths.data_path)?;
        let last: Option<i64> = conn
            .query_row(
                "SELECT MAX(sequence) FROM message_locator WHERE conversation_id=?1",
                [&paths.conversation_id],
                |row| row.get(0),
            )
            .map_err(|err| format!("读取历史消息末尾失败：{err}"))?;
        let Some(last) = last else { return Ok(None) };
        let latest_id =
            u32::try_from(last / HISTORY_PAGE_SIZE).map_err(|_| "历史消息页号无效。")?;
        let selected_block_id = match anchor_message_id {
            Some(id) => {
                let locator = chat_metadata_store_read_locator_by_id_with_conn(&conn, paths, id)?
                    .ok_or("在当前历史消息中找不到这条原文。")?;
                u32::try_from(locator.sequence / HISTORY_PAGE_SIZE)
                    .map_err(|_| "历史消息页号无效。")?
            }
            None => requested_block_id
                .filter(|id| *id <= latest_id)
                .unwrap_or(latest_id),
        };
        let mut edges = conn
            .prepare(
                "SELECT a.message_id, a.created_at, b.message_id, b.created_at
             FROM message_locator a JOIN message_locator b ON b.conversation_id=a.conversation_id
             WHERE a.conversation_id=?1 AND a.sequence=?2 AND b.sequence=?3",
            )
            .map_err(|err| format!("准备读取历史消息页边界失败：{err}"))?;
        let mut blocks = Vec::new();
        for block_id in 0..=latest_id {
            let first = i64::from(block_id) * HISTORY_PAGE_SIZE;
            let end = (first + HISTORY_PAGE_SIZE - 1).min(last);
            let summary = edges
                .query_row(
                    rusqlite::params![paths.conversation_id, first, end],
                    |row| {
                        Ok(MessageStoreBlockSummary {
                            block_id,
                            message_count: (end - first + 1) as usize,
                            first_message_id: row.get(0)?,
                            first_created_at: row
                                .get::<_, Option<String>>(1)?
                                .filter(|v| !v.is_empty()),
                            last_message_id: row.get(2)?,
                            last_created_at: row
                                .get::<_, Option<String>>(3)?
                                .filter(|v| !v.is_empty()),
                            is_latest: block_id == latest_id,
                        })
                    },
                )
                .map_err(|err| format!("读取第 {block_id} 块历史消息边界失败：{err}"))?;
            blocks.push(summary);
        }
        let start = i64::from(selected_block_id) * HISTORY_PAGE_SIZE;
        let locators = chat_metadata_store_query_locators(
            &conn,
            &paths.conversation_id,
            "AND sequence>=?2 AND sequence<?3",
            &[&start, &(start + HISTORY_PAGE_SIZE)],
        )?;
        // 缓存版会组装整个物理块；流水只按选中的定位器解码。
        let messages = chat_metadata_store_read_messages_for_locators(paths, &locators, false)?;
        Ok(Some(MessageStoreBlockPage {
            blocks,
            selected_block_id,
            messages,
            has_prev_block: selected_block_id > 0,
            has_next_block: selected_block_id < latest_id,
        }))
    })
}

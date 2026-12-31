mod message_store {
    // 本模块的死代码尚未清理：早期「文件目录 + 索引」读取路径已被 sqlite 索引路径取代，
    // 存量约 70 个未使用函数待逐层删除（删一个会暴露下一层，需迭代编译收敛）。
    // 清理完成前保留整模块压制，否则这 70 条警告会淹没其它文件的新增警告。
    #![allow(dead_code)]

    use super::*;

    include!("paths.rs");
    include!("manifest.rs");
    include!("meta.rs");
    include!("index.rs");
    include!("active_plan.rs");
    include!("active_dispatch.rs");
    include!("sqlite.rs");
    include!("jsonl_snapshot.rs");
    include!("zstd_blocks.rs");
    include!("group_lines.rs");
    include!("verification.rs");
    include!("store.rs");
    include!("history_page.rs");
    include!("persist.rs");
    include!("migration.rs");
    include!("migration_v4.rs");
    include!("migration_v5.rs");
    include!("usage_trail.rs");
    include!("model_health_store.rs");
    include!("repair.rs");
}

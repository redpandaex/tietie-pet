/// Phase 1/2 SQLite 持久化表结构预留（待开启 rusqlite 后端时直接迁移）。
pub const SQLITE_SCHEMA_V1: &str = r#"
CREATE TABLE IF NOT EXISTS growth_profile (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    fullness REAL NOT NULL DEFAULT 82.0,
    energy REAL NOT NULL DEFAULT 86.0,
    mood REAL NOT NULL DEFAULT 90.0,
    focus REAL NOT NULL DEFAULT 75.0,
    bond_exp INTEGER NOT NULL DEFAULT 0,
    total_pats INTEGER NOT NULL DEFAULT 0,
    total_snacks INTEGER NOT NULL DEFAULT 0,
    companion_minutes INTEGER NOT NULL DEFAULT 0,
    personality_focused REAL NOT NULL DEFAULT 25.0,
    personality_foodie REAL NOT NULL DEFAULT 25.0,
    personality_chatty REAL NOT NULL DEFAULT 20.0,
    personality_clingy REAL NOT NULL DEFAULT 30.0,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS unlocks (
    item_id TEXT PRIMARY KEY,
    category TEXT NOT NULL,
    unlocked_at TEXT NOT NULL
);

-- Phase 2 预留：每日贴贴成长日记
CREATE TABLE IF NOT EXISTS diary_entries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    diary_date TEXT NOT NULL,
    author TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL
);

-- Phase 2 预留：Agent 长期记忆
CREATE TABLE IF NOT EXISTS memories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    category TEXT NOT NULL,
    summary TEXT NOT NULL,
    importance INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL
);

-- Phase 2 预留：轻工具待办事项
CREATE TABLE IF NOT EXISTS todos (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    completed INTEGER NOT NULL DEFAULT 0,
    due_at TEXT,
    created_at TEXT NOT NULL
);
"#;

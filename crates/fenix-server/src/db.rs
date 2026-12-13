//! SQLite storage. One connection behind a mutex: an instance serves a community, not millions of
//! users, and SQLite in WAL mode handles that comfortably.

use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use rusqlite::Connection;

const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE users (
    id INTEGER PRIMARY KEY,
    username TEXT NOT NULL UNIQUE COLLATE NOCASE,
    email TEXT UNIQUE COLLATE NOCASE,
    password_hash TEXT NOT NULL,
    global_name TEXT,
    avatar TEXT,
    bio TEXT NOT NULL DEFAULT '',
    created_ms INTEGER NOT NULL
);
CREATE TABLE tokens (
    token TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_ms INTEGER NOT NULL
);
CREATE TABLE guilds (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    icon TEXT,
    owner_id INTEGER NOT NULL REFERENCES users(id)
);
CREATE TABLE roles (
    id INTEGER PRIMARY KEY,
    guild_id INTEGER NOT NULL REFERENCES guilds(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    permissions TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0,
    color INTEGER NOT NULL DEFAULT 0,
    hoist INTEGER NOT NULL DEFAULT 0,
    mentionable INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE members (
    guild_id INTEGER NOT NULL REFERENCES guilds(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    nick TEXT,
    roles TEXT NOT NULL DEFAULT '[]',
    joined_ms INTEGER NOT NULL,
    PRIMARY KEY (guild_id, user_id)
);
CREATE TABLE channels (
    id INTEGER PRIMARY KEY,
    guild_id INTEGER REFERENCES guilds(id) ON DELETE CASCADE,
    type INTEGER NOT NULL,
    name TEXT,
    topic TEXT,
    position INTEGER NOT NULL DEFAULT 0,
    parent_id INTEGER,
    last_message_id INTEGER
);
CREATE TABLE channel_recipients (
    channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    PRIMARY KEY (channel_id, user_id)
);
CREATE TABLE messages (
    id INTEGER PRIMARY KEY,
    channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    author_id INTEGER NOT NULL REFERENCES users(id),
    content TEXT NOT NULL,
    type INTEGER NOT NULL DEFAULT 0,
    edited_ms INTEGER,
    reference_id INTEGER,
    nonce TEXT
);
CREATE INDEX messages_by_channel ON messages(channel_id, id);
CREATE INDEX members_by_user ON members(user_id);
"#,
    r#"
CREATE TABLE invites (
    code TEXT PRIMARY KEY,
    guild_id INTEGER NOT NULL REFERENCES guilds(id) ON DELETE CASCADE,
    channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    inviter_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    max_age INTEGER NOT NULL,
    max_uses INTEGER NOT NULL,
    uses INTEGER NOT NULL DEFAULT 0,
    temporary INTEGER NOT NULL DEFAULT 0,
    created_ms INTEGER NOT NULL
);
CREATE INDEX invites_by_guild ON invites(guild_id);
CREATE TABLE reactions (
    message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    emoji_key TEXT NOT NULL,
    emoji_name TEXT,
    emoji_id INTEGER,
    created_ms INTEGER NOT NULL,
    PRIMARY KEY (message_id, emoji_key, user_id)
);
CREATE TABLE relationships (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    other_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    type INTEGER NOT NULL,
    since_ms INTEGER NOT NULL,
    PRIMARY KEY (user_id, other_id)
);
ALTER TABLE channels ADD COLUMN owner_id INTEGER;
"#,
    r#"
CREATE TABLE attachments (
    id INTEGER PRIMARY KEY,
    message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    channel_id INTEGER NOT NULL,
    filename TEXT NOT NULL,
    size INTEGER NOT NULL,
    content_type TEXT,
    width INTEGER,
    height INTEGER,
    key TEXT NOT NULL,
    description TEXT,
    duration_secs REAL,
    waveform TEXT
);
CREATE INDEX attachments_by_message ON attachments(message_id);
"#,
    r#"
CREATE TABLE bans (
    guild_id INTEGER NOT NULL REFERENCES guilds(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    reason TEXT,
    PRIMARY KEY (guild_id, user_id)
);
CREATE TABLE pins (
    channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    pinned_ms INTEGER NOT NULL,
    PRIMARY KEY (channel_id, message_id)
);
CREATE TABLE read_states (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    last_message_id INTEGER NOT NULL,
    PRIMARY KEY (user_id, channel_id)
);
"#,
    // Message search: an external-content FTS5 index over `messages.content`, kept in sync by
    // triggers and filled from the existing messages.
    r#"
CREATE VIRTUAL TABLE messages_fts USING fts5(
    content,
    content = 'messages',
    content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2'
);
INSERT INTO messages_fts (messages_fts) VALUES ('rebuild');
CREATE TRIGGER messages_fts_insert AFTER INSERT ON messages BEGIN
    INSERT INTO messages_fts (rowid, content) VALUES (new.id, new.content);
END;
CREATE TRIGGER messages_fts_delete AFTER DELETE ON messages BEGIN
    INSERT INTO messages_fts (messages_fts, rowid, content) VALUES ('delete', old.id, old.content);
END;
CREATE TRIGGER messages_fts_update AFTER UPDATE OF content ON messages BEGIN
    INSERT INTO messages_fts (messages_fts, rowid, content) VALUES ('delete', old.id, old.content);
    INSERT INTO messages_fts (rowid, content) VALUES (new.id, new.content);
END;
"#,
    // Per-user settings: notification settings per guild (`guild_id` 0 = DMs) as a JSON object, and
    // the client's protobuf settings blobs (`type` 1 = preloaded settings, 2 = frecency).
    r#"
CREATE TABLE user_guild_settings (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    guild_id INTEGER NOT NULL,
    settings TEXT NOT NULL,
    PRIMARY KEY (user_id, guild_id)
);
CREATE TABLE user_settings_proto (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    type INTEGER NOT NULL,
    data BLOB NOT NULL,
    PRIMARY KEY (user_id, type)
);
"#,
    "ALTER TABLE users ADD COLUMN banner TEXT;
     ALTER TABLE users ADD COLUMN pronouns TEXT NOT NULL DEFAULT '';",
    // Custom guild emojis; the image lives in the media store under `emojis/<id>/data`.
    r#"
CREATE TABLE emojis (
    id INTEGER PRIMARY KEY,
    guild_id INTEGER NOT NULL REFERENCES guilds(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    animated INTEGER NOT NULL DEFAULT 0,
    user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    available INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX emojis_by_guild ON emojis(guild_id, id);
"#,
    // Web Push subscriptions (UnifiedPush endpoints), one per device: tied to the token that
    // registered it, so signing out of that device drops it.
    r#"
CREATE TABLE push_subscriptions (
    endpoint TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token TEXT NOT NULL REFERENCES tokens(token) ON DELETE CASCADE,
    p256dh TEXT NOT NULL,
    auth TEXT NOT NULL,
    created_ms INTEGER NOT NULL
);
CREATE INDEX push_by_user ON push_subscriptions(user_id);
"#,
];

/// The full schema on a bare connection, for unit tests.
#[cfg(test)]
pub(crate) fn tests_schema(conn: &mut Connection) {
    migrate(conn, MIGRATIONS.len()).expect("migrations");
}

/// Applies the migrations not yet applied, up to `upto` (exclusive).
fn migrate(conn: &mut Connection, upto: usize) -> Result<()> {
    let version: usize = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate().take(upto).skip(version) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", i + 1)?;
        tx.commit()?;
    }
    Ok(())
}

#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        Self::setup(conn)
    }

    pub fn memory() -> Result<Self> {
        Self::setup(Connection::open_in_memory()?)
    }

    fn setup(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrate(&mut conn, MIGRATIONS.len())?;
        Ok(Self(Arc::new(Mutex::new(conn))))
    }

    /// Runs `f` on the connection from a blocking thread so the async runtime never waits on disk.
    pub async fn run<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let db = self.0.clone();
        tokio::task::spawn_blocking(move || {
            let mut conn = db.lock().expect("db lock");
            f(&mut conn)
        })
        .await?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrations_apply_once() {
        let db = Db::memory().unwrap();
        let v: usize = db
            .run(|c| Ok(c.pragma_query_value(None, "user_version", |r| r.get(0))?))
            .await
            .unwrap();
        assert_eq!(v, MIGRATIONS.len());
    }

    /// The search index is filled with the messages written before it existed, then follows edits
    /// and deletions.
    #[test]
    fn search_index_covers_old_and_new_messages() {
        let mut c = Connection::open_in_memory().unwrap();
        migrate(&mut c, 4).unwrap();
        c.execute_batch(
            "INSERT INTO users (id, username, password_hash, created_ms) VALUES (1, 'clem', '', 0);
             INSERT INTO channels (id, type) VALUES (2, 1);
             INSERT INTO messages (id, channel_id, author_id, content) VALUES (3, 2, 1, 'Le café est prêt');",
        )
        .unwrap();
        migrate(&mut c, MIGRATIONS.len()).unwrap();
        let hits = |c: &Connection, q: &str| -> Vec<i64> {
            c.prepare("SELECT rowid FROM messages_fts WHERE messages_fts MATCH ?1 ORDER BY rowid")
                .unwrap()
                .query_map([q], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert_eq!(hits(&c, "cafe"), vec![3], "accents are folded");
        c.execute(
            "INSERT INTO messages (id, channel_id, author_id, content) VALUES (4, 2, 1, 'un autre café')",
            [],
        )
        .unwrap();
        assert_eq!(hits(&c, "café"), vec![3, 4]);
        c.execute("UPDATE messages SET content = 'du thé' WHERE id = 3", [])
            .unwrap();
        assert_eq!(hits(&c, "café"), vec![4]);
        assert_eq!(hits(&c, "thé"), vec![3]);
        c.execute("DELETE FROM messages WHERE id = 4", []).unwrap();
        assert!(hits(&c, "café").is_empty());
    }
}

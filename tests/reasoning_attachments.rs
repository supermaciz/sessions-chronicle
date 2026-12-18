use rusqlite::Connection;
use sessions_chronicle::database::{load_reasoning_attachment, schema::initialize_database};
use std::path::PathBuf;

struct TempDatabase {
    path: PathBuf,
    connection: Connection,
    _dir: tempfile::TempDir,
}

impl TempDatabase {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("Failed to create temp directory");
        let path = dir.path().join("sessions-chronicle-test.db");
        let connection = Connection::open(&path).unwrap();
        initialize_database(&connection).unwrap();
        Self {
            path,
            connection,
            _dir: dir,
        }
    }
}

#[test]
fn load_reasoning_attachment_returns_full_payload() {
    let db = TempDatabase::new();
    db.connection
        .execute(
            "INSERT INTO reasoning_attachments
             (session_id, transcript_item_index, visible_text, summary_text, has_encrypted_content, source_model, source_timestamp)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![
                "s1",
                4_i64,
                Some("full reasoning"),
                Some("summary"),
                true,
                Some("o3-mini"),
                Some(1_700_000_000_i64),
            ],
        )
        .unwrap();

    let attachment = load_reasoning_attachment(&db.path, "s1", 4)
        .unwrap()
        .expect("attachment should exist");

    assert_eq!(attachment.visible_text.as_deref(), Some("full reasoning"));
    assert_eq!(attachment.summary_text.as_deref(), Some("summary"));
    assert!(attachment.has_encrypted_content);
    assert_eq!(attachment.source_model.as_deref(), Some("o3-mini"));
    assert_eq!(
        attachment.source_timestamp.unwrap().timestamp(),
        1_700_000_000
    );
}

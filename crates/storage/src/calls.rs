use crate::{SqliteRepository, decode, encode, failed};
use domain::{AiCall, AiCallLog, StorageError};
use rusqlite::params;
use uuid::Uuid;

const KEPT_CALLS: usize = 200;

impl AiCallLog for SqliteRepository {
    fn record_call(&self, call: &AiCall) -> Result<(), StorageError> {
        let connection = self.connection();
        connection
            .execute(
                "INSERT INTO setting (name, value) VALUES (?1, ?2)",
                params![format!("ai_call/{}", Uuid::now_v7()), encode(call)?],
            )
            .map_err(failed)?;
        connection
            .execute(
                "DELETE FROM setting WHERE name GLOB 'ai_call/*' AND name NOT IN
                 (SELECT name FROM setting WHERE name GLOB 'ai_call/*' ORDER BY name DESC LIMIT ?1)",
                [KEPT_CALLS],
            )
            .map_err(failed)?;
        Ok(())
    }

    fn calls(&self) -> Result<Vec<AiCall>, StorageError> {
        let connection = self.connection();
        let mut statement = connection
            .prepare("SELECT value FROM setting WHERE name GLOB 'ai_call/*' ORDER BY name DESC")
            .map_err(failed)?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(failed)?;
        rows.map(|row| decode(&row.map_err(failed)?)).collect()
    }
}

use std::collections::BTreeMap;

use crate::server::db::pool;

pub struct IntakeRow {
    pub mode: String,
    pub started_by_name: String,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub sent_to_triage_at: Option<chrono::DateTime<chrono::Utc>>,
    pub sent_to_triage_by_name: String,
    pub markers: BTreeMap<String, String>,
}

type RawRow = (
    String,
    String,
    chrono::DateTime<chrono::Utc>,
    Option<chrono::DateTime<chrono::Utc>>,
    String,
    serde_json::Value,
);

fn from_raw(row: RawRow) -> IntakeRow {
    let (mode, started_by_name, started_at, sent_to_triage_at, sent_to_triage_by_name, markers) =
        row;
    IntakeRow {
        mode,
        started_by_name,
        started_at,
        sent_to_triage_at,
        sent_to_triage_by_name,
        markers: serde_json::from_value(markers).unwrap_or_default(),
    }
}

const COLUMNS: &str = "mode, started_by_name, started_at, sent_to_triage_at, sent_to_triage_by_name, markers";

pub async fn get(case_id: &str) -> Result<Option<IntakeRow>, sqlx::Error> {
    let row = sqlx::query_as::<_, RawRow>(&format!(
        "SELECT {COLUMNS} FROM case_intakes WHERE case_id = $1"
    ))
    .bind(case_id)
    .fetch_optional(pool())
    .await?;
    Ok(row.map(from_raw))
}

pub async fn start(
    case_id: &str,
    mode: &str,
    user_id: &str,
    user_name: &str,
) -> Result<IntakeRow, sqlx::Error> {
    sqlx::query(
        "INSERT INTO case_intakes (case_id, mode, started_by_id, started_by_name)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (case_id) DO NOTHING",
    )
    .bind(case_id)
    .bind(mode)
    .bind(user_id)
    .bind(user_name)
    .execute(pool())
    .await?;
    let row = sqlx::query_as::<_, RawRow>(&format!(
        "SELECT {COLUMNS} FROM case_intakes WHERE case_id = $1"
    ))
    .bind(case_id)
    .fetch_one(pool())
    .await?;
    Ok(from_raw(row))
}

pub async fn set_marker(
    case_id: &str,
    key: &str,
    marker: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let result = match marker {
        Some(marker) => {
            sqlx::query(
                "UPDATE case_intakes SET markers = markers || jsonb_build_object($2::text, $3::text)
                 WHERE case_id = $1 AND sent_to_triage_at IS NULL",
            )
            .bind(case_id)
            .bind(key)
            .bind(marker)
            .execute(pool())
            .await?
        }
        None => {
            sqlx::query(
                "UPDATE case_intakes SET markers = markers - $2::text
                 WHERE case_id = $1 AND sent_to_triage_at IS NULL",
            )
            .bind(case_id)
            .bind(key)
            .execute(pool())
            .await?
        }
    };
    Ok(result.rows_affected() == 1)
}

pub async fn mark_sent(case_id: &str, user_id: &str, user_name: &str) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE case_intakes
         SET sent_to_triage_at = now(), sent_to_triage_by_id = $2, sent_to_triage_by_name = $3
         WHERE case_id = $1 AND sent_to_triage_at IS NULL",
    )
    .bind(case_id)
    .bind(user_id)
    .bind(user_name)
    .execute(pool())
    .await?;
    Ok(result.rows_affected() == 1)
}

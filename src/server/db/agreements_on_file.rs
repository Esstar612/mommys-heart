use crate::server::db::pool;

pub const UPLOADED: &str = "uploaded";
pub const EXISTING_FILE: &str = "existing_file";

#[derive(Clone, Debug, sqlx::FromRow)]
pub struct OnFile {
    pub method: String,
    pub item_id: String,
    pub relative_path: String,
    pub file_name: String,
    pub recorded_by: Option<String>,
    pub recorded_by_name: String,
    pub recorded_on: String,
}

pub async fn for_case(case_id: &str) -> Result<Option<OnFile>, sqlx::Error> {
    sqlx::query_as(
        "SELECT method, item_id, relative_path, file_name, recorded_by, recorded_by_name,
                to_char(recorded_at AT TIME ZONE $2, 'FMMonth FMDD, YYYY') AS recorded_on
         FROM agreements_on_file WHERE case_id = $1",
    )
    .bind(case_id)
    .bind(super::client_agreements::ORGANIZATION_TIME_ZONE)
    .fetch_optional(pool())
    .await
}

pub struct NewOnFile<'a> {
    pub case_id: &'a str,
    pub method: &'static str,
    pub item_id: &'a str,
    pub relative_path: &'a str,
    pub file_name: &'a str,
    pub recorded_by: &'a str,
    pub recorded_by_name: &'a str,
}

pub async fn insert_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    record: &NewOnFile<'_>,
) -> Result<bool, sqlx::Error> {
    let inserted = sqlx::query(
        "INSERT INTO agreements_on_file
             (case_id, method, item_id, relative_path, file_name, recorded_by, recorded_by_name)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (case_id) DO NOTHING",
    )
    .bind(record.case_id)
    .bind(record.method)
    .bind(record.item_id)
    .bind(record.relative_path)
    .bind(record.file_name)
    .bind(record.recorded_by)
    .bind(record.recorded_by_name)
    .execute(&mut **tx)
    .await?;
    Ok(inserted.rows_affected() == 1)
}

pub async fn delete_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    case_id: &str,
) -> Result<Option<OnFile>, sqlx::Error> {
    sqlx::query_as(
        "DELETE FROM agreements_on_file WHERE case_id = $1
         RETURNING method, item_id, relative_path, file_name, recorded_by, recorded_by_name,
                   to_char(recorded_at AT TIME ZONE $2, 'FMMonth FMDD, YYYY') AS recorded_on",
    )
    .bind(case_id)
    .bind(super::client_agreements::ORGANIZATION_TIME_ZONE)
    .fetch_optional(&mut **tx)
    .await
}

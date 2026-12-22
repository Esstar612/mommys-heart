use crate::server::db::{ids, pool};
use crate::server_fns::client_uploads::ClientUpload;

pub async fn record(
    case_id: &str,
    user_id: &str,
    category: &str,
    file_name: &str,
    size_bytes: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO client_uploads (id, case_id, user_id, category, file_name, size_bytes)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(ids::opaque("cu"))
    .bind(case_id)
    .bind(user_id)
    .bind(category)
    .bind(file_name)
    .bind(size_bytes)
    .execute(pool())
    .await?;
    Ok(())
}

pub async fn list(case_id: &str, user_id: &str) -> Result<Vec<ClientUpload>, sqlx::Error> {
    let rows: Vec<(String, String, i64, String)> = sqlx::query_as(
        "SELECT category, file_name, size_bytes,
                to_char(uploaded_at AT TIME ZONE 'America/New_York', 'Mon FMDD, YYYY')
         FROM client_uploads
         WHERE case_id = $1 AND user_id = $2
         ORDER BY uploaded_at DESC",
    )
    .bind(case_id)
    .bind(user_id)
    .fetch_all(pool())
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(category, file_name, size_bytes, uploaded_on)| ClientUpload {
                category,
                file_name,
                size_bytes,
                uploaded_on,
            },
        )
        .collect())
}

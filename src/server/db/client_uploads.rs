use crate::server::db::{ids, pool};
use crate::server_fns::client_uploads::ClientUpload;

pub struct Submission {
    pub id: String,
    pub file_name: String,
    pub completed: bool,
}

pub async fn claim(
    case_id: &str,
    user_id: &str,
    category: &str,
    sha256: &str,
    original_name: &str,
    size_bytes: i64,
) -> Result<Submission, sqlx::Error> {
    let (id, file_name, completed): (String, String, bool) = sqlx::query_as(
        "INSERT INTO client_uploads
             (id, case_id, user_id, category, sha256, original_name, size_bytes)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (case_id, user_id, category, sha256)
             DO UPDATE SET original_name = EXCLUDED.original_name
         RETURNING id, file_name, completed_at IS NOT NULL",
    )
    .bind(ids::opaque("cu"))
    .bind(case_id)
    .bind(user_id)
    .bind(category)
    .bind(sha256)
    .bind(original_name)
    .bind(size_bytes)
    .fetch_one(pool())
    .await?;
    Ok(Submission {
        id,
        file_name,
        completed,
    })
}

pub async fn reserve_name(id: &str, file_name: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE client_uploads SET file_name = $2, completed_at = NULL WHERE id = $1")
        .bind(id)
        .bind(file_name)
        .execute(pool())
        .await?;
    Ok(())
}

pub async fn complete(id: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE client_uploads SET completed_at = now(), uploaded_at = now() WHERE id = $1",
    )
    .bind(id)
    .execute(pool())
    .await?;
    Ok(())
}

pub async fn list(case_id: &str, user_id: &str) -> Result<Vec<ClientUpload>, sqlx::Error> {
    let rows: Vec<(String, String, i64, String)> = sqlx::query_as(
        "SELECT category, file_name, size_bytes,
                to_char(uploaded_at AT TIME ZONE 'America/New_York', 'Mon FMDD, YYYY')
         FROM client_uploads
         WHERE case_id = $1 AND user_id = $2 AND completed_at IS NOT NULL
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

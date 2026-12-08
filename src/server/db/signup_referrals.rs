pub async fn insert_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: &str,
    case_id: &str,
    heard_about: &str,
    detail: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO signup_referrals (user_id, case_id, heard_about, detail)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (user_id) DO NOTHING",
    )
    .bind(user_id)
    .bind(case_id)
    .bind(heard_about)
    .bind(detail)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

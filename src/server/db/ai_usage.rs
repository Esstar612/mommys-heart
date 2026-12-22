use crate::server::db::pool;
use crate::server_fns::ai_case::AiPart;

const SPENT_THIS_MONTH: &str = "SELECT COALESCE(sum(cost_usd), 0)::float8 FROM ai_usage
     WHERE created_at >= date_trunc('month', now())";

pub struct UsageRecord<'a> {
    pub case_id: &'a str,
    pub part: AiPart,
    pub model: &'a str,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cost_usd: f64,
}

pub async fn reserve(usage: UsageRecord<'_>, monthly_usd: f64) -> Result<Option<i64>, sqlx::Error> {
    let mut tx = pool().begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('ai_usage:budget'))")
        .execute(&mut *tx)
        .await?;
    let spent: f64 = sqlx::query_scalar(SPENT_THIS_MONTH)
        .fetch_one(&mut *tx)
        .await?;
    if spent + usage.cost_usd > monthly_usd {
        return Ok(None);
    }
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO ai_usage (case_id, part, model, input_tokens, output_tokens, cost_usd, status)
         VALUES ($1, $2, $3, $4, $5, $6, 'reserved')
         RETURNING id",
    )
    .bind(usage.case_id)
    .bind(usage.part.slug())
    .bind(usage.model)
    .bind(usage.input_tokens)
    .bind(usage.output_tokens)
    .bind(usage.cost_usd)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(id))
}

pub async fn settle(
    id: i64,
    model: &str,
    input_tokens: i64,
    output_tokens: i64,
    cost_usd: f64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE ai_usage
         SET model = $2, input_tokens = $3, output_tokens = $4, cost_usd = $5, status = 'reported'
         WHERE id = $1 AND status = 'reserved'",
    )
    .bind(id)
    .bind(model)
    .bind(input_tokens)
    .bind(output_tokens)
    .bind(cost_usd)
    .execute(pool())
    .await
    .map(|_| ())
}

pub async fn keep_reservation(id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE ai_usage SET status = 'unreported' WHERE id = $1 AND status = 'reserved'")
        .bind(id)
        .execute(pool())
        .await
        .map(|_| ())
}

pub async fn release(id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM ai_usage WHERE id = $1 AND status = 'reserved'")
        .bind(id)
        .execute(pool())
        .await
        .map(|_| ())
}

pub async fn spent_this_month() -> Result<f64, sqlx::Error> {
    sqlx::query_scalar(SPENT_THIS_MONTH).fetch_one(pool()).await
}

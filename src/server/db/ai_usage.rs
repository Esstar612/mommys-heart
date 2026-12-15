use crate::server::db::pool;
use crate::server_fns::ai_case::AiPart;

pub struct UsageRecord<'a> {
    pub case_id: &'a str,
    pub part: AiPart,
    pub model: &'a str,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cost_usd: f64,
}

pub async fn record(usage: UsageRecord<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO ai_usage (case_id, part, model, input_tokens, output_tokens, cost_usd)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(usage.case_id)
    .bind(usage.part.slug())
    .bind(usage.model)
    .bind(usage.input_tokens)
    .bind(usage.output_tokens)
    .bind(usage.cost_usd)
    .execute(pool())
    .await
    .map(|_| ())
}

pub async fn spent_this_month() -> Result<f64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COALESCE(sum(cost_usd), 0)::float8 FROM ai_usage
         WHERE created_at >= date_trunc('month', now())",
    )
    .fetch_one(pool())
    .await
}

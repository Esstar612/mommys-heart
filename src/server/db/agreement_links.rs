use crate::server::db::pool;

pub const LINK_TTL_DAYS: i64 = 14;

fn hash(raw: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(raw.as_bytes()))
}

#[derive(Clone, Debug, sqlx::FromRow)]
pub struct CaseClient {
    pub contact_id: String,
    pub user_id: Option<String>,
    pub first_name: String,
    pub email: String,
    pub do_not_contact: bool,
}

pub async fn case_client(case_id: &str) -> Result<Option<CaseClient>, sqlx::Error> {
    sqlx::query_as(
        "SELECT c.id AS contact_id, c.user_id,
                COALESCE(NULLIF(c.preferred_name, ''), c.first_name) AS first_name,
                COALESCE(NULLIF(btrim(c.email), ''), u.email, '') AS email,
                (c.do_not_contact OR c.archived) AS do_not_contact
         FROM case_contacts cc
         JOIN contacts c ON c.id = cc.contact_id
         LEFT JOIN users u ON u.id = c.user_id
         WHERE cc.case_id = $1 AND cc.role = 'client'
         ORDER BY cc.is_primary DESC, cc.seq DESC
         LIMIT 1",
    )
    .bind(case_id)
    .fetch_optional(pool())
    .await
}

pub async fn needs_agreement(case_id: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT c.status IN ('pending_review', 'open', 'monitor')
                AND NOT EXISTS(SELECT 1 FROM client_agreements a WHERE a.case_id = c.id)
                AND NOT EXISTS(SELECT 1 FROM agreements_on_file f WHERE f.case_id = c.id)
         FROM cases c WHERE c.id = $1",
    )
    .bind(case_id)
    .fetch_optional(pool())
    .await
    .map(|found| found.unwrap_or(false))
}

pub async fn create(
    token: &str,
    case_id: &str,
    contact_id: Option<&str>,
    created_by: &str,
    emailed_to: Option<&str>,
) -> Result<String, sqlx::Error> {
    let expires_at = chrono::Utc::now() + chrono::Duration::days(LINK_TTL_DAYS);
    sqlx::query_scalar(
        "INSERT INTO agreement_links
             (token_hash, case_id, contact_id, created_by, expires_at, emailed_to)
         VALUES ($1, $2, $3, $4, $5, $7)
         RETURNING to_char(expires_at AT TIME ZONE $6, 'FMMonth FMDD')",
    )
    .bind(hash(token))
    .bind(case_id)
    .bind(contact_id)
    .bind(created_by)
    .bind(expires_at)
    .bind(super::client_agreements::ORGANIZATION_TIME_ZONE)
    .bind(emailed_to)
    .fetch_one(pool())
    .await
}

#[derive(Clone, Debug, sqlx::FromRow)]
pub struct ClaimedLink {
    pub case_id: String,
    pub contact_id: Option<String>,
}

const LIVE: &str = "l.used_at IS NULL AND l.expires_at > now()
                    AND c.status IN ('pending_review', 'open', 'monitor')
                    AND NOT EXISTS(SELECT 1 FROM client_agreements a WHERE a.case_id = l.case_id)
                    AND NOT EXISTS(SELECT 1 FROM agreements_on_file f WHERE f.case_id = l.case_id)";

pub enum LinkState {
    Ready { expires_on: String },
    Used,
    Expired,
}

pub async fn open(token: &str) -> Result<LinkState, sqlx::Error> {
    let row: Option<(bool, bool, bool, String)> = sqlx::query_as(
        "UPDATE agreement_links l SET opened_at = COALESCE(l.opened_at, now())
         FROM cases c
         WHERE c.id = l.case_id AND l.token_hash = $1
         RETURNING l.used_at IS NOT NULL
                       OR EXISTS(SELECT 1 FROM client_agreements a WHERE a.case_id = l.case_id)
                       OR EXISTS(SELECT 1 FROM agreements_on_file f WHERE f.case_id = l.case_id),
                   l.expires_at > now(),
                   c.status IN ('pending_review', 'open', 'monitor'),
                   to_char(l.expires_at AT TIME ZONE $2, 'FMMonth FMDD')",
    )
    .bind(hash(token))
    .bind(super::client_agreements::ORGANIZATION_TIME_ZONE)
    .fetch_optional(pool())
    .await?;
    Ok(match row {
        Some((true, _, _, _)) => LinkState::Used,
        Some((false, true, true, expires_on)) => LinkState::Ready { expires_on },
        _ => LinkState::Expired,
    })
}

#[derive(Clone, Debug, sqlx::FromRow)]
pub struct EmailedLink {
    pub sent_on: String,
    pub emailed_to: String,
    pub expires_on: String,
    pub opened_on: Option<String>,
}

pub async fn last_emailed(case_id: &str) -> Result<Option<EmailedLink>, sqlx::Error> {
    sqlx::query_as(
        "SELECT to_char(created_at AT TIME ZONE $2, 'Mon FMDD') AS sent_on,
                emailed_to,
                to_char(expires_at AT TIME ZONE $2, 'Mon FMDD') AS expires_on,
                to_char(opened_at AT TIME ZONE $2, 'Mon FMDD') AS opened_on
         FROM agreement_links
         WHERE case_id = $1 AND emailed_to IS NOT NULL AND used_at IS NULL AND expires_at > now()
         ORDER BY created_at DESC
         LIMIT 1",
    )
    .bind(case_id)
    .bind(super::client_agreements::ORGANIZATION_TIME_ZONE)
    .fetch_optional(pool())
    .await
}

pub async fn claim_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    token: &str,
) -> Result<Option<ClaimedLink>, sqlx::Error> {
    let found: Option<ClaimedLink> = sqlx::query_as(
        "SELECT l.case_id, l.contact_id
         FROM agreement_links l JOIN cases c ON c.id = l.case_id
         WHERE l.token_hash = $1
         FOR UPDATE OF c, l",
    )
    .bind(hash(token))
    .fetch_optional(&mut **tx)
    .await?;
    if found.is_none() {
        return Ok(None);
    }
    sqlx::query_as(&format!(
        "UPDATE agreement_links l SET used_at = now()
         FROM cases c
         WHERE c.id = l.case_id AND l.token_hash = $1 AND {LIVE}
         RETURNING l.case_id, l.contact_id"
    ))
    .bind(hash(token))
    .fetch_optional(&mut **tx)
    .await
}

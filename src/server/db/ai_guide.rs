//! The next-steps guide the AI action plan cites: common situations and their
//! usual next steps, approved by the organization's attorneys.

use chrono::NaiveDate;

use crate::server::db::{audit, ids, local_stamp, pool};
use crate::server_fns::ai_guide::{GuideEntry, GuideEntryInput};

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    situation: String,
    next_steps: String,
    jurisdiction: String,
    reference: String,
    approved_by: String,
    approved_on: Option<NaiveDate>,
    approval_recorded_by: String,
    archived: bool,
    updated_by_name: String,
    updated_at: chrono::DateTime<chrono::Utc>,
}

impl From<Row> for GuideEntry {
    fn from(row: Row) -> Self {
        GuideEntry {
            id: row.id,
            situation: row.situation,
            next_steps: row.next_steps,
            jurisdiction: row.jurisdiction,
            reference: row.reference,
            approved_by: row.approved_by,
            approved_on: row
                .approved_on
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default(),
            approval_recorded_by: row.approval_recorded_by,
            archived: row.archived,
            updated_by_name: row.updated_by_name,
            updated_at: local_stamp(row.updated_at),
        }
    }
}

const COLUMNS: &str = "id, situation, next_steps, jurisdiction, reference, approved_by, \
                       approved_on, approval_recorded_by, archived, updated_by_name, updated_at";

pub async fn list() -> Result<Vec<GuideEntry>, sqlx::Error> {
    let rows: Vec<Row> = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM ai_guide_entries ORDER BY archived, seq"
    ))
    .fetch_all(pool())
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// The entries the AI may use: approved and not archived.
pub async fn approved() -> Result<Vec<GuideEntry>, sqlx::Error> {
    let rows: Vec<Row> = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM ai_guide_entries
         WHERE NOT archived AND approved_on IS NOT NULL
         ORDER BY seq"
    ))
    .fetch_all(pool())
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// Create or update an entry. Changing what an entry says clears its approval
/// unless the same save records a new one.
pub async fn save(
    input: &GuideEntryInput,
    approved_on: Option<NaiveDate>,
    actor_user_id: &str,
    actor: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = pool().begin().await?;
    let existing: Option<Row> = match &input.id {
        Some(id) => {
            sqlx::query_as(&format!(
                "SELECT {COLUMNS} FROM ai_guide_entries WHERE id = $1 FOR UPDATE"
            ))
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
        }
        None => None,
    };
    if input.id.is_some() && existing.is_none() {
        return Err(sqlx::Error::Protocol("That guide entry no longer exists.".into()));
    }

    let mut approved_by = input.approved_by.clone();
    let mut approved_on = approved_on;
    let mut recorded_by = actor.to_string();
    if let Some(old) = &existing {
        let wording_changed = old.situation != input.situation
            || old.next_steps != input.next_steps
            || old.jurisdiction != input.jurisdiction
            || old.reference != input.reference;
        let approval_unchanged = old.approved_by == approved_by && old.approved_on == approved_on;
        if wording_changed && approval_unchanged {
            approved_by.clear();
            approved_on = None;
        } else if approval_unchanged {
            recorded_by = old.approval_recorded_by.clone();
        }
    }
    if approved_on.is_none() {
        recorded_by.clear();
    }

    let id = input.id.clone().unwrap_or_else(|| ids::opaque("aig"));
    sqlx::query(
        "INSERT INTO ai_guide_entries
            (id, situation, next_steps, jurisdiction, reference, approved_by, approved_on,
             archived, updated_by_id, updated_by_name, approval_recorded_by, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now())
         ON CONFLICT (id) DO UPDATE SET
            situation = EXCLUDED.situation, next_steps = EXCLUDED.next_steps,
            jurisdiction = EXCLUDED.jurisdiction, reference = EXCLUDED.reference,
            approved_by = EXCLUDED.approved_by, approved_on = EXCLUDED.approved_on,
            archived = EXCLUDED.archived, updated_by_id = EXCLUDED.updated_by_id,
            updated_by_name = EXCLUDED.updated_by_name,
            approval_recorded_by = EXCLUDED.approval_recorded_by, updated_at = now()",
    )
    .bind(&id)
    .bind(&input.situation)
    .bind(&input.next_steps)
    .bind(&input.jurisdiction)
    .bind(&input.reference)
    .bind(&approved_by)
    .bind(approved_on)
    .bind(input.archived)
    .bind(actor_user_id)
    .bind(actor)
    .bind(&recorded_by)
    .execute(&mut *tx)
    .await?;

    let change = match (&existing, approved_on.is_some()) {
        (None, true) => "added, approved".to_string(),
        (None, false) => "added, not approved".to_string(),
        (Some(old), approved) => {
            let was_approved = old.approved_on.is_some();
            match (was_approved, approved, old.archived, input.archived) {
                (_, _, false, true) => "archived".into(),
                (_, _, true, false) => "restored".into(),
                (true, false, _, _) => "edited; approval cleared".into(),
                (false, true, _, _) => "approved".into(),
                _ => "edited".into(),
            }
        }
    };
    let detail = if approved_on.is_some() {
        format!("{change} (approved by {approved_by})")
    } else {
        change
    };
    audit::record_in_transaction_by(
        &mut tx,
        audit::Entity::AiGuideEntry,
        &id,
        actor_user_id,
        actor,
        "next-steps guide",
        "",
        &detail,
    )
    .await?;
    tx.commit().await
}

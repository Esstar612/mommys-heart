use crate::helpers::format::first_name;
use crate::helpers::visibility::Visibility;
use crate::server::db::{audit, case_plan, closing_notes, ids, pool};
use crate::server_fns::case_closing::{
    CaseReferral, CleanReferral, CloseState, HowTold, ReferralStatus, TrackedReferral,
    PENDING_REVIEW_TITLE, REFERRAL_STATUS_CHANGED_ERROR,
};
use crate::server_fns::case_plan::{PlanAssignee, TaskOutcome};
use crate::server_fns::cases::CaseStatus;
use crate::server_fns::closing_notes::{CloseOutcome, ClosingNoteContent, CASE_CHANGED_ERROR};
use crate::server_fns::users::User;

type Tx<'a> = sqlx::Transaction<'a, sqlx::Postgres>;

#[derive(sqlx::FromRow)]
struct ReferralRow {
    id: String,
    kind: String,
    organization_id: Option<String>,
    provider_name: String,
    provider_detail: String,
    referred_on: String,
    how_told: String,
    note: String,
    client_consented: Option<bool>,
    track: bool,
    follow_up_on: Option<String>,
    follow_up_assignee_id: Option<String>,
    follow_up_assignee_name: String,
    tracking_started_on: Option<String>,
    status: String,
    status_note: String,
    follow_up_open: bool,
}

impl ReferralRow {
    fn into_referral(self) -> CaseReferral {
        CaseReferral {
            id: self.id,
            kind: CloseOutcome::from_slug(&self.kind).unwrap_or(CloseOutcome::ReferredElsewhere),
            organization_id: self.organization_id.unwrap_or_default(),
            provider_name: self.provider_name,
            provider_detail: self.provider_detail,
            referred_on: self.referred_on,
            how_told: HowTold::from_slug(&self.how_told).unwrap_or(HowTold::PhoneCall),
            note: self.note,
            client_consented: self.client_consented,
            track: self.track,
            follow_up_on: self.follow_up_on.unwrap_or_default(),
            follow_up_assignee_id: self.follow_up_assignee_id.unwrap_or_default(),
            follow_up_assignee_name: self.follow_up_assignee_name,
            tracking_started_on: self.tracking_started_on.unwrap_or_default(),
            status: ReferralStatus::from_slug(&self.status).unwrap_or(ReferralStatus::ReferralMade),
            status_note: self.status_note,
            follow_up_open: self.follow_up_open,
        }
    }
}

const REFERRAL_COLUMNS: &str = "id, kind, organization_id, provider_name, provider_detail,
    to_char(referred_on, 'YYYY-MM-DD') AS referred_on, how_told, note, client_consented, track,
    to_char(follow_up_on, 'YYYY-MM-DD') AS follow_up_on, follow_up_assignee_id,
    follow_up_assignee_name, to_char(tracking_started_on, 'YYYY-MM-DD') AS tracking_started_on,
    status, status_note,
    coalesce((SELECT t.outcome = '' FROM case_tasks t
              WHERE t.id = case_referrals.follow_up_task_id), false) AS follow_up_open";

async fn referrals_where(filter: &str, value: &str) -> Result<Vec<CaseReferral>, sqlx::Error> {
    let rows = sqlx::query_as::<_, ReferralRow>(&format!(
        "SELECT {REFERRAL_COLUMNS} FROM case_referrals WHERE {filter} ORDER BY seq"
    ))
    .bind(value)
    .fetch_all(pool())
    .await?;
    Ok(rows.into_iter().map(ReferralRow::into_referral).collect())
}

pub async fn case_referrals(case_id: &str) -> Result<Vec<CaseReferral>, sqlx::Error> {
    referrals_where("case_id = $1", case_id).await
}

pub async fn pending_referrals(case_id: &str) -> Result<Vec<CaseReferral>, sqlx::Error> {
    referrals_where("case_id = $1 AND tracking_started_on IS NULL", case_id).await
}

pub async fn note_referrals(note_id: &str) -> Result<Vec<CaseReferral>, sqlx::Error> {
    let snapshots: Vec<String> = sqlx::query_scalar(
        "SELECT note_snapshot::text FROM case_referrals WHERE closing_note_id = $1 ORDER BY seq",
    )
    .bind(note_id)
    .fetch_all(pool())
    .await?;
    snapshots
        .iter()
        .map(|raw| {
            serde_json::from_str(raw).map_err(|_| {
                sqlx::Error::Protocol("This closing note's referral couldn't be read.".into())
            })
        })
        .collect()
}

pub async fn has_pending_referral_in(tx: &mut Tx<'_>, case_id: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM case_referrals
                        WHERE case_id = $1 AND tracking_started_on IS NULL)",
    )
    .bind(case_id)
    .fetch_one(&mut **tx)
    .await
}

pub async fn pending_referral_revision(
    db: impl sqlx::PgExecutor<'_>,
    case_id: &str,
) -> Result<String, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT coalesce(md5(string_agg(r::text, '|' ORDER BY r.seq)), '')
         FROM case_referrals r WHERE r.case_id = $1 AND r.tracking_started_on IS NULL",
    )
    .bind(case_id)
    .fetch_one(db)
    .await
}

pub async fn close_revision(
    db: impl sqlx::PgExecutor<'_>,
    case_id: &str,
) -> Result<String, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT md5(concat_ws('|', c.status,
                    (SELECT n::text FROM closing_notes n
                     WHERE n.case_id = c.id AND n.state = 'draft'),
                    (SELECT string_agg(r::text, '|' ORDER BY r.seq) FROM case_referrals r
                     WHERE r.case_id = c.id AND r.tracking_started_on IS NULL)))
         FROM cases c WHERE c.id = $1",
    )
    .bind(case_id)
    .fetch_optional(db)
    .await
    .map(Option::unwrap_or_default)
}

async fn require_close_revision(
    tx: &mut Tx<'_>,
    case_id: &str,
    expected: &str,
) -> Result<(), sqlx::Error> {
    if close_revision(&mut **tx, case_id).await? != expected {
        return Err(sqlx::Error::Protocol(CASE_CHANGED_ERROR.into()));
    }
    Ok(())
}

pub async fn client_name(case_id: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT btrim(u.first_name || ' ' || u.last_name)
         FROM cases c JOIN users u ON u.id = c.owner_id
         WHERE c.id = $1",
    )
    .bind(case_id)
    .fetch_optional(pool())
    .await
}

#[derive(sqlx::FromRow)]
struct CaseRow {
    case_name: String,
    status: String,
    client_name: String,
    note_id: Option<String>,
    note_author: Option<String>,
    note_outcome: Option<String>,
}

pub async fn close_state(case_id: &str) -> Result<Option<CloseState>, sqlx::Error> {
    let revision = close_revision(pool(), case_id).await?;
    let row = sqlx::query_as::<_, CaseRow>(
        "SELECT c.name AS case_name, c.status, btrim(u.first_name || ' ' || u.last_name) AS client_name,
                n.id AS note_id, n.author_name AS note_author, n.outcome AS note_outcome
         FROM cases c
         JOIN users u ON u.id = c.owner_id
         LEFT JOIN closing_notes n ON n.case_id = c.id AND n.state = 'draft'
         WHERE c.id = $1",
    )
    .bind(case_id)
    .fetch_optional(pool())
    .await?;
    let Some(r) = row else {
        return Ok(None);
    };
    Ok(Some(CloseState {
        case_id: case_id.to_string(),
        case_name: r.case_name,
        client_name: r.client_name,
        status: CaseStatus::from_slug(&r.status).unwrap_or(CaseStatus::Open),
        draft_note_id: r.note_id.unwrap_or_default(),
        draft_author: r.note_author.unwrap_or_default(),
        draft_outcome: r.note_outcome.as_deref().and_then(CloseOutcome::from_slug),
        revision,
        referrals: case_referrals(case_id).await?,
        assignees: Vec::new(),
        can_close: false,
        can_write_note: false,
        can_track: false,
    }))
}

#[allow(clippy::too_many_arguments)]
pub async fn save_outcome(
    case_id: &str,
    expected: CaseStatus,
    revision: &str,
    outcome: CloseOutcome,
    referral: Option<&CleanReferral>,
    may_link_directory: bool,
    may_start_note: bool,
    actor_id: &str,
    actor: &str,
) -> Result<String, sqlx::Error> {
    let mut tx = pool().begin().await?;
    audit::set_actor_in_transaction(&mut tx, actor_id).await?;
    lock_case_in(&mut tx, case_id, expected).await?;
    require_close_revision(&mut tx, case_id, revision).await?;
    let draft: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT id, outcome FROM closing_notes
         WHERE case_id = $1 AND state = 'draft' FOR UPDATE",
    )
    .bind(case_id)
    .fetch_optional(&mut *tx)
    .await?;
    let note_id = match draft {
        Some((id, previous)) => {
            let previous = previous.as_deref().and_then(CloseOutcome::from_slug);
            if previous != Some(outcome) {
                sqlx::query("UPDATE closing_notes SET outcome = $2 WHERE id = $1")
                    .bind(&id)
                    .bind(outcome.slug())
                    .execute(&mut *tx)
                    .await?;
                closing_notes::record(
                    &mut tx,
                    case_id,
                    actor,
                    &format!("outcome: {}", previous.map(|o| o.label()).unwrap_or("none")),
                    &format!("outcome: {}", outcome.label()),
                )
                .await?;
            }
            id
        }
        None if may_start_note => {
            let content = ClosingNoteContent {
                contact_staff: actor.to_string(),
                ..Default::default()
            }
            .with_all_services();
            closing_notes::insert_draft_in(
                &mut tx,
                case_id,
                Some(outcome),
                &content,
                actor_id,
                actor,
            )
            .await?
        }
        None => {
            return Err(sqlx::Error::Protocol(
                "You can't start a closing note on this case, so the outcome can't be saved."
                    .into(),
            ))
        }
    };
    match referral {
        Some(referral) => {
            upsert_referral(
                &mut tx,
                case_id,
                outcome,
                referral,
                may_link_directory,
                actor_id,
                actor,
            )
            .await?
        }
        None => discard_pending_referrals_in(&mut tx, case_id, actor).await?,
    }
    tx.commit().await?;
    Ok(note_id)
}

async fn upsert_referral(
    tx: &mut Tx<'_>,
    case_id: &str,
    kind: CloseOutcome,
    referral: &CleanReferral,
    may_link_directory: bool,
    actor_id: &str,
    actor: &str,
) -> Result<(), sqlx::Error> {
    let (organization_id, provider_name, provider_detail) = match &referral.organization_id {
        Some(id) if !may_link_directory => {
            let stored: Option<(String, String)> = sqlx::query_as(
                "SELECT provider_name, provider_detail FROM case_referrals
                 WHERE case_id = $1 AND tracking_started_on IS NULL AND organization_id = $2",
            )
            .bind(case_id)
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
            match stored {
                Some((name, detail)) if name == referral.provider_name => {
                    (Some(id.clone()), name, detail)
                }
                _ => (None, referral.provider_name.clone(), String::new()),
            }
        }
        Some(id) => {
            let org: Option<(String, String, String)> = sqlx::query_as(
                "SELECT name, address, phone FROM organizations WHERE id = $1 AND NOT archived",
            )
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
            let (name, address, phone) = org.ok_or_else(|| {
                sqlx::Error::Protocol("That organization is no longer in the directory.".into())
            })?;
            let detail = [address, phone]
                .into_iter()
                .filter(|part| !part.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" \u{b7} ");
            (Some(id.clone()), name, detail)
        }
        None => (None, referral.provider_name.clone(), String::new()),
    };
    let (assignee_id, assignee_name) = referral
        .assignee
        .as_ref()
        .map(|a| (Some(a.id.clone()), a.name.clone()))
        .unwrap_or((None, String::new()));
    let existing: Option<String> = sqlx::query_scalar(
        "SELECT id FROM case_referrals
         WHERE case_id = $1 AND tracking_started_on IS NULL FOR UPDATE",
    )
    .bind(case_id)
    .fetch_optional(&mut **tx)
    .await?;
    let id = match existing {
        Some(id) => id,
        None => ids::next(&mut **tx, "rf").await?,
    };
    sqlx::query(
        "INSERT INTO case_referrals
             (id, case_id, kind, organization_id, provider_name, provider_detail, referred_on,
              how_told, client_consented, note, track, follow_up_on, follow_up_assignee_id,
              follow_up_assignee_name, created_by_id, created_by_name)
         VALUES ($1, $2, $3, $4, $5, $6, $7::date, $8, $9, $10, $11, NULLIF($12, '')::date,
                 $13, $14, $15, $16)
         ON CONFLICT (id) DO UPDATE SET
             kind = EXCLUDED.kind, organization_id = EXCLUDED.organization_id,
             provider_name = EXCLUDED.provider_name, provider_detail = EXCLUDED.provider_detail,
             referred_on = EXCLUDED.referred_on, how_told = EXCLUDED.how_told,
             client_consented = EXCLUDED.client_consented, note = EXCLUDED.note,
             track = EXCLUDED.track, follow_up_on = EXCLUDED.follow_up_on,
             follow_up_assignee_id = EXCLUDED.follow_up_assignee_id,
             follow_up_assignee_name = EXCLUDED.follow_up_assignee_name",
    )
    .bind(&id)
    .bind(case_id)
    .bind(kind.slug())
    .bind(organization_id)
    .bind(&provider_name)
    .bind(provider_detail)
    .bind(&referral.referred_on)
    .bind(referral.how_told.slug())
    .bind(referral.client_consented)
    .bind(&referral.note)
    .bind(referral.track)
    .bind(&referral.follow_up_on)
    .bind(assignee_id)
    .bind(assignee_name)
    .bind(actor_id)
    .bind(actor)
    .execute(&mut **tx)
    .await?;
    audit::record_in_transaction_with_visibility(
        tx,
        audit::Entity::Case,
        case_id,
        actor,
        &format!("referral: {provider_name}"),
        "",
        &format!("{} recorded", kind.label()),
        Visibility::VolunteerOnly,
    )
    .await
}

async fn lock_case_in(
    tx: &mut Tx<'_>,
    case_id: &str,
    expected: CaseStatus,
) -> Result<(), sqlx::Error> {
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM cases WHERE id = $1 FOR UPDATE")
            .bind(case_id)
            .fetch_optional(&mut **tx)
            .await?;
    if status.as_deref() != Some(expected.slug()) {
        return Err(sqlx::Error::Protocol(CASE_CHANGED_ERROR.into()));
    }
    Ok(())
}

pub async fn discard_pending_referrals_in(
    tx: &mut Tx<'_>,
    case_id: &str,
    actor: &str,
) -> Result<(), sqlx::Error> {
    let providers: Vec<String> = sqlx::query_scalar(
        "DELETE FROM case_referrals WHERE case_id = $1 AND tracking_started_on IS NULL
         RETURNING provider_name",
    )
    .bind(case_id)
    .fetch_all(&mut **tx)
    .await?;
    for provider in providers {
        audit::record_in_transaction_with_visibility(
            tx,
            audit::Entity::Case,
            case_id,
            actor,
            &format!("referral: {provider}"),
            "draft",
            "discarded",
            Visibility::VolunteerOnly,
        )
        .await?;
    }
    Ok(())
}

pub async fn keep_pending(
    case_id: &str,
    expected: CaseStatus,
    revision: &str,
    assignee: &PlanAssignee,
    review_on: &str,
    actor_id: &str,
    actor: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = pool().begin().await?;
    audit::set_actor_in_transaction(&mut tx, actor_id).await?;
    lock_case_in(&mut tx, case_id, expected).await?;
    require_close_revision(&mut tx, case_id, revision).await?;
    let kept = if expected == CaseStatus::PendingReview {
        "kept awaiting review"
    } else {
        "kept open"
    };
    case_plan::add_task_action_in(
        &mut tx,
        case_id,
        PENDING_REVIEW_TITLE,
        assignee,
        review_on,
        actor_id,
        actor,
    )
    .await?;
    discard_pending_referrals_in(&mut tx, case_id, actor).await?;
    closing_notes::delete_draft_in(&mut tx, case_id, actor, &format!("the case was {kept}"))
        .await?;
    audit::record_in_transaction_with_visibility(
        &mut tx,
        audit::Entity::Case,
        case_id,
        actor,
        "closing",
        "",
        &format!("{kept}, review on {review_on}"),
        Visibility::VolunteerOnly,
    )
    .await?;
    tx.commit().await
}

async fn client_first_name_in(tx: &mut Tx<'_>, case_id: &str) -> Result<String, sqlx::Error> {
    let client: String = sqlx::query_scalar(
        "SELECT u.first_name FROM cases c JOIN users u ON u.id = c.owner_id WHERE c.id = $1",
    )
    .bind(case_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(first_name(&client))
}

fn follow_up_title(client: &str, provider: &str) -> String {
    format!("Ask whether {client} connected with {provider}")
}

pub async fn start_tracking_in(
    tx: &mut Tx<'_>,
    case_id: &str,
    note_id: &str,
    outcome: CloseOutcome,
    actor_id: &str,
    actor: &str,
) -> Result<(), sqlx::Error> {
    if !outcome.is_referral() {
        return discard_pending_referrals_in(tx, case_id, actor).await;
    }
    let client = client_first_name_in(tx, case_id).await?;
    let assignees = case_plan::assignees(case_id).await?;
    let today = crate::helpers::dates::today();
    let rows = sqlx::query_as::<_, ReferralRow>(&format!(
        "SELECT {REFERRAL_COLUMNS} FROM case_referrals
         WHERE case_id = $1 AND tracking_started_on IS NULL
         ORDER BY seq FOR UPDATE"
    ))
    .bind(case_id)
    .fetch_all(&mut **tx)
    .await?;
    for row in rows {
        let mut referral = row.into_referral();
        let task_id = if referral.track {
            let provider = &referral.provider_name;
            let assignee = assignees
                .iter()
                .find(|a| a.id == referral.follow_up_assignee_id)
                .ok_or_else(|| {
                    sqlx::Error::Protocol(format!(
                        "The follow-up on the referral to {provider} is assigned to someone who is no longer on this case. Choose someone else in Close or decline this case."
                    ))
                })?;
            if referral.follow_up_on <= today {
                referral.follow_up_on = today.clone();
            }
            let task_id = case_plan::add_task_action_in(
                tx,
                case_id,
                &follow_up_title(&client, provider),
                assignee,
                &referral.follow_up_on,
                actor_id,
                actor,
            )
            .await?;
            referral.follow_up_open = true;
            Some(task_id)
        } else {
            None
        };
        referral.kind = outcome;
        referral.tracking_started_on = today.clone();
        let snapshot = serde_json::to_string(&referral).map_err(|_| {
            sqlx::Error::Protocol("The referral couldn't be saved with the note.".into())
        })?;
        sqlx::query(
            "UPDATE case_referrals
             SET kind = $2, closing_note_id = $3, tracking_started_on = $4::date,
                 status_updated_on = $4::date, follow_up_task_id = $5,
                 follow_up_on = NULLIF($6, '')::date, note_snapshot = $7::jsonb
             WHERE id = $1",
        )
        .bind(&referral.id)
        .bind(outcome.slug())
        .bind(note_id)
        .bind(&today)
        .bind(task_id)
        .bind(&referral.follow_up_on)
        .bind(snapshot)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn referral_case(referral_id: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT case_id FROM case_referrals WHERE id = $1")
        .bind(referral_id)
        .fetch_optional(pool())
        .await
}

#[derive(sqlx::FromRow)]
struct StatusRow {
    provider_name: String,
    status: String,
    status_note: String,
    track: bool,
    follow_up_assignee_id: Option<String>,
    task_id: Option<String>,
    task_assignee_id: Option<String>,
    task_open: Option<bool>,
}

enum TaskStep {
    Complete(String),
    Restate(String),
    Reopen(String),
    Create,
}

#[allow(clippy::too_many_arguments)]
pub async fn set_referral_status(
    referral_id: &str,
    case_id: &str,
    expected: (ReferralStatus, &str),
    status: ReferralStatus,
    note: &str,
    follow_up_on: &str,
    may_edit_case: bool,
    actor_id: &str,
    actor: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = pool().begin().await?;
    audit::set_actor_in_transaction(&mut tx, actor_id).await?;
    let row = sqlx::query_as::<_, StatusRow>(
        "SELECT r.provider_name, r.status, r.status_note, r.track, r.follow_up_assignee_id,
                t.id AS task_id, t.assignee_id AS task_assignee_id, t.outcome = '' AS task_open
         FROM case_referrals r
         LEFT JOIN case_tasks t ON t.id = r.follow_up_task_id
         WHERE r.id = $1 AND r.tracking_started_on IS NOT NULL FOR UPDATE OF r",
    )
    .bind(referral_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        sqlx::Error::Protocol("Tracking starts when the closing note is finalized.".into())
    })?;
    if !row.track {
        return Err(sqlx::Error::Protocol(
            "This referral isn't tracked, so its status can't be updated.".into(),
        ));
    }
    let provider = row.provider_name;
    let previous = ReferralStatus::from_slug(&row.status).unwrap_or(ReferralStatus::ReferralMade);
    if previous != expected.0 || row.status_note != expected.1 {
        return Err(sqlx::Error::Protocol(REFERRAL_STATUS_CHANGED_ERROR.into()));
    }
    let task_open = row.task_open.unwrap_or(false);
    let needs_follow_up = !status.is_final() && (previous.is_final() || !task_open);
    if needs_follow_up && follow_up_on.is_empty() {
        return Err(sqlx::Error::Protocol(
            "Choose when to follow up on the referral.".into(),
        ));
    }
    let step = match row.task_id {
        Some(task_id) if task_open && status.is_final() => Some(TaskStep::Complete(task_id)),
        Some(task_id) if status.is_final() && previous.is_final() => {
            Some(TaskStep::Restate(task_id))
        }
        Some(task_id) if needs_follow_up => Some(TaskStep::Reopen(task_id)),
        None if needs_follow_up => Some(TaskStep::Create),
        _ => None,
    };
    let task_assignee = match step {
        Some(TaskStep::Create) => row.follow_up_assignee_id,
        Some(_) => row.task_assignee_id,
        None => None,
    };
    if step.is_some() && !may_edit_case && task_assignee.as_deref() != Some(actor_id) {
        return Err(sqlx::Error::Protocol(
            "Only the person the follow-up is assigned to, or someone who can edit this case, can change this referral's status.".into(),
        ));
    }
    let today = crate::helpers::dates::today();
    sqlx::query(
        "UPDATE case_referrals SET status = $2, status_note = $3, status_updated_on = $4::date
         WHERE id = $1",
    )
    .bind(referral_id)
    .bind(status.slug())
    .bind(note)
    .bind(&today)
    .execute(&mut *tx)
    .await?;
    let outcome_notes = format!("Referral: {}", status.label());
    match step {
        Some(TaskStep::Complete(task_id)) => {
            case_plan::record_outcome_in(
                &mut tx,
                &task_id,
                case_id,
                TaskOutcome::Completed,
                &outcome_notes,
                actor,
            )
            .await?;
        }
        Some(TaskStep::Restate(task_id)) => {
            case_plan::restate_outcome_in(&mut tx, &task_id, &outcome_notes).await?;
        }
        Some(TaskStep::Reopen(task_id)) => {
            let assignee =
                follow_up_assignee(case_id, task_assignee.as_deref(), actor_id, &provider).await?;
            case_plan::reopen_task_in(&mut tx, &task_id, case_id, follow_up_on, actor).await?;
            if task_assignee.as_deref() != Some(assignee.id.as_str()) {
                case_plan::reassign_task_in(&mut tx, &task_id, case_id, &assignee, actor).await?;
                set_follow_up_assignee_in(&mut tx, referral_id, &assignee).await?;
            }
        }
        Some(TaskStep::Create) => {
            let assignee =
                follow_up_assignee(case_id, task_assignee.as_deref(), actor_id, &provider).await?;
            if task_assignee.as_deref() != Some(assignee.id.as_str()) {
                set_follow_up_assignee_in(&mut tx, referral_id, &assignee).await?;
            }
            let client = client_first_name_in(&mut tx, case_id).await?;
            let task_id = case_plan::add_task_action_in(
                &mut tx,
                case_id,
                &follow_up_title(&client, &provider),
                &assignee,
                follow_up_on,
                actor_id,
                actor,
            )
            .await?;
            sqlx::query("UPDATE case_referrals SET follow_up_task_id = $2 WHERE id = $1")
                .bind(referral_id)
                .bind(task_id)
                .execute(&mut *tx)
                .await?;
        }
        None => {}
    }
    if needs_follow_up {
        sqlx::query("UPDATE case_referrals SET follow_up_on = $2::date WHERE id = $1")
            .bind(referral_id)
            .bind(follow_up_on)
            .execute(&mut *tx)
            .await?;
    }
    audit::record_in_transaction_with_visibility(
        &mut tx,
        audit::Entity::Case,
        case_id,
        actor,
        &format!("referral: {provider}"),
        previous.label(),
        status.label(),
        Visibility::VolunteerOnly,
    )
    .await?;
    tx.commit().await
}

async fn follow_up_assignee(
    case_id: &str,
    wanted: Option<&str>,
    actor_id: &str,
    provider: &str,
) -> Result<PlanAssignee, sqlx::Error> {
    let assignees = case_plan::assignees(case_id).await?;
    let find = |id: Option<&str>| {
        assignees
            .iter()
            .find(|a| Some(a.id.as_str()) == id)
            .cloned()
    };
    find(wanted).or_else(|| find(Some(actor_id))).ok_or_else(|| {
        sqlx::Error::Protocol(format!(
            "The follow-up on the referral to {provider} is assigned to someone who is no longer on this case, and you can't take it over. Ask someone on this case who can be assigned tasks to update this status."
        ))
    })
}

async fn set_follow_up_assignee_in(
    tx: &mut Tx<'_>,
    referral_id: &str,
    assignee: &PlanAssignee,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE case_referrals SET follow_up_assignee_id = $2, follow_up_assignee_name = $3
         WHERE id = $1",
    )
    .bind(referral_id)
    .bind(&assignee.id)
    .bind(&assignee.name)
    .execute(&mut **tx)
    .await
    .map(|_| ())
}

#[derive(sqlx::FromRow)]
struct TrackedRow {
    id: String,
    case_id: String,
    client_name: String,
    provider_name: String,
    kind: String,
    tracking_started_on: String,
    status: String,
    status_note: String,
    follow_up_open: bool,
}

pub async fn tracked(user: &User) -> Result<Vec<TrackedReferral>, sqlx::Error> {
    let rows = sqlx::query_as::<_, TrackedRow>(
        "SELECT r.id, c.id AS case_id,
                btrim(u.first_name || ' ' || u.last_name) AS client_name, r.provider_name,
                r.kind, to_char(r.tracking_started_on, 'YYYY-MM-DD') AS tracking_started_on,
                r.status, r.status_note, coalesce(t.outcome = '', false) AS follow_up_open
         FROM case_referrals r
         JOIN cases c ON c.id = r.case_id
         JOIN users u ON u.id = c.owner_id
         LEFT JOIN case_tasks t ON t.id = r.follow_up_task_id
         WHERE r.tracking_started_on IS NOT NULL AND r.track
           AND (r.status IN ('referral_made', 'client_contacted_provider')
                OR r.status_updated_on >= CURRENT_DATE - 30)
           AND ($1 OR EXISTS (
               SELECT 1 FROM case_assignments a
               WHERE a.case_id = c.id AND a.user_id = $2 AND a.capability = 'view_evidence'
           ))
         ORDER BY r.tracking_started_on DESC, r.seq DESC
         LIMIT 50",
    )
    .bind(user.role.has_full_case_access())
    .bind(&user.id)
    .fetch_all(pool())
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| TrackedReferral {
            id: r.id,
            case_id: r.case_id,
            client_name: r.client_name,
            provider_name: r.provider_name,
            kind: CloseOutcome::from_slug(&r.kind).unwrap_or(CloseOutcome::ReferredElsewhere),
            tracking_started_on: r.tracking_started_on,
            status: ReferralStatus::from_slug(&r.status).unwrap_or(ReferralStatus::ReferralMade),
            status_note: r.status_note,
            follow_up_open: r.follow_up_open,
            can_update: false,
        })
        .collect())
}

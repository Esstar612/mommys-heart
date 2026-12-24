use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;

use crate::helpers::visibility::Visibility;
use crate::server::db::case_plan::{self, NewPlanAction, NewPlanTask};
use crate::server::db::{audit, ids, local_stamp, pool};
use crate::server_fns::ai_case::{
    ActionArea, ActionDecision, ActionPriority, ActionView, AiPart, AiRunState, AiRunStatus, AiTrigger,
    ApprovedTask, DecisionEdit, DecisionView, EligibilityCriterion, NewerInfo, PastAction, PlanProgress, PlanView,
    SourceKind, SourceRecordView, SummaryContent, SummaryEditInput, SummaryEditView,
    SummaryReviewStatus, SummarySection, SummaryView, TeamAssignment, WhyFact, SUMMARY_FIRST,
};
use crate::server_fns::case_plan::{PlanSource, TaskOutcome};
use crate::server_fns::users::AccountRole;

type Tx<'a> = sqlx::Transaction<'a, sqlx::Postgres>;

const ALREADY_GENERATING: &str = "This is already being generated for this case.";
const SUMMARY_GENERATING: &str =
    "The case summary is still being generated. Start the action plan once it's ready.";
const ALREADY_DECIDED: &str = "This action already has a decision. Reload to see it.";
const STALE_GENERATION_ERROR: &str = "Generation stopped before it finished. Try again.";

pub struct NewSourceRecord {
    pub ref_id: String,
    pub kind: SourceKind,
    pub record_id: String,
    pub label: String,
    pub version_label: String,
    pub as_of: Option<DateTime<Utc>>,
}

pub struct NewAiAction {
    pub match_key: String,
    pub title: String,
    pub client_need_quote: String,
    pub need_source: String,
    pub step: String,
    pub why: Vec<WhyFact>,
    pub priority: ActionPriority,
    pub priority_reason: String,
    pub area: ActionArea,
    pub required_reviewer_role: String,
    pub suggested_follow_up: String,
    pub deadline_note: String,
    pub clarify: Vec<String>,
    pub documents: Vec<String>,
    pub team_assignments: Vec<TeamAssignment>,
    pub eligibility: Vec<EligibilityCriterion>,
    pub eligibility_note: String,
}

pub struct Completion<'a> {
    pub model: &'a str,
    pub uses_legal_memos: bool,
    pub records_through: Option<DateTime<Utc>>,
    pub sources: &'a [NewSourceRecord],
}

pub struct PriorDecided {
    pub match_key: String,
    pub uses_legal_memos: bool,
    pub past: PastAction,
}

pub struct ActionHeader {
    pub case_id: String,
    pub plan_id: String,
    pub plan_version: Option<i32>,
    pub uses_legal_memos: bool,
    pub title: String,
    pub team_assignments: Vec<TeamAssignment>,
}

pub struct NewDecision<'a> {
    pub action_id: &'a str,
    pub case_id: &'a str,
    pub decision: ActionDecision,
    pub reason: &'a str,
    pub edits: Vec<DecisionEdit>,
    pub tasks: Vec<ApprovedTask>,
    pub actor_user_id: &'a str,
    pub actor: &'a str,
}

pub struct ReviewInput<'a> {
    pub summary_id: &'a str,
    pub status: SummaryReviewStatus,
    pub reason: &'a str,
    pub edits: &'a [SummaryEditInput],
    pub actor_user_id: &'a str,
    pub actor: &'a str,
}

fn stamp(at: Option<DateTime<Utc>>) -> String {
    at.map(local_stamp).unwrap_or_default()
}

fn json_or_default<T: DeserializeOwned + Default>(raw: Option<&str>) -> T {
    raw.and_then(|r| serde_json::from_str(r).ok())
        .unwrap_or_default()
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<String, sqlx::Error> {
    serde_json::to_string(value)
        .map_err(|_| sqlx::Error::Protocol("The AI output couldn't be saved.".to_string()))
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(db) if db.code().as_deref() == Some("23505"))
}

pub struct NewGeneration<'a> {
    pub case_id: &'a str,
    pub trigger: AiTrigger,
    pub prompt_version: &'a str,
    pub actor_user_id: &'a str,
    pub actor: &'a str,
}

fn started(result: Result<sqlx::postgres::PgQueryResult, sqlx::Error>) -> Result<(), sqlx::Error> {
    match result {
        Err(error) if is_unique_violation(&error) => {
            Err(sqlx::Error::Protocol(ALREADY_GENERATING.into()))
        }
        other => other.map(|_| ()),
    }
}

pub async fn start_summary(run: NewGeneration<'_>) -> Result<String, sqlx::Error> {
    let summary_id = ids::opaque("ais");
    started(
        sqlx::query(
            "INSERT INTO ai_case_summaries
                 (id, case_id, trigger_kind, started_by_id, started_by_name, prompt_version)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&summary_id)
        .bind(run.case_id)
        .bind(run.trigger.slug())
        .bind(run.actor_user_id)
        .bind(run.actor)
        .bind(run.prompt_version)
        .execute(pool())
        .await,
    )?;
    Ok(summary_id)
}

pub struct StartedPlan {
    pub plan_id: String,
    pub summary: SummaryView,
}

pub async fn start_plan(run: NewGeneration<'_>) -> Result<StartedPlan, sqlx::Error> {
    if latest_run("ai_case_summaries", run.case_id)
        .await?
        .is_some_and(|r| r.status == AiRunStatus::Generating)
    {
        return Err(sqlx::Error::Protocol(SUMMARY_GENERATING.into()));
    }
    let Some(summary) = latest_ready_summary(run.case_id).await? else {
        return Err(sqlx::Error::Protocol(SUMMARY_FIRST.into()));
    };
    let plan_id = ids::opaque("aip");
    started(
        sqlx::query(
            "INSERT INTO ai_action_plans
                 (id, case_id, summary_id, trigger_kind, started_by_id, started_by_name,
                  prompt_version)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(&plan_id)
        .bind(run.case_id)
        .bind(&summary.id)
        .bind(run.trigger.slug())
        .bind(run.actor_user_id)
        .bind(run.actor)
        .bind(run.prompt_version)
        .execute(pool())
        .await,
    )?;
    Ok(StartedPlan { plan_id, summary })
}

struct LockedRun {
    case_id: String,
    started_by_id: Option<String>,
    started_by_name: String,
}

async fn lock_case(tx: &mut Tx<'_>, case_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('ai:' || $1))")
        .bind(case_id)
        .execute(&mut **tx)
        .await
        .map(|_| ())
}

async fn lock_case_of(tx: &mut Tx<'_>, table: &str, id: &str) -> Result<(), sqlx::Error> {
    let case_id: Option<String> =
        sqlx::query_scalar(&format!("SELECT case_id FROM {table} WHERE id = $1"))
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
    match case_id {
        Some(case_id) => lock_case(tx, &case_id).await,
        None => Ok(()),
    }
}

async fn lock_generating(
    tx: &mut Tx<'_>,
    table: &str,
    id: &str,
) -> Result<LockedRun, sqlx::Error> {
    lock_case_of(tx, table, id).await?;
    let row = sqlx::query_as::<_, (String, Option<String>, String)>(&format!(
        "SELECT case_id, started_by_id, started_by_name FROM {table}
         WHERE id = $1 AND status = 'generating' FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| sqlx::Error::Protocol("This generation is no longer running.".into()))?;
    Ok(LockedRun {
        case_id: row.0,
        started_by_id: row.1,
        started_by_name: row.2,
    })
}

async fn next_version(tx: &mut Tx<'_>, table: &str, case_id: &str) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar(&format!(
        "SELECT COALESCE(MAX(version_no), 0) + 1 FROM {table} WHERE case_id = $1"
    ))
    .bind(case_id)
    .fetch_one(&mut **tx)
    .await
}

async fn insert_sources(
    tx: &mut Tx<'_>,
    owner_column: &str,
    owner_id: &str,
    sources: &[NewSourceRecord],
) -> Result<(), sqlx::Error> {
    for source in sources {
        sqlx::query(&format!(
            "INSERT INTO ai_source_records
                 (id, {owner_column}, ref, kind, record_id, label, version_label, as_of)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"
        ))
        .bind(ids::opaque("asr"))
        .bind(owner_id)
        .bind(&source.ref_id)
        .bind(source.kind.slug())
        .bind(&source.record_id)
        .bind(&source.label)
        .bind(&source.version_label)
        .bind(source.as_of)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn complete_summary(
    summary_id: &str,
    content: &SummaryContent,
    done: Completion<'_>,
) -> Result<i32, sqlx::Error> {
    let mut tx = pool().begin().await?;
    let run = lock_generating(&mut tx, "ai_case_summaries", summary_id).await?;
    if let Some(actor_id) = &run.started_by_id {
        audit::set_actor_in_transaction(&mut tx, actor_id).await?;
    }
    insert_sources(&mut tx, "summary_id", summary_id, done.sources).await?;
    let version = next_version(&mut tx, "ai_case_summaries", &run.case_id).await?;
    sqlx::query(
        "UPDATE ai_case_summaries SET
             status = 'ready', version_no = $2, finished_at = now(), model = $3,
             records_through = $4, source_count = $5, content = $6::jsonb,
             uses_legal_memos = $7
         WHERE id = $1",
    )
    .bind(summary_id)
    .bind(version)
    .bind(done.model)
    .bind(done.records_through)
    .bind(done.sources.len() as i32)
    .bind(to_json(content)?)
    .bind(done.uses_legal_memos)
    .execute(&mut *tx)
    .await?;
    audit::record_in_transaction_with_visibility(
        &mut tx,
        audit::Entity::Case,
        &run.case_id,
        &run.started_by_name,
        "AI case summary",
        "",
        &format!("generated version {version}"),
        Visibility::VolunteerOnly,
    )
    .await?;
    tx.commit().await?;
    Ok(version)
}

pub async fn complete_plan(
    plan_id: &str,
    actions: &[NewAiAction],
    done: Completion<'_>,
) -> Result<i32, sqlx::Error> {
    let mut tx = pool().begin().await?;
    let run = lock_generating(&mut tx, "ai_action_plans", plan_id).await?;
    if let Some(actor_id) = &run.started_by_id {
        audit::set_actor_in_transaction(&mut tx, actor_id).await?;
    }
    for (index, action) in actions.iter().enumerate() {
        let action_id = ids::opaque("apa");
        let team_assignments = to_json(&action.team_assignments)?;
        let prior =
            prior_decision_for(&mut tx, &run.case_id, &action.match_key, &action.step, &team_assignments)
                .await?;
        let carried = prior.as_ref().map(|(id, _, _)| id.clone());
        sqlx::query(
            "INSERT INTO ai_plan_actions
                 (id, plan_id, ord, match_key, title, client_need_quote, need_source, step,
                  why, priority, priority_reason, area, required_reviewer_role,
                  suggested_follow_up, deadline_note, clarify, documents, team_assignments,
                  carried_from_action_id, eligibility, eligibility_note)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::jsonb, $10, $11, $12, $13, $14, $15,
                     $16::jsonb, $17::jsonb, $18::jsonb, $19, $20::jsonb, $21)",
        )
        .bind(&action_id)
        .bind(plan_id)
        .bind(index as i32 + 1)
        .bind(&action.match_key)
        .bind(&action.title)
        .bind(&action.client_need_quote)
        .bind(&action.need_source)
        .bind(&action.step)
        .bind(to_json(&action.why)?)
        .bind(action.priority.slug())
        .bind(&action.priority_reason)
        .bind(action.area.slug())
        .bind(&action.required_reviewer_role)
        .bind(&action.suggested_follow_up)
        .bind(&action.deadline_note)
        .bind(to_json(&action.clarify)?)
        .bind(to_json(&action.documents)?)
        .bind(&team_assignments)
        .bind(carried.as_deref())
        .bind(to_json(&action.eligibility)?)
        .bind(&action.eligibility_note)
        .execute(&mut *tx)
        .await?;
        let unchanged_decision =
            prior.filter(|(_, decision, unchanged)| *unchanged && decision != "deferred");
        if let Some((prior_id, _, _)) = unchanged_decision {
            sqlx::query(
                "INSERT INTO ai_plan_action_decisions
                     (id, action_id, decision, reason, decided_by_id, decided_by_name,
                      decided_at, edits, tasks, case_plan_action_id, carried_forward)
                 SELECT $1, $2, decision, reason, decided_by_id, decided_by_name,
                        decided_at, edits, tasks, case_plan_action_id, true
                 FROM ai_plan_action_decisions WHERE action_id = $3",
            )
            .bind(ids::opaque("apd"))
            .bind(&action_id)
            .bind(&prior_id)
            .execute(&mut *tx)
            .await?;
        }
    }
    insert_sources(&mut tx, "plan_id", plan_id, done.sources).await?;
    let version = next_version(&mut tx, "ai_action_plans", &run.case_id).await?;
    sqlx::query(
        "UPDATE ai_action_plans SET
             status = 'ready', version_no = $2, finished_at = now(), model = $3,
             records_through = $4, source_count = $5, uses_legal_memos = $6
         WHERE id = $1",
    )
    .bind(plan_id)
    .bind(version)
    .bind(done.model)
    .bind(done.records_through)
    .bind(done.sources.len() as i32)
    .bind(done.uses_legal_memos)
    .execute(&mut *tx)
    .await?;
    audit::record_in_transaction_with_visibility(
        &mut tx,
        audit::Entity::Case,
        &run.case_id,
        &run.started_by_name,
        "AI proposed action plan",
        "",
        &format!("generated version {version}"),
        Visibility::VolunteerOnly,
    )
    .await?;
    tx.commit().await?;
    Ok(version)
}

async fn prior_decision_for(
    tx: &mut Tx<'_>,
    case_id: &str,
    match_key: &str,
    step: &str,
    team_assignments: &str,
) -> Result<Option<(String, String, bool)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT a.id, d.decision,
                btrim(a.step) = btrim($3) AND a.team_assignments = $4::jsonb AS unchanged
         FROM ai_plan_actions a
         JOIN ai_action_plans p ON p.id = a.plan_id
         JOIN ai_plan_action_decisions d ON d.action_id = a.id
         WHERE p.case_id = $1 AND p.status = 'ready' AND a.match_key = $2
         ORDER BY p.version_no DESC, a.ord
         LIMIT 1",
    )
    .bind(case_id)
    .bind(match_key)
    .bind(step)
    .bind(team_assignments)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn begin_plan_phase(plan_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE ai_action_plans SET started_at = now() WHERE id = $1 AND status = 'generating'",
    )
    .bind(plan_id)
    .execute(pool())
    .await
    .map(|_| ())
}

pub async fn fail_summary(summary_id: &str, error: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE ai_case_summaries SET status = 'failed', error = $2, finished_at = now()
         WHERE id = $1 AND status = 'generating'",
    )
    .bind(summary_id)
    .bind(error)
    .execute(pool())
    .await
    .map(|_| ())
}

pub async fn fail_plan(plan_id: &str, error: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE ai_action_plans SET status = 'failed', error = $2, finished_at = now()
         WHERE id = $1 AND status = 'generating'",
    )
    .bind(plan_id)
    .bind(error)
    .execute(pool())
    .await
    .map(|_| ())
}

pub async fn fail_stale_generations(older_than_minutes: i32) -> Result<u64, sqlx::Error> {
    let mut swept = 0;
    for table in ["ai_case_summaries", "ai_action_plans"] {
        swept += sqlx::query(&format!(
            "UPDATE {table} SET status = 'failed', error = $1, finished_at = now()
             WHERE status = 'generating'
               AND started_at < now() - make_interval(mins => $2)"
        ))
        .bind(STALE_GENERATION_ERROR)
        .bind(older_than_minutes)
        .execute(pool())
        .await?
        .rows_affected();
    }
    Ok(swept)
}

#[derive(sqlx::FromRow)]
struct SummaryRow {
    id: String,
    case_id: String,
    version_no: Option<i32>,
    status: String,
    trigger_kind: String,
    started_by_name: String,
    started_at: DateTime<Utc>,
    finished_at: Option<DateTime<Utc>>,
    error: String,
    prompt_version: String,
    model: String,
    records_through: Option<DateTime<Utc>>,
    source_count: i32,
    uses_legal_memos: bool,
    content: Option<String>,
    review_status: String,
    reviewed_by_name: String,
    reviewed_by_role: Option<String>,
    reviewed_at: Option<DateTime<Utc>>,
    review_reason: String,
}

const SUMMARY_SELECT: &str = "SELECT id, case_id, version_no, status, trigger_kind,
    started_by_name, started_at, finished_at, error, prompt_version, model, records_through,
    source_count, uses_legal_memos, content::text AS content, review_status, reviewed_by_name, reviewed_at,
    review_reason, (SELECT u.role FROM users u WHERE u.id = reviewed_by_id) AS reviewed_by_role
 FROM ai_case_summaries";

fn role_label(slug: Option<&str>) -> String {
    match slug.and_then(AccountRole::from_slug) {
        Some(AccountRole::Deactivated) | None => String::new(),
        Some(role) => role.label().to_lowercase(),
    }
}

async fn summary_view(row: SummaryRow) -> Result<SummaryView, sqlx::Error> {
    let edits = summary_edits(&row.id).await?;
    let sources = sources_for("summary_id", &row.id).await?;
    Ok(SummaryView {
        content: row
            .content
            .as_deref()
            .and_then(|raw| serde_json::from_str(raw).ok()),
        version_no: row.version_no,
        status: AiRunStatus::from_slug(&row.status).unwrap_or(AiRunStatus::Failed),
        trigger: AiTrigger::from_slug(&row.trigger_kind).unwrap_or(AiTrigger::Manual),
        started_by_name: row.started_by_name,
        started_at: local_stamp(row.started_at),
        finished_at: stamp(row.finished_at),
        error: row.error,
        prompt_version: row.prompt_version,
        model: row.model,
        records_through: stamp(row.records_through),
        source_count: row.source_count,
        uses_legal_memos: row.uses_legal_memos,
        restricted: false,
        restricted_message: String::new(),
        review_status: SummaryReviewStatus::from_slug(&row.review_status)
            .unwrap_or(SummaryReviewStatus::NotReviewed),
        reviewed_by_name: row.reviewed_by_name,
        reviewed_by_role: role_label(row.reviewed_by_role.as_deref()),
        reviewed_at: stamp(row.reviewed_at),
        review_reason: row.review_reason,
        edits,
        sources,
        id: row.id,
        case_id: row.case_id,
    })
}

async fn summaries_where(clause: &str, case_id: &str) -> Result<Vec<SummaryView>, sqlx::Error> {
    let rows = sqlx::query_as::<_, SummaryRow>(&format!("{SUMMARY_SELECT} WHERE {clause}"))
        .bind(case_id)
        .fetch_all(pool())
        .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(summary_view(row).await?);
    }
    Ok(out)
}

pub async fn latest_summary(case_id: &str) -> Result<Option<SummaryView>, sqlx::Error> {
    Ok(summaries_where("case_id = $1 ORDER BY seq DESC LIMIT 1", case_id)
        .await?
        .pop())
}

pub async fn latest_ready_summary(case_id: &str) -> Result<Option<SummaryView>, sqlx::Error> {
    Ok(summaries_where(
        "case_id = $1 AND status = 'ready' ORDER BY version_no DESC LIMIT 1",
        case_id,
    )
    .await?
    .pop())
}

pub async fn summary_history(case_id: &str) -> Result<Vec<SummaryView>, sqlx::Error> {
    summaries_where(
        "case_id = $1 AND status = 'ready' ORDER BY version_no DESC",
        case_id,
    )
    .await
}

async fn summary_edits(summary_id: &str) -> Result<Vec<SummaryEditView>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, String, String, String, DateTime<Utc>)>(
        "SELECT section, removed, added, edited_by_name, edited_at
         FROM ai_summary_edits WHERE summary_id = $1 ORDER BY seq",
    )
    .bind(summary_id)
    .fetch_all(pool())
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(section, removed, added, edited_by_name, edited_at)| {
            Some(SummaryEditView {
                section: SummarySection::from_slug(&section)?,
                removed,
                added,
                edited_by_name,
                edited_at: local_stamp(edited_at),
            })
        })
        .collect())
}

async fn sources_for(
    owner_column: &str,
    owner_id: &str,
) -> Result<Vec<SourceRecordView>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, String, String, String, String, Option<DateTime<Utc>>)>(
        &format!(
            "SELECT ref, kind, record_id, label, version_label, as_of
             FROM ai_source_records WHERE {owner_column} = $1 ORDER BY seq"
        ),
    )
    .bind(owner_id)
    .fetch_all(pool())
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(ref_id, kind, record_id, label, version_label, as_of)| {
            Some(SourceRecordView {
                ref_id,
                kind: SourceKind::from_slug(&kind)?,
                record_id,
                label,
                version_label,
                as_of: stamp(as_of),
            })
        })
        .collect())
}

pub struct SummaryHeader {
    pub case_id: String,
    pub uses_legal_memos: bool,
    pub status: AiRunStatus,
    pub review_status: SummaryReviewStatus,
}

pub async fn summary_header(summary_id: &str) -> Result<Option<SummaryHeader>, sqlx::Error> {
    sqlx::query_as::<_, (String, String, String, bool)>(
        "SELECT case_id, status, review_status, uses_legal_memos
         FROM ai_case_summaries WHERE id = $1",
    )
    .bind(summary_id)
    .fetch_optional(pool())
    .await
    .map(|row| {
        row.map(|(case_id, status, review_status, uses_legal_memos)| SummaryHeader {
            case_id,
            uses_legal_memos,
            status: AiRunStatus::from_slug(&status).unwrap_or(AiRunStatus::Failed),
            review_status: SummaryReviewStatus::from_slug(&review_status)
                .unwrap_or(SummaryReviewStatus::NotReviewed),
        })
    })
}

pub async fn review_summary(review: ReviewInput<'_>) -> Result<(), sqlx::Error> {
    let mut tx = pool().begin().await?;
    audit::set_actor_in_transaction(&mut tx, review.actor_user_id).await?;
    lock_case_of(&mut tx, "ai_case_summaries", review.summary_id).await?;
    let (case_id, version): (String, i32) = sqlx::query_as(
        "SELECT case_id, version_no FROM ai_case_summaries
         WHERE id = $1 AND status = 'ready' AND review_status = 'not_reviewed' FOR UPDATE",
    )
    .bind(review.summary_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| sqlx::Error::Protocol("This summary has already been reviewed.".into()))?;
    for edit in review.edits {
        sqlx::query(
            "INSERT INTO ai_summary_edits
                 (id, summary_id, section, removed, added, edited_by_id, edited_by_name)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(ids::opaque("ase"))
        .bind(review.summary_id)
        .bind(edit.section.slug())
        .bind(&edit.removed)
        .bind(&edit.added)
        .bind(review.actor_user_id)
        .bind(review.actor)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "UPDATE ai_case_summaries SET
             review_status = $2, reviewed_by_id = $3, reviewed_by_name = $4,
             reviewed_at = now(), review_reason = $5
         WHERE id = $1",
    )
    .bind(review.summary_id)
    .bind(review.status.slug())
    .bind(review.actor_user_id)
    .bind(review.actor)
    .bind(review.reason)
    .execute(&mut *tx)
    .await?;
    audit::record_in_transaction_with_visibility(
        &mut tx,
        audit::Entity::Case,
        &case_id,
        review.actor,
        "AI case summary",
        "",
        &format!(
            "version {version} {}",
            review.status.label().to_lowercase()
        ),
        Visibility::VolunteerOnly,
    )
    .await?;
    tx.commit().await
}

#[derive(sqlx::FromRow)]
struct PlanRow {
    id: String,
    case_id: String,
    summary_id: String,
    version_no: Option<i32>,
    status: String,
    trigger_kind: String,
    started_by_name: String,
    started_at: DateTime<Utc>,
    finished_at: Option<DateTime<Utc>>,
    error: String,
    prompt_version: String,
    model: String,
    records_through: Option<DateTime<Utc>>,
    source_count: i32,
    uses_legal_memos: bool,
}

const PLAN_SELECT: &str = "SELECT id, case_id, summary_id, version_no, status, trigger_kind,
    started_by_name, started_at, finished_at, error, prompt_version, model, records_through,
    source_count, uses_legal_memos
 FROM ai_action_plans";

async fn plan_view(row: PlanRow) -> Result<PlanView, sqlx::Error> {
    let actions = plan_actions(&row.id).await?;
    let sources = sources_for("plan_id", &row.id).await?;
    Ok(PlanView {
        summary_id: row.summary_id,
        version_no: row.version_no,
        status: AiRunStatus::from_slug(&row.status).unwrap_or(AiRunStatus::Failed),
        trigger: AiTrigger::from_slug(&row.trigger_kind).unwrap_or(AiTrigger::Manual),
        started_by_name: row.started_by_name,
        started_at: local_stamp(row.started_at),
        finished_at: stamp(row.finished_at),
        error: row.error,
        prompt_version: row.prompt_version,
        model: row.model,
        records_through: stamp(row.records_through),
        source_count: row.source_count,
        uses_legal_memos: row.uses_legal_memos,
        restricted: false,
        restricted_message: String::new(),
        actions,
        sources,
        id: row.id,
        case_id: row.case_id,
    })
}

async fn plans_where(clause: &str, key: &str) -> Result<Vec<PlanView>, sqlx::Error> {
    let rows = sqlx::query_as::<_, PlanRow>(&format!("{PLAN_SELECT} WHERE {clause}"))
        .bind(key)
        .fetch_all(pool())
        .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(plan_view(row).await?);
    }
    Ok(out)
}

pub async fn latest_plan(case_id: &str) -> Result<Option<PlanView>, sqlx::Error> {
    Ok(plans_where("case_id = $1 ORDER BY seq DESC LIMIT 1", case_id)
        .await?
        .pop())
}

pub async fn latest_ready_plan(case_id: &str) -> Result<Option<PlanView>, sqlx::Error> {
    Ok(plans_where(
        "case_id = $1 AND status = 'ready' ORDER BY version_no DESC LIMIT 1",
        case_id,
    )
    .await?
    .pop())
}

pub async fn plan(plan_id: &str) -> Result<Option<PlanView>, sqlx::Error> {
    Ok(plans_where("id = $1", plan_id).await?.pop())
}

pub async fn plan_history(case_id: &str) -> Result<Vec<PlanView>, sqlx::Error> {
    plans_where(
        "case_id = $1 AND status = 'ready' ORDER BY version_no DESC",
        case_id,
    )
    .await
}

pub async fn latest_ready_plan_id(case_id: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM ai_action_plans
         WHERE case_id = $1 AND status = 'ready' ORDER BY version_no DESC LIMIT 1",
    )
    .bind(case_id)
    .fetch_optional(pool())
    .await
}

#[derive(sqlx::FromRow)]
struct ActionRow {
    id: String,
    ord: i32,
    title: String,
    client_need_quote: String,
    need_source: String,
    step: String,
    why: String,
    priority: String,
    priority_reason: String,
    area: String,
    required_reviewer_role: String,
    suggested_follow_up: String,
    deadline_note: String,
    clarify: String,
    documents: String,
    team_assignments: String,
    eligibility: String,
    eligibility_note: String,
    carried_from_action_id: Option<String>,
    decision: Option<String>,
    reason: Option<String>,
    decided_by_name: Option<String>,
    decided_by_role: Option<String>,
    decided_at: Option<DateTime<Utc>>,
    edits: Option<String>,
    tasks: Option<String>,
    case_plan_action_id: Option<String>,
    carried_forward: Option<bool>,
    prev_decision: Option<String>,
    prev_reason: Option<String>,
    prev_decided_by_name: Option<String>,
    prev_decided_by_role: Option<String>,
    prev_decided_at: Option<DateTime<Utc>>,
    prev_edits: Option<String>,
    prev_tasks: Option<String>,
    prev_case_plan_action_id: Option<String>,
    open_tasks: Option<i64>,
    closed_tasks: Option<i64>,
    completed_tasks: Option<i64>,
    last_outcome_notes: Option<String>,
    last_outcome_on: Option<String>,
}

impl ActionRow {
    fn into_view(self) -> ActionView {
        let decision = self
            .decision
            .as_deref()
            .and_then(ActionDecision::from_slug)
            .map(|decision| DecisionView {
                decision,
                reason: self.reason.unwrap_or_default(),
                decided_by_name: self.decided_by_name.unwrap_or_default(),
                decided_by_role: role_label(self.decided_by_role.as_deref()),
                decided_at: stamp(self.decided_at),
                edits: json_or_default(self.edits.as_deref()),
                tasks: json_or_default(self.tasks.as_deref()),
                case_plan_action_id: self.case_plan_action_id.clone(),
                carried_forward: self.carried_forward.unwrap_or(false),
            });
        let previous_decision = self
            .prev_decision
            .as_deref()
            .and_then(ActionDecision::from_slug)
            .filter(|_| decision.is_none())
            .map(|decision| DecisionView {
                decision,
                reason: self.prev_reason.unwrap_or_default(),
                decided_by_name: self.prev_decided_by_name.unwrap_or_default(),
                decided_by_role: role_label(self.prev_decided_by_role.as_deref()),
                decided_at: stamp(self.prev_decided_at),
                edits: json_or_default(self.prev_edits.as_deref()),
                tasks: json_or_default(self.prev_tasks.as_deref()),
                case_plan_action_id: self.prev_case_plan_action_id,
                carried_forward: false,
            });
        let progress = self.case_plan_action_id.as_ref().map(|_| PlanProgress {
            open_tasks: self.open_tasks.unwrap_or(0),
            closed_tasks: self.closed_tasks.unwrap_or(0),
            completed_tasks: self.completed_tasks.unwrap_or(0),
            last_outcome_notes: self.last_outcome_notes.unwrap_or_default(),
            last_outcome_on: self.last_outcome_on.unwrap_or_default(),
        });
        ActionView {
            id: self.id,
            ord: self.ord,
            title: self.title,
            client_need_quote: self.client_need_quote,
            need_source: self.need_source,
            step: self.step,
            why: json_or_default(Some(&self.why)),
            priority: ActionPriority::from_slug(&self.priority).unwrap_or(ActionPriority::Medium),
            priority_reason: self.priority_reason,
            area: ActionArea::from_slug(&self.area).unwrap_or(ActionArea::Other),
            required_reviewer_role: self.required_reviewer_role,
            suggested_follow_up: self.suggested_follow_up,
            deadline_note: self.deadline_note,
            clarify: json_or_default(Some(&self.clarify)),
            documents: json_or_default(Some(&self.documents)),
            team_assignments: json_or_default(Some(&self.team_assignments)),
            eligibility: json_or_default(Some(&self.eligibility)),
            eligibility_note: self.eligibility_note,
            carried_from_action_id: self.carried_from_action_id,
            decision,
            previous_decision,
            progress,
        }
    }
}

async fn plan_actions(plan_id: &str) -> Result<Vec<ActionView>, sqlx::Error> {
    let rows = sqlx::query_as::<_, ActionRow>(
        "SELECT a.id, a.ord, a.title, a.client_need_quote, a.need_source, a.step,
                a.why::text AS why, a.priority, a.priority_reason, a.area,
                a.required_reviewer_role, a.suggested_follow_up, a.deadline_note,
                a.clarify::text AS clarify, a.documents::text AS documents,
                a.team_assignments::text AS team_assignments,
                a.eligibility::text AS eligibility, a.eligibility_note, a.carried_from_action_id,
                d.decision, d.reason, d.decided_by_name, d.decided_at,
                (SELECT u.role FROM users u WHERE u.id = d.decided_by_id) AS decided_by_role,
                d.edits::text AS edits, d.tasks::text AS tasks, d.case_plan_action_id,
                d.carried_forward,
                pd.decision AS prev_decision, pd.reason AS prev_reason,
                pd.decided_by_name AS prev_decided_by_name, pd.decided_at AS prev_decided_at,
                (SELECT u.role FROM users u WHERE u.id = pd.decided_by_id) AS prev_decided_by_role,
                pd.edits::text AS prev_edits, pd.tasks::text AS prev_tasks,
                pd.case_plan_action_id AS prev_case_plan_action_id,
                p.open_tasks, p.closed_tasks, p.completed_tasks,
                o.outcome_notes AS last_outcome_notes,
                to_char(o.outcome_recorded_on, 'YYYY-MM-DD') AS last_outcome_on
         FROM ai_plan_actions a
         LEFT JOIN ai_plan_action_decisions d ON d.action_id = a.id
         LEFT JOIN ai_plan_action_decisions pd ON pd.action_id = a.carried_from_action_id
         LEFT JOIN LATERAL (
             SELECT count(*) FILTER (WHERE t.outcome = '') AS open_tasks,
                    count(*) FILTER (WHERE t.outcome <> '') AS closed_tasks,
                    count(*) FILTER (WHERE t.outcome = 'completed') AS completed_tasks
             FROM case_tasks t WHERE t.action_id = d.case_plan_action_id
         ) p ON d.case_plan_action_id IS NOT NULL
         LEFT JOIN LATERAL (
             SELECT t.outcome_notes, t.outcome_recorded_on
             FROM case_tasks t
             WHERE t.action_id = d.case_plan_action_id AND t.outcome <> ''
             ORDER BY t.outcome_recorded_on DESC NULLS LAST, t.seq DESC
             LIMIT 1
         ) o ON true
         WHERE a.plan_id = $1
         ORDER BY a.ord",
    )
    .bind(plan_id)
    .fetch_all(pool())
    .await?;
    Ok(rows.into_iter().map(ActionRow::into_view).collect())
}

pub async fn action_header(action_id: &str) -> Result<Option<ActionHeader>, sqlx::Error> {
    let row = sqlx::query_as::<_, (String, String, Option<i32>, bool, String, String)>(
        "SELECT p.case_id, p.id, p.version_no, p.uses_legal_memos, a.title,
                a.team_assignments::text
         FROM ai_plan_actions a JOIN ai_action_plans p ON p.id = a.plan_id
         WHERE a.id = $1",
    )
    .bind(action_id)
    .fetch_optional(pool())
    .await?;
    Ok(row.map(
        |(case_id, plan_id, plan_version, uses_legal_memos, title, team_assignments)| ActionHeader {
            case_id,
            plan_id,
            plan_version,
            uses_legal_memos,
            title,
            team_assignments: json_or_default(Some(&team_assignments)),
        },
    ))
}

pub async fn decide(decision: NewDecision<'_>) -> Result<(), sqlx::Error> {
    let mut tx = pool().begin().await?;
    audit::set_actor_in_transaction(&mut tx, decision.actor_user_id).await?;
    lock_case(&mut tx, decision.case_id).await?;
    let (plan_id, plan_version, title, ord): (String, i32, String, i32) = sqlx::query_as(
        "SELECT p.id, p.version_no, a.title, a.ord
         FROM ai_plan_actions a JOIN ai_action_plans p ON p.id = a.plan_id
         WHERE a.id = $1 AND p.case_id = $2 AND p.status = 'ready'
         FOR UPDATE OF a",
    )
    .bind(decision.action_id)
    .bind(decision.case_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| sqlx::Error::Protocol("Proposed action not found.".into()))?;
    let latest: Option<String> = sqlx::query_scalar(
        "SELECT id FROM ai_action_plans
         WHERE case_id = $1 AND status = 'ready' ORDER BY version_no DESC LIMIT 1",
    )
    .bind(decision.case_id)
    .fetch_optional(&mut *tx)
    .await?;
    if latest.as_deref() != Some(plan_id.as_str()) {
        return Err(sqlx::Error::Protocol(
            "A newer version of this plan exists. Decide actions on the current plan.".into(),
        ));
    }
    let decided: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ai_plan_action_decisions WHERE action_id = $1)",
    )
    .bind(decision.action_id)
    .fetch_one(&mut *tx)
    .await?;
    if decided {
        return Err(sqlx::Error::Protocol(ALREADY_DECIDED.into()));
    }

    let case_plan_action_id = if decision.decision == ActionDecision::Approved {
        let assigned = decision
            .tasks
            .iter()
            .map(|task| task.assignee_name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let source_label = format!("From AI plan version {plan_version}");
        let title = plan_entry_title(&title, &decision.tasks);
        let tasks: Vec<NewPlanTask> = decision
            .tasks
            .iter()
            .map(|task| NewPlanTask {
                assignee: crate::server_fns::case_plan::PlanAssignee {
                    id: task.assignee_id.clone(),
                    name: task.assignee_name.clone(),
                },
                follow_up_on: task.follow_up_on.clone(),
            })
            .collect();
        let existing = approved_plan_entry(&mut tx, decision.case_id, decision.action_id).await?;
        Some(match existing {
            Some(entry_id) => {
                update_plan_entry(
                    &mut tx,
                    PlanEntryUpdate {
                        case_id: decision.case_id,
                        entry_id: &entry_id,
                        title: &title,
                        source_id: decision.action_id,
                        source_label: &source_label,
                        actor: decision.actor,
                    },
                    &tasks,
                )
                .await?;
                audit::record_in_transaction_with_visibility(
                    &mut tx,
                    audit::Entity::Case,
                    decision.case_id,
                    decision.actor,
                    "case plan",
                    "",
                    &format!(
                        "updated an action from action {ord} of AI plan version {plan_version}, assigned to {assigned}"
                    ),
                    Visibility::VolunteerOnly,
                )
                .await?;
                entry_id
            }
            None => {
                case_plan::add_action_in(
                    &mut tx,
                    NewPlanAction {
                        case_id: decision.case_id,
                        title: &title,
                        source: PlanSource::AiPlan,
                        source_id: Some(decision.action_id),
                        source_label: &source_label,
                        tasks,
                        audit_text: format!(
                            "added action {ord} of AI plan version {plan_version}, assigned to {assigned}"
                        ),
                        actor_user_id: decision.actor_user_id,
                        actor: decision.actor,
                    },
                )
                .await?
            }
        })
    } else {
        None
    };

    let inserted = sqlx::query(
        "INSERT INTO ai_plan_action_decisions
             (id, action_id, decision, reason, decided_by_id, decided_by_name, edits, tasks,
              case_plan_action_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7::jsonb, $8::jsonb, $9)",
    )
    .bind(ids::opaque("apd"))
    .bind(decision.action_id)
    .bind(decision.decision.slug())
    .bind(decision.reason)
    .bind(decision.actor_user_id)
    .bind(decision.actor)
    .bind(to_json(&decision.edits)?)
    .bind(to_json(&decision.tasks)?)
    .bind(case_plan_action_id.as_deref())
    .execute(&mut *tx)
    .await;
    match inserted {
        Err(error) if is_unique_violation(&error) => {
            return Err(sqlx::Error::Protocol(ALREADY_DECIDED.into()))
        }
        other => other?,
    };
    audit::record_in_transaction_with_visibility(
        &mut tx,
        audit::Entity::Case,
        decision.case_id,
        decision.actor,
        "AI proposed action",
        "",
        &format!(
            "decided action {ord} of plan version {plan_version}: {}",
            decision.decision.slug()
        ),
        Visibility::VolunteerOnly,
    )
    .await?;
    tx.commit().await
}

fn plan_entry_title(title: &str, tasks: &[ApprovedTask]) -> String {
    let texts: Vec<&ApprovedTask> = tasks.iter().filter(|t| !t.task.trim().is_empty()).collect();
    let detail = match texts.as_slice() {
        [] => return title.to_string(),
        [only] => only.task.trim().to_string(),
        many => many
            .iter()
            .map(|t| format!("{}: {}", t.role.trim(), t.task.trim()))
            .collect::<Vec<_>>()
            .join("; "),
    };
    format!("{title} \u{2014} {detail}")
}

async fn approved_plan_entry(
    tx: &mut Tx<'_>,
    case_id: &str,
    action_id: &str,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT d.case_plan_action_id
         FROM ai_plan_action_decisions d
         JOIN ai_plan_actions a ON a.id = d.action_id
         JOIN ai_action_plans p ON p.id = a.plan_id
         JOIN case_plan_actions c ON c.id = d.case_plan_action_id
         WHERE p.case_id = $1
           AND a.match_key = (SELECT match_key FROM ai_plan_actions WHERE id = $2)
         ORDER BY p.version_no DESC, d.decided_at DESC
         LIMIT 1",
    )
    .bind(case_id)
    .bind(action_id)
    .fetch_optional(&mut **tx)
    .await
}

struct PlanEntryUpdate<'a> {
    case_id: &'a str,
    entry_id: &'a str,
    title: &'a str,
    source_id: &'a str,
    source_label: &'a str,
    actor: &'a str,
}

async fn update_plan_entry(
    tx: &mut Tx<'_>,
    entry: PlanEntryUpdate<'_>,
    tasks: &[NewPlanTask],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE case_plan_actions SET title = $2, source_id = $3, source_label = $4 WHERE id = $1",
    )
    .bind(entry.entry_id)
    .bind(entry.title)
    .bind(entry.source_id)
    .bind(entry.source_label)
    .execute(&mut **tx)
    .await?;
    let open: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT id, assignee_id FROM case_tasks
         WHERE action_id = $1 AND outcome = '' ORDER BY seq FOR UPDATE",
    )
    .bind(entry.entry_id)
    .fetch_all(&mut **tx)
    .await?;
    for (task_id, assignee_id) in &open {
        let kept = tasks
            .iter()
            .find(|task| assignee_id.as_deref() == Some(task.assignee.id.as_str()));
        match kept {
            Some(task) => {
                sqlx::query(
                    "UPDATE case_tasks SET assignee_name = $2, follow_up_on = NULLIF($3, '')::date
                     WHERE id = $1",
                )
                .bind(task_id)
                .bind(&task.assignee.name)
                .bind(&task.follow_up_on)
                .execute(&mut **tx)
                .await?;
            }
            None => {
                sqlx::query(
                    "UPDATE case_tasks SET
                         outcome = $2,
                         outcome_recorded_by = $3,
                         outcome_recorded_on = $4::date
                     WHERE id = $1",
                )
                .bind(task_id)
                .bind(TaskOutcome::NoLongerNeeded.slug())
                .bind(entry.actor)
                .bind(case_plan::today())
                .execute(&mut **tx)
                .await?;
                audit::record_in_transaction_with_visibility(
                    tx,
                    audit::Entity::Case,
                    entry.case_id,
                    entry.actor,
                    &format!("task: {}", entry.title),
                    "Active",
                    TaskOutcome::NoLongerNeeded.label(),
                    Visibility::VolunteerOnly,
                )
                .await?;
            }
        }
    }
    let mut assigned: Vec<&str> = open.iter().filter_map(|(_, id)| id.as_deref()).collect();
    for task in tasks {
        if assigned.contains(&task.assignee.id.as_str()) {
            continue;
        }
        assigned.push(&task.assignee.id);
        let task_id = ids::next(&mut **tx, "pt").await?;
        sqlx::query(
            "INSERT INTO case_tasks (id, action_id, assignee_id, assignee_name, follow_up_on)
             VALUES ($1, $2, $3, $4, NULLIF($5, '')::date)",
        )
        .bind(&task_id)
        .bind(entry.entry_id)
        .bind(&task.assignee.id)
        .bind(&task.assignee.name)
        .bind(&task.follow_up_on)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn prior_decided_actions(case_id: &str) -> Result<Vec<PriorDecided>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        id: String,
        match_key: String,
        title: String,
        version_no: i32,
        uses_legal_memos: bool,
        decision: String,
        reason: String,
        decided_at: DateTime<Utc>,
        completed: bool,
    }
    let rows = sqlx::query_as::<_, Row>(
        "SELECT a.id, a.match_key, a.title, p.version_no, p.uses_legal_memos, d.decision,
                d.reason, d.decided_at,
                COALESCE(d.case_plan_action_id IS NOT NULL
                    AND EXISTS (SELECT 1 FROM case_tasks t
                                WHERE t.action_id = d.case_plan_action_id
                                  AND t.outcome = 'completed')
                    AND NOT EXISTS (SELECT 1 FROM case_tasks t
                                    WHERE t.action_id = d.case_plan_action_id
                                      AND t.outcome = ''), false) AS completed
         FROM ai_plan_actions a
         JOIN ai_action_plans p ON p.id = a.plan_id
         JOIN ai_plan_action_decisions d ON d.action_id = a.id
         WHERE p.case_id = $1 AND p.status = 'ready' AND NOT d.carried_forward
         ORDER BY p.version_no DESC, a.ord",
    )
    .bind(case_id)
    .fetch_all(pool())
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            Some(PriorDecided {
                match_key: row.match_key,
                uses_legal_memos: row.uses_legal_memos,
                past: PastAction {
                    action_id: row.id,
                    title: row.title,
                    plan_version: row.version_no,
                    decision: ActionDecision::from_slug(&row.decision)?,
                    reason: row.reason,
                    decided_at: local_stamp(row.decided_at),
                    completed: row.completed,
                },
            })
        })
        .collect())
}

pub const CASE_DETAIL_EXCLUDED_FIELDS: [&str; 8] = [
    "status",
    "closing note",
    "case plan",
    "case contact",
    "case",
    "message",
    "message channel",
    "message transcript export",
];

pub struct RecordsThrough {
    pub at: DateTime<Utc>,
    pub read_closing_notes: bool,
}

pub async fn newer_info(case_id: &str, since: &RecordsThrough) -> Result<NewerInfo, sqlx::Error> {
    let (notes, contacts, status_changes, legal_memos, closing_notes, tasks, case_details): (
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = sqlx::query_as(
        "SELECT
             (SELECT count(*) FROM case_notes
              WHERE case_id = $1 AND state = 'finalized' AND finalized_at_utc > $2)
           + (SELECT count(*) FROM case_note_addenda
              WHERE case_id = $1 AND signed_at_utc > $2),
             (SELECT count(*) FROM case_contacts WHERE case_id = $1 AND created_at > $2),
             (SELECT count(*) FROM audit_log
              WHERE entity_type = 'case' AND entity_id = $1 AND field = 'status'
                AND created_at > $2),
             (SELECT count(*) FROM legal_memo_versions v JOIN legal_memos m ON m.id = v.memo_id
              WHERE m.case_id = $1 AND v.event = 'approved' AND v.created_at > $2),
             (SELECT count(*) FROM closing_notes
              WHERE case_id = $1 AND state = 'finalized' AND (finalized_at > $2 OR NOT $4)),
             (SELECT count(*) FROM case_tasks t JOIN case_plan_actions a ON a.id = t.action_id
              WHERE a.case_id = $1 AND a.source_kind <> 'ai_plan' AND t.created_at > $2)
           + (SELECT count(*) FROM audit_log
              WHERE entity_type = 'case' AND entity_id = $1 AND field LIKE 'task: %'
                AND created_at > $2),
             (SELECT count(*) FROM audit_log
              WHERE entity_type = 'case' AND entity_id = $1 AND created_at > $2
                AND field <> ALL($3) AND field NOT LIKE 'task: %' AND field NOT LIKE 'AI %'
                AND field NOT LIKE 'legal memo %' AND field NOT LIKE 'referral: %')",
    )
    .bind(case_id)
    .bind(since.at)
    .bind(&CASE_DETAIL_EXCLUDED_FIELDS[..])
    .bind(since.read_closing_notes)
    .fetch_one(pool())
    .await?;
    Ok(NewerInfo {
        count: notes + contacts + status_changes + legal_memos + closing_notes + tasks + case_details,
        notes,
        contacts,
        status_changes,
        legal_memos,
        closing_notes,
        tasks,
        case_details,
    })
}

pub async fn part_records_through(
    case_id: &str,
    part: AiPart,
) -> Result<Option<RecordsThrough>, sqlx::Error> {
    let latest: Option<(Option<DateTime<Utc>>, bool)> = sqlx::query_as(&format!(
        "SELECT records_through, read_closing_notes FROM {} WHERE case_id = $1 AND status = 'ready'
         ORDER BY version_no DESC LIMIT 1",
        part_table(part)
    ))
    .bind(case_id)
    .fetch_optional(pool())
    .await?;
    Ok(latest.map(|(through, read_closing_notes)| RecordsThrough {
        at: through.unwrap_or(DateTime::UNIX_EPOCH),
        read_closing_notes,
    }))
}

pub async fn latest_part_run(
    case_id: &str,
    part: AiPart,
) -> Result<Option<AiRunState>, sqlx::Error> {
    latest_run(part_table(part), case_id).await
}

fn part_table(part: AiPart) -> &'static str {
    match part {
        AiPart::Summary => "ai_case_summaries",
        AiPart::Plan => "ai_action_plans",
    }
}

pub async fn draft_note_count(case_id: &str) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM case_notes WHERE case_id = $1 AND state = 'draft'")
        .bind(case_id)
        .fetch_one(pool())
        .await
}

async fn latest_run(table: &str, case_id: &str) -> Result<Option<AiRunState>, sqlx::Error> {
    let row = sqlx::query_as::<_, (String, String, DateTime<Utc>, String)>(&format!(
        "SELECT id, status, started_at, error FROM {table}
         WHERE case_id = $1 ORDER BY seq DESC LIMIT 1"
    ))
    .bind(case_id)
    .fetch_optional(pool())
    .await?;
    Ok(row.map(|(id, status, started_at, error)| AiRunState {
        id,
        status: AiRunStatus::from_slug(&status).unwrap_or(AiRunStatus::Failed),
        started_at: local_stamp(started_at),
        error,
    }))
}

pub async fn latest_runs(
    case_id: &str,
) -> Result<(Option<AiRunState>, Option<AiRunState>), sqlx::Error> {
    Ok((
        latest_run("ai_case_summaries", case_id).await?,
        latest_run("ai_action_plans", case_id).await?,
    ))
}

pub async fn has_ready_version(case_id: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ai_case_summaries WHERE case_id = $1 AND status = 'ready')
             OR EXISTS (SELECT 1 FROM ai_action_plans WHERE case_id = $1 AND status = 'ready')",
    )
    .bind(case_id)
    .fetch_one(pool())
    .await
}

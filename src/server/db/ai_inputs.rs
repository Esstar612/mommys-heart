use chrono::{DateTime, Utc};
use sqlx::PgConnection;

use crate::server_fns::case_contacts::CaseContactRole;

pub struct AiProperty {
    pub key: String,
    pub value: String,
    pub section: String,
}

pub struct AiContact {
    pub id: String,
    pub name: String,
    pub organization: String,
    pub role: CaseContactRole,
    pub is_primary: bool,
    pub added_at: DateTime<Utc>,
}

pub struct AiPlanTask {
    pub assignee_name: String,
    pub follow_up_on: String,
    pub outcome: String,
    pub outcome_notes: String,
}

pub struct AiPlanAction {
    pub id: String,
    pub title: String,
    pub added_by_name: String,
    pub added_on: String,
    pub source_label: String,
    pub tasks: Vec<AiPlanTask>,
}

pub async fn begin_snapshot(
    conn: &mut PgConnection,
) -> Result<DateTime<Utc>, sqlx::Error> {
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *conn)
        .await?;
    sqlx::query_scalar("SELECT now()").fetch_one(&mut *conn).await
}

pub async fn case_status(
    conn: &mut PgConnection,
    case_id: &str,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT status FROM cases WHERE id = $1")
        .bind(case_id)
        .fetch_optional(&mut *conn)
        .await
}

pub async fn properties(
    conn: &mut PgConnection,
    case_id: &str,
) -> Result<Vec<AiProperty>, sqlx::Error> {
    sqlx::query_as::<_, (String, String, String)>(
        "SELECT key, value, section FROM case_properties
         WHERE case_id = $1 ORDER BY visibility, ord",
    )
    .bind(case_id)
    .fetch_all(&mut *conn)
    .await
    .map(|rows| {
        rows.into_iter()
            .map(|(key, value, section)| AiProperty {
                key,
                value,
                section,
            })
            .collect()
    })
}

pub async fn contacts(
    conn: &mut PgConnection,
    case_id: &str,
) -> Result<Vec<AiContact>, sqlx::Error> {
    sqlx::query_as::<_, (String, String, Option<String>, String, bool, DateTime<Utc>)>(
        "SELECT cc.id,
                coalesce(nullif(btrim(coalesce(nullif(c.preferred_name, ''), c.first_name)
                    || ' ' || c.last_name), ''), nullif(o.name, ''), '') AS name,
                o.name, cc.role, cc.is_primary, cc.created_at
         FROM case_contacts cc
         JOIN contacts c ON c.id = cc.contact_id
         LEFT JOIN organizations o ON o.id = c.organization_id
         WHERE cc.case_id = $1
         ORDER BY cc.created_at, cc.seq",
    )
    .bind(case_id)
    .fetch_all(&mut *conn)
    .await
    .map(|rows| {
        rows.into_iter()
            .map(|(id, name, organization, role, is_primary, added_at)| AiContact {
                id,
                name,
                organization: organization.unwrap_or_default(),
                role: CaseContactRole::from_slug(&role).unwrap_or_default(),
                is_primary,
                added_at,
            })
            .collect()
    })
}

pub struct AiPersonName {
    pub name: String,
    pub role: CaseContactRole,
}

pub async fn person_names(
    conn: &mut PgConnection,
    case_id: &str,
) -> Result<Vec<AiPersonName>, sqlx::Error> {
    sqlx::query_as::<_, (String, String)>(
        "SELECT n.name, n.role
         FROM (SELECT cc.role, unnest(ARRAY[
                      btrim(c.first_name || ' ' || c.last_name),
                      btrim(c.preferred_name || ' ' || c.last_name),
                      c.preferred_name]) AS name
               FROM case_contacts cc JOIN contacts c ON c.id = cc.contact_id
               WHERE cc.case_id = $1
               UNION ALL
               SELECT 'client', btrim(u.first_name || ' ' || u.last_name)
               FROM users u
               WHERE u.role = 'client'
                 AND (u.id = (SELECT owner_id FROM cases WHERE id = $1)
                      OR u.id IN (SELECT user_id FROM case_assignments WHERE case_id = $1))) n
         WHERE btrim(n.name) <> ''",
    )
    .bind(case_id)
    .fetch_all(&mut *conn)
    .await
    .map(|rows| {
        rows.into_iter()
            .map(|(name, role)| AiPersonName {
                name,
                role: CaseContactRole::from_slug(&role).unwrap_or_default(),
            })
            .collect()
    })
}

pub async fn record_counts(
    conn: &mut PgConnection,
    case_id: &str,
) -> Result<(i64, Option<DateTime<Utc>>), sqlx::Error> {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM case_notes
                 WHERE case_id = $1 AND state IN ('finalized', 'legacy'))
              + (SELECT count(DISTINCT v.memo_id) FROM legal_memo_versions v
                 JOIN legal_memos m ON m.id = v.memo_id
                 WHERE m.case_id = $1 AND v.event = 'approved')
              + (SELECT count(*) FROM closing_notes WHERE case_id = $1 AND state = 'finalized')
              + (SELECT count(*) FROM case_plan_actions WHERE case_id = $1)
              + (SELECT count(*) FROM case_contacts WHERE case_id = $1),
                greatest(
                    (SELECT max(CASE
                                WHEN state = 'finalized' THEN COALESCE(finalized_at_utc, created_at_utc)
                                WHEN created_at ~ '^\\d{4}-\\d{2}-\\d{2}'
                                    THEN to_timestamp(left(created_at, 10), 'YYYY-MM-DD')
                                ELSE created_at_utc
                            END)
                     FROM case_notes WHERE case_id = $1 AND state IN ('finalized', 'legacy')),
                    (SELECT max(signed_at_utc) FROM case_note_addenda WHERE case_id = $1),
                    (SELECT max(created_at) FROM case_contacts WHERE case_id = $1),
                    (SELECT max(created_at) FROM audit_log
                     WHERE entity_type = 'case' AND entity_id = $1 AND field = 'status'),
                    (SELECT max(v.created_at) FROM legal_memo_versions v
                     JOIN legal_memos m ON m.id = v.memo_id
                     WHERE m.case_id = $1 AND v.event = 'approved'),
                    (SELECT max(finalized_at) FROM closing_notes
                     WHERE case_id = $1 AND state = 'finalized'))",
    )
    .bind(case_id)
    .fetch_one(&mut *conn)
    .await
}

pub async fn plan_actions(
    conn: &mut PgConnection,
    case_id: &str,
) -> Result<Vec<AiPlanAction>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        action_id: String,
        title: String,
        added_by_name: String,
        added_on: String,
        source_label: String,
        assignee_name: Option<String>,
        follow_up_on: Option<String>,
        outcome: Option<String>,
        outcome_notes: Option<String>,
    }
    let rows = sqlx::query_as::<_, Row>(
        "SELECT a.id AS action_id, a.title, a.added_by_name,
                to_char(a.added_on, 'YYYY-MM-DD') AS added_on, a.source_label,
                t.assignee_name, to_char(t.follow_up_on, 'YYYY-MM-DD') AS follow_up_on,
                t.outcome, t.outcome_notes
         FROM case_plan_actions a
         LEFT JOIN case_tasks t ON t.action_id = a.id
         WHERE a.case_id = $1
         ORDER BY a.seq, t.seq",
    )
    .bind(case_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut actions: Vec<AiPlanAction> = Vec::new();
    for row in rows {
        if actions.last().is_none_or(|a| a.id != row.action_id) {
            actions.push(AiPlanAction {
                id: row.action_id,
                title: row.title,
                added_by_name: row.added_by_name,
                added_on: row.added_on,
                source_label: row.source_label,
                tasks: Vec::new(),
            });
        }
        if let (Some(assignee_name), Some(action)) = (row.assignee_name, actions.last_mut()) {
            action.tasks.push(AiPlanTask {
                assignee_name,
                follow_up_on: row.follow_up_on.unwrap_or_default(),
                outcome: row.outcome.unwrap_or_default(),
                outcome_notes: row.outcome_notes.unwrap_or_default(),
            });
        }
    }
    Ok(actions)
}

pub async fn latest_task_or_detail_change(
    conn: &mut PgConnection,
    case_id: &str,
) -> Result<Option<DateTime<Utc>>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT greatest(
             (SELECT max(t.created_at) FROM case_tasks t
              JOIN case_plan_actions a ON a.id = t.action_id
              WHERE a.case_id = $1 AND a.source_kind <> 'ai_plan'),
             (SELECT max(created_at) FROM audit_log
              WHERE entity_type = 'case' AND entity_id = $1
                AND (field LIKE 'task: %'
                     OR (field <> ALL($2) AND field NOT LIKE 'AI %'
                         AND field NOT LIKE 'legal memo %'
                         AND field NOT LIKE 'referral: %'))))",
    )
    .bind(case_id)
    .bind(&super::ai_case::CASE_DETAIL_EXCLUDED_FIELDS[..])
    .fetch_one(&mut *conn)
    .await
}

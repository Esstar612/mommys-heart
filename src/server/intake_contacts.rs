use std::collections::BTreeMap;

use crate::helpers::case_questionnaires::{COMPLETED_KEY, COMPLETED_VALUE, GENERAL_QUESTIONNAIRE};
use crate::server::db::case_contacts::{sync_client_from_intake, IntakeContact};
use crate::server::db::pool;

const ACTOR: &str = "Intake catch-up";

pub fn start_client_catch_up() {
    tokio::spawn(async move {
        let cases = match submitted_general_intakes().await {
            Ok(cases) => cases,
            Err(e) => {
                tracing::warn!("could not read submitted intakes for the client catch-up: {e}");
                return;
            }
        };
        for (case_id, answers) in cases {
            let intake = IntakeContact::from_answers(&answers);
            if let Err(e) = sync_client_from_intake(&case_id, &intake, "", ACTOR).await {
                tracing::warn!("could not copy intake contact details for case {case_id}: {e}");
            }
        }
    });
}

async fn submitted_general_intakes() -> Result<Vec<(String, BTreeMap<String, String>)>, sqlx::Error> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT p.case_id, p.key, p.value
         FROM case_properties p
         WHERE p.section = $1 AND p.visibility = 'volunteer_only' AND p.key <> $2
           AND EXISTS (
               SELECT 1 FROM case_properties done
               WHERE done.case_id = p.case_id AND done.section = $1
                 AND done.visibility = 'volunteer_only' AND done.key = $2
                 AND done.value = $3
           )
           AND NOT EXISTS (
               SELECT 1 FROM case_contacts cc
               WHERE cc.case_id = p.case_id AND cc.role = 'client'
           )
           AND NOT EXISTS (
               SELECT 1 FROM audit_log a
               WHERE a.entity_type = 'case' AND a.entity_id = p.case_id
                 AND a.field = 'case contact' AND a.new_value LIKE 'removed % as client'
           )
         ORDER BY p.case_id, p.ord",
    )
    .bind(GENERAL_QUESTIONNAIRE.section)
    .bind(COMPLETED_KEY)
    .bind(COMPLETED_VALUE)
    .fetch_all(pool())
    .await?;
    let mut cases: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    for (case_id, key, value) in rows {
        match cases.last_mut() {
            Some((id, answers)) if *id == case_id => {
                answers.insert(key, value);
            }
            _ => cases.push((case_id, BTreeMap::from([(key, value)]))),
        }
    }
    Ok(cases)
}

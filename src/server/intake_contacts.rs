use std::collections::BTreeMap;

use crate::helpers::case_questionnaires::{COMPLETED_KEY, COMPLETED_VALUE, GENERAL_QUESTIONNAIRE};
use crate::server::db::case_contacts::{
    create_client_in, lock_case_and_mark_caught_up_in, lock_client_in, protect_client_in,
    IntakeContact,
};
use crate::server::db::{audit, pool};

const ACTOR: &str = "Intake catch-up";

enum CatchUp {
    Created { unstorable_fields: Vec<&'static str> },
    NoUsableSurname,
    NotNeeded,
}

pub fn start_client_catch_up() {
    tokio::spawn(async move {
        let case_ids = match eligible_case_ids().await {
            Ok(case_ids) => case_ids,
            Err(e) => {
                tracing::warn!("could not read cases for the intake client catch-up: {e}");
                return;
            }
        };
        for case_id in case_ids {
            match catch_up_case(&case_id).await {
                Ok(CatchUp::Created { unstorable_fields }) if !unstorable_fields.is_empty() => {
                    tracing::warn!(
                        "intake catch-up for case {case_id} left out invalid fields: {}",
                        unstorable_fields.join(", ")
                    );
                }
                Ok(CatchUp::NoUsableSurname) => {
                    tracing::warn!("intake catch-up skipped case {case_id}: no usable last name");
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("intake catch-up failed for case {case_id}: {e}"),
            }
        }
    });
}

async fn eligible_case_ids() -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT c.id FROM cases c
         WHERE c.intake_people_catchup_at IS NULL
           AND EXISTS (
               SELECT 1 FROM case_properties done
               WHERE done.case_id = c.id AND done.section = $1
                 AND done.visibility = 'volunteer_only' AND done.key = $2
                 AND done.value = $3
           )
         ORDER BY c.id",
    )
    .bind(GENERAL_QUESTIONNAIRE.section)
    .bind(COMPLETED_KEY)
    .bind(COMPLETED_VALUE)
    .fetch_all(pool())
    .await
}

async fn catch_up_case(case_id: &str) -> Result<CatchUp, sqlx::Error> {
    let mut tx = pool().begin().await?;
    audit::set_actor_in_transaction(&mut tx, "").await?;
    if lock_case_and_mark_caught_up_in(&mut tx, case_id).await? != Some(false) {
        return Ok(CatchUp::NotNeeded);
    }
    let answers: BTreeMap<String, String> = sqlx::query_as::<_, (String, String)>(
        "SELECT key, value FROM case_properties
         WHERE case_id = $1 AND section = $2 AND visibility = 'volunteer_only'
         ORDER BY ord",
    )
    .bind(case_id)
    .bind(GENERAL_QUESTIONNAIRE.section)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();
    let submitted = answers.get(COMPLETED_KEY).map(String::as_str) == Some(COMPLETED_VALUE);
    let outcome = if !submitted {
        CatchUp::NotNeeded
    } else {
        let intake = IntakeContact::from_answers(&answers);
        match lock_client_in(&mut tx, case_id).await? {
            Some(client) => {
                protect_client_in(&mut tx, &client, &intake, ACTOR).await?;
                CatchUp::NotNeeded
            }
            None if create_client_in(&mut tx, case_id, &intake, ACTOR).await? => {
                CatchUp::Created { unstorable_fields: intake.unstorable_fields }
            }
            None => CatchUp::NoUsableSurname,
        }
    };
    tx.commit().await?;
    Ok(outcome)
}

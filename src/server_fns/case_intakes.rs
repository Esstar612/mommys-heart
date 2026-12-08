use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CaseIntake {
    pub mode: String,
    pub started_by_name: String,
    pub started_on: String,
    pub minutes_taken: i64,
    pub markers: BTreeMap<String, String>,
    pub sent_to_triage_on: Option<String>,
    pub sent_to_triage_by_name: String,
}

#[cfg(feature = "ssr")]
impl From<crate::server::db::case_intakes::IntakeRow> for CaseIntake {
    fn from(row: crate::server::db::case_intakes::IntakeRow) -> Self {
        use chrono::TimeZone;
        let local = |at: chrono::DateTime<chrono::Utc>| {
            chrono::Local.from_utc_datetime(&at.naive_utc())
        };
        let finished = row.sent_to_triage_at.unwrap_or_else(chrono::Utc::now);
        Self {
            mode: row.mode,
            started_by_name: row.started_by_name,
            started_on: local(row.started_at).format("%b %-d").to_string(),
            minutes_taken: (finished - row.started_at).num_minutes().max(0),
            markers: row.markers,
            sent_to_triage_on: row
                .sent_to_triage_at
                .map(|at| local(at).format("%b %-d, %Y").to_string()),
            sent_to_triage_by_name: row.sent_to_triage_by_name,
        }
    }
}

#[cfg(feature = "ssr")]
async fn require_intake_access(
    case_id: &str,
) -> Result<crate::server_fns::users::User, ServerFnError> {
    use crate::helpers::visibility::Visibility;
    use crate::server::permissions::{require_cap, require_user, require_visibility};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    require_cap(&user, case_id, CaseCapability::AddNotes).await?;
    require_visibility(&user, Visibility::VolunteerOnly)?;
    Ok(user)
}

#[server(prefix = "/api")]
pub async fn load_case_intake(case_id: String) -> Result<Option<CaseIntake>, ServerFnError> {
    use crate::server::db::case_intakes;

    require_intake_access(&case_id).await?;
    Ok(case_intakes::get(&case_id)
        .await
        .map_err(ServerFnError::new)?
        .map(CaseIntake::from))
}

#[server(prefix = "/api")]
pub async fn start_phone_intake(case_id: String) -> Result<CaseIntake, ServerFnError> {
    use crate::helpers::case_questionnaires::{is_complete, GENERAL_QUESTIONNAIRE};
    use crate::server::db::{case_intakes, case_properties};

    let user = require_intake_access(&case_id).await?;
    let properties = case_properties::get_case_properties(&case_id, true)
        .await
        .map_err(ServerFnError::new)?;
    if is_complete(&properties, &GENERAL_QUESTIONNAIRE) {
        return Err(ServerFnError::new("The general intake is already complete."));
    }
    let row = case_intakes::start(&case_id, "phone", &user.id, &user.full_name())
        .await
        .map_err(ServerFnError::new)?;
    Ok(row.into())
}

#[server(prefix = "/api")]
pub async fn set_intake_marker(
    case_id: String,
    key: String,
    marker: Option<String>,
) -> Result<(), ServerFnError> {
    use crate::helpers::case_questionnaires::{is_field_key, ANSWER_MARKERS, GENERAL_QUESTIONNAIRE};
    use crate::server::db::case_intakes;

    require_intake_access(&case_id).await?;
    if !is_field_key(&GENERAL_QUESTIONNAIRE, &key) {
        return Err(ServerFnError::new("That question is not part of the general intake."));
    }
    if let Some(marker) = &marker {
        if !ANSWER_MARKERS.contains(&marker.as_str()) {
            return Err(ServerFnError::new("Choose Unknown, Declined or Not yet assessed."));
        }
    }
    let saved = case_intakes::set_marker(&case_id, &key, marker.as_deref())
        .await
        .map_err(ServerFnError::new)?;
    if saved {
        Ok(())
    } else {
        Err(ServerFnError::new(
            "This intake has not been started or was already sent to triage.",
        ))
    }
}

#[server(prefix = "/api")]
pub async fn send_intake_to_triage(
    case_id: String,
    answers: BTreeMap<String, String>,
) -> Result<(), ServerFnError> {
    use crate::helpers::case_questionnaires::GENERAL_QUESTIONNAIRE;
    use crate::helpers::visibility::Visibility;
    use crate::server::db::case_intakes;
    use crate::server::notifications;
    use crate::server_fns::case_properties::submit_questionnaire;
    use crate::server_fns::settings::NotificationKind;

    let user = require_intake_access(&case_id).await?;
    let intake = case_intakes::get(&case_id)
        .await
        .map_err(ServerFnError::new)?
        .ok_or_else(|| ServerFnError::new("Start the intake before sending it."))?;
    if intake.sent_to_triage_at.is_some() {
        return Err(ServerFnError::new("This intake was already sent to triage."));
    }
    submit_questionnaire(
        &user.full_name(),
        &case_id,
        &GENERAL_QUESTIONNAIRE,
        &answers,
        &intake.markers,
    )
    .await?;
    if !case_intakes::mark_sent(&case_id, &user.id, &user.full_name())
        .await
        .map_err(ServerFnError::new)?
    {
        return Err(ServerFnError::new("This intake was already sent to triage."));
    }
    notifications::notify_case(
        case_id.clone(),
        user.id.clone(),
        user.full_name(),
        NotificationKind::CaseData,
        "sent the general intake summary to triage".to_string(),
        notifications::audience_for(Visibility::VolunteerOnly),
    );
    notifications::notify_intake_ready_for_triage(case_id, user.id.clone());
    Ok(())
}

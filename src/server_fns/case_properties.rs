//! Case properties: the named key/value facts recorded on a case ("Attorney",
//! "Court", "Referral source").
//!
//! Its own module, and its own `case_properties` table, rather than a field of
//! the case: properties are a list with their own display order, their own
//! visibility, and their own edit operation, all of which are independent of the
//! case's name, status, and owner.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::helpers::visibility::Visibility;

/// A named key/value property on a case (e.g. attorney names, court, docket).
///
/// An empty `value` is meaningful: it is a property that has been named but not
/// filled in yet, which is how a new case can list the facts it is still waiting
/// on. An empty `key` is not — an unlabelled property has nothing to show — and
/// is dropped on save.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaseProperty {
    pub key: String,
    pub value: String,
    /// Display grouping heading, e.g. "Intake". Free text; empty groups the row
    /// under [`sections::DEFAULT_LABEL`](crate::helpers::sections::DEFAULT_LABEL).
    #[serde(default)]
    pub section: String,
    /// Who may see this property.
    #[serde(default)]
    pub visibility: Visibility,
}

impl CaseProperty {
    /// A shared, unsectioned property — the shape every property had before
    /// visibility and sections existed.
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            section: String::new(),
            visibility: Visibility::Shared,
        }
    }
}

/// Replace the properties a case holds at one visibility (requires the
/// `EditCase` capability).
///
/// Scoped to a single visibility on purpose. The write deletes before it
/// reinserts, and a case holds shared and volunteer-only properties side by
/// side; replacing everything at once would let an edit made from the shared
/// list — which a client can make, and which never even loads the volunteer-only
/// properties — silently wipe the team's intake record.
/// One questionnaire submission, for the dates shown on a completed questionnaire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestionnaireSubmission {
    /// The questionnaire's property section.
    pub section: String,
    /// `YYYY-MM-DD`, for display.
    pub date: String,
    pub actor: String,
}

/// When each questionnaire on a case was submitted, oldest first.
#[server(prefix = "/api")]
pub async fn list_questionnaire_submissions(
    case_id: String,
) -> Result<Vec<QuestionnaireSubmission>, ServerFnError> {
    use crate::server::db::case_properties;
    use crate::server::permissions::{require_cap, require_user, require_visibility};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    require_cap(&user, &case_id, CaseCapability::ViewCase).await?;
    require_visibility(&user, Visibility::VolunteerOnly)?;
    case_properties::questionnaire_submissions(&case_id)
        .await
        .map_err(ServerFnError::new)
}

pub const CASE_INFO_CHANGED_ERROR: &str =
    "Someone changed this case information while you were editing. Copy anything you need, then reload to see the latest version.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CasePropertyListEdit {
    pub visibility: Visibility,
    #[serde(default)]
    pub loaded: Vec<CaseProperty>,
    #[serde(default)]
    pub properties: Vec<CaseProperty>,
}

#[server(prefix = "/api")]
pub async fn set_case_properties(
    case_id: String,
    edits: Vec<CasePropertyListEdit>,
) -> Result<Vec<CaseProperty>, ServerFnError> {
    use crate::server::db::case_properties;
    use crate::server::permissions::{
        has_volunteer_access, require_cap, require_user, require_visibility,
    };
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    require_cap(&user, &case_id, CaseCapability::AddNotes).await?;
    for (i, edit) in edits.iter().enumerate() {
        require_visibility(&user, edit.visibility)?;
        if edits[..i].iter().any(|e| e.visibility == edit.visibility) {
            return Err(ServerFnError::new("Each case information list can be saved once."));
        }
    }
    let visibilities: Vec<Visibility> = edits.iter().map(|edit| edit.visibility).collect();
    let saved = case_properties::replace(
        &case_id,
        edits,
        has_volunteer_access(&user),
        &user.full_name(),
    )
    .await
    .map_err(ServerFnError::new)?
    .ok_or_else(|| ServerFnError::new(CASE_INFO_CHANGED_ERROR))?;
    for visibility in visibilities {
        crate::server::notifications::notify_case(
            case_id.clone(),
            user.id.clone(),
            user.full_name(),
            crate::server_fns::settings::NotificationKind::CaseData,
            "updated the case properties".to_string(),
            crate::server::notifications::audience_for(visibility),
        );
    }
    Ok(saved)
}

/// Save one volunteer-only intake questionnaire without replacing any other
/// case information.
#[server(prefix = "/api")]
pub async fn save_case_questionnaire(
    case_id: String,
    questionnaire_slug: String,
    answers: BTreeMap<String, String>,
) -> Result<(), ServerFnError> {
    use crate::helpers::case_questionnaires::{questionnaire, GENERAL_QUESTIONNAIRE};
    use crate::server::db::case_intakes;
    use crate::server::permissions::{require_cap, require_user, require_visibility};
    use crate::server_fns::capabilities::CaseCapability;

    // `AddNotes`, matching `set_case_properties`: completing an intake form is
    // recording information on a case, not editing the case itself.
    let user = require_user().await?;
    require_cap(&user, &case_id, CaseCapability::AddNotes).await?;
    require_visibility(&user, Visibility::VolunteerOnly)?;

    let questionnaire = questionnaire(&questionnaire_slug)
        .ok_or_else(|| ServerFnError::new("Questionnaire not found."))?;
    let mut tx = crate::server::db::pool().begin().await.map_err(ServerFnError::new)?;
    sqlx::query("SELECT id FROM cases WHERE id = $1 FOR UPDATE")
        .bind(&case_id)
        .execute(&mut *tx)
        .await
        .map_err(ServerFnError::new)?;
    let markers = if questionnaire.slug == GENERAL_QUESTIONNAIRE.slug {
        match case_intakes::get_with(&mut *tx, &case_id).await.map_err(ServerFnError::new)? {
            Some(intake) if intake.sent_to_triage_at.is_none() => {
                return Err(ServerFnError::new(
                    "This intake is in progress. Send it to triage from the guided intake.",
                ));
            }
            Some(intake) => intake.markers,
            None => BTreeMap::new(),
        }
    } else {
        BTreeMap::new()
    };
    let actor = user.full_name();
    let outcome =
        submit_questionnaire_in(&mut tx, &case_id, questionnaire, &answers, &markers, &actor)
            .await?;
    tx.commit().await.map_err(ServerFnError::new)?;
    if let Err(error) = record_submission(&case_id, questionnaire, &actor, outcome).await {
        tracing::error!("questionnaire submission audit failed for {case_id}: {error}");
    }
    if questionnaire.slug == GENERAL_QUESTIONNAIRE.slug {
        sync_intake_client(&case_id, &answers, &user.id, &actor).await;
    }
    crate::server::notifications::notify_case(
        case_id,
        user.id.clone(),
        actor,
        crate::server_fns::settings::NotificationKind::CaseData,
        format!("completed the {}", questionnaire.title.to_lowercase()),
        crate::server::notifications::audience_for(Visibility::VolunteerOnly),
    );
    Ok(())
}

#[cfg(feature = "ssr")]
const SUBMITTED: crate::server::db::case_properties::SectionWrite<'static> =
    crate::server::db::case_properties::SectionWrite::Submit {
        audit_event: crate::server::db::case_properties::QUESTIONNAIRE_SUBMITTED,
        restored_from: None,
    };

#[cfg(feature = "ssr")]
pub(crate) async fn submit_questionnaire_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    case_id: &str,
    questionnaire: &'static crate::helpers::case_questionnaires::CaseQuestionnaire,
    answers: &BTreeMap<String, String>,
    markers: &BTreeMap<String, String>,
    actor: &str,
) -> Result<crate::server::db::case_properties::SectionOutcome, ServerFnError> {
    use crate::helpers::case_questionnaires::{
        answer_properties, first_answer_error, required_followups, GENERAL_QUESTIONNAIRE,
    };
    use crate::server::db::case_properties;

    first_answer_error(questionnaire, answers, markers).map_err(ServerFnError::new)?;

    if questionnaire.slug != GENERAL_QUESTIONNAIRE.slug {
        let properties = case_properties::get_case_properties_with(&mut **tx, case_id, true)
            .await
            .map_err(ServerFnError::new)?;
        let is_required = required_followups(&properties)
            .iter()
            .any(|required| required.questionnaire.slug == questionnaire.slug);
        if !is_required {
            return Err(ServerFnError::new(
                "This follow-up is not required by the current general intake.",
            ));
        }
    }

    case_properties::replace_section_in(
        tx,
        case_id,
        Visibility::VolunteerOnly,
        questionnaire.section,
        answer_properties(questionnaire, answers),
        actor,
        &SUBMITTED,
    )
    .await
    .map_err(ServerFnError::new)
}

#[cfg(feature = "ssr")]
pub(crate) async fn sync_intake_client(
    case_id: &str,
    answers: &BTreeMap<String, String>,
    user_id: &str,
    actor: &str,
) {
    use crate::server::db::case_contacts::{sync_client_from_intake, IntakeContact};

    let intake = IntakeContact::from_answers(answers);
    if let Err(error) = sync_client_from_intake(case_id, &intake, user_id, actor).await {
        tracing::warn!("failed to copy intake contact details for case {case_id}: {error}");
    }
}

#[cfg(feature = "ssr")]
pub(crate) async fn record_submission(
    case_id: &str,
    questionnaire: &crate::helpers::case_questionnaires::CaseQuestionnaire,
    actor: &str,
    outcome: crate::server::db::case_properties::SectionOutcome,
) -> Result<(), ServerFnError> {
    use crate::server::db::case_properties::{record_section_write, SectionOutcome};

    if outcome == SectionOutcome::Written {
        record_section_write(
            case_id,
            Visibility::VolunteerOnly,
            questionnaire.section,
            actor,
            &SUBMITTED,
        )
        .await
        .map_err(ServerFnError::new)?;
    }
    Ok(())
}

/// One saved version of a questionnaire's answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestionnaireVersion {
    pub id: i64,
    /// `(stored key, answer)` pairs in form order.
    pub answers: Vec<(String, String)>,
    pub saved_by: String,
    /// `YYYY-MM-DD HH:MM` in New York time, for display.
    pub saved_at: String,
    pub restored_from: Option<i64>,
}

/// A questionnaire's saved versions on a case, newest first.
#[server(prefix = "/api")]
pub async fn list_questionnaire_versions(
    case_id: String,
    questionnaire_slug: String,
) -> Result<Vec<QuestionnaireVersion>, ServerFnError> {
    use crate::helpers::case_questionnaires::questionnaire;
    use crate::server::db::case_properties;
    use crate::server::permissions::{require_cap, require_user, require_visibility};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    require_cap(&user, &case_id, CaseCapability::ViewCase).await?;
    require_visibility(&user, Visibility::VolunteerOnly)?;
    let questionnaire = questionnaire(&questionnaire_slug)
        .ok_or_else(|| ServerFnError::new("Questionnaire not found."))?;
    let rows = case_properties::questionnaire_versions(&case_id, questionnaire.section)
        .await
        .map_err(ServerFnError::new)?;
    Ok(rows.into_iter().map(version_view).collect())
}

#[cfg(feature = "ssr")]
fn version_view(row: crate::server::db::case_properties::VersionRow) -> QuestionnaireVersion {
    QuestionnaireVersion {
        id: row.id,
        answers: row.answers,
        saved_by: row.saved_by,
        saved_at: row.saved_at,
        restored_from: row.restored_from,
    }
}

/// Put a saved version's answers back as the questionnaire's current answers.
/// The restore is itself kept as a new version, so it can be undone the same way.
#[server(prefix = "/api")]
pub async fn restore_questionnaire_version(
    case_id: String,
    questionnaire_slug: String,
    version_id: i64,
) -> Result<(), ServerFnError> {
    use crate::helpers::case_questionnaires::{
        answer_properties, first_answer_error, questionnaire, required_followups,
        GENERAL_QUESTIONNAIRE,
    };
    use crate::server::db::case_properties;
    use crate::server::permissions::{require_cap, require_user, require_visibility};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    require_cap(&user, &case_id, CaseCapability::AddNotes).await?;
    require_visibility(&user, Visibility::VolunteerOnly)?;
    let questionnaire = questionnaire(&questionnaire_slug)
        .ok_or_else(|| ServerFnError::new("Questionnaire not found."))?;
    let (_, version) = case_properties::questionnaire_version(&case_id, version_id)
        .await
        .map_err(ServerFnError::new)?
        .filter(|(section, _)| section == questionnaire.section)
        .ok_or_else(|| ServerFnError::new("That version was not found."))?;

    if questionnaire.slug != GENERAL_QUESTIONNAIRE.slug {
        let properties = case_properties::get_case_properties(&case_id, true)
            .await
            .map_err(ServerFnError::new)?;
        if !required_followups(&properties)
            .iter()
            .any(|required| required.questionnaire.slug == questionnaire.slug)
        {
            return Err(ServerFnError::new(
                "This follow-up is not required by the current general intake.",
            ));
        }
    }

    let answers = version
        .answers
        .iter()
        .cloned()
        .collect::<BTreeMap<_, _>>();
    first_answer_error(questionnaire, &answers, &BTreeMap::new()).map_err(ServerFnError::new)?;
    let properties = answer_properties(questionnaire, &answers);
    let changed = case_properties::replace_section(
        &case_id,
        Visibility::VolunteerOnly,
        questionnaire.section,
        properties,
        &user.full_name(),
        case_properties::SectionWrite::Submit {
            audit_event: case_properties::QUESTIONNAIRE_SUBMITTED,
            restored_from: Some(version.id),
        },
    )
    .await
    .map_err(ServerFnError::new)?;
    if !changed {
        return Ok(());
    }

    if questionnaire.slug == GENERAL_QUESTIONNAIRE.slug {
        use crate::server::db::case_contacts::{sync_client_from_intake, IntakeContact};
        let intake = IntakeContact::from_answers(&answers);
        if let Err(error) =
            sync_client_from_intake(&case_id, &intake, &user.id, &user.full_name()).await
        {
            tracing::warn!("failed to copy intake contact details for case {case_id}: {error}");
        }
    }
    crate::server::notifications::notify_case(
        case_id,
        user.id.clone(),
        user.full_name(),
        crate::server_fns::settings::NotificationKind::CaseData,
        format!(
            "restored an earlier version of the {}",
            questionnaire.title.to_lowercase()
        ),
        crate::server::notifications::audience_for(Visibility::VolunteerOnly),
    );
    Ok(())
}

#[server(prefix = "/api")]
pub async fn save_questionnaire_draft(
    case_id: String,
    questionnaire_slug: String,
    answers: BTreeMap<String, String>,
) -> Result<(), ServerFnError> {
    use crate::helpers::case_questionnaires::{
        draft_properties, is_complete, questionnaire, required_followups, GENERAL_QUESTIONNAIRE,
    };
    use crate::server::db::case_properties;
    use crate::server::permissions::{require_cap, require_user, require_visibility};
    use crate::server_fns::capabilities::CaseCapability;

    const ALREADY_SUBMITTED: &str =
        "This questionnaire is already submitted. Open it with View, then Edit, to change it.";

    let user = require_user().await?;
    require_cap(&user, &case_id, CaseCapability::AddNotes).await?;
    require_visibility(&user, Visibility::VolunteerOnly)?;

    let questionnaire = questionnaire(&questionnaire_slug)
        .ok_or_else(|| ServerFnError::new("Questionnaire not found."))?;
    let properties = case_properties::get_case_properties(&case_id, true)
        .await
        .map_err(ServerFnError::new)?;
    if is_complete(&properties, questionnaire) {
        return Err(ServerFnError::new(ALREADY_SUBMITTED));
    }
    if questionnaire.slug != GENERAL_QUESTIONNAIRE.slug
        && !required_followups(&properties)
            .iter()
            .any(|required| required.questionnaire.slug == questionnaire.slug)
    {
        return Err(ServerFnError::new(
            "This follow-up is not required by the current general intake.",
        ));
    }

    let saved = case_properties::replace_section(
        &case_id,
        Visibility::VolunteerOnly,
        questionnaire.section,
        draft_properties(questionnaire, &answers),
        &user.full_name(),
        case_properties::SectionWrite::Draft,
    )
    .await
    .map_err(ServerFnError::new)?;
    if !saved {
        return Err(ServerFnError::new(ALREADY_SUBMITTED));
    }
    if questionnaire.slug == GENERAL_QUESTIONNAIRE.slug {
        if let Err(error) = crate::server::db::case_intakes::touch_unsent(&case_id).await {
            tracing::error!("intake saved time update failed for {case_id}: {error}");
        }
    }
    Ok(())
}

#[server(prefix = "/api")]
pub async fn general_intake_prefill(
    case_id: String,
) -> Result<BTreeMap<String, String>, ServerFnError> {
    use crate::server::db::client_agreements;
    use crate::server::permissions::{require_cap, require_user, require_visibility};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    require_cap(&user, &case_id, CaseCapability::AddNotes).await?;
    require_visibility(&user, Visibility::VolunteerOnly)?;

    let Some(signup) =
        client_agreements::intake_prefill_for_case(&case_id)
            .await
            .map_err(ServerFnError::new)?
    else {
        return Ok(BTreeMap::new());
    };
    Ok([
        ("First name", signup.first_name),
        ("Last name", signup.last_name),
        ("Date of birth", signup.date_of_birth),
        ("Phone", signup.phone),
        ("Email", signup.email),
    ]
    .into_iter()
    .filter(|(_, value)| !value.trim().is_empty())
    .map(|(key, value)| (key.to_string(), value))
    .collect())
}

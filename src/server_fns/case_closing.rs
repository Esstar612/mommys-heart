use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use crate::helpers::format::date_long;
use crate::server_fns::case_plan::PlanAssignee;
use crate::server_fns::cases::CaseStatus;
use crate::server_fns::closing_notes::CloseOutcome;
use crate::server_fns::crm::coded_enum;

coded_enum!(HowTold {
    PhoneCall => ("phone_call", "Phone call"),
    Text => ("text", "Text"),
    Email => ("email", "Email"),
    Letter => ("letter", "Letter"),
});

coded_enum!(ReferralStatus {
    ReferralMade => ("referral_made", "Referral made"),
    ClientContactedProvider => ("client_contacted_provider", "Client contacted provider"),
    Connected => ("connected", "Connected"),
    DidNotConnect => ("did_not_connect", "Didn't connect"),
});

impl ReferralStatus {
    pub fn is_final(self) -> bool {
        matches!(
            self,
            ReferralStatus::Connected | ReferralStatus::DidNotConnect
        )
    }
}

pub const PENDING_REVIEW_TITLE: &str = "Decide whether to close this case";
pub const REFERRAL_STATUS_CHANGED_ERROR: &str =
    "Someone else updated this referral. Reload to see it.";
pub const MAX_REFERRAL_NOTE: usize = 2_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaseReferral {
    pub id: String,
    pub kind: CloseOutcome,
    pub organization_id: String,
    pub provider_name: String,
    pub provider_detail: String,
    pub referred_on: String,
    pub how_told: HowTold,
    pub note: String,
    pub client_consented: Option<bool>,
    pub track: bool,
    pub follow_up_on: String,
    pub follow_up_assignee_id: String,
    pub follow_up_assignee_name: String,
    pub tracking_started_on: String,
    pub status: ReferralStatus,
    pub status_note: String,
    #[serde(default)]
    pub follow_up_open: bool,
}

impl CaseReferral {
    pub fn is_tracked(&self) -> bool {
        !self.tracking_started_on.is_empty()
    }

    pub fn consent_label(&self) -> &'static str {
        match self.client_consented {
            Some(true) => "Client consented",
            Some(false) => "Client did not consent",
            None => "Consent not recorded",
        }
    }

    pub fn summary(&self) -> String {
        let mut parts = vec![
            self.kind.label().to_string(),
            format!("referred {}", date_long(&self.referred_on)),
            format!("told by {}", self.how_told.label().to_lowercase()),
            self.consent_label().to_string(),
        ];
        if !self.provider_detail.is_empty() {
            parts.insert(0, self.provider_detail.clone());
        }
        parts.push(if !self.track {
            "Not tracked".to_string()
        } else if self.follow_up_on.is_empty() {
            format!("Tracked by {}", self.follow_up_assignee_name)
        } else {
            format!(
                "Follow-up by {} on {}",
                self.follow_up_assignee_name,
                date_long(&self.follow_up_on)
            )
        });
        if !self.note.trim().is_empty() {
            parts.push(format!("Note: {}", self.note.trim()));
        }
        parts.join(" \u{b7} ")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReferralInput {
    pub organization_id: String,
    pub provider_name: String,
    pub referred_on: String,
    pub how_told: Option<HowTold>,
    pub client_consented: Option<bool>,
    pub note: String,
    pub track: bool,
    pub follow_up_on: String,
    pub follow_up_assignee_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CloseState {
    pub case_id: String,
    pub case_name: String,
    pub client_name: String,
    pub status: CaseStatus,
    pub draft_note_id: String,
    pub draft_author: String,
    pub draft_outcome: Option<CloseOutcome>,
    pub revision: String,
    pub referrals: Vec<CaseReferral>,
    pub assignees: Vec<PlanAssignee>,
    pub can_close: bool,
    pub can_write_note: bool,
    pub can_track: bool,
}

impl CloseState {
    pub fn awaiting_review(&self) -> bool {
        self.status == CaseStatus::PendingReview
    }

    pub fn pending_referral(&self) -> Option<&CaseReferral> {
        self.referrals.iter().find(|r| !r.is_tracked())
    }

    pub fn can_start_closing(&self) -> bool {
        self.can_close && (self.can_write_note || !self.draft_note_id.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackedReferral {
    pub id: String,
    pub case_id: String,
    pub client_name: String,
    pub provider_name: String,
    pub kind: CloseOutcome,
    pub tracking_started_on: String,
    pub status: ReferralStatus,
    pub status_note: String,
    pub follow_up_open: bool,
    pub can_update: bool,
}

#[server(prefix = "/api")]
pub async fn load_close_state(case_id: String) -> Result<CloseState, ServerFnError> {
    use crate::server::db::{case_closing, case_plan};
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    crate::server_fns::crm::require_staff(&user)?;
    require_cap(&user, &case_id, CaseCapability::ViewEvidence).await?;
    let mut state = case_closing::close_state(&case_id)
        .await
        .map_err(closing_error)?
        .ok_or_else(|| ServerFnError::new("Case not found."))?;
    state.assignees = case_plan::assignees(&case_id)
        .await
        .map_err(closing_error)?;
    state.can_close = crate::server_fns::closing_notes::authorize_close(&user, &case_id)
        .await
        .is_ok();
    state.can_write_note =
        crate::server_fns::closing_notes::can_write(&user, &case_id, state.status).await;
    state.can_track = can_track(&user, &case_id).await;
    Ok(state)
}

#[server(prefix = "/api")]
pub async fn save_close_outcome(
    case_id: String,
    outcome: CloseOutcome,
    referral: Option<ReferralInput>,
    revision: String,
) -> Result<String, ServerFnError> {
    use crate::server::db::{case_closing, case_plan};
    use crate::server::permissions::{has_information_management_access, require_user};
    use crate::server_fns::closing_notes::{authorize_close, can_write};

    let user = require_user().await?;
    let status = authorize_close(&user, &case_id).await?;
    if status == CaseStatus::PendingReview && outcome == CloseOutcome::ServicesCompleted {
        return Err(ServerFnError::new(
            "This case is awaiting review, so it can't be closed as Services completed.",
        ));
    }
    let referral = if outcome.is_referral() {
        let input = referral
            .ok_or_else(|| ServerFnError::new("Choose who the client is being referred to."))?;
        let assignees = case_plan::assignees(&case_id)
            .await
            .map_err(closing_error)?;
        Some(clean_referral(input, &assignees)?)
    } else {
        None
    };
    let may_start = can_write(&user, &case_id, status).await;
    case_closing::save_outcome(
        &case_id,
        status,
        &revision,
        outcome,
        referral.as_ref(),
        has_information_management_access(&user),
        may_start,
        &user.id,
        &user.full_name(),
    )
    .await
    .map_err(closing_error)
}

#[server(prefix = "/api")]
pub async fn keep_case_pending(
    case_id: String,
    review_on: String,
    assignee_id: String,
    revision: String,
) -> Result<(), ServerFnError> {
    use crate::server::db::{case_closing, case_plan};
    use crate::server::permissions::require_user;
    use crate::server_fns::case_plan::reject_past;
    use crate::server_fns::crm::clean_date;

    let user = require_user().await?;
    let status = crate::server_fns::closing_notes::authorize_close(&user, &case_id).await?;
    let review_on = clean_date(&review_on, "review date").map_err(ServerFnError::new)?;
    if review_on.is_empty() {
        return Err(ServerFnError::new("Choose a review date."));
    }
    reject_past(&review_on, "The review date")?;
    let assignee = case_plan::assignees(&case_id)
        .await
        .map_err(closing_error)?
        .into_iter()
        .find(|a| a.id == assignee_id)
        .ok_or_else(|| ServerFnError::new("Choose someone on this case to review it."))?;
    case_closing::keep_pending(
        &case_id,
        status,
        &revision,
        &assignee,
        &review_on,
        &user.id,
        &user.full_name(),
    )
    .await
    .map_err(closing_error)
}

#[server(prefix = "/api")]
pub async fn update_referral_status(
    referral_id: String,
    expected_status: ReferralStatus,
    expected_note: String,
    status: ReferralStatus,
    note: String,
    follow_up_on: String,
) -> Result<(), ServerFnError> {
    use crate::server::db::case_closing;
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;
    use crate::server_fns::case_plan::reject_past;
    use crate::server_fns::crm::{clean_date, clean_text};

    let user = require_user().await?;
    crate::server_fns::crm::require_staff(&user)?;
    let not_found = || ServerFnError::new("Referral not found.");
    let case_id = case_closing::referral_case(&referral_id)
        .await
        .map_err(closing_error)?
        .ok_or_else(not_found)?;
    if !can_track(&user, &case_id).await {
        return Err(not_found());
    }
    let note = clean_text(&note, "note", MAX_REFERRAL_NOTE).map_err(ServerFnError::new)?;
    let follow_up_on = clean_date(&follow_up_on, "follow-up date").map_err(ServerFnError::new)?;
    reject_past(&follow_up_on, "The follow-up date")?;
    let may_edit_case = require_cap(&user, &case_id, CaseCapability::EditCase)
        .await
        .is_ok();
    case_closing::set_referral_status(
        &referral_id,
        &case_id,
        (expected_status, expected_note.trim()),
        status,
        &note,
        &follow_up_on,
        may_edit_case,
        &user.id,
        &user.full_name(),
    )
    .await
    .map_err(closing_error)
}

#[server(prefix = "/api")]
pub async fn tracked_referrals() -> Result<Vec<TrackedReferral>, ServerFnError> {
    use crate::server::db::case_closing;
    use crate::server::permissions::require_user;

    let user = require_user().await?;
    crate::server_fns::crm::require_staff(&user)?;
    let mut list = case_closing::tracked(&user).await.map_err(closing_error)?;
    let mut by_case = std::collections::HashMap::new();
    for referral in &mut list {
        if !by_case.contains_key(&referral.case_id) {
            let allowed = can_track(&user, &referral.case_id).await;
            by_case.insert(referral.case_id.clone(), allowed);
        }
        referral.can_update = by_case[&referral.case_id];
    }
    Ok(list)
}

#[cfg(feature = "ssr")]
async fn can_track(user: &crate::server_fns::users::User, case_id: &str) -> bool {
    crate::server_fns::crm::require_staff(user).is_ok()
        && crate::server_fns::closing_notes::holds_add_notes(user, case_id).await
}

#[cfg(feature = "ssr")]
pub struct CleanReferral {
    pub organization_id: Option<String>,
    pub provider_name: String,
    pub referred_on: String,
    pub how_told: HowTold,
    pub client_consented: Option<bool>,
    pub note: String,
    pub track: bool,
    pub follow_up_on: String,
    pub assignee: Option<PlanAssignee>,
}

#[cfg(feature = "ssr")]
fn clean_referral(
    input: ReferralInput,
    assignees: &[PlanAssignee],
) -> Result<CleanReferral, ServerFnError> {
    use crate::server_fns::case_plan::reject_past;
    use crate::server_fns::crm::{clean_date, clean_text, MAX_SHORT_TEXT};

    let provider_name =
        clean_text(&input.provider_name, "provider", MAX_SHORT_TEXT).map_err(ServerFnError::new)?;
    if provider_name.is_empty() {
        return Err(ServerFnError::new(
            "Choose who the client is being referred to.",
        ));
    }
    let referred_on =
        clean_date(&input.referred_on, "referral date").map_err(ServerFnError::new)?;
    if referred_on.is_empty() {
        return Err(ServerFnError::new("Add the date of the referral."));
    }
    let how_told = input
        .how_told
        .ok_or_else(|| ServerFnError::new("Choose how the client was told."))?;
    let note = clean_text(&input.note, "note", MAX_REFERRAL_NOTE).map_err(ServerFnError::new)?;
    let (follow_up_on, assignee) = if input.track {
        let date = clean_date(&input.follow_up_on, "follow-up date").map_err(ServerFnError::new)?;
        if date.is_empty() {
            return Err(ServerFnError::new(
                "Choose when to follow up on the referral.",
            ));
        }
        reject_past(&date, "The follow-up date")?;
        let assignee = assignees
            .iter()
            .find(|a| a.id == input.follow_up_assignee_id)
            .cloned()
            .ok_or_else(|| {
                ServerFnError::new("Choose someone on this case to follow up on the referral.")
            })?;
        (date, Some(assignee))
    } else {
        (String::new(), None)
    };
    let organization_id =
        Some(input.organization_id.trim().to_string()).filter(|id| !id.is_empty());
    Ok(CleanReferral {
        organization_id,
        provider_name,
        referred_on,
        how_told,
        client_consented: input.client_consented,
        note,
        track: input.track,
        follow_up_on,
        assignee,
    })
}

#[cfg(feature = "ssr")]
fn closing_error(error: sqlx::Error) -> ServerFnError {
    match error {
        sqlx::Error::Protocol(message) => ServerFnError::new(message),
        other => {
            tracing::warn!("case closing request failed: {other}");
            ServerFnError::new("Something went wrong while closing the case. Try again.")
        }
    }
}

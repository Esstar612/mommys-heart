//! The next-steps guide the AI action plan may cite.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GuideEntry {
    pub id: String,
    /// The situation the entry applies to, e.g. "The client is married and seeks custody".
    pub situation: String,
    pub next_steps: String,
    pub jurisdiction: String,
    /// What the entry is based on, such as a statute, court rule or court page.
    pub reference: String,
    /// The attorney who approved this wording; empty until approved.
    pub approved_by: String,
    /// YYYY-MM-DD; empty until approved.
    pub approved_on: String,
    /// Who entered the approval in the CRM.
    pub approval_recorded_by: String,
    pub archived: bool,
    pub updated_by_name: String,
    pub updated_at: String,
}

impl GuideEntry {
    /// Whether the AI may use this entry.
    pub fn in_use(&self) -> bool {
        !self.archived && !self.approved_on.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GuideEntryInput {
    /// `None` adds a new entry.
    pub id: Option<String>,
    pub situation: String,
    pub next_steps: String,
    pub jurisdiction: String,
    pub reference: String,
    pub approved_by: String,
    pub approved_on: String,
    pub archived: bool,
}

/// Every entry, active ones first. Any staff member can read it, since action
/// plans cite it and it holds no client details.
#[server(prefix = "/api")]
pub async fn list_ai_guide() -> Result<Vec<GuideEntry>, ServerFnError> {
    use crate::server::db::ai_guide;
    use crate::server::permissions::require_user;

    let user = require_user().await?;
    crate::server_fns::crm::require_staff(&user)?;
    ai_guide::list().await.map_err(|e| {
        tracing::warn!("listing the AI guide failed: {e}");
        ServerFnError::new("The guide couldn't be loaded. Try again.")
    })
}

/// Add or change an entry (site admins). Changing its wording clears the
/// approval unless the same save records who approved the new wording.
#[server(prefix = "/api")]
pub async fn save_ai_guide_entry(input: GuideEntryInput) -> Result<Vec<GuideEntry>, ServerFnError> {
    use crate::server::db::ai_guide;
    use crate::server::permissions::{require_site_admin, require_user};
    use crate::server_fns::crm::{clean_text, MAX_LONG_TEXT, MAX_NAME, MAX_SHORT_TEXT};

    let user = require_user().await?;
    require_site_admin(&user)?;
    let field = |value: &str, label: &str, max: usize| {
        clean_text(value, label, max).map_err(ServerFnError::new)
    };
    let cleaned = GuideEntryInput {
        id: input.id.filter(|id| !id.trim().is_empty()),
        situation: field(&input.situation, "situation", MAX_SHORT_TEXT)?,
        next_steps: field(&input.next_steps, "next steps", MAX_LONG_TEXT)?,
        jurisdiction: field(&input.jurisdiction, "jurisdiction", MAX_NAME)?,
        reference: field(&input.reference, "reference", MAX_SHORT_TEXT)?,
        approved_by: field(&input.approved_by, "approver", MAX_NAME)?,
        approved_on: input.approved_on.trim().to_string(),
        archived: input.archived,
    };
    if cleaned.situation.is_empty() || cleaned.next_steps.is_empty() {
        return Err(ServerFnError::new("Describe the situation and its usual next steps."));
    }
    let approved_on = if cleaned.approved_on.is_empty() {
        None
    } else {
        let date = chrono::NaiveDate::parse_from_str(&cleaned.approved_on, "%Y-%m-%d")
            .map_err(|_| ServerFnError::new("Enter the approval date as YYYY-MM-DD."))?;
        if date > chrono::Local::now().date_naive() {
            return Err(ServerFnError::new("The approval date can't be in the future."));
        }
        Some(date)
    };
    if cleaned.approved_by.is_empty() != approved_on.is_none() {
        return Err(ServerFnError::new(
            "Give both the approving attorney and the date, or neither.",
        ));
    }
    ai_guide::save(&cleaned, approved_on, &user.id, &user.full_name())
        .await
        .map_err(|e| match e {
            sqlx::Error::Protocol(message) => ServerFnError::new(message),
            other => {
                tracing::warn!("saving an AI guide entry failed: {other}");
                ServerFnError::new("The entry couldn't be saved. Try again.")
            }
        })?;
    ai_guide::list().await.map_err(|e| {
        tracing::warn!("listing the AI guide failed: {e}");
        ServerFnError::new("The guide couldn't be loaded. Try again.")
    })
}

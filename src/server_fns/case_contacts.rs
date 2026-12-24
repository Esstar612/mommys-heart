//! Case contacts: who is involved in a case, and in what role.
//!
//! These links are readable through case access or the admin read path. Every
//! mutation remains anchored to the stored case's `EditCase` capability.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use crate::server_fns::crm::coded_enum;

coded_enum!(CaseContactRole {
    Client => ("client", "Client"),
    Family => ("family", "Family"),
    Referrer => ("referrer", "Referrer"),
    HouseholdMember => ("household_member", "Household member"),
    EmergencyContact => ("emergency_contact", "Emergency contact"),
    Attorney => ("attorney", "Attorney"),
    OpposingParty => ("opposing_party", "Opposing party"),
    Caseworker => ("caseworker", "Caseworker"),
    ProviderContact => ("provider_contact", "Provider contact"),
    CourtProfessional => ("court_professional", "Court professional"),
    Other => ("other", "Other"),
});

pub const NOTE_LIMIT: usize = 150;

impl CaseContactRole {
    pub const PICKER: [CaseContactRole; 4] = [
        CaseContactRole::Client,
        CaseContactRole::Family,
        CaseContactRole::Referrer,
        CaseContactRole::Other,
    ];

    pub const SPECIFIC: [CaseContactRole; 7] = [
        CaseContactRole::Attorney,
        CaseContactRole::Caseworker,
        CaseContactRole::CourtProfessional,
        CaseContactRole::ProviderContact,
        CaseContactRole::OpposingParty,
        CaseContactRole::EmergencyContact,
        CaseContactRole::HouseholdMember,
    ];

    pub fn badge_classes(self) -> &'static str {
        match self {
            Self::Client => "bg-emerald-500/15 text-emerald-300 ring-1 ring-emerald-500/30",
            Self::EmergencyContact | Self::Family | Self::HouseholdMember => {
                "bg-rose-500/15 text-rose-300 ring-1 ring-rose-500/30"
            }
            Self::Attorney | Self::CourtProfessional | Self::Referrer => {
                "bg-amber-500/15 text-amber-300 ring-1 ring-amber-500/30"
            }
            Self::OpposingParty => "bg-slate-700/40 text-slate-300 ring-1 ring-slate-600",
            _ => "bg-sky-500/15 text-sky-300 ring-1 ring-sky-500/30",
        }
    }

    pub fn tag_classes(self) -> &'static str {
        match self {
            Self::Client => "bg-[#e3f5ec] text-[#11633f]",
            Self::Family | Self::HouseholdMember | Self::EmergencyContact => {
                "bg-[#fbe4e1] text-[#9b2c22]"
            }
            Self::Referrer | Self::Caseworker | Self::ProviderContact => {
                "bg-[#fef3c7] text-[#7a4a06]"
            }
            Self::OpposingParty => "bg-[#f3ece1] text-[#5b4f43]",
            _ => "bg-[#e3effa] text-[#1a5d99]",
        }
    }
}

impl Default for CaseContactRole {
    fn default() -> Self {
        Self::Other
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CaseContact {
    pub id: String,
    pub case_id: String,
    pub contact_id: String,
    pub contact_name: String,
    pub organization_name: String,
    #[serde(default)]
    pub job_title: String,
    pub email: String,
    pub phone: String,
    pub role: CaseContactRole,
    pub note: String,
    pub is_primary: bool,
    pub contact_archived: bool,
    #[serde(default)]
    pub has_staff_login: bool,
    #[serde(default)]
    pub on_case_team: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClientSignup {
    pub signature_name: String,
    pub signed_at: String,
    pub can_download: bool,
}

/// One case link shown from a person's record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContactCaseLink {
    pub id: String,
    pub case_id: String,
    pub case_name: String,
    pub case_status: crate::server_fns::cases::CaseStatus,
    pub role: CaseContactRole,
    pub note: String,
    pub is_primary: bool,
    pub can_edit: bool,
}

/// One writable case returned by the person-side typeahead.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EditableCaseSummary {
    pub id: String,
    pub name: String,
    pub status: crate::server_fns::cases::CaseStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchedBy {
    Name,
    Email,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccountMatch {
    pub user_id: String,
    pub name: String,
    pub first_name: String,
    pub role: crate::server_fns::users::AccountRole,
    pub matched_by: MatchedBy,
    pub email: String,
    pub on_team: bool,
    pub access: String,
    pub contact_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContactCheck {
    pub account: Option<AccountMatch>,
    pub accounts_checked: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NewCaseContact {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub job_title: String,
    pub role: CaseContactRole,
    pub note: String,
}

#[cfg(feature = "ssr")]
fn clean_new_note(note: &str) -> Result<String, ServerFnError> {
    let note = clean_note(note)?;
    if note.chars().count() > NOTE_LIMIT {
        return Err(ServerFnError::new(format!(
            "Keep the note to {NOTE_LIMIT} characters. Longer updates belong in a case note."
        )));
    }
    Ok(note)
}

#[cfg(feature = "ssr")]
fn clean_note(note: &str) -> Result<String, ServerFnError> {
    crate::server_fns::crm::clean_text(note, "note", crate::server_fns::crm::MAX_SHORT_TEXT)
        .map_err(ServerFnError::new)
}

#[cfg(feature = "ssr")]
fn relationship_error(error: sqlx::Error) -> ServerFnError {
    let message = error.to_string();
    if message.contains("case_contacts_unique") || message.contains("duplicate key") {
        ServerFnError::new("This person already has that role on this case.")
    } else if message.contains("archived contact") {
        ServerFnError::new("Restore this person before linking them to a case.")
    } else {
        ServerFnError::new(error)
    }
}

#[server(prefix = "/api")]
pub async fn list_case_contacts(case_id: String) -> Result<Vec<CaseContact>, ServerFnError> {
    use crate::server::db::case_contacts;
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    crate::server::permissions::require_information_management_access(&user)?;
    crate::server_fns::crm::require_staff(&user)?;
    require_cap(&user, &case_id, CaseCapability::ViewEvidence).await?;
    case_contacts::list(&case_id)
        .await
        .map_err(ServerFnError::new)
}

/// The client's online signup details for `case_id`, behind the same checks as
/// the case's contacts.
#[server(prefix = "/api")]
pub async fn case_client_signup(case_id: String) -> Result<Option<ClientSignup>, ServerFnError> {
    use crate::server::db::client_agreements;
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    crate::server::permissions::require_information_management_access(&user)?;
    crate::server_fns::crm::require_staff(&user)?;
    require_cap(&user, &case_id, CaseCapability::ViewEvidence).await?;
    let record = client_agreements::for_case(&case_id)
        .await
        .map_err(ServerFnError::new)?;
    let can_download = user.role.has_volunteer_privileges()
        && require_cap(&user, &case_id, CaseCapability::ViewEvidence)
            .await
            .is_ok();
    Ok(record.map(|record| ClientSignup {
        signature_name: record.signature_name,
        signed_at: record.signed_at,
        can_download,
    }))
}

/// What the general intake of each case where this person is the client says about reaching them safely.
#[server(prefix = "/api")]
pub async fn contact_safety(
    contact_id: String,
) -> Result<crate::helpers::client_safety::ClientSafety, ServerFnError> {
    use crate::helpers::case_questionnaires::GENERAL_QUESTIONNAIRE;
    use crate::helpers::client_safety::ClientSafety;
    use crate::server::db::pool;
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    crate::server::permissions::require_information_management_access(&user)?;
    crate::server_fns::crm::require_staff(&user)?;
    let mut safety = ClientSafety::default();
    if !user.role.has_volunteer_privileges() {
        return Ok(safety);
    }
    let answers: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT p.case_id, p.key, p.value
         FROM case_contacts cc
         JOIN case_properties p ON p.case_id = cc.case_id
         WHERE cc.contact_id = $1 AND cc.role = 'client'
           AND p.section = $2 AND p.visibility = 'volunteer_only'
           AND p.key IN ('Address is confidential', 'Safe contact methods',
                         'Unsafe contact methods', 'Best time to contact')
         ORDER BY cc.seq DESC, p.ord",
    )
    .bind(&contact_id)
    .bind(GENERAL_QUESTIONNAIRE.section)
    .fetch_all(pool())
    .await
    .map_err(ServerFnError::new)?;
    // Same gate as the case page, which only shows intake answers to viewers of evidence.
    let mut allowed: Vec<(String, bool)> = Vec::new();
    for (case_id, key, value) in answers {
        let can_view = match allowed.iter().find(|(id, _)| *id == case_id) {
            Some((_, ok)) => *ok,
            None => {
                let ok = require_cap(&user, &case_id, CaseCapability::ViewEvidence).await.is_ok();
                allowed.push((case_id, ok));
                ok
            }
        };
        if can_view {
            safety.add_answer(&key, &value);
        }
    }
    Ok(safety)
}

/// List every case-contact row for one person through the admin read path.
#[server(prefix = "/api")]
pub async fn list_contact_cases(contact_id: String) -> Result<Vec<ContactCaseLink>, ServerFnError> {
    use crate::server::db::case_contacts;
    use crate::server::permissions::require_user;

    let user = require_user().await?;
    crate::server::permissions::require_information_management_access(&user)?;
    case_contacts::list_for_contact(&contact_id, &user.id)
        .await
        .map_err(ServerFnError::new)
}

/// Search only cases on which the caller can edit case information.
#[server(prefix = "/api")]
pub async fn search_editable_cases(
    query: String,
) -> Result<Vec<EditableCaseSummary>, ServerFnError> {
    use crate::server::db::cases;
    use crate::server::permissions::require_user;

    let user = require_user().await?;
    crate::server::permissions::require_information_management_access(&user)?;
    cases::search_editable(&query, &user, 10)
        .await
        .map_err(ServerFnError::new)
}

#[server(prefix = "/api")]
pub async fn add_case_contact(
    case_id: String,
    contact_id: String,
    role: CaseContactRole,
    note: String,
    is_primary: bool,
) -> Result<(), ServerFnError> {
    use crate::server::db::case_contacts;
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    crate::server::permissions::require_information_management_access(&user)?;
    crate::server_fns::crm::require_staff(&user)?;
    require_cap(&user, &case_id, CaseCapability::EditCase).await?;
    case_contacts::add(
        &case_id,
        contact_id.trim(),
        role,
        &clean_new_note(&note)?,
        is_primary,
        &user.id,
        &user.full_name(),
    )
    .await
    .map_err(relationship_error)
}

#[server(prefix = "/api")]
pub async fn check_case_contact(case_id: String, query: String) -> Result<ContactCheck, ServerFnError> {
    use crate::helpers::format::access_label;
    use crate::server::db::{case_contacts, cases};
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    crate::server::permissions::require_information_management_access(&user)?;
    crate::server_fns::crm::require_staff(&user)?;
    require_cap(&user, &case_id, CaseCapability::EditCase).await?;
    let directory = user.role.has_operations_admin_permissions();
    let query = query.trim();
    if query.chars().count() < 3 {
        return Ok(ContactCheck { account: None, accounts_checked: directory });
    }
    let Some(found) = case_contacts::account_match(query)
        .await
        .map_err(ServerFnError::new)?
    else {
        return Ok(ContactCheck { account: None, accounts_checked: directory });
    };
    let team = cases::team(&case_id).await.map_err(ServerFnError::new)?;
    let member = team.iter().find(|m| m.user_id == found.user_id);
    let visible = directory || member.is_some();
    if !visible {
        return Ok(ContactCheck { account: None, accounts_checked: false });
    }
    let access = if found.role.has_full_case_access() {
        "Full access".to_string()
    } else {
        member
            .and_then(|m| access_label(&m.capabilities))
            .map(|(label, _)| label.to_string())
            .unwrap_or_default()
    };
    let matched_by = if found.by_email { MatchedBy::Email } else { MatchedBy::Name };
    Ok(ContactCheck {
        account: Some(AccountMatch {
            name: found.name,
            first_name: found.first_name,
            role: found.role,
            matched_by,
            email: if directory || matched_by == MatchedBy::Email { found.email } else { String::new() },
            on_team: member.is_some() || found.role.has_full_case_access(),
            access,
            contact_id: found.contact_id.unwrap_or_default(),
            user_id: found.user_id,
        }),
        accounts_checked: directory,
    })
}

#[server(prefix = "/api", input = leptos::server_fn::codec::Json)]
pub async fn add_new_case_contact(case_id: String, person: NewCaseContact) -> Result<(), ServerFnError> {
    use crate::server::db::case_contacts;
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;
    use crate::server_fns::contacts::{ContactInput, ContactType};

    let user = require_user().await?;
    crate::server::permissions::require_information_management_access(&user)?;
    crate::server_fns::crm::require_staff(&user)?;
    require_cap(&user, &case_id, CaseCapability::EditCase).await?;
    let name = person.name.split_whitespace().collect::<Vec<_>>();
    let Some((last, first)) = name.split_last() else {
        return Err(ServerFnError::new("Enter their name."));
    };
    let input = ContactInput {
        first_name: first.join(" "),
        last_name: (*last).to_string(),
        email: person.email,
        phone: person.phone,
        job_title: person.job_title,
        types: vec![match person.role {
            CaseContactRole::Client => ContactType::Client,
            CaseContactRole::Attorney => ContactType::Attorney,
            CaseContactRole::CourtProfessional => ContactType::CourtProfessional,
            CaseContactRole::EmergencyContact => ContactType::EmergencyContact,
            CaseContactRole::Caseworker | CaseContactRole::ProviderContact => ContactType::ServiceProvider,
            _ => ContactType::Other,
        }],
        ..ContactInput::default()
    }
    .validate()
    .map_err(ServerFnError::new)?;
    case_contacts::add_new(
        &case_id,
        &input,
        person.role,
        &clean_new_note(&person.note)?,
        &user.id,
        &user.full_name(),
    )
    .await
    .map_err(relationship_error)
}

/// Update role, note, and primary state while authorizing against the stored case.
#[server(prefix = "/api")]
pub async fn update_case_contact(
    id: String,
    role: CaseContactRole,
    note: String,
    is_primary: bool,
) -> Result<(), ServerFnError> {
    use crate::server::db::case_contacts;
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    crate::server::permissions::require_information_management_access(&user)?;
    crate::server_fns::crm::require_staff(&user)?;
    let case_id = case_contacts::case_id(&id)
        .await
        .map_err(ServerFnError::new)?
        .ok_or_else(|| ServerFnError::new("That case contact no longer exists."))?;
    require_cap(&user, &case_id, CaseCapability::EditCase).await?;
    case_contacts::update(
        &id,
        &case_id,
        role,
        &clean_note(&note)?,
        is_primary,
        &user.id,
        &user.full_name(),
    )
    .await
    .map_err(relationship_error)
}

#[server(prefix = "/api")]
pub async fn remove_case_contact(id: String) -> Result<(), ServerFnError> {
    use crate::server::db::case_contacts;
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    crate::server::permissions::require_information_management_access(&user)?;
    crate::server_fns::crm::require_staff(&user)?;
    let case_id = case_contacts::case_id(&id)
        .await
        .map_err(ServerFnError::new)?
        .ok_or_else(|| ServerFnError::new("That case contact no longer exists."))?;
    require_cap(&user, &case_id, CaseCapability::EditCase).await?;
    case_contacts::remove(&id, &case_id, &user.id, &user.full_name())
        .await
        .map_err(ServerFnError::new)
}

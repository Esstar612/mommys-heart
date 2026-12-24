use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use crate::helpers::client_details::ClientAgreementDetails;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgreementRequest {
    pub client_first_name: String,
    pub email: String,
    pub email_blocked: Option<String>,
    pub text_unsafe: bool,
    pub last_email: Option<EmailedLink>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EmailedLink {
    pub sent_on: String,
    pub expires_on: String,
    pub opened_on: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LinkStatus {
    Ready { expires_on: String },
    Used,
    Expired,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SignedReceipt {
    pub signed_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgreementLink {
    pub url: String,
    pub expires_on: String,
}

pub const LINK_UNUSABLE: &str = "This link can't be used to sign any more.";

#[cfg(feature = "ssr")]
async fn authorize(case_id: &str) -> Result<crate::server_fns::users::User, ServerFnError> {
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    crate::server::permissions::require_information_management_access(&user)?;
    crate::server_fns::crm::require_staff(&user)?;
    require_cap(&user, case_id, CaseCapability::EditCase).await?;
    Ok(user)
}

#[cfg(feature = "ssr")]
async fn client_safety(
    case_id: &str,
    contact_id: &str,
) -> Result<crate::helpers::client_safety::ClientSafety, sqlx::Error> {
    use crate::helpers::case_questionnaires::GENERAL_QUESTIONNAIRE;
    use crate::helpers::client_safety::ClientSafety;
    use crate::server::db::pool;

    let answers: Vec<(String, String)> = sqlx::query_as(
        "SELECT p.key, p.value
         FROM case_properties p
         WHERE p.section = $3 AND p.key = 'Unsafe contact methods'
           AND (p.case_id = $1 OR p.case_id IN (
               SELECT cc.case_id FROM case_contacts cc
               WHERE cc.contact_id = $2 AND cc.role = 'client'))",
    )
    .bind(case_id)
    .bind(contact_id)
    .bind(GENERAL_QUESTIONNAIRE.section)
    .fetch_all(pool())
    .await?;
    let mut safety = ClientSafety::default();
    for (key, value) in answers {
        safety.add_answer(&key, &value);
    }
    Ok(safety)
}

#[cfg(feature = "ssr")]
async fn email_block(
    case_id: &str,
    client: &crate::server::db::agreement_links::CaseClient,
) -> Result<Option<String>, sqlx::Error> {
    use crate::server::db::contact_mail;

    if client.email.trim().is_empty() {
        return Ok(Some("There is no email on file for the client.".to_string()));
    }
    let blocked = "The client's safety settings say not to email them.".to_string();
    if client.do_not_contact
        || !contact_mail::do_not_contact_addresses(std::slice::from_ref(&client.email))
            .await?
            .is_empty()
    {
        return Ok(Some(blocked));
    }
    let safety = client_safety(case_id, &client.contact_id).await?;
    Ok(safety.email_is_unsafe().then_some(blocked))
}

#[cfg(feature = "ssr")]
fn sign_url(token: &str) -> String {
    let base = crate::server::config::Brand::from_env().app_url;
    format!("{}/sign-agreement?token={token}", base.trim_end_matches('/'))
}

#[cfg(feature = "ssr")]
async fn issue(
    case_id: &str,
    user: &crate::server_fns::users::User,
    emailed_to: Option<&str>,
) -> Result<(String, String), ServerFnError> {
    use crate::helpers::visibility::Visibility;
    use crate::server::db::{agreement_links, audit, pool};

    if !agreement_links::needs_agreement(case_id)
        .await
        .map_err(ServerFnError::new)?
    {
        return Err(ServerFnError::new(
            "This case already has a signed service agreement, or is no longer active.",
        ));
    }
    let client = agreement_links::case_client(case_id)
        .await
        .map_err(ServerFnError::new)?;
    let token = crate::server::auth::generate_token();
    let expires_on = agreement_links::create(
        &token,
        case_id,
        client.as_ref().map(|c| c.contact_id.as_str()),
        &user.id,
        emailed_to,
    )
    .await
    .map_err(ServerFnError::new)?;
    if let Err(error) = audit::record_with_visibility(
        pool(),
        audit::Entity::Case,
        case_id,
        &user.full_name(),
        "service_agreement_link",
        "",
        if emailed_to.is_some() { "link emailed to the client" } else { "link copied" },
        Visibility::VolunteerOnly,
    )
    .await
    {
        tracing::warn!("could not record the service agreement link for {case_id}: {error}");
    }
    Ok((sign_url(&token), expires_on))
}

#[server(prefix = "/api")]
pub async fn load_agreement_request(case_id: String) -> Result<Option<AgreementRequest>, ServerFnError> {
    use crate::server::db::agreement_links;

    authorize(&case_id).await?;
    if !agreement_links::needs_agreement(&case_id)
        .await
        .map_err(ServerFnError::new)?
    {
        return Ok(None);
    }
    let Some(client) = agreement_links::case_client(&case_id)
        .await
        .map_err(ServerFnError::new)?
    else {
        return Ok(Some(AgreementRequest {
            client_first_name: String::new(),
            email: String::new(),
            email_blocked: Some("No client is linked to this case yet.".to_string()),
            text_unsafe: false,
            last_email: None,
        }));
    };
    let email_blocked = email_block(&case_id, &client)
        .await
        .map_err(ServerFnError::new)?;
    let text_unsafe = client_safety(&case_id, &client.contact_id)
        .await
        .map_err(ServerFnError::new)?
        .text_is_unsafe();
    let last_email = agreement_links::last_emailed(&case_id)
        .await
        .map_err(ServerFnError::new)?
        .filter(|link| email_blocked.is_none() && link.emailed_to.eq_ignore_ascii_case(&client.email))
        .map(|link| EmailedLink {
            sent_on: link.sent_on,
            expires_on: link.expires_on,
            opened_on: link.opened_on,
        });
    Ok(Some(AgreementRequest {
        client_first_name: client.first_name.clone(),
        email: if email_blocked.is_some() { String::new() } else { client.email.clone() },
        email_blocked,
        text_unsafe,
        last_email,
    }))
}

#[server(prefix = "/api")]
pub async fn copy_agreement_link(case_id: String) -> Result<AgreementLink, ServerFnError> {
    let user = authorize(&case_id).await?;
    let (url, expires_on) = issue(&case_id, &user, None).await?;
    Ok(AgreementLink { url, expires_on })
}

#[server(prefix = "/api")]
pub async fn email_agreement_link(case_id: String) -> Result<String, ServerFnError> {
    use crate::server::db::agreement_links::{self, LINK_TTL_DAYS};

    let user = authorize(&case_id).await?;
    let client = agreement_links::case_client(&case_id)
        .await
        .map_err(ServerFnError::new)?
        .ok_or_else(|| ServerFnError::new("No client is linked to this case yet."))?;
    if let Some(reason) = email_block(&case_id, &client)
        .await
        .map_err(ServerFnError::new)?
    {
        return Err(ServerFnError::new(reason));
    }
    let (url, _) = issue(&case_id, &user, Some(&client.email)).await?;
    crate::server::email::auth_notifications::send_agreement_link(
        &client.email,
        &client.first_name,
        &url,
        LINK_TTL_DAYS,
    )
    .await
    .map_err(|error| {
        tracing::warn!("could not email the service agreement link for {case_id}: {error}");
        ServerFnError::new("We couldn't send the email. Copy the link instead, or try again.")
    })?;
    Ok(format!("Sent to {}.", client.email))
}

#[server(prefix = "/api")]
pub async fn preview_agreement_link(case_id: String) -> Result<LinkStatus, ServerFnError> {
    use crate::server::db::{agreement_links, client_agreements::ORGANIZATION_TIME_ZONE, pool};

    authorize(&case_id).await?;
    if !agreement_links::needs_agreement(&case_id)
        .await
        .map_err(ServerFnError::new)?
    {
        return Ok(LinkStatus::Used);
    }
    let expires_at = chrono::Utc::now() + chrono::Duration::days(agreement_links::LINK_TTL_DAYS);
    let expires_on: String = sqlx::query_scalar("SELECT to_char($1 AT TIME ZONE $2, 'FMMonth FMDD')")
        .bind(expires_at)
        .bind(ORGANIZATION_TIME_ZONE)
        .fetch_one(pool())
        .await
        .map_err(ServerFnError::new)?;
    Ok(LinkStatus::Ready { expires_on })
}

#[server(prefix = "/api")]
pub async fn open_agreement_link(token: String) -> Result<LinkStatus, ServerFnError> {
    use crate::server::db::agreement_links::{self, LinkState};

    let state = agreement_links::open(token.trim())
        .await
        .map_err(ServerFnError::new)?;
    Ok(match state {
        LinkState::Ready { expires_on } => LinkStatus::Ready { expires_on },
        LinkState::Used => LinkStatus::Used,
        LinkState::Expired => LinkStatus::Expired,
    })
}

#[server(prefix = "/api")]
pub async fn sign_with_agreement_link(
    token: String,
    terms_version: String,
    details: ClientAgreementDetails,
) -> Result<SignedReceipt, ServerFnError> {
    use crate::server::db::{agreement_links, audit, client_agreements, pool};
    use crate::server::notifications::{notify_case, Audience};
    use crate::server_fns::settings::NotificationKind;

    if !crate::helpers::terms::is_current(terms_version.trim()) {
        return Err(ServerFnError::new(
            "Please read and accept the service agreement before signing.",
        ));
    }
    let mut details = details.signed_by_link();
    if let Some(error) = details.link_errors().into_iter().next() {
        return Err(ServerFnError::new(error.message));
    }
    let failed = |error: sqlx::Error| {
        tracing::error!(%error, "signing a service agreement by link failed");
        ServerFnError::new("Something went wrong saving your agreement. Please try again.")
    };

    let mut tx = pool().begin().await.map_err(failed)?;
    let Some(link) = agreement_links::claim_in(&mut tx, token.trim())
        .await
        .map_err(failed)?
    else {
        return Err(ServerFnError::new(LINK_UNUSABLE));
    };
    let contact: Option<(Option<String>, String, String)> = match &link.contact_id {
        Some(contact_id) => sqlx::query_as(
            "SELECT c.user_id, COALESCE(NULLIF(btrim(c.email), ''), u.email, ''), c.phone
             FROM contacts c LEFT JOIN users u ON u.id = c.user_id
             WHERE c.id = $1",
        )
        .bind(contact_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(failed)?,
        None => None,
    };
    let (user_id, email, phone) = contact.unwrap_or_default();
    details.email = email;
    details.phone = phone;
    client_agreements::insert_for_case_in(
        &mut tx,
        &link.case_id,
        user_id.as_deref(),
        link.contact_id.as_deref(),
        terms_version.trim(),
        &details,
    )
    .await
    .map_err(failed)?;
    audit::record_in_transaction(
        &mut tx,
        audit::Entity::Case,
        &link.case_id,
        &details.legal_name,
        "service_agreement",
        "",
        "signed online",
    )
    .await
    .map_err(failed)?;
    let signed_at: String = sqlx::query_scalar(
        "SELECT to_char(now() AT TIME ZONE $1, 'FMMonth FMDD \"at\" FMHH12:MI AM')",
    )
    .bind(client_agreements::ORGANIZATION_TIME_ZONE)
    .fetch_one(&mut *tx)
    .await
    .map_err(failed)?;
    tx.commit().await.map_err(failed)?;

    notify_case(
        link.case_id.clone(),
        String::new(),
        details.legal_name.clone(),
        NotificationKind::CaseData,
        "signed the service agreement online".to_string(),
        Audience::StaffOnly,
    );
    crate::server::case_records::service_agreement::file_in_background(link.case_id);
    Ok(SignedReceipt { signed_at })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FolderFile {
    pub item_id: String,
    pub name: String,
    pub size_bytes: i64,
    pub modified: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgreementFolder {
    pub path: String,
    pub files: Vec<FolderFile>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgreementOnFile {
    pub file_name: String,
    pub folder: String,
    pub uploaded: bool,
    pub recorded_by_name: String,
    pub recorded_on: String,
    pub recorded_short: String,
    pub signed_on: Option<String>,
    pub view_href: String,
    pub can_undo: bool,
}

#[cfg(feature = "ssr")]
const SIGNED_COPY_MIME: &[&str] = &[
    "application/pdf",
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
];

#[cfg(feature = "ssr")]
fn folder_label(segments: &[String]) -> String {
    segments.join(" / ")
}

#[cfg(feature = "ssr")]
async fn case_folder_item(case_id: &str) -> Result<String, ServerFnError> {
    let folder = crate::server::sharepoint::sync::ensure_folder_ref(case_id)
        .await
        .map_err(ServerFnError::new)?;
    if !folder.is_ready() {
        return Err(ServerFnError::new(
            "This case's documents folder is not ready. Try again.",
        ));
    }
    Ok(folder.item_id)
}

#[cfg(feature = "ssr")]
async fn signed_date(raw: &str, confirmed: bool) -> Result<String, ServerFnError> {
    use crate::server::db::{client_agreements::ORGANIZATION_TIME_ZONE, pool};

    if !confirmed {
        return Err(ServerFnError::new(
            "Open the file and confirm it's signed by the client or their parent or guardian.",
        ));
    }
    let date = chrono::NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
        .map_err(|_| ServerFnError::new("Enter the date the client signed it."))?
        .format("%Y-%m-%d")
        .to_string();
    let plausible: bool = sqlx::query_scalar(
        "SELECT $1::date BETWEEN DATE '2000-01-01' AND (now() AT TIME ZONE $2)::date",
    )
    .bind(&date)
    .bind(ORGANIZATION_TIME_ZONE)
    .fetch_one(pool())
    .await
    .map_err(ServerFnError::new)?;
    if !plausible {
        return Err(ServerFnError::new(
            "Check the signed date. It can't be in the future or before 2000.",
        ));
    }
    Ok(date)
}

#[cfg(feature = "ssr")]
async fn record_on_file(
    user: &crate::server_fns::users::User,
    record: crate::server::db::agreements_on_file::NewOnFile<'_>,
) -> Result<(), ServerFnError> {
    use crate::helpers::visibility::Visibility;
    use crate::server::db::{agreements_on_file, audit, pool};

    let failed = |error: sqlx::Error| {
        tracing::error!(%error, "recording a service agreement on file failed");
        ServerFnError::new("Something went wrong saving this. Please try again.")
    };
    let mut tx = pool().begin().await.map_err(failed)?;
    let needed: Option<bool> = sqlx::query_scalar(
        "SELECT c.status IN ('pending_review', 'open', 'monitor')
                AND NOT EXISTS(SELECT 1 FROM client_agreements a WHERE a.case_id = c.id)
         FROM cases c WHERE c.id = $1
         FOR UPDATE OF c",
    )
    .bind(record.case_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(failed)?;
    if needed != Some(true) || !agreements_on_file::insert_in(&mut tx, &record).await.map_err(failed)? {
        return Err(ServerFnError::new(
            "This case already has a signed service agreement, or is no longer active.",
        ));
    }
    let how = if record.method == agreements_on_file::UPLOADED {
        "uploaded"
    } else {
        "chosen from the case folder"
    };
    audit::record_in_transaction_by_with_visibility(
        &mut tx,
        audit::Entity::Case,
        record.case_id,
        &user.id,
        &user.full_name(),
        "service_agreement",
        "",
        &format!(
            "signed copy on file ({how}, signed {}): {}",
            record.signed_on, record.relative_path
        ),
        Visibility::VolunteerOnly,
    )
    .await
    .map_err(failed)?;
    tx.commit().await.map_err(failed)
}

#[server(prefix = "/api")]
pub async fn agreement_folder_files(case_id: String) -> Result<AgreementFolder, ServerFnError> {
    use crate::server::case_records::service_agreement;
    use crate::server::sharepoint;

    authorize(&case_id).await?;
    let case_item = case_folder_item(&case_id).await?;
    let store = sharepoint::store().map_err(ServerFnError::new)?;
    let Some((folder_item, segments)) = service_agreement::find_folder(store, &case_item)
        .await
        .map_err(ServerFnError::new)?
    else {
        return Ok(AgreementFolder {
            path: "Intake / Service agreement and application".to_string(),
            files: Vec::new(),
        });
    };
    let files = store
        .list_children(&folder_item)
        .await
        .map_err(ServerFnError::new)?
        .into_iter()
        .filter(|entry| !entry.is_folder)
        .map(|entry| FolderFile {
            item_id: entry.item_id,
            name: entry.name,
            size_bytes: entry.size_bytes,
            modified: entry.modified,
        })
        .collect();
    Ok(AgreementFolder {
        path: folder_label(&segments),
        files,
    })
}

#[server(prefix = "/api")]
pub async fn choose_signed_agreement(
    case_id: String,
    item_id: String,
    signed_on: String,
    confirmed: bool,
) -> Result<(), ServerFnError> {
    use crate::server::case_records::service_agreement;
    use crate::server::db::agreements_on_file::{NewOnFile, EXISTING_FILE};
    use crate::server::sharepoint;

    let user = authorize(&case_id).await?;
    let signed_on = signed_date(&signed_on, confirmed).await?;
    let case_item = case_folder_item(&case_id).await?;
    let store = sharepoint::store().map_err(ServerFnError::new)?;
    let missing = || ServerFnError::new("That file is no longer in the case folder. Refresh and try again.");
    let (folder_item, segments) = service_agreement::find_folder(store, &case_item)
        .await
        .map_err(ServerFnError::new)?
        .ok_or_else(missing)?;
    let file = store
        .list_children(&folder_item)
        .await
        .map_err(ServerFnError::new)?
        .into_iter()
        .find(|entry| !entry.is_folder && entry.item_id == item_id)
        .ok_or_else(missing)?;
    let relative_path = format!("{}/{}", segments.join("/"), file.name);
    record_on_file(
        &user,
        NewOnFile {
            case_id: &case_id,
            method: EXISTING_FILE,
            item_id: &file.item_id,
            relative_path: &relative_path,
            file_name: &file.name,
            recorded_by: &user.id,
            recorded_by_name: &user.full_name(),
            signed_on: &signed_on,
        },
    )
    .await
}

#[server(prefix = "/api", input = leptos::server_fn::codec::MultipartFormData)]
pub async fn upload_signed_agreement(
    data: leptos::server_fn::codec::MultipartData,
) -> Result<String, ServerFnError> {
    use crate::server::case_records::service_agreement;
    use crate::server::db::agreement_links;
    use crate::server::db::agreements_on_file::{NewOnFile, UPLOADED};
    use crate::server::sharepoint;
    use crate::server_fns::documents::{
        fitted_name, notify_documents_changed, sanitize_filename, validate_upload, MAX_NAME_ATTEMPTS,
        MAX_SIZE_BYTES,
    };

    let mut multipart = data
        .into_inner()
        .ok_or_else(|| ServerFnError::new("Malformed upload."))?;
    let mut case_id = String::new();
    let mut signed_on = String::new();
    let mut confirmed = false;
    let mut file: Option<(String, Vec<u8>)> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| ServerFnError::new(format!("Malformed upload: {e}")))?
    {
        match field.name() {
            Some("file") => {
                let name = field.file_name().unwrap_or("upload").to_string();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|e| ServerFnError::new(format!("Could not read file: {e}")))?;
                file = Some((name, bytes.to_vec()));
            }
            Some("case_id") => case_id = field.text().await.unwrap_or_default(),
            Some("signed_on") => signed_on = field.text().await.unwrap_or_default(),
            Some("confirmed") => confirmed = field.text().await.is_ok_and(|v| v == "true"),
            _ => {
                let _ = field.bytes().await;
            }
        }
    }

    let case_id = case_id.trim().to_string();
    let user = authorize(&case_id).await?;
    let signed_on = signed_date(&signed_on, confirmed).await?;
    let (raw_name, bytes) = file.ok_or_else(|| ServerFnError::new("Choose a file to upload."))?;
    let content_type = validate_upload(&bytes, MAX_SIZE_BYTES, SIGNED_COPY_MIME, "a PDF or an image")
        .map_err(ServerFnError::new)?;
    let case_item = case_folder_item(&case_id).await?;
    let store = sharepoint::store().map_err(ServerFnError::new)?;
    let case_lock = sharepoint::sync::lock_for(&case_id).await;
    let _guard = case_lock.lock().await;
    if !agreement_links::needs_agreement(&case_id)
        .await
        .map_err(ServerFnError::new)?
    {
        return Err(ServerFnError::new(
            "This case already has a signed service agreement, or is no longer active.",
        ));
    }
    let (parent, segments) = service_agreement::ensure_folder(store, &case_item)
        .await
        .map_err(ServerFnError::new)?;
    let original = sanitize_filename(&raw_name);
    let mut stored = None;
    for copy in (1..=MAX_NAME_ATTEMPTS).map(|n| (n > 1).then_some(n)) {
        let candidate = fitted_name(&original, copy);
        sharepoint::clean_name(&candidate).map_err(ServerFnError::new)?;
        let outcome = store
            .create_file(&parent, &candidate, bytes.clone(), content_type)
            .await
            .map_err(|e| ServerFnError::new(format!("Could not save the file: {e}")))?;
        if outcome == sharepoint::NewFile::Created {
            stored = Some(candidate);
            break;
        }
    }
    let file_name = stored.ok_or_else(|| {
        ServerFnError::new("Too many files already have this name. Rename it and try again.")
    })?;
    let item_id = store
        .list_children(&parent)
        .await
        .map_err(ServerFnError::new)?
        .into_iter()
        .find(|entry| !entry.is_folder && entry.name == file_name)
        .map(|entry| entry.item_id)
        .unwrap_or_default();
    let relative_path = format!("{}/{file_name}", segments.join("/"));
    record_on_file(
        &user,
        NewOnFile {
            case_id: &case_id,
            method: UPLOADED,
            item_id: &item_id,
            relative_path: &relative_path,
            file_name: &file_name,
            recorded_by: &user.id,
            recorded_by_name: &user.full_name(),
            signed_on: &signed_on,
        },
    )
    .await?;
    notify_documents_changed(
        &case_id,
        &user,
        format!("uploaded \"{file_name}\" to {}", folder_label(&segments)),
    );
    Ok(file_name)
}

#[cfg(feature = "ssr")]
fn may_undo(user: &crate::server_fns::users::User, recorded_by: Option<&str>) -> bool {
    user.role.has_operations_admin_permissions() || recorded_by == Some(user.id.as_str())
}

#[server(prefix = "/api")]
pub async fn load_agreement_on_file(case_id: String) -> Result<Option<AgreementOnFile>, ServerFnError> {
    use crate::helpers::format::encode_query;
    use crate::server::db::agreements_on_file::{self, UPLOADED};
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    crate::server::permissions::require_information_management_access(&user)?;
    crate::server_fns::crm::require_staff(&user)?;
    require_cap(&user, &case_id, CaseCapability::ViewEvidence).await?;
    let Some(on_file) = agreements_on_file::for_case(&case_id)
        .await
        .map_err(ServerFnError::new)?
    else {
        return Ok(None);
    };
    let can_undo = may_undo(&user, on_file.recorded_by.as_deref())
        && require_cap(&user, &case_id, CaseCapability::EditCase).await.is_ok();
    let view_href = format!(
        "/api/cases/{}/documents/download?path={}",
        encode_query(&case_id),
        encode_query(&on_file.relative_path)
    );
    Ok(Some(AgreementOnFile {
        file_name: on_file.file_name,
        folder: on_file
            .relative_path
            .rsplit_once('/')
            .map(|(folder, _)| folder.replace('/', " / "))
            .unwrap_or_default(),
        uploaded: on_file.method == UPLOADED,
        recorded_by_name: on_file.recorded_by_name,
        recorded_on: on_file.recorded_on,
        recorded_short: on_file.recorded_short,
        signed_on: on_file.signed_on,
        view_href,
        can_undo,
    }))
}

#[server(prefix = "/api")]
pub async fn undo_agreement_on_file(case_id: String) -> Result<(), ServerFnError> {
    use crate::helpers::visibility::Visibility;
    use crate::server::db::{agreements_on_file, audit, pool};

    let user = authorize(&case_id).await?;
    let failed = |error: sqlx::Error| {
        tracing::error!(%error, "undoing a service agreement on file failed");
        ServerFnError::new("Something went wrong. Please try again.")
    };
    let on_file = agreements_on_file::for_case(&case_id)
        .await
        .map_err(failed)?
        .ok_or_else(|| ServerFnError::new("There is no signed copy on file to undo."))?;
    if !may_undo(&user, on_file.recorded_by.as_deref()) {
        return Err(ServerFnError::new(format!(
            "Only an admin or {} can undo this.",
            on_file.recorded_by_name
        )));
    }
    let mut tx = pool().begin().await.map_err(failed)?;
    let removed = agreements_on_file::delete_in(&mut tx, &case_id)
        .await
        .map_err(failed)?
        .ok_or_else(|| ServerFnError::new("There is no signed copy on file to undo."))?;
    audit::record_in_transaction_by_with_visibility(
        &mut tx,
        audit::Entity::Case,
        &case_id,
        &user.id,
        &user.full_name(),
        "service_agreement",
        &format!("signed copy on file: {}", removed.relative_path),
        "no longer on file (undone)",
        Visibility::VolunteerOnly,
    )
    .await
    .map_err(failed)?;
    tx.commit().await.map_err(failed)
}

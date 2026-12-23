use leptos::prelude::*;
use leptos::server_fn::codec::{MultipartData, MultipartFormData};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClientUpload {
    pub category: String,
    pub file_name: String,
    pub size_bytes: i64,
    pub uploaded_on: String,
}

#[server(prefix = "/api")]
pub async fn list_client_uploads(case_id: String) -> Result<Vec<ClientUpload>, ServerFnError> {
    use crate::server::permissions::{require_cap, require_user};
    use crate::server_fns::capabilities::CaseCapability;

    let user = require_user().await?;
    require_cap(&user, &case_id, CaseCapability::UploadEvidence).await?;
    crate::server::db::client_uploads::list(&case_id, &user.id)
        .await
        .map_err(|e| ServerFnError::new(format!("database error: {e}")))
}

#[server(prefix = "/api", input = MultipartFormData)]
pub async fn upload_client_document(data: MultipartData) -> Result<String, ServerFnError> {
    use crate::helpers::new_case_folders::upload_category;
    use crate::server::db::client_uploads;
    use crate::server::permissions::{require_cap, require_user};
    use crate::server::sharepoint;
    use crate::server_fns::capabilities::CaseCapability;
    use crate::server_fns::documents::{
        audit_document, notify_documents_changed, sanitize_filename, validate_bytes,
    };

    let mut multipart = data
        .into_inner()
        .ok_or_else(|| ServerFnError::new("Malformed upload."))?;
    let mut case_id = String::new();
    let mut category = String::new();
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
            Some("category") => category = field.text().await.unwrap_or_default(),
            _ => {
                let _ = field.bytes().await;
            }
        }
    }

    let case_id = case_id.trim().to_string();
    let user = require_user().await?;
    require_cap(&user, &case_id, CaseCapability::UploadEvidence).await?;
    let category = upload_category(category.trim())
        .ok_or_else(|| ServerFnError::new("Choose what kind of document this is."))?;
    let (raw_name, bytes) = file.ok_or_else(|| ServerFnError::new("Choose a file to upload."))?;
    let content_type = validate_bytes(&bytes).map_err(ServerFnError::new)?;
    let size_bytes = bytes.len() as i64;

    sharepoint::sync::ensure_folder_ref(&case_id)
        .await
        .map_err(ServerFnError::new)?;
    let store = sharepoint::store().map_err(ServerFnError::new)?;
    let case_lock = sharepoint::sync::lock_for(&case_id).await;
    let _guard = case_lock.lock().await;
    let folder = crate::server::db::case_documents::folder_ref(&case_id)
        .await
        .map_err(db_error)?;
    if !folder.is_ready() {
        return Err(ServerFnError::new(
            "This case's documents folder is not ready. Try again.",
        ));
    }
    let original = sanitize_filename(&raw_name);
    let sha256 = {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(&bytes))
    };
    let submission = client_uploads::claim(
        &case_id,
        &user.id,
        category.name,
        &sha256,
        &original,
        size_bytes,
    )
    .await
    .map_err(db_error)?;

    let mut parent = folder.item_id;
    for segment in category.parent.iter().chain([&category.name]) {
        parent = store
            .ensure_folder(&parent, segment)
            .await
            .map_err(ServerFnError::new)?
            .item_id;
    }
    let children = store
        .list_children(&parent)
        .await
        .map_err(ServerFnError::new)?;
    let already_stored = !submission.file_name.is_empty()
        && children.iter().any(|entry| {
            !entry.is_folder
                && entry.size_bytes == size_bytes
                && entry.name.eq_ignore_ascii_case(&submission.file_name)
        });
    if already_stored && submission.completed {
        return Ok(submission.file_name);
    }

    let file_name = if already_stored {
        submission.file_name
    } else {
        let taken: Vec<String> = children
            .into_iter()
            .map(|entry| entry.name.to_lowercase())
            .collect();
        let mut file_name = None;
        for copy in (1..=MAX_NAME_ATTEMPTS).map(|n| (n > 1).then_some(n)) {
            let candidate = fitted_name(&original, copy);
            sharepoint::clean_name(&candidate).map_err(ServerFnError::new)?;
            if taken.contains(&candidate.to_lowercase()) {
                continue;
            }
            client_uploads::reserve_name(&submission.id, &candidate)
                .await
                .map_err(db_error)?;
            let outcome = store
                .create_file(&parent, &candidate, bytes.clone(), content_type)
                .await
                .map_err(|e| ServerFnError::new(format!("Could not save the file: {e}")))?;
            if outcome == sharepoint::NewFile::Created {
                file_name = Some(candidate);
                break;
            }
        }
        file_name.ok_or_else(|| {
            ServerFnError::new("Too many files already have this name. Rename it and try again.")
        })?
    };

    client_uploads::complete(&submission.id)
        .await
        .map_err(db_error)?;
    audit_document(&case_id, &user, "document", "", &file_name).await;
    notify_documents_changed(
        &case_id,
        &user,
        format!(
            "uploaded \"{file_name}\" to {}",
            category.path().replace('/', " / ")
        ),
    );
    Ok(file_name)
}

#[cfg(feature = "ssr")]
fn db_error(e: sqlx::Error) -> ServerFnError {
    ServerFnError::new(format!("database error: {e}"))
}

#[cfg(feature = "ssr")]
const MAX_NAME_ATTEMPTS: u32 = 100;

#[cfg(feature = "ssr")]
fn fitted_name(name: &str, copy: Option<u32>) -> String {
    use crate::server::sharepoint::MAX_NAME_LEN;

    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let suffix = copy.map(|n| format!(" ({n})")).unwrap_or_default();
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 && name[dot..].chars().count() + suffix.len() < MAX_NAME_LEN => {
            (&name[..dot], &name[dot..])
        }
        _ => (name.as_str(), ""),
    };
    let room = MAX_NAME_LEN - suffix.len() - ext.chars().count();
    let stem: String = stem.chars().take(room).collect();
    let stem = stem.trim_end();
    let stem = if stem.is_empty() { "upload" } else { stem };
    format!("{stem}{suffix}{ext}")
}

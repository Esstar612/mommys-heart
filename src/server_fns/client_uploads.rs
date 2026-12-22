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

    let folder = sharepoint::sync::ensure_folder_ref(&case_id)
        .await
        .map_err(ServerFnError::new)?;
    let store = sharepoint::store().map_err(ServerFnError::new)?;
    let mut parent = folder.item_id;
    for segment in category.parent.iter().chain([&category.name]) {
        parent = store
            .ensure_folder(&parent, segment)
            .await
            .map_err(ServerFnError::new)?
            .item_id;
    }
    let case_lock = sharepoint::sync::lock_for(&case_id).await;
    let _guard = case_lock.lock().await;
    let taken: Vec<String> = store
        .list_children(&parent)
        .await
        .map_err(ServerFnError::new)?
        .into_iter()
        .map(|entry| entry.name.to_lowercase())
        .collect();
    let file_name = unused_name(&sanitize_filename(&raw_name), &taken);
    store
        .upload(&parent, &file_name, bytes, content_type)
        .await
        .map_err(|e| ServerFnError::new(format!("Could not save the file: {e}")))?;

    crate::server::db::client_uploads::record(
        &case_id,
        &user.id,
        category.name,
        &file_name,
        size_bytes,
    )
    .await
    .map_err(|e| ServerFnError::new(format!("database error: {e}")))?;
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
fn unused_name(name: &str, taken: &[String]) -> String {
    if !taken.contains(&name.to_lowercase()) {
        return name.to_string();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    };
    (2..)
        .map(|n| format!("{stem} ({n}){ext}"))
        .find(|candidate| !taken.contains(&candidate.to_lowercase()))
        .unwrap_or_else(|| name.to_string())
}

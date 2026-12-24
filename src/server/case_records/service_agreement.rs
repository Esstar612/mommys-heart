use crate::server::db::{case_documents, case_record_files, client_agreements};
use crate::server::sharepoint::{self, NewFile};
use crate::server_fns::documents::fitted_name;

use super::FileError;

pub const KIND: &str = "service_agreement";
pub const FILED_VERSION: i32 = 1;
const FOLDER: [&str; 2] = ["Intake", "Service agreement and application"];
const PDF_MIME: &str = "application/pdf";

pub fn file_in_background(case_id: String) {
    tokio::spawn(async move {
        if let Err(e) = file_for_case(&case_id).await {
            tracing::warn!("could not file the service agreement for case {case_id}: {e}");
        }
    });
}

pub async fn file_for_case(case_id: &str) -> Result<(), FileError> {
    let unfiled = client_agreements::unfiled(KIND, Some(case_id), 0, 1)
        .await
        .map_err(db_error)?;
    if unfiled.is_empty() {
        return Ok(());
    }
    file(case_id).await
}

pub async fn file_pending() {
    let mut after = 0;
    loop {
        let pending =
            match client_agreements::unfiled(KIND, None, after, super::BACKFILL_LIMIT)
                .await
            {
                Ok(pending) => pending,
                Err(e) => {
                    tracing::warn!("could not look for service agreements to file: {e}");
                    return;
                }
            };
        let Some(&(last, _)) = pending.last() else {
            return;
        };
        for (_, case_id) in pending {
            match file(&case_id).await {
                Ok(()) => {}
                Err(FileError::Store(e)) => {
                    tracing::warn!("could not file service agreements; retrying later: {e}");
                    return;
                }
                Err(FileError::Record(e)) => {
                    tracing::warn!("skipped filing the service agreement for case {case_id}: {e}");
                }
            }
        }
        after = last;
    }
}

async fn file(case_id: &str) -> Result<(), FileError> {
    let record = client_agreements::for_case(case_id)
        .await
        .map_err(db_error)?
        .ok_or_else(|| FileError::Record("no signed service agreement".to_string()))?;
    let case_folder = case_documents::folder_ref(case_id)
        .await
        .map_err(db_error)?;
    if !case_folder.is_ready() {
        return Ok(());
    }

    let store = sharepoint::store().map_err(FileError::Store)?;
    let (parent, folder) = ensure_folder(store, &case_folder.item_id)
        .await
        .map_err(FileError::Store)?;

    let file_name = file_name(&record.legal_name);
    let bytes = crate::server::client_agreement_pdf::render(&record);
    let outcome = store
        .create_file(&parent, &file_name, bytes, PDF_MIME)
        .await
        .map_err(FileError::Store)?;

    let relative_path = format!("{}/{file_name}", folder.join("/"));
    case_record_files::record(
        KIND,
        &record.id.to_string(),
        FILED_VERSION,
        case_id,
        &relative_path,
        &file_name,
    )
    .await
    .map_err(db_error)?;
    match outcome {
        NewFile::Created => {
            tracing::info!("filed the service agreement for case {case_id} as '{relative_path}'")
        }
        NewFile::NameTaken => tracing::info!(
            "the service agreement for case {case_id} was already at '{relative_path}'"
        ),
    }
    Ok(())
}

pub async fn ensure_folder(
    store: &dyn sharepoint::DocumentStore,
    case_item_id: &str,
) -> Result<(String, Vec<String>), String> {
    let folder = agreement_folder().await?;
    let mut parent = case_item_id.to_string();
    for segment in &folder {
        parent = store.ensure_folder(&parent, segment).await?.item_id;
    }
    Ok((parent, folder))
}

pub async fn find_folder(
    store: &dyn sharepoint::DocumentStore,
    case_item_id: &str,
) -> Result<Option<(String, Vec<String>)>, String> {
    let folder = agreement_folder().await?;
    Ok(store
        .resolve_path(case_item_id, &folder.join("/"))
        .await?
        .map(|item_id| (item_id, folder)))
}

async fn agreement_folder() -> Result<Vec<String>, String> {
    let standing = sharepoint::sync::standing_folders().await?;
    Ok(standing
        .into_iter()
        .find(|path| {
            path.len() == FOLDER.len()
                && path
                    .iter()
                    .zip(FOLDER)
                    .all(|(a, b)| a.eq_ignore_ascii_case(b))
        })
        .unwrap_or_else(|| FOLDER.map(str::to_string).to_vec()))
}

fn file_name(legal_name: &str) -> String {
    let cleaned: String = legal_name
        .chars()
        .map(|c| {
            if "/\\*:<>?\"|#%".contains(c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = cleaned.trim_matches('.');
    let name = if cleaned.is_empty() { "Client" } else { cleaned };
    fitted_name(&format!("Service Agreement \u{2013} {name}.pdf"), None)
}

fn db_error(e: sqlx::Error) -> FileError {
    FileError::Record(format!("database error: {e}"))
}

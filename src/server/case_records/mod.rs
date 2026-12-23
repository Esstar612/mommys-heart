pub mod closing_note;
pub mod legal_memo;
pub mod service_agreement;

use crate::server::docx::{Block, DOCX_MIME};
use crate::server::sharepoint;

pub const BACKFILL_LIMIT: i64 = 50;

pub enum FileError {
    Store(String),
    Record(String),
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileError::Store(e) | FileError::Record(e) => f.write_str(e),
        }
    }
}

pub async fn file_case_document(
    case_id: &str,
    folder: &[&str],
    file_name: &str,
    bytes: Vec<u8>,
) -> Result<(), String> {
    let case_folder = sharepoint::sync::ensure_folder_ref(case_id).await?;
    let store = sharepoint::store()?;
    let mut parent = case_folder.item_id;
    for segment in folder {
        parent = store.ensure_folder(&parent, segment).await?.item_id;
    }
    store.upload(&parent, file_name, bytes, DOCX_MIME).await?;
    Ok(())
}

fn heading(out: &mut Vec<Block>, text: &str) {
    out.push(Block::Spacer);
    out.push(Block::Heading(text.to_string()));
}

pub fn start_filing_backfill() {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        if let Err(e) = backfill().await {
            tracing::warn!("case record filing backfill stopped: {e}");
        }
    });
}

async fn backfill() -> Result<(), String> {
    legal_memo::backfill().await?;
    closing_note::backfill().await
}

use crate::helpers::format::date_long;
use crate::server::db::{case_closing, case_record_files, closing_notes};
use crate::server::docx::{placeholder, Block};
use crate::server_fns::closing_notes::{ClosingNote, NoteState, CLOSING_FOLDER};

use super::{file_case_document, heading, FileError};

pub const KIND: &str = "closing_note";
pub const FILED_VERSION: i32 = 1;

pub fn file_note_in_background(note_id: String) {
    tokio::spawn(async move {
        if let Err(e) = file_note(&note_id).await {
            tracing::warn!("could not file closing note {note_id}: {e}");
        }
    });
}

pub async fn file_note(note_id: &str) -> Result<(), FileError> {
    let db = |e: sqlx::Error| FileError::Record(format!("database error: {e}"));
    let note = closing_notes::get(note_id)
        .await
        .map_err(db)?
        .ok_or_else(|| FileError::Record("closing note not found".to_string()))?;
    if note.state != NoteState::Finalized {
        return Err(FileError::Record(
            "only a finalized closing note is filed".to_string(),
        ));
    }
    let client = case_closing::client_name(&note.case_id)
        .await
        .map_err(db)?
        .unwrap_or_default();
    let bytes =
        crate::server::docx::render(&note_blocks(&note, &client)).map_err(FileError::Record)?;
    let file_name = format!("Closing note {note_id}.docx");
    file_case_document(&note.case_id, &CLOSING_FOLDER, &file_name, bytes)
        .await
        .map_err(FileError::Store)?;
    let relative_path = format!("{}/{file_name}", CLOSING_FOLDER.join("/"));
    case_record_files::record(
        KIND,
        note_id,
        FILED_VERSION,
        &note.case_id,
        &relative_path,
        &file_name,
    )
    .await
    .map_err(db)?;
    tracing::info!("filed closing note {note_id} as '{relative_path}'");
    Ok(())
}

pub(super) async fn backfill() -> Result<(), String> {
    let mut after = 0;
    loop {
        let pending = closing_notes::needing_filing(KIND, after, super::BACKFILL_LIMIT)
            .await
            .map_err(|e| format!("database error: {e}"))?;
        let Some(&(last, _)) = pending.last() else {
            return Ok(());
        };
        for (_, note_id) in pending {
            match file_note(&note_id).await {
                Ok(()) => {}
                Err(FileError::Store(e)) => return Err(e),
                Err(FileError::Record(e)) => {
                    tracing::warn!("skipped filing closing note {note_id}: {e}");
                }
            }
        }
        after = last;
    }
}

fn note_blocks(note: &ClosingNote, client: &str) -> Vec<Block> {
    let c = &note.content;
    let mut out = vec![
        Block::Title(format!("Closing note: {}", placeholder(client))),
        Block::Note("Volunteers only. Not for client distribution.".into()),
        Block::Spacer,
        Block::Field("Client".into(), placeholder(client)),
        Block::Field("Case".into(), note.case_name.clone()),
        Block::Field("Prepared by".into(), note.author_name.clone()),
        Block::Field(
            "Outcome".into(),
            note.outcome
                .map(|o| o.label().to_string())
                .unwrap_or_else(|| "Not recorded".into()),
        ),
        Block::Field(
            "Finalized".into(),
            format!(
                "{} by {}",
                date_long(&note.finalized_at),
                note.finalized_by_name
            ),
        ),
    ];
    if !c.client_reason.trim().is_empty() {
        out.push(Block::Field(
            "Reason the client sees".into(),
            c.client_reason.clone(),
        ));
    }
    heading(&mut out, "Reason for intake");
    out.push(Block::Body(placeholder(&c.reason_for_intake)));
    heading(&mut out, "Services provided");
    let before = out.len();
    for service in c.services.iter().filter(|s| s.provided) {
        out.push(Block::Field(
            service.kind.label().into(),
            format!(
                "{} ({}, {})",
                service.what,
                service.status.map(|s| s.label()).unwrap_or("No status"),
                placeholder(&service.dates)
            ),
        ));
    }
    if out.len() == before {
        out.push(Block::Body("None".into()));
    }
    if let Some(scope) = c.legal_scope {
        out.push(Block::Field(
            "Scope of legal services".into(),
            scope.label().into(),
        ));
    }
    if !note.referrals.is_empty() {
        heading(&mut out, "Referrals");
        for r in &note.referrals {
            out.push(Block::Body(format!(
                "{} \u{b7} {} \u{b7} {}",
                r.provider_name,
                date_long(&r.referred_on),
                r.consent_label()
            )));
            if !r.note.trim().is_empty() {
                out.push(Block::Body(format!("Note: {}", r.note.trim())));
            }
        }
    }
    heading(&mut out, "Safety check");
    out.push(Block::Body(match c.safety_concern {
        Some(true) => format!(
            "Safety concern reported. Action: {}",
            placeholder(&c.safety_action)
        ),
        Some(false) => "No immediate safety concerns reported at closure.".into(),
        None => "Not recorded".into(),
    }));
    heading(&mut out, "Last contact");
    out.push(Block::Body(format!(
        "{} \u{b7} {} \u{b7} {}. {}",
        placeholder(&date_long(&c.contact_date)),
        c.contact_method
            .map(|m| m.label())
            .unwrap_or("Method not recorded"),
        placeholder(&c.contact_staff),
        match c.told_how_to_return {
            Some(true) => "Client told how to contact us again.",
            Some(false) => "Client not told how to contact us again.",
            None => "Not recorded whether the client was told how to contact us again.",
        }
    )));
    heading(&mut out, "Pending items");
    let before = out.len();
    for p in c.pending.iter().filter(|p| !p.item.trim().is_empty()) {
        out.push(Block::Body(format!(
            "{} \u{b7} {} \u{b7} Responsible: {}",
            p.item,
            placeholder(&date_long(&p.date)),
            p.responsible.map(|r| r.label()).unwrap_or("Not recorded")
        )));
    }
    if out.len() == before {
        out.push(Block::Body("None".into()));
    }
    out.push(Block::Spacer);
    out.push(Block::Note(
        "Filed record of the finalized closing note. Generated by Mommy's Heart.".into(),
    ));
    out
}

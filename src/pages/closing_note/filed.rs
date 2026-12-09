use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::components::design::{icon, Icon, BTN_SM, CARD, HINT, LINK};
use crate::components::legal_memos::ERRTEXT;
use crate::helpers::format::encode_query;
use crate::server_fns::closing_notes::{
    closing_note_document, file_closing_note_document, ClosingNoteFile,
};
use crate::server_fns::err_text;

const FILING_CHECKS: u32 = 3;
const FILING_CHECK_DELAY: std::time::Duration = std::time::Duration::from_secs(2);

#[component]
pub(super) fn FiledCopy(note_id: String, case_id: String, can_file: bool) -> impl IntoView {
    let note_sv = StoredValue::new(note_id);
    let case_sv = StoredValue::new(case_id);
    let document = RwSignal::new(None::<ClosingNoteFile>);
    let loading = RwSignal::new(true);
    let error = RwSignal::new(String::new());
    let filing = RwSignal::new(false);

    let fetch = move |attempt: u32| {
        fn run(
            note_sv: StoredValue<String>,
            document: RwSignal<Option<ClosingNoteFile>>,
            loading: RwSignal<bool>,
            error: RwSignal<String>,
            attempt: u32,
        ) {
            let Some(id) = note_sv.try_get_value() else {
                return;
            };
            spawn_local(async move {
                match closing_note_document(id).await {
                    Ok(None) if attempt + 1 < FILING_CHECKS => {
                        set_timeout(
                            move || run(note_sv, document, loading, error, attempt + 1),
                            FILING_CHECK_DELAY,
                        );
                        return;
                    }
                    Ok(found) => {
                        let _ = error.try_set(String::new());
                        let _ = document.try_set(found);
                    }
                    Err(e) => {
                        let _ = error.try_set(err_text(e));
                    }
                }
                let _ = loading.try_set(false);
            });
        }
        run(note_sv, document, loading, error, attempt);
    };
    fetch(0);

    let file_now = move |_| {
        if filing.get_untracked() {
            return;
        }
        filing.set(true);
        error.set(String::new());
        let id = note_sv.get_value();
        spawn_local(async move {
            let result = file_closing_note_document(id).await;
            let _ = filing.try_set(false);
            match result {
                Ok(()) => fetch(FILING_CHECKS),
                Err(e) => {
                    let _ = error.try_set(err_text(e));
                }
            }
        });
    };

    view! {
        <section class=format!("{CARD} px-5 py-4") aria-labelledby="filed-copy-h">
            <h2 id="filed-copy-h" class="font-serif text-[18px] font-semibold text-slate-200">"Word copy"</h2>
            {move || {
                if loading.get() {
                    return view! { <p class=format!("{HINT} mt-2")>"Checking SharePoint\u{2026}"</p> }.into_any();
                }
                if let Some(doc) = document.get() {
                    let href = format!(
                        "/api/cases/{}/documents/download?path={}",
                        case_sv.get_value(),
                        encode_query(&doc.relative_path)
                    );
                    return view! {
                        <p class="mt-2 flex flex-wrap items-center gap-2 text-[13.5px]">
                            <span class="text-ok-700">{icon(Icon::Check, "h-4 w-4 flex-none")}</span>
                            "Saved to SharePoint: Closing"
                            <a href=href class=LINK download=doc.file_name.clone()>{doc.file_name.clone()}</a>
                        </p>
                    }
                    .into_any();
                }
                view! {
                    <p class="mt-2 text-[13.5px]">"Not saved to SharePoint yet."</p>
                    {can_file.then(|| view! {
                        <button type="button" class=format!("{BTN_SM} mt-2") on:click=file_now prop:disabled=move || filing.get()>
                            {move || if filing.get() { "Saving\u{2026}" } else { "Save it now" }}
                        </button>
                    })}
                }
                .into_any()
            }}
            <Show when=move || !error.get().is_empty()>
                <p class=format!("{ERRTEXT} mt-2") role="alert">{move || error.get()}</p>
            </Show>
        </section>
    }
}

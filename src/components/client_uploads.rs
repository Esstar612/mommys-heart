use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::helpers::format::human_size;
use crate::helpers::new_case_folders::CLIENT_UPLOAD_CATEGORIES;
use crate::server_fns::client_uploads::{list_client_uploads, ClientUpload};
use crate::server_fns::err_text;

const SECTION_CLASS: &str = "rounded-card border border-slate-800 bg-slate-900 shadow-card p-4";
const FIELD_LABEL: &str = "block text-sm font-medium text-slate-200";

#[cfg(feature = "hydrate")]
async fn send_file(
    file_ref: NodeRef<leptos::html::Input>,
    case_id: &str,
    category: &str,
) -> Result<Option<String>, String> {
    use crate::server_fns::client_uploads::upload_client_document;
    use crate::server_fns::documents::MAX_SIZE_BYTES;
    use leptos::server_fn::codec::MultipartData;

    let Some(file) = file_ref
        .get_untracked()
        .and_then(|input| input.files())
        .and_then(|files| files.get(0))
    else {
        return Ok(None);
    };
    if file.size() > MAX_SIZE_BYTES as f64 {
        return Err("This file is too large. The limit is 25 MB.".to_string());
    }
    let form = web_sys::FormData::new().map_err(|_| "Could not prepare the upload.".to_string())?;
    form.append_with_blob_and_filename("file", file.as_ref(), &file.name())
        .map_err(|_| "Could not attach the file.".to_string())?;
    for (key, value) in [("case_id", case_id), ("category", category)] {
        form.append_with_str(key, value)
            .map_err(|_| "Could not prepare the upload.".to_string())?;
    }
    upload_client_document(MultipartData::from(form))
        .await
        .map(Some)
        .map_err(err_text)
}

#[cfg(not(feature = "hydrate"))]
async fn send_file(
    _file_ref: NodeRef<leptos::html::Input>,
    _case_id: &str,
    _category: &str,
) -> Result<Option<String>, String> {
    Ok(None)
}

fn category_options() -> impl IntoView {
    let mut groups: Vec<(String, Vec<(String, &'static str)>)> = Vec::new();
    for category in CLIENT_UPLOAD_CATEGORIES {
        let group = category.group();
        match groups.last_mut() {
            Some((name, items)) if *name == group => items.push((category.path(), category.name)),
            _ => groups.push((group, vec![(category.path(), category.name)])),
        }
    }
    groups
        .into_iter()
        .map(|(group, items)| {
            view! {
                <optgroup label=group>
                    {items
                        .into_iter()
                        .map(|(path, name)| view! { <option value=path>{name}</option> })
                        .collect_view()}
                </optgroup>
            }
        })
        .collect_view()
}

fn upload_row(upload: ClientUpload) -> impl IntoView {
    view! {
        <li class="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-800 bg-slate-950 px-3 py-2">
            <div class="min-w-0">
                <p class="truncate text-sm text-slate-200">{upload.file_name}</p>
                <p class="text-xs text-slate-500">{upload.category}" \u{b7} "{human_size(upload.size_bytes)}</p>
            </div>
            <span class="text-xs text-slate-500">{upload.uploaded_on}</span>
        </li>
    }
}

#[component]
pub fn ClientUploads(case_id: String) -> impl IntoView {
    let case_id = StoredValue::new(case_id);
    let category = RwSignal::new(String::new());
    let file_ref = NodeRef::<leptos::html::Input>::new();
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let notice = RwSignal::new(None::<String>);
    let uploads = RwSignal::new(None::<Vec<ClientUpload>>);
    let reload = RwSignal::new(0u32);

    Effect::new(move |_| {
        reload.track();
        spawn_local(async move {
            match list_client_uploads(case_id.get_value()).await {
                Ok(list) => uploads.set(Some(list)),
                Err(e) => error.set(Some(err_text(e))),
            }
        });
    });

    let upload = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        error.set(None);
        notice.set(None);
        let chosen = category.get_untracked();
        if chosen.is_empty() {
            error.set(Some("Choose what kind of document this is.".to_string()));
            return;
        }
        busy.set(true);
        spawn_local(async move {
            match send_file(file_ref, &case_id.get_value(), &chosen).await {
                Ok(Some(name)) => {
                    notice.set(Some(format!(
                        "Sent \u{201c}{name}\u{201d}. Your case team can see it now."
                    )));
                    if let Some(input) = file_ref.get_untracked() {
                        input.set_value("");
                    }
                    category.set(String::new());
                    reload.update(|n| *n += 1);
                }
                Ok(None) => error.set(Some("Choose a file first.".to_string())),
                Err(message) => error.set(Some(message)),
            }
            busy.set(false);
        });
    };

    let sent = move || match uploads.get() {
        None => ().into_any(),
        Some(list) if list.is_empty() => view! {
            <p class="mt-2 text-sm text-slate-500 italic">"You haven't sent any documents yet."</p>
        }
        .into_any(),
        Some(list) => view! {
            <ul class="mt-2 space-y-2">{list.into_iter().map(upload_row).collect_view()}</ul>
        }
        .into_any(),
    };

    view! {
        <section class=SECTION_CLASS aria-labelledby="client-uploads-h">
            <h3 id="client-uploads-h" class="text-sm font-semibold text-slate-200">
                "Send a document to your case team"
            </h3>
            <p class="mt-1 text-sm text-slate-400">
                "Choose what kind of document it is, then pick the file. It is filed in your case folder for your case team."
            </p>
            <form class="mt-4 space-y-3" on:submit=upload>
                <div>
                    <label for="client-upload-category" class=FIELD_LABEL>"What is this document?"</label>
                    <select
                        id="client-upload-category"
                        class="mt-1 w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-200"
                        prop:value=move || category.get()
                        on:change=move |ev| category.set(event_target_value(&ev))
                    >
                        <option value="">"Choose a type\u{2026}"</option>
                        {category_options()}
                    </select>
                </div>
                <div>
                    <label for="client-upload-file" class=FIELD_LABEL>"File"</label>
                    <input
                        id="client-upload-file"
                        node_ref=file_ref
                        type="file"
                        accept=".pdf,.png,.jpg,.jpeg,.gif,.webp,.doc,.docx,.xls,.xlsx,.ppt,.pptx"
                        class="mt-1 block w-full text-sm text-slate-300 file:mr-3 file:rounded-lg file:border-0 file:bg-slate-800 file:px-3 file:py-2 file:text-sm file:font-medium file:text-slate-200 hover:file:bg-slate-700"
                    />
                    <p class="mt-1 text-xs text-slate-500">"PDF, images, or Office documents, up to 25 MB."</p>
                </div>
                <button
                    type="submit"
                    prop:disabled=move || busy.get()
                    class="rounded-full bg-primary-500 px-4 py-2 text-sm font-semibold text-white hover:bg-primary-600 disabled:opacity-60"
                >
                    {move || if busy.get() { "Sending\u{2026}" } else { "Send" }}
                </button>
            </form>
            <Show when=move || notice.get().is_some()>
                <p class="mt-3 text-sm text-emerald-300" role="status">{move || notice.get().unwrap_or_default()}</p>
            </Show>
            <Show when=move || error.get().is_some()>
                <p class="mt-3 text-sm text-rose-300" role="alert">{move || error.get().unwrap_or_default()}</p>
            </Show>
            <div class="mt-5 border-t border-slate-800 pt-4">
                <h4 class="text-sm font-semibold text-slate-200">"What you've sent"</h4>
                {sent}
            </div>
        </section>
    }
}

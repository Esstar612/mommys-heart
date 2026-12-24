use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::components::ai_case::copy_text;
use crate::components::design::{
    icon, Icon, BTN, BTN_PRIMARY, BTN_SM, CARD, CARD_PAD, FIELD, HINT, INPUT, LBL, LINK,
};
use crate::helpers::format::human_size;
use crate::server_fns::agreement_links::{
    agreement_folder_files, choose_signed_agreement, copy_agreement_link, email_agreement_link,
    load_agreement_on_file, load_agreement_request, undo_agreement_on_file, AgreementFolder,
    AgreementLink, AgreementOnFile, AgreementRequest,
};
use crate::server_fns::case_contacts::{case_client_signup, ClientSignup};
use crate::server_fns::err_text;

#[derive(Clone, Copy, Default)]
pub struct AgreementRefresh(RwSignal<u32>);

impl AgreementRefresh {
    fn current() -> Self {
        use_context::<Self>().unwrap_or_default()
    }

    fn bump(self) {
        self.0.update(|n| *n += 1);
    }

    fn on_change(self, run: impl Fn() + 'static) {
        Effect::new(move |seen: Option<()>| {
            self.0.track();
            if seen.is_some() {
                run();
            }
        });
    }
}

#[component]
pub fn ServiceAgreementSigned(case_id: String) -> impl IntoView {
    let signup = RwSignal::new(None::<ClientSignup>);
    let on_file = RwSignal::new(None::<AgreementOnFile>);
    let refresh = AgreementRefresh::current();
    let pdf_href = format!(
        "/api/cases/{}/service-agreement.pdf",
        crate::helpers::format::encode_query(&case_id)
    );
    let case_id = StoredValue::new(case_id);
    let load = move || {
        spawn_local(async move {
            if let Ok(found) = case_client_signup(case_id.get_value()).await {
                let _ = signup.try_set(found);
            }
            if let Ok(found) = load_agreement_on_file(case_id.get_value()).await {
                let _ = on_file.try_set(found);
            }
        });
    };
    load();
    refresh.on_change(load);
    let signed = move || {
        signup.get().map(|s| {
            let by = (!s.signature_name.is_empty()).then(|| format!(" by {}", s.signature_name));
            view! {
                <section class=format!("{CARD} {CARD_PAD}") aria-label="Service agreement">
                    <h3 class="text-sm font-semibold text-slate-200">"Service agreement"</h3>
                    <p class="mt-1 text-sm text-slate-300">"Signed online " {s.signed_at} {by}</p>
                    {s.can_download.then(|| view! {
                        <a
                            href=pdf_href.clone()
                            download="service-agreement.pdf"
                            class="mt-1 inline-block text-sm font-semibold text-primary-300 underline-offset-2 hover:underline"
                        >
                            "Download the signed agreement (PDF)"
                        </a>
                    })}
                </section>
            }
        })
    };
    let busy = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let undo = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            match undo_agreement_on_file(case_id.get_value()).await {
                Ok(()) => {
                    let _ = on_file.try_set(None);
                    refresh.bump();
                }
                Err(e) => {
                    let _ = error.try_set(err_text(e));
                }
            }
            let _ = busy.try_set(false);
        });
    };
    let on_file_card = move || {
        if signup.with(Option::is_some) {
            return None;
        }
        on_file.get().map(|f| {
            let how = if f.uploaded { "Uploaded" } else { "Chosen from the case folder" };
            view! {
                <section class=format!("{CARD} {CARD_PAD}") aria-label="Service agreement">
                    <h3 class="text-sm font-semibold text-slate-200">"Service agreement"</h3>
                    <p class="mt-1 text-sm text-slate-300">
                        "Signed copy on file: " <b class="[overflow-wrap:anywhere]">{f.file_name}</b>
                    </p>
                    <p class="mt-0.5 text-sm text-slate-500">
                        {format!("{how} by {} on {} \u{b7} In {}", f.recorded_by_name, f.recorded_on, f.folder)}
                    </p>
                    <p class="mt-0.5 text-sm text-slate-500">
                        {f.signed_on.clone().map(|date| format!("Signed {date}. "))}
                        "Not signed online. Staff put the client's signed copy on file."
                    </p>
                    {f.can_undo.then(|| view! {
                        <button type="button" class=format!("{BTN_SM} mt-2.5") on:click=undo prop:disabled=move || busy.get()>
                            "Undo"
                        </button>
                        <p class="mt-1 text-xs text-slate-500">"Use this if the wrong file was picked. The file stays in the folder and the case asks for an agreement again."</p>
                    })}
                    {move || {
                        let message = error.get();
                        (!message.is_empty()).then(|| view! {
                            <p class="mt-2 text-sm font-semibold text-[#9b2c22]" role="alert">{message}</p>
                        })
                    }}
                </section>
            }
        })
    };
    view! { {signed} {on_file_card} }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SavedCopy {
    who: String,
    on_file: AgreementOnFile,
}

#[derive(Clone, Copy)]
pub struct AgreementNeed {
    pub request: RwSignal<Option<AgreementRequest>>,
    pub loading: RwSignal<bool>,
    saved: RwSignal<Option<SavedCopy>>,
}

impl AgreementNeed {
    pub fn new(case_id: String) -> Self {
        let need = Self {
            request: RwSignal::new(None),
            loading: RwSignal::new(true),
            saved: RwSignal::new(None),
        };
        let case_id = StoredValue::new(case_id);
        spawn_local(async move {
            let found = load_agreement_request(case_id.get_value()).await.ok().flatten();
            let _ = need.request.try_set(found);
            let _ = need.loading.try_set(false);
        });
        AgreementRefresh::current().on_change(move || {
            spawn_local(async move {
                if let Ok(found) = load_agreement_request(case_id.get_value()).await {
                    if found.is_some() {
                        let _ = need.saved.try_set(None);
                    }
                    let _ = need.request.try_set(found);
                }
            });
        });
        need
    }

    pub fn waiting(self) -> bool {
        self.request.with(Option::is_some) || self.saved.with(Option::is_some)
    }
}

const COPY_ICON: &str = "M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3";
const UPLOAD_ICON: &[&str] = &["M12 16V4", "M7 9l5-5 5 5", "M4 16v3a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-3"];
const FOLDER_ICON: &[&str] = &["M3 6a1 1 0 0 1 1-1h5l2 2h9a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"];
const FILE_ICON: &[&str] = &["M6 3h8l4 4v14H6z", "M14 3v4h4"];
const FILE_CHECK_ICON: &[&str] = &["M6 3h8l4 4v14H6z", "M9 14l2 2 4-4"];
const LINK_BUTTON: &str =
    "font-bold whitespace-nowrap text-primary-300 underline underline-offset-[3px] hover:text-primary-800";
const ALERT_TEXT: &str = "mt-2.5 text-[13.5px] font-semibold text-[#9b2c22]";

fn copy_icon(class: &'static str) -> impl IntoView {
    view! {
        <svg class=class viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <rect x="8" y="8" width="12" height="12" rx="2"></rect>
            <path d=COPY_ICON></path>
        </svg>
    }
}

fn line_icon(paths: &'static [&'static str], class: &'static str) -> impl IntoView {
    view! {
        <svg class=class viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            {paths.iter().map(|d| view! { <path d=*d></path> }).collect_view()}
        </svg>
    }
}

fn tile_title(tone: &'static str, glyph: AnyView, title: &'static str) -> impl IntoView {
    view! {
        <div class="flex items-center gap-2.5">
            <span class=format!("inline-flex h-9 w-9 flex-none items-center justify-center rounded-full {tone}")>
                {glyph}
            </span>
            <h3 class="font-sans text-[17px] font-bold leading-[1.25] text-slate-200">{title}</h3>
        </div>
    }
}

fn client_name(request: &AgreementRequest) -> String {
    let first = request.client_first_name.trim();
    if first.is_empty() { "the client".to_string() } else { first.to_string() }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
enum Source {
    Upload,
    Folder(String),
}

#[derive(Clone, Debug, PartialEq)]
struct Picked {
    name: String,
    detail: String,
    source: Source,
}

#[cfg(feature = "hydrate")]
fn open_file_picker(file_ref: NodeRef<leptos::html::Input>) {
    if let Some(input) = file_ref.get_untracked() {
        input.set_value("");
        input.click();
    }
}

#[cfg(not(feature = "hydrate"))]
fn open_file_picker(_file_ref: NodeRef<leptos::html::Input>) {}

#[cfg(feature = "hydrate")]
fn picked_upload(file_ref: NodeRef<leptos::html::Input>) -> Option<Picked> {
    let file = file_ref.get_untracked()?.files()?.get(0)?;
    Some(Picked {
        name: file.name(),
        detail: format!("From your computer \u{b7} {}", human_size(file.size() as i64)),
        source: Source::Upload,
    })
}

#[cfg(not(feature = "hydrate"))]
fn picked_upload(_file_ref: NodeRef<leptos::html::Input>) -> Option<Picked> {
    None
}

#[cfg(feature = "hydrate")]
async fn send_signed_copy(
    file_ref: NodeRef<leptos::html::Input>,
    case_id: &str,
    signed_on: &str,
    confirmed: bool,
) -> Result<(), String> {
    use crate::server_fns::agreement_links::upload_signed_agreement;
    use crate::server_fns::documents::MAX_SIZE_BYTES;
    use leptos::server_fn::codec::MultipartData;

    let Some(file) = file_ref
        .get_untracked()
        .and_then(|input| input.files())
        .and_then(|files| files.get(0))
    else {
        return Err("Choose the file first.".to_string());
    };
    if file.size() > MAX_SIZE_BYTES as f64 {
        return Err("This file is too large. The limit is 25 MB.".to_string());
    }
    let prepare = |_| "Could not prepare the upload.".to_string();
    let form = web_sys::FormData::new().map_err(prepare)?;
    form.append_with_str("case_id", case_id).map_err(prepare)?;
    form.append_with_str("signed_on", signed_on).map_err(prepare)?;
    form.append_with_str("confirmed", if confirmed { "true" } else { "false" })
        .map_err(prepare)?;
    form.append_with_blob_and_filename("file", file.as_ref(), &file.name())
        .map_err(|_| "Could not attach the file.".to_string())?;
    upload_signed_agreement(MultipartData::from(form))
        .await
        .map(|_| ())
        .map_err(err_text)
}

#[cfg(not(feature = "hydrate"))]
async fn send_signed_copy(
    _file_ref: NodeRef<leptos::html::Input>,
    _case_id: &str,
    _signed_on: &str,
    _confirmed: bool,
) -> Result<(), String> {
    Err("Choose the file first.".to_string())
}

#[component]
pub fn AgreementNeedsYouItem(case_id: String, need: AgreementNeed) -> impl IntoView {
    let case_id = StoredValue::new(case_id);
    let refresh = AgreementRefresh::current();
    let busy = RwSignal::new(false);
    let copied = RwSignal::new(None::<AgreementLink>);
    let copy_failed = RwSignal::new(false);
    let copy_attempt = StoredValue::new(0u32);
    let error = RwSignal::new(String::new());
    let adding = RwSignal::new(false);
    let folder = RwSignal::new(None::<AgreementFolder>);
    let picked = RwSignal::new(None::<Picked>);
    let signed_on = RwSignal::new(String::new());
    let confirmed = RwSignal::new(false);
    let file_ref = NodeRef::<leptos::html::Input>::new();

    let reload = move || {
        spawn_local(async move {
            if let Ok(found) = load_agreement_request(case_id.get_value()).await {
                let _ = need.request.try_set(found);
            }
        });
    };
    let copy = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            match copy_agreement_link(case_id.get_value()).await {
                Ok(created) => {
                    let url = created.url.clone();
                    let _ = copy_failed.try_set(false);
                    let _ = copied.try_set(Some(created));
                    let attempt = copy_attempt.get_value() + 1;
                    copy_attempt.set_value(attempt);
                    set_timeout(
                        move || {
                            if copy_attempt.try_get_value() == Some(attempt) {
                                let _ = copy_failed.try_set(true);
                            }
                        },
                        std::time::Duration::from_millis(2000),
                    );
                    spawn_local(async move {
                        let ok = copy_text(url).await;
                        if copy_attempt.try_get_value() == Some(attempt) {
                            copy_attempt.set_value(attempt + 1);
                            let _ = copy_failed.try_set(!ok);
                        }
                    });
                }
                Err(e) => {
                    let _ = error.try_set(err_text(e));
                }
            }
            let _ = busy.try_set(false);
        });
    };
    let send = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            match email_agreement_link(case_id.get_value()).await {
                Ok(_) => {
                    let _ = copied.try_set(None);
                    reload();
                }
                Err(e) => {
                    let _ = error.try_set(err_text(e));
                }
            }
            let _ = busy.try_set(false);
        });
    };

    let reset_adding = move |open: bool| {
        let _ = adding.try_set(open);
        let _ = picked.try_set(None);
        let _ = folder.try_set(None);
        let _ = signed_on.try_set(String::new());
        let _ = confirmed.try_set(false);
        let _ = error.try_set(String::new());
    };
    let start_adding = move |_| reset_adding(true);
    let stop_adding = move |_| reset_adding(false);
    let upload = move |_| open_file_picker(file_ref);
    let file_chosen = move |_| {
        if let Some(choice) = picked_upload(file_ref) {
            error.set(String::new());
            picked.set(Some(choice));
        }
    };
    let browse = move |_| {
        error.set(String::new());
        spawn_local(async move {
            match agreement_folder_files(case_id.get_value()).await {
                Ok(found) => {
                    let _ = folder.try_set(Some(found));
                }
                Err(e) => {
                    let _ = error.try_set(err_text(e));
                }
            }
        });
    };
    let back_to_choice = move |_| {
        error.set(String::new());
        picked.set(None);
        signed_on.set(String::new());
        confirmed.set(false);
    };
    let save = move |_| {
        if busy.get_untracked() {
            return;
        }
        let Some(choice) = picked.get_untracked() else {
            return;
        };
        let who = need
            .request
            .with_untracked(|r| r.as_ref().map(client_name))
            .unwrap_or_else(|| "the client".to_string());
        let date = signed_on.get_untracked();
        let checked = confirmed.get_untracked();
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            let id = case_id.get_value();
            let result = match choice.source {
                Source::Upload => send_signed_copy(file_ref, &id, &date, checked).await,
                Source::Folder(item_id) => choose_signed_agreement(id.clone(), item_id, date, checked)
                    .await
                    .map_err(err_text),
            };
            match result {
                Ok(()) => {
                    if let Ok(Some(on_file)) = load_agreement_on_file(id).await {
                        let _ = need.saved.try_set(Some(SavedCopy { who, on_file }));
                    }
                    reset_adding(false);
                    refresh.bump();
                }
                Err(message) => {
                    let _ = error.try_set(message);
                }
            }
            let _ = busy.try_set(false);
        });
    };
    let replace = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            match undo_agreement_on_file(case_id.get_value()).await {
                Ok(()) => {
                    reset_adding(true);
                    if let Ok(found) = load_agreement_request(case_id.get_value()).await {
                        let _ = need.request.try_set(found);
                    }
                    let _ = need.saved.try_set(None);
                    refresh.bump();
                }
                Err(e) => {
                    let _ = error.try_set(err_text(e));
                }
            }
            let _ = busy.try_set(false);
        });
    };

    let error_line = move || {
        let message = error.get();
        (!message.is_empty()).then(|| view! { <p class=ALERT_TEXT role="alert">{message}</p> })
    };

    let saved_tile = move |saved: SavedCopy| {
        let SavedCopy { who, on_file } = saved;
        let signed = match on_file.signed_on {
            Some(date) => format!("Signed by {who} on {date}."),
            None => format!("Signed by {who}."),
        };
        let how = if on_file.uploaded { "Uploaded" } else { "Added from the case folder" };
        view! {
            <div class="rounded-[20px] border border-[#bfe3cf] bg-[#f1faf5] p-5">
                {tile_title(
                    "bg-[#d9f0e3] text-[#11633f]",
                    line_icon(FILE_CHECK_ICON, "h-5 w-5").into_any(),
                    "Service agreement on file",
                )}
                <p class="mt-2.5 text-[15px] text-[#14532d]">{signed}</p>
                <p class="mt-1 text-[13.5px] text-slate-500">
                    {format!("{how} by {}, {}.", on_file.recorded_by_name, on_file.recorded_short)}
                </p>
                <div class="mt-3 flex gap-2">
                    <a class=BTN_SM href=on_file.view_href>"View agreement"</a>
                    {on_file.can_undo.then(|| view! {
                        <button type="button" class=BTN_SM on:click=replace prop:disabled=move || busy.get()>
                            "Replace"
                        </button>
                    })}
                </div>
                {error_line}
            </div>
        }
    };

    let folder_files = move || {
        folder.get().map(|found| {
            if found.files.is_empty() {
                return view! {
                    <p class="mt-2.5 text-[13.5px] text-slate-500">
                        {format!("No files in {} yet. Upload it instead.", found.path)}
                    </p>
                }
                .into_any();
            }
            view! {
                <p class="mt-3 text-[13.5px] font-semibold text-slate-200">{format!("In {}", found.path)}</p>
                <ul class="mt-1.5 space-y-1.5">
                    {found.files.into_iter().map(|file| {
                        let detail = format!("{} \u{b7} {}", human_size(file.size_bytes), file.modified);
                        let name = file.name.clone();
                        let choice = Picked {
                            name: file.name,
                            detail: format!("From the case folder \u{b7} {}", human_size(file.size_bytes)),
                            source: Source::Folder(file.item_id),
                        };
                        view! {
                            <li class="flex items-center justify-between gap-2 rounded-[12px] border border-[#efe6d8] px-3 py-2">
                                <div class="min-w-0">
                                    <p class="truncate text-[13.5px] font-semibold text-slate-200">{name}</p>
                                    <p class="text-[12.5px] text-slate-500">{detail}</p>
                                </div>
                                <button
                                    type="button"
                                    class=BTN_SM
                                    on:click=move |_| {
                                        error.set(String::new());
                                        picked.set(Some(choice.clone()));
                                    }
                                >
                                    "Use this"
                                </button>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }
            .into_any()
        })
    };

    let add_panel = move |who: String| {
        let wide = BTN.replace("justify-center", "justify-start");
        view! {
            <div class="mt-3 rounded-[14px] border border-[#f1c4bc] bg-white p-3.5">
                <p class="font-bold text-slate-200">"Add the signed copy"</p>
                <p class="mt-0.5 text-[13.5px] text-slate-500">
                    {format!("Use this when {who} already signed it, like on paper or in Jotform, and the signed copy just isn't in the CRM yet.")}
                </p>
                <div class="mt-3 flex flex-col gap-2">
                    <button type="button" class=wide.clone() on:click=upload>
                        {line_icon(UPLOAD_ICON, "h-[17px] w-[17px] flex-none")}
                        "Upload a file"
                    </button>
                    <button type="button" class=wide on:click=browse>
                        {line_icon(FOLDER_ICON, "h-[17px] w-[17px] flex-none")}
                        "Choose from the case folder"
                    </button>
                </div>
                {folder_files}
                <p class=format!("{HINT} mt-2")>"A PDF, a Jotform download, a scan or a photo all work."</p>
                <p class=format!("{HINT} mt-2")>
                    "Only clicked \"I agree\" in the old online form? That doesn't count as signed. Send a link instead."
                </p>
            </div>
            <p class="mt-2.5 text-[13.5px]">
                <button type="button" class=LINK_BUTTON.replace("font-bold ", "") on:click=stop_adding>
                    "Back to sending a link"
                </button>
            </p>
            {error_line}
        }
    };

    let review_panel = move |who: String, choice: Picked| {
        let primary_sm = BTN_PRIMARY
            .replace("min-h-10", "min-h-[34px]")
            .replace("px-[18px]", "px-3.5")
            .replace("text-[14.5px]", "text-[13.5px]");
        view! {
            <div class="mt-3 flex flex-col gap-3 rounded-[14px] border border-[#f1c4bc] bg-white p-3.5">
                <p class="font-bold text-slate-200">"Add the signed copy"</p>
                <div class="flex items-center gap-2.5 rounded-xl bg-[#fbf7f0] px-3 py-2.5">
                    <span class="text-slate-500">{line_icon(FILE_ICON, "h-5 w-5 flex-none")}</span>
                    <span class="min-w-0 flex-1">
                        <span class="block text-sm font-semibold text-slate-200 [overflow-wrap:anywhere]">{choice.name}</span>
                        <span class="text-[13.5px] text-slate-500">{choice.detail}</span>
                    </span>
                    <button type="button" class=format!("{LINK} text-[13.5px] underline") on:click=back_to_choice>"Change"</button>
                </div>
                <div class=FIELD>
                    <label class=LBL for="agreement-signed-on">{format!("Date {who} signed it")}</label>
                    <input
                        id="agreement-signed-on"
                        type="date"
                        class=INPUT
                        required=true
                        prop:value=move || signed_on.get()
                        on:input=move |event| signed_on.set(event_target_value(&event))
                    />
                    <p class=HINT>"Check the date on the signature line."</p>
                </div>
                <label class="flex items-start gap-2.5 text-sm text-slate-200">
                    <input
                        type="checkbox"
                        class="mt-px h-5 w-5 flex-none accent-primary-600"
                        prop:checked=move || confirmed.get()
                        on:change=move |event| confirmed.set(event_target_checked(&event))
                    />
                    <span>{format!("I opened it and it's signed by {who}, or by {who}'s parent or guardian.")}</span>
                </label>
                <div class="flex justify-end gap-2">
                    <button type="button" class=BTN_SM on:click=back_to_choice>"Cancel"</button>
                    <button
                        type="button"
                        class=primary_sm
                        on:click=save
                        prop:disabled=move || busy.get() || !confirmed.get() || signed_on.with(String::is_empty)
                    >
                        {move || if busy.get() { "Saving\u{2026}" } else { "Save as signed" }}
                    </button>
                </div>
            </div>
            {error_line}
        }
    };

    let send_panel = move |request: AgreementRequest| {
        let who = client_name(&request);
        let can_email = !request.email.is_empty();
        let email = request.email.clone();
        let blocked = request.email_blocked.clone();
        let text_unsafe = request.text_unsafe;
        let sent = request.last_email.clone();
        let who_for_status = who.clone();
        let copy_label = move || {
            if copied.with(Option::is_some) {
                view! { {icon(Icon::Check, "h-[18px] w-[18px] flex-none")} "Copied" }.into_any()
            } else {
                view! { {copy_icon("h-[17px] w-[17px] flex-none")} "Copy link" }.into_any()
            }
        };
        let actions = match sent {
            Some(sent) => view! {
                <div class="mt-3.5 rounded-[14px] border border-[#f1c4bc] bg-white px-3.5 py-3">
                    <p class="text-[14.5px] font-bold">{format!("Link emailed {}", sent.sent_on)}</p>
                    <p class="mt-0.5 text-[13.5px] text-slate-500">
                        {format!(
                            "To {email} \u{b7} Expires {} \u{b7} {}",
                            sent.expires_on,
                            sent.opened_on.map(|on| format!("Opened {on}")).unwrap_or_else(|| "Not opened yet".to_string()),
                        )}
                    </p>
                </div>
                <div class="mt-2.5 flex gap-2">
                    <button type="button" class=BTN_SM on:click=copy prop:disabled=move || busy.get()>
                        {copy_label}
                    </button>
                    <button type="button" class=BTN_SM on:click=send prop:disabled=move || busy.get()>
                        "Send again"
                    </button>
                </div>
            }
            .into_any(),
            None => view! {
                <div class=if can_email { "mt-3.5 grid grid-cols-[repeat(auto-fit,minmax(120px,1fr))] gap-2" } else { "mt-3.5 grid grid-cols-1 gap-2" }>
                    <button type="button" class=BTN_PRIMARY on:click=copy prop:disabled=move || busy.get()>
                        {copy_label}
                    </button>
                    {can_email.then(|| view! {
                        <button type="button" class=BTN on:click=send prop:disabled=move || busy.get()>
                            {icon(Icon::Mail, "h-[17px] w-[17px] flex-none")}
                            "Email link"
                        </button>
                    })}
                </div>
            }
            .into_any(),
        };
        let emailed = request.last_email.is_some();
        let preview_href = format!(
            "/sign-agreement?preview={}",
            crate::helpers::format::encode_query(&case_id.get_value())
        );
        let preview_label = format!("See what {who} sees");
        let preview = move || (emailed || copied.with(Option::is_some)).then(|| view! {
            <p class="mt-2 text-[13.5px]">
                <a
                    href=preview_href.clone()
                    target="_blank"
                    rel="noopener"
                    class="text-primary-300 underline underline-offset-[3px] hover:text-primary-800"
                >
                    {preview_label.clone()}
                </a>
            </p>
        });
        let note = move || {
            if let Some(link) = copied.get() {
                let how = if text_unsafe {
                    format!("Share it with {who_for_status} a safe way.")
                } else {
                    format!("Paste it into a text to {who_for_status}.")
                };
                return view! {
                    <p class="mt-2.5 text-[13.5px] text-[#7c2d22]" role="status">
                        {format!("{how} It works once and expires {}.", link.expires_on)}
                    </p>
                }
                .into_any();
            }
            if emailed {
                return ().into_any();
            }
            match blocked.clone() {
                Some(reason) => view! {
                    <p class="mt-2.5 text-[13.5px] text-[#7c2d22]">
                        {reason} " Copy the link and share it a safe way. Links expire after 14 days."
                    </p>
                }
                .into_any(),
                None => view! {
                    <p class="mt-2.5 text-[13.5px] text-[#7c2d22]">
                        "Email goes to " <b class="[overflow-wrap:anywhere]">{request.email.clone()}</b>
                        ". Links expire after 14 days."
                    </p>
                }
                .into_any(),
            }
        };
        let fallback = move || (copied.with(Option::is_some) && copy_failed.get()).then(|| {
            let url = copied.with(|c| c.as_ref().map(|c| c.url.clone()).unwrap_or_default());
            view! {
                <label class="mt-2 block text-[13.5px] text-slate-500">
                    "Copy this link"
                    <input
                        type="text"
                        readonly=true
                        class="mt-1 w-full rounded-lg border border-slate-700 bg-white px-2.5 py-1.5 text-[13px] text-slate-200"
                        prop:value=url
                        on:focus=move |event| {
                            use leptos::wasm_bindgen::JsCast;
                            if let Some(input) = event
                                .target()
                                .and_then(|t| t.dyn_into::<leptos::web_sys::HtmlInputElement>().ok())
                            {
                                input.select();
                            }
                        }
                    />
                </label>
            }
        });
        view! {
            <p class="mt-2.5 text-[15px] text-[#7c2d22]">
                {format!("Services can't start until {who} signs it. Send {who} a private link to sign online.")}
            </p>
            {actions}
            {note}
            {preview}
            {fallback}
            {error_line}
            <div class="mt-3.5 border-t border-[#f1c4bc] pt-3">
                <p class="text-[13.5px] text-[#7c2d22]">
                    "Already signed? "
                    <button type="button" class=LINK_BUTTON on:click=start_adding>"Add the signed copy"</button>
                </p>
            </div>
        }
    };

    let tile = move || {
        if let Some(saved) = need.saved.get() {
            return Some(saved_tile(saved).into_any());
        }
        need.request.get().map(|request| {
            let who = client_name(&request);
            let body = move || match (adding.get(), picked.get()) {
                (true, Some(choice)) => review_panel(who.clone(), choice).into_any(),
                (true, None) => add_panel(who.clone()).into_any(),
                (false, _) => send_panel(request.clone()).into_any(),
            };
            view! {
                <div class="rounded-[20px] border border-[#f1c4bc] bg-[#fdf3f1] p-5">
                    {tile_title(
                        "bg-[#fbe0db] text-[#9b2c22]",
                        icon(Icon::Warning, "h-5 w-5"),
                        "No signed service agreement",
                    )}
                    {body}
                </div>
            }
            .into_any()
        })
    };

    view! {
        <input
            node_ref=file_ref
            type="file"
            class="hidden"
            accept=".pdf,.png,.jpg,.jpeg,.gif,.webp"
            aria-label="Signed agreement file"
            on:change=file_chosen
        />
        {tile}
    }
}

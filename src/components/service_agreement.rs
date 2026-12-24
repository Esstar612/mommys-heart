use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::components::ai_case::copy_text;
use crate::components::design::{icon, Icon, BTN, BTN_PRIMARY, BTN_SM, CARD, CARD_PAD};
use crate::server_fns::agreement_links::{
    copy_agreement_link, email_agreement_link, load_agreement_request, AgreementLink,
    AgreementRequest,
};
use crate::server_fns::case_contacts::{case_client_signup, ClientSignup};
use crate::server_fns::err_text;

#[component]
pub fn ServiceAgreementSigned(case_id: String) -> impl IntoView {
    let signup = RwSignal::new(None::<ClientSignup>);
    let pdf_href = format!(
        "/api/cases/{}/service-agreement.pdf",
        crate::helpers::format::encode_query(&case_id)
    );
    spawn_local(async move {
        if let Ok(found) = case_client_signup(case_id).await {
            let _ = signup.try_set(found);
        }
    });
    move || {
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
    }
}

#[derive(Clone, Copy)]
pub struct AgreementNeed {
    pub request: RwSignal<Option<AgreementRequest>>,
    pub loading: RwSignal<bool>,
}

impl AgreementNeed {
    pub fn new(case_id: String) -> Self {
        let need = Self {
            request: RwSignal::new(None),
            loading: RwSignal::new(true),
        };
        spawn_local(async move {
            let found = load_agreement_request(case_id).await.ok().flatten();
            let _ = need.request.try_set(found);
            let _ = need.loading.try_set(false);
        });
        need
    }

    pub fn waiting(self) -> bool {
        self.request.with(Option::is_some)
    }
}

const COPY_ICON: &str = "M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3";

fn copy_icon(class: &'static str) -> impl IntoView {
    view! {
        <svg class=class viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <rect x="8" y="8" width="12" height="12" rx="2"></rect>
            <path d=COPY_ICON></path>
        </svg>
    }
}

#[component]
pub fn AgreementNeedsYouItem(case_id: String, need: AgreementNeed) -> impl IntoView {
    let case_id = StoredValue::new(case_id);
    let busy = RwSignal::new(false);
    let copied = RwSignal::new(None::<AgreementLink>);
    let copy_failed = RwSignal::new(false);
    let copy_attempt = StoredValue::new(0u32);
    let error = RwSignal::new(String::new());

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

    move || {
        need.request.get().map(|request| {
            let who = if request.client_first_name.trim().is_empty() {
                "the client".to_string()
            } else {
                request.client_first_name.trim().to_string()
            };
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
                                if sent.opened { "Opened" } else { "Not opened yet" },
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
                    <div class=if can_email { "mt-3.5 grid grid-cols-2 gap-2" } else { "mt-3.5 grid grid-cols-1 gap-2" }>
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
                if request.last_email.is_some() {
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
            view! {
                <div class="rounded-[20px] border border-[#f1c4bc] bg-[#fdf3f1] p-5">
                    <div class="flex items-center gap-2.5">
                        <span class="inline-flex h-9 w-9 flex-none items-center justify-center rounded-full bg-[#fbe0db] text-[#9b2c22]">
                            {icon(Icon::Warning, "h-5 w-5")}
                        </span>
                        <h3 class="font-sans text-[17px] font-bold leading-[1.25] text-slate-200">"No signed service agreement"</h3>
                    </div>
                    <p class="mt-2.5 text-[15px] text-[#7c2d22]">
                        {format!("Services can't start until {who} signs it. Send {who} a private link to sign online.")}
                    </p>
                    {actions}
                    {note}
                    {move || (copied.with(Option::is_some) && copy_failed.get()).then(|| {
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
                    })}
                    {move || {
                        let message = error.get();
                        (!message.is_empty()).then(|| view! {
                            <p class="mt-2.5 text-[13.5px] font-semibold text-[#9b2c22]" role="alert">{message}</p>
                        })
                    }}
                </div>
            }
        })
    }
}

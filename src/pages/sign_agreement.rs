use leptos::prelude::*;
#[cfg(feature = "hydrate")]
use leptos::task::spawn_local;

use crate::components::design::{icon, Icon, BTN, BTN_PRIMARY, BTN_SM, ERRMSG, HINT, INPUT, LBL};
use crate::helpers::client_details::{
    ClientAgreementDetails, DetailsField, MAX_EMAIL_CHARS, MAX_NAME_CHARS,
};
use crate::helpers::terms::CONSENT_CHECKBOX_LABEL;
#[cfg(feature = "hydrate")]
use crate::helpers::terms::{TERMS_SECTIONS, TERMS_VERSION};
use crate::pages::case_signup::AgreementWording;
use crate::server_fns::agreement_links::{LinkStatus, SignedReceipt};
#[cfg(feature = "hydrate")]
use crate::server_fns::agreement_links::{
    open_agreement_link, preview_agreement_link, sign_with_agreement_link,
};
#[cfg(feature = "hydrate")]
use crate::server_fns::err_text;
use crate::server_fns::settings::org_public_phone;

const QUICK_EXIT_URL: &str = "https://weather.com";
const CARD: &str = "rounded-[20px] border border-slate-800 bg-white shadow-card";
const STEP: &str = "mr-2.5 inline-flex h-[30px] w-[30px] items-center justify-center rounded-full bg-primary-600 align-[3px] font-sans text-[15px] font-bold text-white";

const SUMMARY: [(&str, &str); 6] = [
    (
        "Volunteers help you directly.",
        "Mommy's Heart connects you with volunteer professionals. It isn't responsible for their advice or work.",
    ),
    (
        "We can't promise results.",
        "Mommy's Heart is not a law firm and can't guarantee legal, health or other outcomes.",
    ),
    (
        "You release Mommy's Heart from claims.",
        "You accept the risks of the services and agree not to hold Mommy's Heart responsible, except for gross negligence or willful misconduct.",
    ),
    (
        "Your information stays confidential.",
        "We keep it in strict confidence and never sell it. Please don't share privileged information, like what you've told a lawyer, doctor or therapist.",
    ),
    (
        "You won't speak badly of Mommy's Heart.",
        "You can always answer truthfully when the law requires it.",
    ),
    (
        "Disputes go to arbitration.",
        "Under New York law, in Manhattan.",
    ),
];

#[cfg(feature = "hydrate")]
mod speech {
    use leptos::wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        pub type SpeechSynthesisUtterance;

        #[wasm_bindgen(constructor, catch)]
        pub fn new(text: &str) -> Result<SpeechSynthesisUtterance, JsValue>;

        #[wasm_bindgen(catch, js_namespace = speechSynthesis, js_name = speak)]
        pub fn speak(utterance: &SpeechSynthesisUtterance) -> Result<(), JsValue>;

        #[wasm_bindgen(catch, js_namespace = speechSynthesis, js_name = cancel)]
        pub fn cancel() -> Result<(), JsValue>;
    }
}

fn read_aloud(on: bool) {
    #[cfg(feature = "hydrate")]
    {
        let _ = speech::cancel();
        if on {
            let mut text: Vec<String> = SUMMARY
                .iter()
                .map(|(title, body)| format!("{title} {body}"))
                .collect();
            for section in TERMS_SECTIONS {
                text.push(section.heading.to_string());
                text.extend(section.paragraphs.iter().map(|p| p.to_string()));
            }
            if let Ok(utterance) = speech::SpeechSynthesisUtterance::new(&text.join(" ")) {
                let _ = speech::speak(&utterance);
            }
        }
    }
    #[cfg(not(feature = "hydrate"))]
    let _ = on;
}

fn tel(phone: &str) -> String {
    phone.chars().filter(char::is_ascii_digit).collect()
}

fn phone_icon(class: &'static str) -> impl IntoView {
    view! {
        <svg class=class viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M5 4h4l2 5-2.5 1.5a11 11 0 0 0 5 5L15 13l5 2v4a2 2 0 0 1-2 2A16 16 0 0 1 3 6a2 2 0 0 1 2-2"></path>
        </svg>
    }
}

#[component]
fn SignChrome(phone: Signal<Option<String>>, children: Children) -> impl IntoView {
    let quick_exit = move |event: leptos::ev::MouseEvent| {
        event.prevent_default();
        let _ = window().location().replace(QUICK_EXIT_URL);
    };
    view! {
        <div class="apply-page min-h-screen bg-slate-950 text-[15.5px] leading-[1.55] text-slate-200">
            <header class="border-b border-slate-800 bg-white">
                <div class="mx-auto flex max-w-[1180px] items-center justify-between gap-2 py-2 pl-4 pr-3 sm:gap-5 sm:px-8 sm:py-3">
                    <span class="flex items-center gap-2 font-serif text-[17px] font-bold sm:gap-2.5 sm:text-[18px]">
                        <span class="inline-flex h-9 w-9 items-center justify-center rounded-full bg-[#fde7cf] text-[#c0392b]">
                            <svg class="h-[19px] w-[19px]" viewBox="0 0 24 24" aria-hidden="true">
                                <path d="M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z" fill="currentColor"></path>
                            </svg>
                        </span>
                        "Mommy's Heart"
                    </span>
                    <div class="flex items-center gap-2.5">
                        {move || phone.get().map(|phone| view! {
                            <span class="hidden text-[13.5px] text-slate-500 sm:inline">{format!("Questions? Call {phone}")}</span>
                        })}
                        <a
                            href=QUICK_EXIT_URL
                            class=format!("{BTN_SM} min-h-11 px-3 no-underline sm:min-h-[34px] sm:px-3.5")
                            aria-label="Quick exit. Leaves this page right away."
                            on:click=quick_exit
                        >
                            <svg class="h-4 w-4 flex-none" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                                <path d="M14 4h5v16h-5"></path><path d="M10 8l-4 4 4 4"></path><path d="M6 12h9"></path>
                            </svg>
                            <span class="sm:hidden">"Exit"</span>
                            <span class="hidden sm:inline">"Quick exit"</span>
                        </a>
                    </div>
                </div>
            </header>
            {children()}
        </div>
    }
}

#[component]
fn QuestionsCard(phone: Signal<Option<String>>, #[prop(into)] lead: String) -> impl IntoView {
    move || {
        let lead = lead.clone();
        phone.get().map(|phone| view! {
            <div class="flex items-start gap-2.5 rounded-[14px] border border-slate-800 bg-white px-4 py-3.5">
                <span class="mt-0.5 text-slate-500">{phone_icon("h-4 w-4 flex-none")}</span>
                <p class="text-[15px]">
                    {format!("{lead} Call or text ")}
                    <a href=format!("tel:{}", tel(&phone)) class="whitespace-nowrap font-bold">{phone.clone()}</a>
                    "."
                </p>
            </div>
        })
    }
}

#[component]
fn Outcome(
    tone: &'static str,
    glyph: AnyView,
    #[prop(into)] title: String,
    #[prop(into)] lead: String,
    children: Children,
) -> impl IntoView {
    view! {
        <main class="mx-auto flex max-w-[560px] flex-col gap-[18px] px-4 pb-8 pt-[18px] sm:pt-9">
            <div class="px-1 pt-[26px] text-center">
                <span class=format!("inline-flex h-16 w-16 items-center justify-center rounded-full {tone}")>{glyph}</span>
                <h1 class="mt-3.5 font-serif text-[27px] font-semibold leading-[1.2]">{title}</h1>
                <p class="mt-2 text-[16px]">{lead}</p>
            </div>
            {children()}
        </main>
    }
}

#[component]
fn NameField(
    id: &'static str,
    label: &'static str,
    hint: Option<&'static str>,
    #[prop(optional)] signature: bool,
    #[prop(optional)] input_type: Option<&'static str>,
    max_chars: usize,
    value: Signal<String>,
    on_input: Callback<String>,
    error: Signal<Option<String>>,
) -> impl IntoView {
    let size = if signature {
        "min-h-[52px] font-serif text-[20px] italic"
    } else {
        "min-h-12 text-[16px]"
    };
    let base = format!("{INPUT} {size}");
    let invalid = format!("{base} border-2 border-danger-600 bg-danger-50");
    view! {
        <div class="flex min-w-0 flex-col gap-1.5">
            <label class=LBL for=id>{label}</label>
            <input
                id=id
                class=move || if error.with(Option::is_some) { invalid.clone() } else { base.clone() }
                type=input_type.unwrap_or("text")
                maxlength=max_chars
                autocomplete=(!signature && input_type.is_none()).then_some("name")
                aria-invalid=move || error.with(Option::is_some).then_some("true")
                prop:value=move || value.get()
                on:input=move |event| on_input.run(event_target_value(&event))
            />
            {hint.map(|hint| view! { <p class=HINT>{hint}</p> })}
            {move || error.get().map(|message| view! {
                <p class=ERRMSG>{icon(Icon::Warning, "mt-[3px] h-4 w-4 flex-none")}{message}</p>
            })}
        </div>
    }
}

#[component]
pub fn SignAgreementPage() -> impl IntoView {
    let query = leptos_router::hooks::use_query_map();
    let token = StoredValue::new(query.with_untracked(|q| q.get("token").unwrap_or_default()));
    let preview_case = StoredValue::new(query.with_untracked(|q| q.get("preview")));
    let previewing = preview_case.with_value(Option::is_some);
    let preview_error = RwSignal::new(String::new());
    let phone_resource = Resource::new(|| (), |_| async { org_public_phone().await.ok().flatten() });
    let phone = Signal::derive(move || phone_resource.get().flatten());
    let status = RwSignal::new(None::<LinkStatus>);
    let receipt = RwSignal::new(None::<SignedReceipt>);
    let details = RwSignal::new(ClientAgreementDetails::default());
    let attempted = RwSignal::new(false);
    let pending = RwSignal::new(false);
    let listening = RwSignal::new(false);
    let server_error = RwSignal::new(String::new());

    Effect::new(move |_| {
        #[cfg(feature = "hydrate")]
        spawn_local(async move {
            let found = match preview_case.get_value() {
                Some(case_id) => match preview_agreement_link(case_id).await {
                    Ok(found) => found,
                    Err(error) => {
                        preview_error.set(err_text(error));
                        return;
                    }
                },
                None => open_agreement_link(token.get_value())
                    .await
                    .unwrap_or(LinkStatus::Expired),
            };
            status.set(Some(found));
        });
        #[cfg(not(feature = "hydrate"))]
        let _ = (token, status, preview_case, preview_error);
    });
    on_cleanup(|| read_aloud(false));

    let errors = Memo::new(move |_| {
        if !attempted.get() {
            return Vec::new();
        }
        details.get().signed_by_link().link_errors()
    });
    let error_for = move |field: DetailsField| {
        Signal::derive(move || {
            errors.with(|errors| {
                errors
                    .iter()
                    .find(|error| error.field == field)
                    .map(|error| error.message.clone())
            })
        })
    };
    let bind = |get: fn(&ClientAgreementDetails) -> String, set: fn(&mut ClientAgreementDetails, String)| {
        (
            Signal::derive(move || details.with(get)),
            Callback::new(move |value: String| details.update(|d| set(d, value))),
        )
    };
    let (legal_name, set_legal_name) = bind(|d| d.legal_name.clone(), |d, v| d.legal_name = v);
    let (signature, set_signature) = bind(|d| d.signature_name.clone(), |d, v| d.signature_name = v);
    let (minor_name, set_minor_name) = bind(|d| d.minor_name.clone(), |d, v| d.minor_name = v);
    let (relationship, set_relationship) =
        bind(|d| d.guardian_relationship.clone(), |d, v| d.guardian_relationship = v);
    let (guardian_email, set_guardian_email) =
        bind(|d| d.guardian_email.clone(), |d, v| d.guardian_email = v);

    let submit = move || {
        if previewing || pending.get_untracked() {
            return;
        }
        attempted.set(true);
        server_error.set(String::new());
        if !errors.get_untracked().is_empty() {
            return;
        }
        let filled = details.get_untracked();
        pending.set(true);
        #[cfg(feature = "hydrate")]
        spawn_local(async move {
            let result = sign_with_agreement_link(token.get_value(), TERMS_VERSION.to_string(), filled)
                .await
                .map_err(err_text);
            pending.set(false);
            match result {
                Ok(signed) => {
                    read_aloud(false);
                    receipt.set(Some(signed));
                    let _ = window().scroll_to_with_x_and_y(0.0, 0.0);
                }
                Err(error) => server_error.set(error),
            }
        });
        #[cfg(not(feature = "hydrate"))]
        let _ = (filled, receipt);
    };

    let ready = move |expires_on: String| {
        view! {
            <main class="mx-auto grid max-w-[1120px] items-start gap-[18px] px-4 pb-8 pt-[18px] sm:px-8 sm:pb-14 sm:pt-9 lg:grid-cols-[minmax(0,1fr)_420px] lg:gap-10">
                <div class="flex flex-col gap-[18px] lg:gap-5">
                    {previewing.then(|| view! {
                        <p class="flex items-start gap-2 rounded-xl border border-[#8fc1ea] bg-[#f4f9fe] px-3.5 py-2.5 text-[14px] text-[#1a5d99]" role="note">
                            {icon(Icon::Info, "mt-[3px] h-4 w-4 flex-none")}
                            <span>
                                <b>"Staff preview. "</b>
                                "This is what the client sees when they open their link. Signing is turned off here, and no link was used or created."
                            </span>
                        </p>
                    })}
                    <div>
                        <h1 class="font-serif text-[28px] font-semibold leading-[1.15] sm:text-[36px]">"Sign your agreement"</h1>
                        <p class="mt-2 text-[16px]">
                            "Before we can start helping you, we need your signature on our service agreement. It takes about 3 minutes."
                        </p>
                    </div>
                    <p class="flex items-start gap-2 rounded-xl border border-slate-800 bg-sand-50 px-3.5 py-2.5 text-[13.5px]">
                        {icon(Icon::Lock, "mt-[3px] h-4 w-4 flex-none")}
                        <span>{format!("This private link is just for you. It works once and stops working on {expires_on}.")}</span>
                    </p>
                    <section aria-labelledby="sign-read-heading" class="flex flex-col gap-2.5">
                        <div class="flex items-center justify-between gap-2.5">
                            <h2 id="sign-read-heading" class="font-serif text-[22px] font-semibold">
                                <span class=STEP>"1"</span>"Read"
                            </h2>
                            <button
                                type="button"
                                class=format!("{BTN_SM} min-h-10")
                                aria-pressed=move || if listening.get() { "true" } else { "false" }
                                on:click=move |_| {
                                    let on = !listening.get_untracked();
                                    listening.set(on);
                                    read_aloud(on);
                                }
                            >
                                <svg class="h-4 w-4 flex-none" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                                    <path d="M4 9v6h4l5 4V5L8 9z"></path><path d="M16 9a4 4 0 0 1 0 6"></path><path d="M18.5 6.5a8 8 0 0 1 0 11"></path>
                                </svg>
                                {move || if listening.get() { "Stop" } else { "Listen" }}
                            </button>
                        </div>
                        <p class="text-[15px] text-slate-500">"The agreement in short:"</p>
                        <ul class="mt-1">
                            {SUMMARY
                                .iter()
                                .map(|(title, body)| view! {
                                    <li class="flex items-start gap-3 border-t border-sand-300 py-3">
                                        <span class="inline-flex h-7 w-7 flex-none items-center justify-center rounded-full bg-ok-50 text-ok-700">
                                            {icon(Icon::Check, "h-4 w-4")}
                                        </span>
                                        <span>
                                            <b class="block">{*title}</b>
                                            <span class="text-[15px] text-slate-500">{*body}</span>
                                        </span>
                                    </li>
                                })
                                .collect_view()}
                        </ul>
                        <details class="group rounded-[14px] border border-[#d9ccb8] bg-white">
                            <summary class="flex min-h-[52px] cursor-pointer list-none items-center justify-between gap-2.5 px-4 font-bold [&::-webkit-details-marker]:hidden">
                                "Read the full agreement"
                                <span class="text-[#8a7e72]">{icon(Icon::ChevronDown, "h-4 w-4 transition-transform group-open:rotate-180")}</span>
                            </summary>
                            <div class="apply-agreement px-4 pb-3.5 text-[15px] leading-[1.6]">
                                <AgreementWording />
                            </div>
                        </details>
                    </section>
                </div>
                <div class="flex flex-col gap-4 lg:sticky lg:top-6">
                    <form
                        class=format!("{CARD} px-5 py-5 sm:px-[26px] sm:py-6")
                        novalidate
                        aria-labelledby="sign-sign-heading"
                        on:submit=move |event| {
                            event.prevent_default();
                            submit();
                        }
                    >
                        <section class="flex flex-col gap-3.5">
                            <h2 id="sign-sign-heading" class="font-serif text-[22px] font-semibold">
                                <span class=STEP>"2"</span>"Sign"
                            </h2>
                            <div class="flex flex-col gap-1.5">
                                <label class=move || {
                                    let tone = if error_for(DetailsField::Consent).with(Option::is_some) {
                                        "border-2 border-danger-600 bg-danger-50"
                                    } else if details.with(|d| d.electronic_consent) {
                                        "border border-peach-300 bg-peach-100"
                                    } else {
                                        "border border-slate-700 bg-white"
                                    };
                                    format!("flex min-h-11 cursor-pointer items-start gap-2.5 rounded-xl px-3.5 py-3 {tone}")
                                }>
                                    <input
                                        id="sign-consent"
                                        type="checkbox"
                                        class="mt-px h-[22px] w-[22px] flex-none accent-primary-600"
                                        prop:checked=move || details.with(|d| d.electronic_consent)
                                        on:change=move |event| {
                                            let on = event_target_checked(&event);
                                            details.update(|d| d.electronic_consent = on);
                                        }
                                    />
                                    <span class="text-[14.5px] font-semibold">{CONSENT_CHECKBOX_LABEL}</span>
                                </label>
                                {move || error_for(DetailsField::Consent).get().map(|message| view! {
                                    <p class=ERRMSG>{icon(Icon::Warning, "mt-[3px] h-4 w-4 flex-none")}{message}</p>
                                })}
                            </div>
                            <NameField
                                id="sign-name"
                                label="Your full legal name"
                                hint=Some("The name on your ID, if you have one.")
                                max_chars=MAX_NAME_CHARS
                                value=legal_name
                                on_input=set_legal_name
                                error=error_for(DetailsField::LegalName)
                            />
                            <NameField
                                id="sign-signature"
                                label="Type your name again to sign"
                                hint=Some("This is your electronic signature. It counts the same as signing on paper.")
                                signature=true
                                max_chars=MAX_NAME_CHARS
                                value=signature
                                on_input=set_signature
                                error=error_for(DetailsField::Signature)
                            />
                            <details
                                class="group rounded-xl border border-slate-800 bg-sand-50"
                                prop:open=move || errors.with(|e| e.iter().any(|e| matches!(
                                    e.field,
                                    DetailsField::MinorName | DetailsField::GuardianRelationship | DetailsField::GuardianEmail
                                ))) || details.with(ClientAgreementDetails::has_minor_section)
                            >
                                <summary class="flex min-h-12 cursor-pointer list-none items-center justify-between px-3.5 font-semibold [&::-webkit-details-marker]:hidden">
                                    "Signing for a child?"
                                    <span class="text-[#8a7e72]">{icon(Icon::ChevronDown, "h-4 w-4 transition-transform group-open:rotate-180")}</span>
                                </summary>
                                <div class="flex flex-col gap-3 px-3.5 pb-3">
                                    <p class="text-[13.5px] text-slate-500">
                                        "Add the child's full legal name, your relationship to them and your email."
                                    </p>
                                    <NameField
                                        id="sign-minor-name"
                                        label="Child's full legal name"
                                        hint=None
                                        max_chars=MAX_NAME_CHARS
                                        value=minor_name
                                        on_input=set_minor_name
                                        error=error_for(DetailsField::MinorName)
                                    />
                                    <NameField
                                        id="sign-relationship"
                                        label="Your relationship to the child"
                                        hint=None
                                        input_type="text"
                                        max_chars=MAX_NAME_CHARS
                                        value=relationship
                                        on_input=set_relationship
                                        error=error_for(DetailsField::GuardianRelationship)
                                    />
                                    <NameField
                                        id="sign-guardian-email"
                                        label="Your email"
                                        hint=None
                                        input_type="email"
                                        max_chars=MAX_EMAIL_CHARS
                                        value=guardian_email
                                        on_input=set_guardian_email
                                        error=error_for(DetailsField::GuardianEmail)
                                    />
                                </div>
                            </details>
                            <p class="text-[13.5px] text-slate-500">
                                "The date and time are added when you sign. A Mommy's Heart staff member signs after you."
                            </p>
                            {move || {
                                let message = server_error.get();
                                (!message.is_empty()).then(|| view! {
                                    <p class=ERRMSG role="alert">{icon(Icon::Warning, "mt-[3px] h-4 w-4 flex-none")}{message}</p>
                                })
                            }}
                            <button
                                type="submit"
                                class=format!("{BTN_PRIMARY} min-h-[52px] w-full text-[16.5px]")
                                prop:disabled=move || previewing || pending.get()
                            >
                                {move || if pending.get() { "Signing\u{2026}" } else { "Sign agreement" }}
                            </button>
                        </section>
                    </form>
                    <QuestionsCard phone=phone lead="Questions, or want to sign by phone instead?" />
                    <p class="text-center text-[13.5px]">"If you're in danger right now, call 911."</p>
                </div>
            </main>
        }
        .into_any()
    };

    let call_button = move |primary: bool| {
        phone.get().map(|phone| {
            let class = if primary { BTN_PRIMARY } else { BTN };
            view! {
                <a href=format!("tel:{}", tel(&phone)) class=format!("{class} mt-3.5 min-h-[50px] w-full no-underline")>
                    {phone_icon("h-4 w-4 flex-none")}
                    {format!("Call {phone}")}
                </a>
            }
        })
    };

    view! {
        <SignChrome phone=phone>
            {move || {
                if let Some(signed) = receipt.get() {
                    let first = details.with_untracked(|d| {
                        d.legal_name.split_whitespace().next().unwrap_or_default().to_string()
                    });
                    let thanks = if first.is_empty() {
                        format!("Thank you. Signed on {}.", signed.signed_at)
                    } else {
                        format!("Thank you, {first}. Signed on {}.", signed.signed_at)
                    };
                    return view! {
                        <Outcome
                            tone="bg-ok-50 text-ok-700"
                            glyph=icon(Icon::Check, "h-[30px] w-[30px]").into_any()
                            title="You're all signed"
                            lead=thanks
                        >
                            <section class=format!("{CARD} px-5 py-[18px]")>
                                <h2 class="font-serif text-[20px] font-semibold">"What happens next"</h2>
                                <ol class="mt-1.5">
                                    {[
                                        "The Mommy's Heart team has been told you signed.",
                                        "Your signed copy is saved safely in your file with us.",
                                        "Someone from Mommy's Heart will be in touch about your next step.",
                                    ]
                                        .into_iter()
                                        .enumerate()
                                        .map(|(index, line)| view! {
                                            <li class="flex items-start gap-3 border-t border-sand-300 py-3 first:border-t-0">
                                                <span class="inline-flex h-[30px] w-[30px] flex-none items-center justify-center rounded-full bg-primary-600 text-[15px] font-bold text-white">{index + 1}</span>
                                                <span class="pt-[3px] text-[16px]">{line}</span>
                                            </li>
                                        })
                                        .collect_view()}
                                </ol>
                            </section>
                            <div class=format!("{CARD} px-[18px] py-4")>
                                <p class="font-bold">"Want your own copy?"</p>
                                <p class="mt-1 text-[13.5px] text-slate-500">
                                    "Ask the person helping you at Mommy's Heart. They can send it to you in a way that's safe for you."
                                </p>
                            </div>
                            <p class="text-center text-slate-500">"You can close this page now. This link won't open again."</p>
                            <QuestionsCard phone=phone lead="Questions?" />
                        </Outcome>
                    }
                    .into_any();
                }
                match status.get() {
                    None => view! {
                        <main class="mx-auto max-w-[560px] px-4 pt-9">
                            {move || {
                                let message = preview_error.get();
                                if message.is_empty() {
                                    view! { <p class=HINT role="status">"Loading\u{2026}"</p> }.into_any()
                                } else {
                                    view! { <p class=ERRMSG role="alert">{message}</p> }.into_any()
                                }
                            }}
                        </main>
                    }
                    .into_any(),
                    Some(LinkStatus::Ready { expires_on }) => ready(expires_on),
                    Some(LinkStatus::Used) => view! {
                        <Outcome
                            tone="bg-ok-50 text-ok-700"
                            glyph=icon(Icon::Check, "h-[30px] w-[30px]").into_any()
                            title="This agreement is already signed"
                            lead="This link was already used, so it can't be opened again. There's nothing else you need to do here."
                        >
                            <section class=format!("{CARD} px-5 py-[18px]")>
                                <h2 class="font-serif text-[20px] font-semibold">"Not sure you signed?"</h2>
                                <p class="mt-2 text-[16px]">
                                    "If you didn't sign it, or think someone else used your link, call us right away."
                                </p>
                                {move || call_button(false)}
                            </section>
                        </Outcome>
                    }
                    .into_any(),
                    Some(LinkStatus::Expired) => view! {
                        <Outcome
                            tone="bg-primary-100 text-[#7a4a06]"
                            glyph=icon(Icon::Clock, "h-[30px] w-[30px]").into_any()
                            title="This link has expired"
                            lead="Signing links stop working after 14 days, to keep your information safe."
                        >
                            <section class=format!("{CARD} px-5 py-[18px]")>
                                <h2 class="font-serif text-[20px] font-semibold">"What to do"</h2>
                                <p class="mt-2 text-[16px]">
                                    "Ask the person at Mommy's Heart who sent you this link for a new one."
                                </p>
                                {move || call_button(true)}
                                {move || phone.get().map(|phone| view! {
                                    <a href=format!("sms:{}", tel(&phone)) class=format!("{BTN} mt-2 min-h-[50px] w-full no-underline")>
                                        "Send a text"
                                    </a>
                                })}
                            </section>
                        </Outcome>
                    }
                    .into_any(),
                }
            }}
        </SignChrome>
    }
}

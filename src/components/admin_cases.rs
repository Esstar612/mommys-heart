//! The cases waiting for an admin to accept or decline them.

use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::components::A;

use crate::components::design::{
    icon, Icon, BTN, BTN_PRIMARY, BTN_SM, CARD, CARD_HEAD, CARD_PAD, FIELD, HINT, INPUT, LBL,
    SERIF_H1, SERIF_H2,
};
use crate::helpers::format::date_parts;
use crate::server_fns::capabilities::CasePreset;
use crate::server_fns::case_team::save_case_team;
use crate::server_fns::cases::{
    case_request_details, list_caseworkers, list_pending_case_requests, set_case_name,
    set_case_review_decision, CaseRequestInfo, Caseworker, PendingCaseRequest,
};
use crate::server_fns::err_text;
use crate::state::AppState;

pub fn short_date(stamp: &str) -> Option<String> {
    date_parts(stamp).map(|(month, day, _)| format!("{month} {day}"))
}

fn date_time(stamp: &str) -> String {
    let Some(date) = short_date(stamp) else {
        return stamp.to_string();
    };
    let Some((hour, minute)) = stamp
        .get(11..16)
        .and_then(|time| time.split_once(':'))
        .and_then(|(h, m)| Some((h.parse::<u32>().ok()?, m)))
    else {
        return date;
    };
    let (hour12, half) = match hour {
        0 => (12, "AM"),
        1..=11 => (hour, "AM"),
        12 => (12, "PM"),
        _ => (hour - 12, "PM"),
    };
    format!("{date}, {hour12}:{minute} {half}")
}

fn request_title(request: &PendingCaseRequest) -> String {
    if request.from_signup {
        format!("New signup: {}", request.case.owner_full_name())
    } else {
        format!("Case request: {}", request.case.name)
    }
}

fn request_source(from_signup: bool, owner: &str) -> String {
    if from_signup {
        "Applied online".to_string()
    } else {
        format!("From {owner}")
    }
}

#[derive(Clone, Copy)]
pub struct PendingRequests {
    pub items: RwSignal<Vec<PendingCaseRequest>>,
    pub loading: RwSignal<bool>,
    pub error: RwSignal<Option<String>>,
}

impl PendingRequests {
    pub fn load(reload: RwSignal<u32>) -> Self {
        let state = expect_context::<AppState>();
        let requests = Self {
            items: RwSignal::new(Vec::new()),
            loading: RwSignal::new(true),
            error: RwSignal::new(None),
        };
        let request_generation = RwSignal::new(0u64);
        Effect::new(move |_| {
            reload.track();
            if !state.has_operations_admin_permissions() {
                return;
            }
            requests.loading.set(true);
            request_generation.update(|generation| *generation += 1);
            let generation = request_generation.get_untracked();
            spawn_local(async move {
                let response = list_pending_case_requests().await;
                if request_generation.try_get_untracked() != Some(generation) {
                    return;
                }
                match response {
                    Ok(list) => {
                        // Keep the badge honest against what is on screen.
                        state.cases_pending_review.set(list.len() as i64);
                        let _ = requests.items.try_set(list);
                        let _ = requests.error.try_set(None);
                    }
                    Err(e) => {
                        let _ = requests.error.try_set(Some(err_text(e)));
                    }
                }
                let _ = requests.loading.try_set(false);
            });
        });
        requests
    }

    pub fn oldest(&self) -> Option<PendingCaseRequest> {
        self.items.with(|items| {
            items
                .iter()
                .filter(|request| request.requested_at.is_some())
                .min_by(|a, b| a.requested_at.cmp(&b.requested_at))
                .or(items.first())
                .cloned()
        })
    }
}

#[component]
pub fn CaseRequests(
    requests: PendingRequests,
    selected: RwSignal<Option<String>>,
) -> impl IntoView {
    move || {
        if let Some(msg) = requests.error.get() {
            return view! { <p class="text-sm text-rose-300">"Could not load case requests: " {msg}</p> }
                .into_any();
        }
        if requests.loading.get() && requests.items.with(Vec::is_empty) {
            return view! { <p class="text-sm text-slate-500">"Loading\u{2026}"</p> }.into_any();
        }
        let list = requests.items.get();
        if list.is_empty() {
            return view! {
                <p class="py-2 text-sm text-slate-400">"No case requests are waiting for review."</p>
            }
            .into_any();
        }
        view! {
            <ul class="mt-1.5">
                {list
                    .into_iter()
                    .map(|request| {
                        let title = request_title(&request);
                        let source = request_source(request.from_signup, &request.case.owner_full_name());
                        let date = request.requested_at.as_deref().and_then(short_date);
                        let case_id = request.case.id.clone();
                        let is_selected = {
                            let case_id = case_id.clone();
                            move || selected.get().as_deref() == Some(case_id.as_str())
                        };
                        view! {
                            <li class="border-t border-amber-500/20">
                                <button
                                    type="button"
                                    on:click=move |_| selected.set(Some(case_id.clone()))
                                    aria-current=move || is_selected().then_some("true")
                                    class="flex min-h-[52px] w-full items-center gap-2.5 px-1 py-2.5 text-left aria-[current=true]:font-bold"
                                >
                                    <span class="min-w-0 flex-1">
                                        <span class="block truncate text-[14.5px] font-semibold text-slate-200">{title}</span>
                                        <span class="text-[13.5px] text-slate-500">
                                            {source}
                                            {date.map(|date| format!(" \u{b7} {date}"))}
                                        </span>
                                    </span>
                                    {icon(Icon::ArrowRight, "h-4 w-4 shrink-0 text-slate-500")}
                                </button>
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        }
        .into_any()
    }
}

#[component]
pub fn CaseRequestReview(
    case_id: String,
    reload: RwSignal<u32>,
    on_open_full: Callback<()>,
) -> impl IntoView {
    let state = expect_context::<AppState>();
    let case_id = StoredValue::new(case_id);
    let details = RwSignal::new(None::<Result<Option<CaseRequestInfo>, String>>);
    let caseworkers = RwSignal::new(Vec::<Caseworker>::new());
    let name = RwSignal::new(String::new());
    let assignee = RwSignal::new(String::new());
    let saving = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let declining = RwSignal::new(false);
    let reason = RwSignal::new(String::new());

    Effect::new(move |_| {
        reload.track();
        spawn_local(async move {
            let result = case_request_details(case_id.get_value())
                .await
                .map_err(err_text);
            if let Ok(Some(info)) = &result {
                let _ = name.try_set(info.case.name.clone());
            }
            let _ = details.try_set(Some(result));
        });
    });
    Effect::new(move |_| {
        spawn_local(async move {
            if let Ok(list) = list_caseworkers().await {
                let _ = caseworkers.try_set(list);
            }
        });
    });

    let finish = move |message: Option<String>| {
        let _ = saving.try_set(false);
        let _ = error.try_set(message);
        reload.update(|r| *r += 1);
        state.refresh_badges();
    };

    let accept = move |_| {
        let Some(Ok(Some(info))) = details.get_untracked() else {
            return;
        };
        let new_name = name.get_untracked().trim().to_string();
        if new_name.is_empty() {
            error.set(Some("Give the case a name.".to_string()));
            return;
        }
        let rename = (new_name != info.case.name).then_some(new_name);
        let assign = Some(assignee.get_untracked()).filter(|id| !id.is_empty());
        saving.set(true);
        error.set(None);
        spawn_local(async move {
            let id = case_id.get_value();
            if let Err(e) = set_case_review_decision(id.clone(), true, String::new()).await {
                let _ = error.try_set(Some(err_text(e)));
                let _ = saving.try_set(false);
                return;
            }
            let mut problems = Vec::new();
            if let Some(new_name) = rename {
                if let Err(e) = set_case_name(id.clone(), new_name).await {
                    problems.push(format!("The case was accepted but not renamed: {}", err_text(e)));
                }
            }
            if let Some(user_id) = assign {
                let change = vec![(user_id, Some(CasePreset::Manager.capabilities()))];
                if let Err(e) = save_case_team(id, change, String::new()).await {
                    problems.push(format!("The case was accepted but not assigned: {}", err_text(e)));
                }
            }
            finish((!problems.is_empty()).then(|| problems.join(" ")));
        });
    };

    let confirm_decline = move |_| {
        let text = reason.get_untracked().trim().to_string();
        if text.is_empty() {
            error.set(Some(
                "Please give a reason so the client knows why.".to_string(),
            ));
            return;
        }
        saving.set(true);
        error.set(None);
        spawn_local(async move {
            match set_case_review_decision(case_id.get_value(), false, text).await {
                Ok(()) => finish(None),
                Err(e) => {
                    let _ = error.try_set(Some(err_text(e)));
                    let _ = saving.try_set(false);
                }
            }
        });
    };

    let row = |label: &'static str, value: AnyView| {
        view! {
            <div class="grid grid-cols-1 gap-1 border-t border-sand-300 py-2.5 first:border-t-0 sm:grid-cols-[170px_minmax(0,1fr)] sm:gap-3">
                <dt class="text-slate-500">{label}</dt>
                <dd>{value}</dd>
            </div>
        }
    };

    move || {
        let info = match details.get() {
            None => return view! { <p class="text-sm text-slate-500">"Loading request\u{2026}"</p> }.into_any(),
            Some(Err(message)) => {
                return view! { <p class="text-sm text-rose-300" role="alert">{message}</p> }.into_any()
            }
            Some(Ok(None)) => {
                return view! { <p class="text-sm text-slate-400">"Case not found."</p> }.into_any()
            }
            Some(Ok(Some(info))) => info,
        };
        let first = if info.client_first_name.trim().is_empty() {
            "the client".to_string()
        } else {
            info.client_first_name.clone()
        };
        let heading = if info.from_signup {
            info.case.owner_full_name()
        } else {
            info.case.name.clone()
        };
        let source = request_source(info.from_signup, &info.case.owner_full_name());
        let when = info.requested_at.as_deref().map(date_time);
        let possible_match = info.possible_match.clone().map(|found| {
            let reasons = found.reasons.join(", ");
            view! {
                <div role="note" class="flex items-start gap-3 rounded-2xl border border-amber-500/40 bg-amber-500/10 px-4 py-3.5">
                    {icon(Icon::Warning, "mt-0.5 h-4 w-4 shrink-0 text-amber-300")}
                    <span class="flex-1">
                        <span class="block font-bold text-slate-200">
                            "Possible match: contact \u{201c}" {found.name} "\u{201d}"
                        </span>
                        <span class="text-[13.5px] text-slate-500">
                            {reasons} ". Check before accepting so you don't create a second record."
                        </span>
                    </span>
                    <A href=format!("/contacts/{}", found.contact_id) attr:class=BTN_SM>"Compare"</A>
                </div>
            }
        });
        let mut facts = Vec::new();
        if !info.phone.trim().is_empty() {
            facts.push(row("Phone", info.phone.clone().into_any()));
        }
        if !info.email.trim().is_empty() {
            facts.push(row("Email", info.email.clone().into_any()));
        }
        if !info.services.is_empty() {
            let pills = info
                .services
                .iter()
                .map(|service| view! {
                    <span class="mr-1.5 mb-1.5 inline-flex rounded-full bg-sand-200 px-[11px] py-[3px] text-[13px] font-semibold text-ink-600">
                        {service.clone()}
                    </span>
                })
                .collect_view();
            facts.push(row("Support needed", view! { <div>{pills}</div> }.into_any()));
        }
        if !info.summary.trim().is_empty() {
            facts.push(row(
                "In their words",
                format!("\u{201c}{}\u{201d}", info.summary.trim()).into_any(),
            ));
        }
        let has_facts = !facts.is_empty();
        let hint = format!(
            "Accepting opens the case, renames it if you changed the name, assigns the caseworker you pick as a manager, and emails the people on the case, including {first}, that it was accepted and the case team will be in touch."
        );

        view! {
            <div class="flex flex-col gap-5">
                <div>
                    <p class="flex flex-wrap items-center gap-2">
                        <span class="inline-flex items-center gap-1.5 rounded-full bg-amber-500/15 px-[11px] py-[3px] text-[13px] font-semibold text-amber-300">
                            "Pending case request"
                        </span>
                        <span class="text-[13.5px] text-slate-500">
                            {source} {when.map(|when| format!(" \u{b7} {when}"))}
                        </span>
                    </p>
                    <h2 class=format!("mt-2.5 {SERIF_H1}")>{heading}</h2>
                </div>
                {possible_match}
                <section class=format!("{CARD} {CARD_PAD}")>
                    <div class=CARD_HEAD>
                        <h3 class=SERIF_H2>{format!("What {first} told us")}</h3>
                        <button type="button" on:click=move |_| on_open_full.run(()) class="text-[13.5px] font-semibold text-primary-300 hover:text-primary-800">
                            "Open full application"
                        </button>
                    </div>
                    {if has_facts {
                        view! { <dl class="mt-1.5">{facts}</dl> }.into_any()
                    } else {
                        view! { <p class="mt-3 text-sm text-slate-500">"Nothing was recorded with this request."</p> }.into_any()
                    }}
                </section>
                <section class=format!("{CARD} {CARD_PAD}")>
                    <div class=CARD_HEAD>
                        <h3 class=SERIF_H2>"Accept or decline"</h3>
                    </div>
                    <div class="mt-4 grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                        <div class=FIELD>
                            <label class=LBL for="request-case-name">"Case name"</label>
                            <input
                                id="request-case-name"
                                class=INPUT
                                prop:value=move || name.get()
                                on:input=move |ev| name.set(event_target_value(&ev))
                            />
                        </div>
                        <div class=FIELD>
                            <label class=LBL for="request-caseworker">"Assign caseworker"</label>
                            <select
                                id="request-caseworker"
                                class=INPUT
                                on:change=move |ev| assignee.set(event_target_value(&ev))
                            >
                                <option value="" selected=move || assignee.get().is_empty()>"Don\u{2019}t assign yet"</option>
                                {move || caseworkers.get().into_iter().map(|worker| {
                                    let id = worker.id.clone();
                                    let plural = if worker.open_cases == 1 { "" } else { "s" };
                                    view! {
                                        <option value=worker.id selected=move || assignee.get() == id>
                                            {format!("{} ({} open case{plural})", worker.name, worker.open_cases)}
                                        </option>
                                    }
                                }).collect_view()}
                            </select>
                        </div>
                    </div>
                    <p class=format!("mt-2.5 {HINT}")>{hint}</p>
                    {move || error.get().map(|msg| view! {
                        <p class="mt-2 text-sm text-rose-300" role="alert">{msg}</p>
                    })}
                    <Show when=move || declining.get()>
                        <div class="mt-3.5 space-y-2">
                            <label for="request-decline-reason" class=LBL>"Reason (shown to the client)"</label>
                            <textarea
                                id="request-decline-reason"
                                rows="2"
                                class=INPUT
                                placeholder="e.g. Outside our service area; referred to Lakeside Legal Aid."
                                prop:disabled=move || saving.get()
                                prop:value=move || reason.get()
                                on:input=move |ev| reason.set(event_target_value(&ev))
                            ></textarea>
                        </div>
                    </Show>
                    <div class="mt-3.5 flex flex-wrap justify-between gap-2">
                        {move || if declining.get() {
                            view! {
                                <div class="flex gap-2">
                                    <button type="button" class=BTN prop:disabled=move || saving.get() on:click=confirm_decline>
                                        {move || if saving.get() { "Saving\u{2026}" } else { "Confirm decline" }}
                                    </button>
                                    <button
                                        type="button"
                                        class=BTN
                                        on:click=move |_| {
                                            declining.set(false);
                                            error.set(None);
                                        }
                                    >
                                        "Cancel"
                                    </button>
                                </div>
                            }
                            .into_any()
                        } else {
                            view! {
                                <button type="button" class=BTN prop:disabled=move || saving.get() on:click=move |_| declining.set(true)>
                                    "Decline and choose a reason"
                                </button>
                            }
                            .into_any()
                        }}
                        <Show when=move || !declining.get()>
                            <button type="button" class=BTN_PRIMARY prop:disabled=move || saving.get() on:click=accept>
                                {move || if saving.get() { "Saving\u{2026}" } else { "Accept and create case" }}
                            </button>
                        </Show>
                    </div>
                </section>
            </div>
        }
        .into_any()
    }
}

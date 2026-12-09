use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::components::A;
use leptos_router::hooks::{use_navigate, use_params_map};

use crate::components::case_closing::{ReferralStatusEditor, PANEL_INPUT};
use crate::components::case_tabs::CaseTab;
use crate::components::closing_notes::closing_note_href;
use crate::components::design::{
    icon, Icon, PageHeader, StatusPill, Tone, BTN, BTN_PRIMARY, BTN_SM, CARD, CARD_HEAD, FIELD,
    HINT, INPUT, LBL, MUTED, ROWLINE, SERIF_H1, SERIF_H2,
};
use crate::components::guard::require_login;
use crate::components::layout::Layout;
use crate::components::legal_memos::ERRTEXT;
use crate::components::loading::Loading;
use crate::helpers::format::{date_long, first_name};
use crate::server_fns::case_closing::{
    keep_case_pending, load_close_state, save_close_outcome, tracked_referrals, CloseState,
    HowTold, ReferralInput, TrackedReferral,
};
use crate::server_fns::cases::CaseStatus;
use crate::server_fns::closing_notes::CloseOutcome;
use crate::server_fns::err_text;
use crate::server_fns::organizations::search_active_organizations;
use crate::state::{today, AppState};

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Outcome(CloseOutcome),
    Pending,
}

impl Choice {
    fn label(self) -> &'static str {
        match self {
            Choice::Outcome(outcome) => outcome.label(),
            Choice::Pending => "Pending",
        }
    }

    fn description(self, awaiting_review: bool) -> &'static str {
        match self {
            Choice::Outcome(outcome) => outcome.description(),
            Choice::Pending if awaiting_review => {
                "No decision yet. The case stays awaiting review with a review date."
            }
            Choice::Pending => "No decision yet. The case stays open with a review date.",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Choice::Outcome(outcome) => outcome.slug(),
            Choice::Pending => "pending",
        }
    }
}

fn choices(awaiting_review: bool, can_review: bool) -> Vec<Choice> {
    CloseOutcome::ALL
        .iter()
        .copied()
        .filter(|o| !(awaiting_review && *o == CloseOutcome::ServicesCompleted))
        .map(Choice::Outcome)
        .chain(can_review.then_some(Choice::Pending))
        .collect()
}

fn discarded_by_pending(state: &CloseState) -> Vec<String> {
    let mut items = Vec::new();
    if let Some(referral) = state.pending_referral() {
        items.push(format!("The referral to {}", referral.provider_name));
    }
    if !state.draft_note_id.is_empty() {
        items.push(format!("The closing note draft by {}", state.draft_author));
    }
    items
}

fn consent_slug(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "yes",
        Some(false) => "no",
        None => "",
    }
}

#[component]
pub fn CloseCasePage() -> impl IntoView {
    let state = expect_context::<AppState>();
    let params = use_params_map();
    let navigate = StoredValue::new_local(use_navigate());
    let case_id = StoredValue::new(params.read_untracked().get("case_id").unwrap_or_default());

    let close_state = RwSignal::new(None::<CloseState>);
    let loading = RwSignal::new(true);
    let load_error = RwSignal::new(String::new());
    let tracked = RwSignal::new(Vec::<TrackedReferral>::new());
    let tracked_error = RwSignal::new(String::new());
    let tracked_loading = RwSignal::new(true);

    let choice = RwSignal::new(None::<Choice>);
    let organization_id = RwSignal::new(String::new());
    let provider_name = RwSignal::new(String::new());
    let provider_detail = RwSignal::new(String::new());
    let referred_on = RwSignal::new(today());
    let how_told = RwSignal::new(String::new());
    let consent = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let track = RwSignal::new(true);
    let follow_up_on = RwSignal::new(String::new());
    let assignee_id = RwSignal::new(String::new());
    let review_on = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let confirming_pending = RwSignal::new(false);

    Effect::new(move |_| {
        if !state.is_authenticated() {
            return;
        }
        let id = case_id.get_value();
        spawn_local(async move {
            match load_close_state(id).await {
                Ok(loaded) => {
                    let _ = choice.try_set(loaded.draft_outcome.map(Choice::Outcome));
                    match loaded.assignees.first() {
                        Some(first) => {
                            let _ = assignee_id.try_set(first.id.clone());
                        }
                        None => {
                            let _ = track.try_set(false);
                        }
                    }
                    if let Some(referral) = loaded.pending_referral() {
                        let _ = organization_id.try_set(referral.organization_id.clone());
                        let _ = provider_name.try_set(referral.provider_name.clone());
                        let _ = provider_detail.try_set(referral.provider_detail.clone());
                        let _ = referred_on.try_set(referral.referred_on.clone());
                        let _ = how_told.try_set(referral.how_told.slug().to_string());
                        let _ =
                            consent.try_set(consent_slug(referral.client_consented).to_string());
                        let _ = note.try_set(referral.note.clone());
                        let _ = track.try_set(referral.track);
                        let _ = follow_up_on.try_set(referral.follow_up_on.clone());
                        if !referral.follow_up_assignee_id.is_empty() {
                            let _ = assignee_id.try_set(referral.follow_up_assignee_id.clone());
                        }
                    }
                    let _ = close_state.try_set(Some(loaded));
                }
                Err(e) => {
                    let _ = load_error.try_set(err_text(e));
                }
            }
            let _ = loading.try_set(false);
            match tracked_referrals().await {
                Ok(list) => {
                    let _ = tracked.try_set(list);
                }
                Err(e) => {
                    let _ = tracked_error.try_set(err_text(e));
                }
            }
            let _ = tracked_loading.try_set(false);
        });
    });

    let save = Callback::new(move |_: ()| {
        if busy.get_untracked() {
            return;
        }
        let Some(picked) = choice.get_untracked() else {
            error.set("Choose an outcome.".to_string());
            return;
        };
        busy.set(true);
        error.set(String::new());
        let id = case_id.get_value();
        let review = (review_on.get_untracked(), assignee_id.get_untracked());
        let expected = close_state.with_untracked(|s| {
            s.as_ref()
                .map(|s| {
                    (
                        s.draft_note_id.clone(),
                        s.pending_referral()
                            .map(|r| r.id.clone())
                            .unwrap_or_default(),
                    )
                })
                .unwrap_or_default()
        });
        let referral = ReferralInput {
            organization_id: organization_id.get_untracked(),
            provider_name: provider_name.get_untracked(),
            referred_on: referred_on.get_untracked(),
            how_told: HowTold::from_slug(&how_told.get_untracked()),
            client_consented: match consent.get_untracked().as_str() {
                "yes" => Some(true),
                "no" => Some(false),
                _ => None,
            },
            note: note.get_untracked(),
            track: track.get_untracked(),
            follow_up_on: follow_up_on.get_untracked(),
            follow_up_assignee_id: assignee_id.get_untracked(),
        };
        spawn_local(async move {
            let result = match picked {
                Choice::Pending => {
                    keep_case_pending(id.clone(), review.0, review.1, expected.0, expected.1)
                        .await
                        .map(|()| CaseTab::Closing.href(&id))
                }
                Choice::Outcome(outcome) => {
                    let referral = outcome.is_referral().then_some(referral);
                    save_close_outcome(id.clone(), outcome, referral)
                        .await
                        .map(|note_id| closing_note_href(&id, &note_id))
                }
            };
            match result {
                Ok(href) => {
                    navigate.try_with_value(|go| go(&href, Default::default()));
                }
                Err(e) => {
                    let _ = busy.try_set(false);
                    let _ = confirming_pending.try_set(false);
                    let _ = error.try_set(err_text(e));
                }
            }
        });
    });

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        let discards = close_state
            .with_untracked(|s| s.as_ref().map(discarded_by_pending).unwrap_or_default());
        if choice.get_untracked() == Some(Choice::Pending) && !discards.is_empty() {
            error.set(String::new());
            confirming_pending.set(true);
            return;
        }
        save.run(());
    };

    let confirm_shown = move || confirming_pending.get() && choice.get() == Some(Choice::Pending);
    let is_referral =
        Memo::new(move |_| matches!(choice.get(), Some(Choice::Outcome(o)) if o.is_referral()));
    let client_first = move || {
        close_state
            .with(|s| s.as_ref().map(|s| first_name(&s.client_name)))
            .unwrap_or_else(|| "the client".to_string())
    };

    let awaiting =
        move || close_state.with(|s| s.as_ref().is_some_and(CloseState::awaiting_review));
    let can_review =
        move || close_state.with(|s| s.as_ref().is_some_and(|s| !s.assignees.is_empty()));
    let outcome_cards = move |awaiting: bool, can_review: bool| {
        choices(awaiting, can_review)
            .into_iter()
            .map(|option| {
                let selected = move || choice.get() == Some(option);
                let tracks = matches!(option, Choice::Outcome(o) if o.is_referral());
                view! {
                    <label class=move || {
                        format!(
                            "flex cursor-pointer items-start gap-2.5 rounded-xl px-3.5 py-3 has-[:focus-visible]:outline has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-info-600 {}",
                            if selected() {
                                "border-2 border-primary-600 bg-peach-100"
                            } else {
                                "border border-slate-700 bg-white"
                            },
                        )
                    }>
                        <input
                            type="radio"
                            name="close-outcome"
                            value=option.slug()
                            class="mt-px h-5 w-5 flex-none accent-primary-600"
                            prop:checked=selected
                            on:change=move |_| {
                                choice.set(Some(option));
                                confirming_pending.set(false);
                            }
                        />
                        <span class="min-w-0">
                            <span class="block font-bold">{option.label()}</span>
                            <span class=format!("block {HINT}")>{option.description(awaiting)}</span>
                            {tracks.then(|| view! {
                                <span class="mt-1 inline-flex rounded-full bg-info-50 px-2 text-[12px] font-semibold leading-5 text-info-700">
                                    "We keep tracking the connection"
                                </span>
                            })}
                        </span>
                    </label>
                }
            })
            .collect_view()
    };

    let assignee_options = move || {
        close_state
            .get()
            .map(|s| s.assignees)
            .unwrap_or_default()
            .into_iter()
            .map(|a| {
                let id = a.id.clone();
                view! { <option value=a.id selected=move || assignee_id.get() == id>{a.name}</option> }
            })
            .collect_view()
    };

    let referral_block = move || {
        if !is_referral.get() {
            return ().into_any();
        }
        let client = client_first();
        view! {
            <div class="mt-4 flex flex-col gap-3 rounded-2xl border border-peach-200 bg-peach-50 px-[18px] py-4">
                <p class="font-bold">{format!("Who {client} is being referred to")}</p>
                <ProviderPicker organization_id provider_name provider_detail />
                <div class="grid gap-3 sm:grid-cols-2">
                    <div class=FIELD>
                        <label for="referred-on" class=LBL>"Date"</label>
                        <input id="referred-on" type="date" class=INPUT bind:value=referred_on />
                    </div>
                    <div class=FIELD>
                        <label for="how-told" class=LBL>{format!("How {client} was told")}</label>
                        <select id="how-told" class=INPUT bind:value=how_told>
                            <option value="">"Choose one"</option>
                            {HowTold::ALL.iter().map(|h| view! { <option value=h.slug()>{h.label()}</option> }).collect_view()}
                        </select>
                    </div>
                    <div class=FIELD>
                        <label for="referral-consent" class=LBL>{format!("Did {client} agree to the referral?")}</label>
                        <select id="referral-consent" class=INPUT bind:value=consent>
                            <option value="">"Not recorded"</option>
                            <option value="yes">"Yes"</option>
                            <option value="no">"No"</option>
                        </select>
                    </div>
                    <div class=FIELD>
                        <label for="referral-note" class=LBL>"Note"</label>
                        <input id="referral-note" class=INPUT bind:value=note />
                    </div>
                </div>
                <div class="rounded-xl border border-info-200 bg-info-25 px-3.5 py-3">
                    <label class="flex items-center gap-2 font-bold">
                        <input type="checkbox" class="h-[18px] w-[18px] accent-info-600" bind:checked=track prop:disabled=move || !can_review() />
                        "Keep tracking after the case closes"
                    </label>
                    <Show when=move || !can_review()>
                        <p class=format!("mt-1 {HINT}")>"Tracking needs someone on this case who can add notes to take the follow-up task."</p>
                    </Show>
                    <Show when=move || track.get()>
                        <p class="mt-1.5 flex flex-wrap items-center gap-x-1.5 gap-y-2 text-[13.5px]">
                            "A follow-up task goes to"
                            <label for="follow-up-who" class="sr-only">"Who follows up"</label>
                            <select id="follow-up-who" class=PANEL_INPUT bind:value=assignee_id>{assignee_options}</select>
                            "on"
                            <label for="follow-up-on" class="sr-only">"Follow-up date"</label>
                            <input id="follow-up-on" type="date" min=today() class=PANEL_INPUT bind:value=follow_up_on />
                            {format!("to ask whether {} connected with them.", client_first())}
                        </p>
                    </Show>
                </div>
            </div>
        }
        .into_any()
    };

    let pending_block = move || {
        if choice.get() != Some(Choice::Pending) {
            return ().into_any();
        }
        view! {
            <div class="mt-4 grid gap-3 rounded-2xl border border-slate-800 bg-sand-50 px-[18px] py-4 sm:grid-cols-2">
                <p class="font-bold sm:col-span-2">"Set a review date"</p>
                <div class=FIELD>
                    <label for="review-who" class=LBL>"Who reviews it"</label>
                    <select id="review-who" class=INPUT bind:value=assignee_id>{assignee_options}</select>
                </div>
                <div class=FIELD>
                    <label for="review-on" class=LBL>"Review date"</label>
                    <input id="review-on" type="date" min=today() class=INPUT bind:value=review_on />
                </div>
                <p class=format!("{HINT} sm:col-span-2")>
                    {move || if awaiting() {
                        "The case stays awaiting review. A task goes on the case plan for the review."
                    } else {
                        "The case stays open. A task goes on the case plan for the review."
                    }}
                </p>
            </div>
        }
        .into_any()
    };

    let tracked_panel = move || {
        if tracked_loading.get() {
            return view! { <p class=format!("mt-3 {HINT}")>"Loading\u{2026}"</p> }.into_any();
        }
        if !tracked_error.get().is_empty() {
            return view! { <p class=format!("mt-3 {ERRTEXT}") role="alert">{tracked_error.get()}</p> }.into_any();
        }
        let list = tracked.get();
        if list.is_empty() {
            return view! { <p class=format!("mt-3 {HINT}")>"No outside referrals are being tracked."</p> }.into_any();
        }
        view! {
            <ul class="mt-1">
                {list.into_iter().map(|r| {
                    let detail = format!(
                        "{} \u{b7} {} \u{b7} closed {}",
                        r.kind.label(),
                        r.provider_name,
                        date_long(&r.tracking_started_on)
                    );
                    view! {
                        <li class=format!("{ROWLINE} flex-wrap")>
                            <span class="min-w-0 flex-[1_1_220px]">
                                <span class="block font-semibold">{r.client_name.clone()}</span>
                                <span class=HINT>{detail}</span>
                            </span>
                            <ReferralStatusEditor referral_id=r.id status=r.status note=r.status_note can_update=r.can_update />
                        </li>
                    }
                }).collect_view()}
            </ul>
        }
        .into_any()
    };

    let aside = move || {
        view! {
            <aside class="flex min-w-0 flex-col gap-3.5">
                <section class=format!("{CARD} px-5 pt-[18px] pb-[18px]") aria-labelledby="tracked-h">
                    <div class="-mx-5 border-b border-slate-800 px-5 pb-3">
                        <h2 id="tracked-h" class="font-serif text-[18px] font-semibold">"Outside referrals still tracked"</h2>
                    </div>
                    <p class=format!("mt-2.5 {HINT}")>
                        "Closed cases stay on this list until the client connects or we learn they didn't."
                    </p>
                    {tracked_panel}
                </section>
            </aside>
        }
    };

    require_login(state, move || {
        view! {
            <Layout title="Close or decline this case".to_string() hide_heading=true>
                <div class="mx-auto flex max-w-[1240px] flex-col gap-[18px]">
                    {move || {
                        if loading.get() {
                            return view! { <div class=format!("{CARD} p-6")><Loading label="Loading\u{2026}" /></div> }.into_any();
                        }
                        if !load_error.get().is_empty() {
                            return view! {
                                <A href="/cases" attr:class=BTN_SM>"Back to cases"</A>
                                <p class=ERRTEXT role="alert">{load_error.get()}</p>
                            }
                            .into_any();
                        }
                        let Some(loaded) = close_state.get() else {
                            return ().into_any();
                        };
                        let closing_href = CaseTab::Closing.href(&loaded.case_id);
                        let subtitle = format!("Client: {} \u{b7} {}", loaded.client_name, loaded.status.label());
                        let header = view! {
                            <PageHeader back_href=closing_href.clone() back_label=format!("{} \u{b7} Closing", loaded.case_name)>
                                <h1 class=SERIF_H1>"Close or decline this case"</h1>
                                <p class=format!("mt-0.5 {MUTED}")>{subtitle}</p>
                            </PageHeader>
                        };
                        let awaiting = loaded.awaiting_review();
                        let can_review = !loaded.assignees.is_empty();
                        let keep_word = if awaiting { "Keep awaiting review" } else { "Keep open" };
                        let main = if loaded.can_start_closing() {
                            let next_label = move || match choice.get() {
                                Some(Choice::Pending) => format!("{keep_word} and set review"),
                                _ => "Next: closing note".to_string(),
                            };
                            let draft_hint = (!loaded.draft_note_id.is_empty()).then(|| view! {
                                <p class=format!("mt-3 {HINT}")>
                                    {format!("There is a closing note draft by {}. Saving changes its outcome.", loaded.draft_author)}
                                </p>
                            });
                            let finish_hint = if awaiting {
                                "Step 1 of 2. This case is awaiting review, so finalizing the closing note declines it. The reason the client sees goes in the note."
                            } else {
                                "Step 1 of 2. The case closes and referral tracking starts when the closing note is finalized."
                            };
                            view! {
                                <form on:submit=submit class=format!("{CARD} min-w-0 px-[22px] pt-5 pb-[22px]") aria-labelledby="outcome-h">
                                    <div class=CARD_HEAD>
                                        <h2 id="outcome-h" class=SERIF_H2>"Outcome"</h2>
                                        <StatusPill label="Used in reports" tone=Tone::Sand small=true />
                                    </div>
                                    <fieldset class="mt-3.5">
                                        <legend class="sr-only">"Outcome"</legend>
                                        <div class="grid gap-2 sm:grid-cols-2">{outcome_cards(awaiting, can_review)}</div>
                                    </fieldset>
                                    {(!can_review).then(|| view! {
                                        <p class=format!("mt-2 {HINT}")>"Pending isn't offered: nobody on this case can add notes, so nobody could take the review task."</p>
                                    })}
                                    {referral_block}
                                    {pending_block}
                                    {draft_hint}
                                    <Show when=move || !error.get().is_empty()>
                                        <p class=format!("mt-4 {ERRTEXT}") role="alert">{move || error.get()}</p>
                                    </Show>
                                    <Show when=confirm_shown>
                                        <div role="alertdialog" aria-labelledby="discard-h" aria-describedby="discard-list" class="mt-4 rounded-2xl border border-peach-200 bg-peach-50 px-5 py-4">
                                            <p id="discard-h" class="font-bold">{if awaiting { "Keep the case awaiting review and discard the closing draft?" } else { "Keep the case open and discard the closing draft?" }}</p>
                                            <ul id="discard-list" class="mt-1 list-disc pl-6 text-[14px]">
                                                {move || close_state.with(|s| s.as_ref().map(discarded_by_pending).unwrap_or_default())
                                                    .into_iter()
                                                    .map(|item| view! { <li>{item}</li> })
                                                    .collect_view()}
                                            </ul>
                                            <p class="mt-1 text-[14px]">"These are deleted when you set the review."</p>
                                            <div class="mt-3 flex flex-wrap gap-2">
                                                <button type="button" class=BTN prop:disabled=move || busy.get() on:click=move |_| confirming_pending.set(false)>"Cancel"</button>
                                                <button type="button" class=BTN_PRIMARY prop:disabled=move || busy.get() on:click=move |_| save.run(())>
                                                    {move || if busy.get() { "Saving\u{2026}".to_string() } else { format!("Discard and {}", keep_word.to_lowercase()) }}
                                                </button>
                                            </div>
                                        </div>
                                    </Show>
                                    <div class="mt-[18px] flex flex-wrap gap-2">
                                        <Show when=move || !confirm_shown()>
                                            <button type="submit" class=BTN_PRIMARY prop:disabled=move || busy.get()>
                                                {move || if busy.get() { "Saving\u{2026}".to_string() } else { next_label() }}
                                                {icon(Icon::ArrowRight, "h-4 w-4 flex-none")}
                                            </button>
                                        </Show>
                                        <A href=closing_href.clone() attr:class=BTN>"Cancel"</A>
                                    </div>
                                    <p class=format!("mt-3 {HINT}")>{finish_hint}</p>
                                </form>
                            }
                            .into_any()
                        } else {
                            let message = match loaded.status {
                                _ if loaded.can_close => "You can close this case, but you can't write its closing note. Ask someone who can add notes on this case to start it.".to_string(),
                                CaseStatus::PendingReview => "Only an operations admin can decline a case awaiting review.".to_string(),
                                CaseStatus::Open | CaseStatus::Monitor => "You don't have permission to close this case.".to_string(),
                                other => format!("This case is {} and can't be closed again.", other.label().to_lowercase()),
                            };
                            view! { <section class=format!("{CARD} px-[22px] py-5")><p class=MUTED>{message}</p></section> }.into_any()
                        };
                        view! {
                            {header}
                            <div class="grid grid-cols-1 items-start gap-[22px] lg:grid-cols-[minmax(0,1fr)_380px]">
                                {main}
                                {aside()}
                            </div>
                        }
                        .into_any()
                    }}
                </div>
            </Layout>
        }
        .into_any()
    })
}

#[component]
fn ProviderPicker(
    organization_id: RwSignal<String>,
    provider_name: RwSignal<String>,
    provider_detail: RwSignal<String>,
) -> impl IntoView {
    let can_search = expect_context::<AppState>().has_information_management_access();
    let results = RwSignal::new(Vec::<(String, String)>::new());
    let open = RwSignal::new(false);
    let active = RwSignal::new(None::<usize>);
    let search_error = RwSignal::new(String::new());
    let generation = RwSignal::new(0u32);

    let search = move |query: String| {
        generation.update(|g| *g += 1);
        let mine = generation.get_untracked();
        active.set(None);
        if !can_search || query.trim().len() < 2 {
            results.set(Vec::new());
            return;
        }
        set_timeout(
            move || {
                if generation.try_get_untracked() != Some(mine) {
                    return;
                }
                spawn_local(async move {
                    let found = search_active_organizations(query).await;
                    if generation.try_get_untracked() != Some(mine) {
                        return;
                    }
                    match found {
                        Ok(list) => {
                            let _ = search_error.try_set(String::new());
                            let _ =
                                results.try_set(list.into_iter().map(|o| (o.id, o.name)).collect());
                        }
                        Err(e) => {
                            let _ = search_error.try_set(err_text(e));
                        }
                    }
                });
            },
            std::time::Duration::from_millis(300),
        );
    };

    let pick = move |index: usize| {
        let Some((id, name)) = results.with_untracked(|r| r.get(index).cloned()) else {
            return;
        };
        organization_id.set(id);
        provider_name.set(name);
        provider_detail.set(String::new());
        results.set(Vec::new());
        active.set(None);
        open.set(false);
    };

    let expanded = move || open.get() && !results.with(Vec::is_empty);

    let keydown = move |ev: leptos::ev::KeyboardEvent| {
        let count = results.with_untracked(Vec::len);
        let shown = open.get_untracked() && count > 0;
        match ev.key().as_str() {
            "ArrowDown" if count > 0 => {
                ev.prevent_default();
                open.set(true);
                active.update(|a| *a = Some(a.map_or(0, |i| (i + 1) % count)));
            }
            "ArrowUp" if count > 0 => {
                ev.prevent_default();
                open.set(true);
                active.update(|a| *a = Some(a.map_or(count - 1, |i| (i + count - 1) % count)));
            }
            "Enter" if shown => {
                ev.prevent_default();
                if let Some(index) = active.get_untracked() {
                    pick(index);
                }
            }
            "Escape" if shown => {
                ev.prevent_default();
                open.set(false);
                active.set(None);
            }
            _ => {}
        }
    };

    let change = move |_| {
        organization_id.set(String::new());
        provider_detail.set(String::new());
        provider_name.set(String::new());
    };

    view! {
        <Show
            when=move || !organization_id.get().is_empty()
            fallback=move || view! {
                <div class=FIELD>
                    <label for="provider" class=LBL>"Provider"</label>
                    <div class="relative">
                        <input
                            id="provider"
                            class=INPUT
                            autocomplete="off"
                            role="combobox"
                            aria-autocomplete="list"
                            aria-controls="provider-results"
                            aria-expanded=move || expanded().to_string()
                            aria-activedescendant=move || active.get().filter(|_| expanded()).map(|i| format!("provider-option-{i}"))
                            prop:value=move || provider_name.get()
                            on:focus=move |_| open.set(true)
                            on:blur=move |_| {
                                set_timeout(
                                    move || {
                                        let _ = open.try_set(false);
                                        let _ = active.try_set(None);
                                    },
                                    std::time::Duration::from_millis(150),
                                );
                            }
                            on:keydown=keydown
                            on:input=move |ev| {
                                let value = event_target_value(&ev);
                                provider_name.set(value.clone());
                                open.set(true);
                                search(value);
                            }
                        />
                        <ul
                            id="provider-results"
                            role="listbox"
                            aria-label="Organizations in the resource directory"
                            class=move || if expanded() {
                                "absolute z-10 mt-1 max-h-56 w-full overflow-auto rounded-xl border border-slate-700 bg-white py-1 shadow-[0_10px_30px_rgba(60,40,20,.12)]"
                            } else {
                                "hidden"
                            }
                        >
                            {move || results.get().into_iter().enumerate().map(|(index, (_, name))| {
                                view! {
                                    <li
                                        id=format!("provider-option-{index}")
                                        role="option"
                                        aria-selected=move || (active.get() == Some(index)).to_string()
                                        class=move || if active.get() == Some(index) {
                                            "cursor-pointer bg-sand-300 px-3 py-2 text-sm"
                                        } else {
                                            "cursor-pointer px-3 py-2 text-sm hover:bg-sand-300"
                                        }
                                        on:mousedown=move |ev| ev.prevent_default()
                                        on:click=move |_| pick(index)
                                    >
                                        {name}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    </div>
                    <p class=HINT>
                        {move || {
                            if !can_search {
                                "Directory search needs Information access. Type the provider's name.".to_string()
                            } else if !search_error.get().is_empty() {
                                format!("Directory search failed: {}. You can type the provider's name.", search_error.get())
                            } else {
                                "Search the resource directory, or type a name.".to_string()
                            }
                        }}
                    </p>
                </div>
            }
        >
            <div class="rounded-xl border border-ok-200 bg-ok-25 px-3.5 py-3">
                <p class="font-bold">{move || provider_name.get()}</p>
                <Show when=move || !provider_detail.get().is_empty()>
                    <p class="text-[13.5px]">{move || provider_detail.get()}</p>
                </Show>
                <p class="mt-1 flex flex-wrap items-center gap-1.5 text-[13.5px]">
                    <StatusPill label="From the resource directory" tone=Tone::Green small=true />
                    <button type="button" class="font-semibold text-primary-300 underline underline-offset-[3px]" on:click=change>
                        "Change"
                    </button>
                </p>
            </div>
        </Show>
    }
}

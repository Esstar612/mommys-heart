use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::components::A;
use leptos_router::hooks::use_navigate;

use crate::components::case_closing::ReferralStatusEditor;
use crate::components::case_overview::month_day;
use crate::components::design::{
    icon, EdgeTable, Icon, StatusPill, Tone, VolunteersOnlyBadge, BTN, BTN_PRIMARY, CARD,
    CARD_HEAD, HINT, MUTED, ROWLINE, SERIF_PAGE_H2, TD,
};
use crate::components::legal_memos::ERRTEXT;
use crate::helpers::format::date_long;
use crate::server_fns::case_closing::{load_close_state, CloseState};
use crate::server_fns::cases::CaseStatus;
use crate::server_fns::closing_notes::{
    list_closing_notes, start_closing_note, takes_closing_notes, CaseClosingNotes,
    ClosingNoteSummary, NoteState,
};
use crate::server_fns::err_text;

pub fn closing_note_href(case_id: &str, note_id: &str) -> String {
    format!("/cases/{case_id}/closing-notes/{note_id}")
}

#[component]
pub fn ClosingTab(case_id: String) -> impl IntoView {
    let case_sv = StoredValue::new(case_id);
    let loaded = RwSignal::new(None::<CaseClosingNotes>);
    let load_error = RwSignal::new(String::new());
    let starting = RwSignal::new(false);
    let start_error = RwSignal::new(String::new());
    let navigate = StoredValue::new_local(use_navigate());
    let close_state = RwSignal::new(None::<CloseState>);
    let close_error = RwSignal::new(String::new());

    let load_case = case_sv.get_value();
    spawn_local(async move {
        match list_closing_notes(load_case.clone()).await {
            Ok(found) => {
                let _ = loaded.try_set(Some(found));
            }
            Err(e) => {
                let _ = load_error.try_set(err_text(e));
            }
        }
        match load_close_state(load_case).await {
            Ok(found) => {
                let _ = close_state.try_set(Some(found));
            }
            Err(e) => {
                let _ = close_error.try_set(err_text(e));
            }
        }
    });

    let start = move |_| {
        if starting.get_untracked() {
            return;
        }
        starting.set(true);
        start_error.set(String::new());
        let case_id = case_sv.get_value();
        spawn_local(async move {
            match start_closing_note(case_id.clone()).await {
                Ok(id) => {
                    let href = closing_note_href(&case_id, &id);
                    navigate.try_with_value(|go| go(&href, Default::default()));
                }
                Err(e) => {
                    let _ = starting.try_set(false);
                    let _ = start_error.try_set(err_text(e));
                }
            }
        });
    };

    let can_close =
        move || close_state.with(|s| s.as_ref().is_some_and(CloseState::can_start_closing));
    let can_start =
        move || loaded.with(|l| l.as_ref().is_some_and(|l| l.can_start)) && !can_close();
    let latest_finalized = move || {
        loaded.with(|l| {
            l.as_ref().and_then(|l| {
                l.notes
                    .iter()
                    .find(|n| n.state == NoteState::Finalized)
                    .cloned()
            })
        })
    };
    let status_card = move || {
        if !close_error.get().is_empty() {
            return view! {
                <p class=ERRTEXT role="alert">{move || format!("Could not load the close status: {}", close_error.get())}</p>
            }
            .into_any();
        }
        let Some(state) = close_state.get() else {
            return ().into_any();
        };
        status_banner(&state, latest_finalized().as_ref()).into_any()
    };
    let referrals_card = move || {
        let state = close_state.get()?;
        if state.referrals.is_empty() {
            return None;
        }
        let can_track = state.can_track;
        Some(view! {
            <section class=format!("{CARD} px-[22px] pt-5 pb-[18px]") aria-labelledby="closing-referrals-heading">
                <div class=CARD_HEAD>
                    <div class="flex flex-wrap items-center gap-2.5">
                        <h3 id="closing-referrals-heading" class="font-serif text-[20px] font-semibold">"Outside referrals"</h3>
                        <VolunteersOnlyBadge />
                    </div>
                </div>
                <ul class="mt-1">
                    {state.referrals.into_iter().map(|r| {
                        let tracked = r.is_tracked();
                        let summary = r.summary();
                        view! {
                            <li class=format!("{ROWLINE} flex-wrap")>
                                <span class="min-w-0 flex-[1_1_260px]">
                                    <span class="block font-semibold">{r.provider_name.clone()}</span>
                                    <span class=HINT>{summary}</span>
                                </span>
                                {if tracked && !r.track {
                                    ().into_any()
                                } else if tracked {
                                    view! { <ReferralStatusEditor referral_id=r.id status=r.status note=r.status_note follow_up_open=r.follow_up_open can_update=can_track /> }.into_any()
                                } else {
                                    view! { <StatusPill label="Tracking starts when the note is finalized" tone=Tone::Sand small=true /> }.into_any()
                                }}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })
    };
    let body = move || {
        if !load_error.get().is_empty() {
            return view! {
                <p class=format!("{ERRTEXT} mt-3") role="alert">
                    {move || format!("Could not load closing notes: {}", load_error.get())}
                </p>
            }
            .into_any();
        }
        let Some(found) = loaded.get() else {
            return view! { <p class=format!("{HINT} mt-3")>"Loading\u{2026}"</p> }.into_any();
        };
        let frozen = (!takes_closing_notes(found.case_status)).then(|| {
            view! {
                <p class=format!("{MUTED} mt-2.5 text-[13.5px]")>
                    {format!(
                        "This case is {}, so closing notes can't be started or edited.",
                        found.case_status.label().to_lowercase()
                    )}
                </p>
            }
        });
        if found.notes.is_empty() {
            return view! {
                {frozen}
                <p class=format!("{MUTED} mt-3 text-[13.5px]")>"No closing notes on this case yet."</p>
            }
            .into_any();
        }
        view! {
            {frozen}
            <div class="mt-2.5">
                <EdgeTable headers=vec![("Note", None), ("Outcome", None), ("Author", None), ("Finalized by", None), ("Date", None)]>
                    {found
                        .notes
                        .into_iter()
                        .map(|note| {
                            let href = closing_note_href(&case_sv.get_value(), &note.id);
                            let finalized = note.state == NoteState::Finalized;
                            let outcome = note.outcome.map(|o| format!(", {}", o.label())).unwrap_or_default();
                            let label = if finalized {
                                format!(
                                    "Finalized closing note{outcome}, finalized by {} on {}",
                                    note.finalized_by_name,
                                    date_long(&note.finalized_at)
                                )
                            } else {
                                format!(
                                    "Draft closing note{outcome}, by {}, updated {}",
                                    note.author_name,
                                    month_day(&note.updated_at)
                                )
                            };
                            let (pill, date, by) = if finalized {
                                (
                                    view! { <StatusPill label="Finalized" tone=Tone::Green icon_kind=Icon::Check /> }.into_any(),
                                    date_long(&note.finalized_at),
                                    note.finalized_by_name,
                                )
                            } else {
                                (
                                    view! { <StatusPill label="Draft" tone=Tone::Sand /> }.into_any(),
                                    format!("Updated {}", month_day(&note.updated_at)),
                                    String::new(),
                                )
                            };
                            view! {
                                <tr>
                                    <td class=TD>
                                        <A href=href attr:aria-label=label attr:class="inline-flex items-center gap-2 font-bold text-slate-200 underline underline-offset-2 hover:text-primary-300">
                                            "Closing note"
                                        </A>
                                        <div class="mt-1">{pill}</div>
                                    </td>
                                    <td class=TD>{note.outcome.map(|o| o.label()).unwrap_or("Not chosen yet")}</td>
                                    <td class=TD>{note.author_name}</td>
                                    <td class=TD>{by}</td>
                                    <td class=format!("{TD} whitespace-nowrap")>{date}</td>
                                </tr>
                            }
                        })
                        .collect_view()}
                </EdgeTable>
            </div>
        }
        .into_any()
    };

    view! {
        <div class="space-y-[18px]">
            <h2 class=SERIF_PAGE_H2>"Closing"</h2>
            {status_card}
            {referrals_card}
            <section class=format!("{CARD} px-[22px] pt-5 pb-[18px]") aria-labelledby="closing-notes-heading">
                <div class=CARD_HEAD>
                    <div class="flex flex-wrap items-center gap-2.5">
                        <h3 id="closing-notes-heading" class="font-serif text-[20px] font-semibold">"Closing notes"</h3>
                        <VolunteersOnlyBadge />
                    </div>
                    <Show when=can_start>
                        <button type="button" class=BTN_PRIMARY on:click=start prop:disabled=move || starting.get()>
                            {icon(Icon::Plus, "h-4 w-4 flex-none")}
                            {move || if starting.get() { "Starting\u{2026}" } else { "Start closing note" }}
                        </button>
                    </Show>
                </div>
                <p class=format!("{MUTED} mt-2.5 text-[13.5px]")>
                    "Close or decline this case records the outcome and any referral and opens the closing note. Finalizing the note closes the case, or declines it if it is awaiting review. When declining, the client sees the reason given."
                </p>
                <Show when=move || !start_error.get().is_empty()>
                    <p class=format!("{ERRTEXT} mt-2") role="alert">{move || start_error.get()}</p>
                </Show>
                {body}
            </section>
        </div>
    }
}

fn status_banner(state: &CloseState, latest: Option<&ClosingNoteSummary>) -> impl IntoView {
    let open = takes_closing_notes(state.status);
    let finished = match latest.and_then(|n| n.outcome.map(|o| (o, &n.finalized_at))) {
        Some((outcome, at)) => {
            let tracking = state
                .referrals
                .iter()
                .any(|r| r.is_tracked() && r.track && !r.status.is_final());
            let tail = if tracking {
                " The outside referral is still being tracked."
            } else {
                ""
            };
            format!("{}, finalized {}.{tail}", outcome.label(), date_long(at))
        }
        None => "No closing note was finalized.".to_string(),
    };
    let chosen = state.draft_outcome.map(|o| o.label());
    let (headline, sentence) = match state.status {
        CaseStatus::Open | CaseStatus::Monitor => (
            "This case is open",
            match chosen {
                Some(o) => format!(
                    "Outcome chosen: {o}. The case closes when the closing note is finalized."
                ),
                None => "Closing it records an outcome and a closing note.".to_string(),
            },
        ),
        CaseStatus::PendingReview => (
            "This case is awaiting review",
            match chosen {
                Some(o) => format!(
                    "Outcome chosen: {o}. The case is declined when the closing note is finalized."
                ),
                None => "Declining it records an outcome and a closing note.".to_string(),
            },
        ),
        CaseStatus::Closed => ("This case is closed", finished),
        CaseStatus::Declined => ("This case was declined", finished),
        CaseStatus::Withdrawn => (
            "This case was withdrawn",
            "Withdrawn cases can't be closed.".to_string(),
        ),
    };
    let action = (open && state.can_start_closing()).then(|| {
        let (label, class) = if chosen.is_some() {
            ("Change outcome or referral", BTN)
        } else {
            ("Close or decline this case", BTN_PRIMARY)
        };
        view! { <A href=format!("/cases/{}/close", state.case_id) attr:class=class>{label}</A> }
    });
    let (frame, circle, mark) = if open {
        (
            "border-[1.5px] border-dashed border-slate-700 px-6 py-[22px]",
            "bg-ok-50 text-ok-700",
            view! { <span class="h-3 w-3 rounded-full bg-ok-700"></span> }.into_any(),
        )
    } else {
        (
            "border border-slate-800 px-6 py-5",
            "bg-sand-300 text-slate-400",
            icon(Icon::Check, "h-6 w-6"),
        )
    };
    view! {
        <section
            aria-labelledby="closing-status-h"
            class=format!("flex flex-wrap items-center gap-x-5 gap-y-3.5 rounded-[20px] bg-white {frame}")
        >
            <span class=format!("inline-flex h-[52px] w-[52px] flex-none items-center justify-center rounded-full {circle}")>
                {mark}
            </span>
            <div class="min-w-0 flex-[1_1_360px]">
                <h3 id="closing-status-h" class="font-serif text-[21px] font-semibold">{headline}</h3>
                <p class=format!("mt-0.5 {MUTED}")>{sentence}</p>
            </div>
            {action}
        </section>
    }
}

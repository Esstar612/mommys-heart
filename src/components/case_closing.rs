use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::components::design::{Icon, StatusPill, Tone, BTN_SM, FIELD, LBL};
use crate::components::legal_memos::ERRTEXT;
use crate::helpers::dates::today;
use crate::server_fns::case_closing::{update_referral_status, ReferralStatus};
use crate::server_fns::err_text;

pub const PANEL_INPUT: &str = "min-h-10 rounded-xl border border-sand-500 bg-white px-2.5 text-[14px] font-semibold text-slate-200 focus:border-primary-600 focus:outline-none";

pub fn referral_status_pill(status: ReferralStatus, reason: &str) -> AnyView {
    let label = if status == ReferralStatus::DidNotConnect && !reason.trim().is_empty() {
        format!("{}: {}", status.label(), reason.trim())
    } else {
        status.label().to_string()
    };
    match status {
        ReferralStatus::Connected => {
            view! { <StatusPill label=label tone=Tone::Green icon_kind=Icon::Check /> }.into_any()
        }
        ReferralStatus::DidNotConnect => {
            view! { <StatusPill label=label tone=Tone::Red icon_kind=Icon::Cross /> }.into_any()
        }
        ReferralStatus::ClientContactedProvider => {
            view! { <StatusPill label=label tone=Tone::Yellow /> }.into_any()
        }
        ReferralStatus::ReferralMade => {
            view! { <StatusPill label=label tone=Tone::Sand /> }.into_any()
        }
    }
}

#[component]
pub fn ReferralStatusEditor(
    referral_id: String,
    status: ReferralStatus,
    note: String,
    follow_up_open: bool,
    can_update: bool,
) -> impl IntoView {
    let current = RwSignal::new(status);
    let task_open = RwSignal::new(follow_up_open);
    let saved_note = RwSignal::new(note.clone());
    let picked = RwSignal::new(status.slug().to_string());
    let reason = RwSignal::new(note);
    let follow_up_on = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let select_id = StoredValue::new(format!("referral-status-{referral_id}"));
    let note_id = StoredValue::new(format!("referral-note-{referral_id}"));
    let date_id = StoredValue::new(format!("referral-follow-up-{referral_id}"));
    let id = StoredValue::new(referral_id);

    let reopening = move || {
        (current.get().is_final() || !task_open.get())
            && ReferralStatus::from_slug(&picked.get()).is_some_and(|s| !s.is_final())
    };

    let save = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        let Some(next) = ReferralStatus::from_slug(&picked.get_untracked()) else {
            return;
        };
        busy.set(true);
        error.set(String::new());
        let referral_id = id.get_value();
        let text = reason.get_untracked();
        let expected = (current.get_untracked(), saved_note.get_untracked());
        let date = if untrack(reopening) {
            follow_up_on.get_untracked()
        } else {
            String::new()
        };
        spawn_local(async move {
            let result = update_referral_status(
                referral_id,
                expected.0,
                expected.1,
                next,
                text.clone(),
                date,
            )
            .await;
            let _ = busy.try_set(false);
            match result {
                Ok(()) => {
                    let _ = current.try_set(next);
                    let _ = task_open.try_set(!next.is_final());
                    let _ = saved_note.try_set(text);
                    let _ = follow_up_on.try_set(String::new());
                }
                Err(e) => {
                    let _ = error.try_set(err_text(e));
                }
            }
        });
    };

    view! {
        {move || referral_status_pill(current.get(), &saved_note.get())}
        <Show when=move || can_update>
            <details class="w-full">
                <summary class="cursor-pointer text-[13px] font-semibold text-primary-300">"Update"</summary>
                <form on:submit=save class="mt-2 flex flex-wrap items-end gap-2">
                    <div class=FIELD>
                        <label for=select_id.get_value() class=LBL>"Client connected?"</label>
                        <select id=select_id.get_value() class=PANEL_INPUT bind:value=picked>
                            {ReferralStatus::ALL.iter().map(|s| view! { <option value=s.slug()>{s.label()}</option> }).collect_view()}
                        </select>
                    </div>
                    <div class=format!("{FIELD} flex-1")>
                        <label for=note_id.get_value() class=LBL>"Reason or note"</label>
                        <input id=note_id.get_value() class=PANEL_INPUT bind:value=reason placeholder="For example: waitlist" />
                    </div>
                    <Show when=reopening>
                        <div class=FIELD>
                            <label for=date_id.get_value() class=LBL>"Follow up on"</label>
                            <input id=date_id.get_value() type="date" required min=today() class=PANEL_INPUT bind:value=follow_up_on />
                        </div>
                    </Show>
                    <button type="submit" class=BTN_SM prop:disabled=move || busy.get()>
                        {move || if busy.get() { "Saving\u{2026}" } else { "Save" }}
                    </button>
                </form>
                <Show when=move || !error.get().is_empty()>
                    <p class=format!("mt-1 {ERRTEXT}") role="alert">{move || error.get()}</p>
                </Show>
            </details>
        </Show>
    }
}

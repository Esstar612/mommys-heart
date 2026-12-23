use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::components::design::{Icon, StatusPill, Tone, BTN_SM, FIELD, LBL};
use crate::components::legal_memos::ERRTEXT;
use crate::helpers::format::date_long;
use crate::server_fns::case_closing::{update_referral_status, CaseReferral, ReferralStatus};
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

pub fn referral_summary(referral: &CaseReferral) -> String {
    let mut parts = vec![
        referral.kind.label().to_string(),
        format!("referred {}", date_long(&referral.referred_on)),
        format!("told by {}", referral.how_told.label().to_lowercase()),
        referral.consent_label().to_string(),
    ];
    if !referral.provider_detail.is_empty() {
        parts.insert(0, referral.provider_detail.clone());
    }
    parts.push(if !referral.track {
        "Not tracked".to_string()
    } else if referral.follow_up_on.is_empty() {
        format!("Tracked by {}", referral.follow_up_assignee_name)
    } else {
        format!(
            "Follow-up by {} on {}",
            referral.follow_up_assignee_name,
            date_long(&referral.follow_up_on)
        )
    });
    if !referral.note.trim().is_empty() {
        parts.push(format!("Note: {}", referral.note.trim()));
    }
    parts.join(" \u{b7} ")
}

#[component]
pub fn ReferralStatusEditor(
    referral_id: String,
    status: ReferralStatus,
    note: String,
    can_update: bool,
) -> impl IntoView {
    let current = RwSignal::new(status);
    let saved_note = RwSignal::new(note.clone());
    let picked = RwSignal::new(status.slug().to_string());
    let reason = RwSignal::new(note);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let select_id = format!("referral-status-{referral_id}");
    let note_id = format!("referral-note-{referral_id}");
    let id = StoredValue::new(referral_id);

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
        spawn_local(async move {
            let result = update_referral_status(referral_id, next, text.clone()).await;
            let _ = busy.try_set(false);
            match result {
                Ok(()) => {
                    let _ = current.try_set(next);
                    let _ = saved_note.try_set(text);
                }
                Err(e) => {
                    let _ = error.try_set(err_text(e));
                }
            }
        });
    };

    view! {
        {move || referral_status_pill(current.get(), &saved_note.get())}
        {can_update.then(|| view! {
            <details class="w-full">
                <summary class="cursor-pointer text-[13px] font-semibold text-primary-300">"Update"</summary>
                <form on:submit=save class="mt-2 flex flex-wrap items-end gap-2">
                    <div class=FIELD>
                        <label for=select_id.clone() class=LBL>"Client connected?"</label>
                        <select id=select_id class=PANEL_INPUT bind:value=picked>
                            {ReferralStatus::ALL.iter().map(|s| view! { <option value=s.slug()>{s.label()}</option> }).collect_view()}
                        </select>
                    </div>
                    <div class=format!("{FIELD} flex-1")>
                        <label for=note_id.clone() class=LBL>"Reason or note"</label>
                        <input id=note_id class=PANEL_INPUT bind:value=reason placeholder="For example: waitlist" />
                    </div>
                    <button type="submit" class=BTN_SM prop:disabled=move || busy.get()>
                        {move || if busy.get() { "Saving\u{2026}" } else { "Save" }}
                    </button>
                </form>
                <Show when=move || !error.get().is_empty()>
                    <p class=format!("mt-1 {ERRTEXT}") role="alert">{move || error.get()}</p>
                </Show>
            </details>
        })}
    }
}

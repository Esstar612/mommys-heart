//! The next-steps guide: common situations and their usual next steps, approved
//! by the organization's attorneys, which the AI action plan may cite.

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::components::guard::require_volunteer_privileges;
use crate::components::layout::Layout;
use crate::server_fns::ai_guide::{list_ai_guide, save_ai_guide_entry, GuideEntry, GuideEntryInput};
use crate::server_fns::err_text;
use crate::state::AppState;

const INPUT: &str = "w-full rounded-xl border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-slate-100 placeholder:text-slate-500 focus:border-primary-500 focus:outline-none focus:ring-2 focus:ring-primary-500/40";
const LABEL: &str = "mb-1 block text-xs font-medium text-slate-400";
const PANEL: &str = "rounded-card border border-slate-800 bg-slate-900 shadow-card p-5";
const BTN: &str = "rounded-full border border-slate-700 px-3 py-1.5 text-xs font-medium text-slate-300 hover:bg-slate-800 disabled:opacity-50";
const PRIMARY_BTN: &str = "rounded-full bg-primary-500 px-4 py-2 text-sm font-semibold text-white hover:bg-primary-600 disabled:opacity-50";

fn to_input(entry: &GuideEntry) -> GuideEntryInput {
    GuideEntryInput {
        id: Some(entry.id.clone()),
        situation: entry.situation.clone(),
        next_steps: entry.next_steps.clone(),
        jurisdiction: entry.jurisdiction.clone(),
        reference: entry.reference.clone(),
        approved_by: entry.approved_by.clone(),
        approved_on: entry.approved_on.clone(),
        archived: entry.archived,
    }
}

#[component]
pub fn AiGuidePage() -> impl IntoView {
    let state = expect_context::<AppState>();
    require_volunteer_privileges(state, move || {
        view! {
            <Layout title="Next-steps guide".to_string()>
                <GuideManager can_edit=state.is_site_admin() />
            </Layout>
        }
        .into_any()
    })
}

#[component]
fn GuideManager(can_edit: bool) -> impl IntoView {
    let entries = RwSignal::new(None::<Vec<GuideEntry>>);
    let error = RwSignal::new(String::new());
    let notice = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    // The entry being added or edited; `None` when the form is closed.
    let draft = RwSignal::new(None::<GuideEntryInput>);

    Effect::new(move |_| {
        spawn_local(async move {
            match list_ai_guide().await {
                Ok(list) => entries.set(Some(list)),
                Err(e) => error.set(err_text(e)),
            }
        });
    });

    let save = move |input: GuideEntryInput| {
        busy.set(true);
        error.set(String::new());
        notice.set(String::new());
        spawn_local(async move {
            match save_ai_guide_entry(input).await {
                Ok(list) => {
                    entries.set(Some(list));
                    draft.set(None);
                    notice.set("Saved.".to_string());
                }
                Err(e) => error.set(err_text(e)),
            }
            busy.set(false);
        });
    };

    let field = move |label: &'static str, help: &'static str, get: fn(&GuideEntryInput) -> String, set: fn(&mut GuideEntryInput, String), long: bool| {
        let value = move || draft.with(|d| d.as_ref().map(get).unwrap_or_default());
        let on_input = move |ev: leptos::ev::Event| {
            let text = event_target_value(&ev);
            draft.update(|d| {
                if let Some(d) = d.as_mut() {
                    set(d, text);
                }
            });
        };
        view! {
            <label class="block">
                <span class=LABEL>{label}</span>
                {if long {
                    view! { <textarea class=INPUT rows="4" prop:value=value on:input=on_input></textarea> }.into_any()
                } else {
                    view! { <input class=INPUT prop:value=value on:input=on_input /> }.into_any()
                }}
                {(!help.is_empty()).then(|| view! { <span class="mt-1 block text-xs text-slate-500">{help}</span> })}
            </label>
        }
    };

    let form = move || {
        draft.get().map(|current| {
            let editing = current.id.is_some();
            view! {
                <section class=PANEL>
                    <h2 class="text-lg font-semibold text-slate-100">
                        {if editing { "Edit entry" } else { "New entry" }}
                    </h2>
                    <div class="mt-4 grid gap-4">
                        {field("Situation", "When this applies, e.g. \u{201c}The client is married and seeks custody of the children.\u{201d}", |d| d.situation.clone(), |d, v| d.situation = v, false)}
                        {field("Usual next steps", "What staff normally do next, in order, with the court, form or filing if there is one.", |d| d.next_steps.clone(), |d, v| d.next_steps = v, true)}
                        <div class="grid gap-4 sm:grid-cols-2">
                            {field("Applies in", "e.g. New York State", |d| d.jurisdiction.clone(), |d, v| d.jurisdiction = v, false)}
                            {field("Based on", "A statute, court rule or court page, so it can be checked.", |d| d.reference.clone(), |d, v| d.reference = v, false)}
                        </div>
                        <div class="grid gap-4 sm:grid-cols-2">
                            {field("Approved by (attorney)", "Only approved entries are used by the AI.", |d| d.approved_by.clone(), |d, v| d.approved_by = v, false)}
                            {field("Approved on", "YYYY-MM-DD", |d| d.approved_on.clone(), |d, v| d.approved_on = v, false)}
                        </div>
                        {editing.then(|| view! {
                            <p class="text-xs text-slate-500">
                                "Changing the wording clears the approval. Enter a new approval only after an attorney has approved the new wording."
                            </p>
                        })}
                    </div>
                    <div class="mt-4 flex flex-wrap gap-2">
                        <button type="button" class=PRIMARY_BTN prop:disabled=move || busy.get()
                            on:click=move |_| { if let Some(d) = draft.get_untracked() { save(d); } }>
                            "Save"
                        </button>
                        <button type="button" class=BTN on:click=move |_| draft.set(None)>"Cancel"</button>
                    </div>
                </section>
            }
        })
    };

    let entry_card = move |entry: GuideEntry| {
        let status = if entry.archived {
            "Archived"
        } else if entry.in_use() {
            "In use"
        } else {
            "Not approved, not used"
        };
        let tone = if entry.in_use() { "text-emerald-300" } else { "text-amber-300" };
        let edit_input = to_input(&entry);
        let mut toggle_input = to_input(&entry);
        toggle_input.archived = !entry.archived;
        let archived = entry.archived;
        view! {
            <li class=PANEL>
                <div class="flex flex-wrap items-start justify-between gap-3">
                    <h3 class="font-semibold text-slate-100">{entry.situation.clone()}</h3>
                    <span class=format!("text-xs font-medium {tone}")>{status}</span>
                </div>
                <p class="mt-2 whitespace-pre-wrap text-sm text-slate-300">{entry.next_steps.clone()}</p>
                <dl class="mt-3 grid gap-1 text-xs text-slate-500">
                    {(!entry.jurisdiction.is_empty()).then(|| view! { <div>"Applies in: " {entry.jurisdiction.clone()}</div> })}
                    {(!entry.reference.is_empty()).then(|| view! { <div>"Based on: " {entry.reference.clone()}</div> })}
                    {(!entry.approved_by.is_empty()).then(|| view! { <div>"Approved by " {entry.approved_by.clone()} " on " {entry.approved_on.clone()} ", entered by " {entry.approval_recorded_by.clone()}</div> })}
                    <div>"Last changed by " {entry.updated_by_name.clone()} " on " {entry.updated_at.clone()}</div>
                </dl>
                {can_edit.then(|| view! {
                    <div class="mt-3 flex flex-wrap gap-2">
                        <button type="button" class=BTN on:click=move |_| draft.set(Some(edit_input.clone()))>"Edit"</button>
                        <button type="button" class=BTN prop:disabled=move || busy.get()
                            on:click=move |_| save(toggle_input.clone())>
                            {if archived { "Restore" } else { "Archive" }}
                        </button>
                    </div>
                })}
            </li>
        }
    };

    view! {
            <div class="space-y-5">
                <p class="max-w-3xl text-sm text-slate-400">
                    "Common situations and their usual next steps, written and approved by the organization's attorneys. The AI proposed action plan is told to suggest a legal step only from an approved entry here, and only when the case records show the situation applies. A step that cites an entry but no case record is dropped. Each step still needs approval by the right reviewer, so check what it cites."
                </p>
                <Show when=move || !error.get().is_empty()>
                    <p role="alert" class="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-sm text-rose-300">{move || error.get()}</p>
                </Show>
                <Show when=move || !notice.get().is_empty()>
                    <p role="status" class="rounded-lg border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-sm text-emerald-300">{move || notice.get()}</p>
                </Show>
                {can_edit.then(|| view! {
                    <Show when=move || draft.with(|d| d.is_none())>
                        <button type="button" class=PRIMARY_BTN on:click=move |_| draft.set(Some(GuideEntryInput::default()))>
                            "+ New entry"
                        </button>
                    </Show>
                })}
                {form}
                {move || match entries.get() {
                    None => view! { <p class="text-sm text-slate-500">"Loading\u{2026}"</p> }.into_any(),
                    Some(list) if list.is_empty() => view! {
                        <p class=PANEL>"No entries yet. Until an attorney approves some, the action plan has no guide to cite for legal steps."</p>
                    }.into_any(),
                    Some(list) => view! {
                        <ul class="space-y-3">{list.into_iter().map(entry_card).collect_view()}</ul>
                    }.into_any(),
                }}
            </div>
    }
}

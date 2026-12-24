use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::components::A;

use crate::helpers::format::badge_pill;
use crate::server_fns::case_contacts::{
    list_case_contacts, remove_case_contact, update_case_contact, CaseContact, CaseContactRole,
    NOTE_LIMIT,
};
use crate::server_fns::err_text;
use crate::state::AppState;

pub(crate) const PANEL: &str = "rounded-card border border-slate-800 bg-slate-900 shadow-card p-5";
pub(crate) const INPUT: &str =
    "w-full rounded-xl border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-slate-100 placeholder:text-slate-600 focus:border-primary-500 focus:outline-none";
pub(crate) const LABEL: &str = "text-xs font-medium text-slate-400";

pub(crate) fn person_row_dom_id(link_id: &str) -> String {
    format!("case-person-{link_id}")
}

#[component]
pub(crate) fn CaseLinkFields(
    id_prefix: String,
    role: RwSignal<String>,
    note: RwSignal<String>,
    is_primary: RwSignal<bool>,
    disabled: RwSignal<bool>,
    #[prop(into, optional)] primary_label: String,
) -> impl IntoView {
    let primary_label = if primary_label.trim().is_empty() {
        "Primary contact for this case".to_string()
    } else {
        primary_label
    };
    let role_id = StoredValue::new(format!("{id_prefix}-role"));
    let note_id = StoredValue::new(format!("{id_prefix}-note"));
    let primary_id = StoredValue::new(format!("{id_prefix}-primary"));

    view! {
        <div class="space-y-3">
            <label class="block">
                <span class=LABEL>"Role on this case"</span>
                <select
                    id=role_id.get_value()
                    class=INPUT
                    prop:disabled=move || disabled.get()
                    prop:value=move || role.get()
                    on:change=move |event| role.set(event_target_value(&event))
                >
                    {CaseContactRole::PICKER
                        .into_iter()
                        .chain(CaseContactRole::SPECIFIC)
                        .map(|item| view! { <option value=item.slug()>{item.label()}</option> })
                        .collect_view()}
                </select>
            </label>
            <label class="block">
                <span class=LABEL>"Short note"</span>
                <textarea
                    id=note_id.get_value()
                    rows="2"
                    class=INPUT
                    prop:disabled=move || disabled.get()
                    prop:value=move || note.get()
                    on:input=move |event| note.set(event_target_value(&event))
                ></textarea>
                <span class="mt-1 flex justify-between gap-2 text-xs text-slate-500">
                    <span>"A line or two, like the best time to call. Updates and handoff messages go in a case note."</span>
                    <span class=move || {
                        if note.with(|n| n.chars().count()) > NOTE_LIMIT { "shrink-0 font-semibold text-rose-300" } else { "shrink-0" }
                    }>
                        {move || format!("{} / {NOTE_LIMIT}", note.with(|n| n.chars().count()))}
                    </span>
                </span>
            </label>
            <label class="flex items-center gap-2 text-sm text-slate-300">
                <input
                    id=primary_id.get_value()
                    type="checkbox"
                    class="h-4 w-4 rounded border-slate-700 bg-slate-950"
                    prop:disabled=move || disabled.get()
                    prop:checked=move || is_primary.get()
                    on:change=move |event| is_primary.set(event_target_checked(&event))
                />
                {primary_label}
            </label>
        </div>
    }
}

#[component]
fn CaseContactRow(
    person: CaseContact,
    can_edit: bool,
    can_link_person: bool,
    highlighted: Signal<bool>,
    on_changed: Callback<()>,
) -> impl IntoView {
    let row_id = StoredValue::new(person.id.clone());
    let name = person.contact_name.clone();
    let href = format!("/contacts/{}", person.contact_id);
    let meta = {
        let mut parts: Vec<String> = [&person.job_title, &person.organization_name]
            .into_iter()
            .filter(|v| !v.trim().is_empty())
            .cloned()
            .collect();
        if parts.is_empty() {
            parts.push("No organization".to_string());
        }
        if !person.email.is_empty() {
            parts.push(person.email.clone());
        }
        if !person.phone.is_empty() {
            parts.push(person.phone.clone());
        }
        parts.join(" · ")
    };
    let note_text = person.note.clone();
    let has_note = !note_text.trim().is_empty();
    let role_badge = person.role;
    let archived = person.contact_archived;
    let primary = person.is_primary;

    let role = RwSignal::new(person.role.slug().to_string());
    let note = RwSignal::new(person.note.clone());
    let is_primary = RwSignal::new(person.is_primary);
    let editing = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(String::new());

    let seed_role = StoredValue::new(person.role.slug().to_string());
    let seed_note = StoredValue::new(person.note.clone());
    let seed_primary = person.is_primary;

    let begin_edit = move |_| {
        error.set(String::new());
        editing.set(true);
    };
    let cancel = move |_| {
        role.set(seed_role.get_value());
        note.set(seed_note.get_value());
        is_primary.set(seed_primary);
        error.set(String::new());
        editing.set(false);
    };
    let save = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let on_changed = on_changed.clone();
        spawn_local(async move {
            let result = update_case_contact(
                row_id.get_value(),
                CaseContactRole::from_slug(&role.get_untracked()).unwrap_or_default(),
                note.get_untracked(),
                is_primary.get_untracked(),
            )
            .await;
            match result {
                Ok(()) => {
                    editing.set(false);
                    on_changed.run(());
                }
                Err(e) => error.set(err_text(e)),
            }
            busy.set(false);
        });
    };
    let remove = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let on_changed = on_changed.clone();
        spawn_local(async move {
            match remove_case_contact(row_id.get_value()).await {
                Ok(()) => on_changed.run(()),
                Err(e) => error.set(err_text(e)),
            }
            busy.set(false);
        });
    };

    let edit_label = StoredValue::new(format!("Edit link for {name}"));
    let remove_label = StoredValue::new(format!("Remove {name} from this case"));

    view! {
        <div
            id=person_row_dom_id(&row_id.get_value())
            tabindex="-1"
            class=move || {
                if highlighted.get() {
                    "scroll-mt-24 rounded-lg border border-primary-500/60 bg-slate-950 p-3 ring-1 ring-primary-500/40 focus:outline-none"
                } else {
                    "scroll-mt-24 rounded-lg border border-slate-800 bg-slate-950 p-3 focus:outline-none"
                }
            }
            aria-busy=move || busy.get().to_string()
        >
            <div class="flex flex-wrap items-start justify-between gap-3">
                <div class="min-w-0">
                    <div class="flex flex-wrap items-center gap-2">
                        {if can_link_person {
                            view! {
                                <A href=href attr:class="text-sm font-semibold text-slate-100 hover:text-primary-300">
                                    {name.clone()}
                                </A>
                            }
                                .into_any()
                        } else {
                            view! { <span class="text-sm font-semibold text-slate-100">{name.clone()}</span> }
                                .into_any()
                        }}
                        <span class=badge_pill(role_badge.badge_classes())>{role_badge.label()}</span>
                        <Show when=move || primary>
                            <span class=badge_pill("bg-primary-500/15 text-primary-300 ring-1 ring-primary-500/30")>
                                "Primary"
                            </span>
                        </Show>
                        <Show when=move || archived>
                            <span class=badge_pill("bg-slate-700/40 text-slate-300 ring-1 ring-slate-600")>
                                "Archived"
                            </span>
                        </Show>
                    </div>
                    <p class="mt-1 text-xs text-slate-500">{meta}</p>
                    <Show when=move || !editing.get() && has_note>
                        <p class="mt-1 whitespace-pre-wrap text-xs text-slate-400">{note_text.clone()}</p>
                    </Show>
                </div>
                <Show when=move || can_edit && !editing.get()>
                    <div class="flex shrink-0 flex-wrap gap-2">
                        <button
                            type="button"
                            on:click=begin_edit
                            attr:aria-label=move || edit_label.get_value()
                            class="rounded-full border border-slate-700 px-2 py-1 text-xs font-medium text-slate-300 hover:bg-slate-800"
                        >
                            "Edit"
                        </button>
                        <button
                            type="button"
                            on:click=remove.clone()
                            prop:disabled=move || busy.get()
                            attr:aria-label=move || remove_label.get_value()
                            class="rounded-full border border-slate-700 px-2 py-1 text-xs font-medium text-slate-400 hover:bg-slate-800 disabled:opacity-50"
                        >
                            "Remove"
                        </button>
                    </div>
                </Show>
            </div>

            <Show when=move || editing.get()>
                <div class="mt-3 space-y-3 border-t border-slate-800 pt-3">
                    <CaseLinkFields
                        id_prefix=format!("case-contact-{}", row_id.get_value())
                        role
                        note
                        is_primary
                        disabled=busy
                    />
                    <div class="flex flex-wrap gap-2">
                        <button
                            type="button"
                            on:click=save
                            prop:disabled=move || busy.get()
                            class="rounded-full bg-primary-500 px-3 py-1.5 text-sm font-semibold text-white hover:bg-primary-600 disabled:opacity-50"
                        >
                            {move || if busy.get() { "Saving…" } else { "Save changes" }}
                        </button>
                        <button
                            type="button"
                            on:click=cancel
                            prop:disabled=move || busy.get()
                            class="rounded-full border border-slate-700 px-3 py-1.5 text-sm font-medium text-slate-300 hover:bg-slate-800 disabled:opacity-50"
                        >
                            "Cancel"
                        </button>
                        <button
                            type="button"
                            on:click=remove
                            prop:disabled=move || busy.get()
                            attr:aria-label=move || remove_label.get_value()
                            class="rounded-full border border-slate-700 px-3 py-1.5 text-sm font-medium text-slate-400 hover:bg-slate-800 disabled:opacity-50"
                        >
                            "Remove"
                        </button>
                    </div>
                </div>
            </Show>

            <Show when=move || !error.get().is_empty()>
                <p class="mt-3 text-sm text-rose-300" role="alert">{move || error.get()}</p>
            </Show>
        </div>
    }
}

#[component]
pub fn CaseContactsPanel(
    case_id: String,
    can_edit: bool,
    #[prop(into, optional)] highlight: MaybeProp<String>,
    #[prop(optional)] refresh: Option<RwSignal<u32>>,
    #[prop(optional)] on_add: Option<Callback<()>>,
) -> impl IntoView {
    let state = expect_context::<AppState>();
    let id = StoredValue::new(case_id);
    let people = RwSignal::new(Vec::<CaseContact>::new());
    let loading = RwSignal::new(true);
    let error = RwSignal::new(String::new());
    let reload = RwSignal::new(0u32);

    Effect::new(move |_| {
        reload.track();
        if let Some(refresh) = refresh {
            refresh.track();
        }
        loading.set(true);
        spawn_local(async move {
            match list_case_contacts(id.get_value()).await {
                Ok(list) => {
                    people.set(list);
                    error.set(String::new());
                }
                Err(e) => error.set(err_text(e)),
            }
            loading.set(false);
        });
    });

    let rows = move || {
        let list = people.get();
        if list.is_empty() {
            let message = if loading.get() {
                "Loading contacts…"
            } else {
                "No contacts on this case yet."
            };
            return view! { <p class="text-sm text-slate-500">{message}</p> }.into_any();
        }
        let can_link_person = state.has_information_management_access();
        list.into_iter()
            .map(|person| {
                let link_id = person.id.clone();
                let highlighted =
                    Signal::derive(move || highlight.get().as_deref() == Some(link_id.as_str()));
                view! {
                    <CaseContactRow
                        person
                        can_edit
                        can_link_person
                        highlighted
                        on_changed=Callback::new(move |_: ()| reload.update(|value| *value += 1))
                    />
                }
            })
            .collect_view()
            .into_any()
    };

    view! {
        <div class=PANEL aria-busy=move || loading.get().to_string()>
            <div class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
                <div>
                    <h2 class="text-lg font-semibold text-slate-100">"All contacts on this case"</h2>
                    <p class="mt-1 text-sm text-slate-500">
                        "Family, referrers and outside workers. They can't log in or see the case."
                    </p>
                </div>
                {on_add.filter(|_| can_edit).map(|add| view! {
                    <button
                        type="button"
                        on:click=move |_| add.run(())
                        class="shrink-0 rounded-full bg-primary-500 px-4 py-2 text-sm font-semibold text-white hover:bg-primary-600"
                    >
                        "+ Add contact"
                    </button>
                })}
            </div>

            <Show when=move || !error.get().is_empty()>
                <p class="mt-3 text-sm text-rose-300" role="alert">{move || error.get()}</p>
            </Show>

            <div class="mt-4 space-y-2">{rows}</div>
        </div>
    }
}

//! The create/edit form for a contact, shared by the directory and the person
//! page so both write a person the same way.

use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::components::A;

use crate::server_fns::contacts::{
    create_contact, update_contact, Contact, ContactInput, ContactType, MAX_TYPES,
};
use crate::server_fns::err_text;
use crate::server_fns::organizations::{search_active_organizations, ActiveOrganizationSummary};
use crate::state::AppState;

const INPUT: &str =
    "w-full rounded-xl border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-slate-100 placeholder:text-slate-600 focus:border-primary-500 focus:outline-none";
const LABEL: &str = "text-xs font-medium text-slate-400";

/// The fixed broad roles shared by every contact create and edit workflow.
#[component]
pub fn ContactTypeSelector(
    selected: Signal<Vec<ContactType>>,
    on_toggle: Callback<ContactType>,
) -> impl IntoView {
    view! {
        <fieldset>
            <legend class=LABEL>"Contact types *"</legend>
            <p class="mt-1 text-xs text-slate-500">
                "Choose 1 to 6 broad roles. Types are required and fixed; categories and tags are optional, organization-defined groupings."
            </p>
            <div class="mt-2 flex flex-wrap gap-2">
                {ContactType::ALL
                    .iter()
                    .map(|contact_type| {
                        let contact_type = *contact_type;
                        let is_selected = move || selected.get().contains(&contact_type);
                        let at_limit = move || {
                            !is_selected() && selected.get().len() >= MAX_TYPES
                        };
                        view! {
                            <button
                                type="button"
                                on:click=move |_| on_toggle.run(contact_type)
                                aria-pressed=move || is_selected().to_string()
                                prop:disabled=at_limit
                                class=move || {
                                    if is_selected() {
                                        "rounded-full border border-primary-500/40 bg-primary-500/15 px-3 py-1 text-xs font-medium text-primary-200"
                                    } else {
                                        "rounded-full border border-slate-700 px-3 py-1 text-xs font-medium text-slate-400 hover:bg-slate-800 disabled:cursor-not-allowed disabled:opacity-40"
                                    }
                                }
                            >
                                {contact_type.label()}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <p class="mt-2 text-xs text-slate-500" aria-live="polite">
                {move || format!("{} of {MAX_TYPES} selected", selected.get().len())}
            </p>
        </fieldset>
    }
}

/// Edits `contact` when given, otherwise creates a new person. `on_saved`
/// receives the contact id so the caller can close the form and refresh.
#[component]
pub fn ContactForm(
    contact: Option<Contact>,
    organizations: RwSignal<Vec<(String, String)>>,
    #[prop(optional)] initial_organization_id: String,
    on_saved: Callback<String>,
) -> impl IntoView {
    let existing_id = contact.as_ref().map(|c| c.id.clone());
    let editing = StoredValue::new(existing_id.clone());

    let seed = contact.unwrap_or_default();
    let account_owned_identity = seed.has_account();
    let account_identity = account_owned_identity.then(|| view! { <AccountIdentity contact=seed.clone() /> });
    let initial_organization_name = if !seed.organization_name.is_empty() {
        seed.organization_name.clone()
    } else {
        organizations
            .get_untracked()
            .into_iter()
            .find_map(|(id, name)| (id == initial_organization_id).then_some(name))
            .unwrap_or_default()
    };
    let first_name = RwSignal::new(seed.first_name.clone());
    let last_name = RwSignal::new(seed.last_name.clone());
    let preferred_name = RwSignal::new(seed.preferred_name.clone());
    let email = RwSignal::new(seed.email.clone());
    let phone = RwSignal::new(seed.phone.clone());
    let mobile = RwSignal::new(seed.mobile.clone());
    let address = RwSignal::new(seed.address.clone());
    let job_title = RwSignal::new(seed.job_title.clone());
    let credentials = RwSignal::new(seed.credentials.clone());
    let secondary_email = RwSignal::new(seed.secondary_email.clone());
    let organization_id = RwSignal::new(if seed.organization_id.is_empty() {
        initial_organization_id
    } else {
        seed.organization_id.clone()
    });
    let organization_query = RwSignal::new(initial_organization_name);
    let debounced_organization_query = RwSignal::new(String::new());
    let organization_results = RwSignal::new(Vec::<ActiveOrganizationSummary>::new());
    let organization_picker_open = RwSignal::new(false);
    let organization_search_generation = RwSignal::new(0u64);
    let selected_organization_archived = seed.organization_archived;
    let source = RwSignal::new(seed.source.clone());
    let description = RwSignal::new(seed.description.clone());
    let do_not_contact = RwSignal::new(seed.do_not_contact);
    let types = RwSignal::new(seed.types.clone());

    let error = RwSignal::new(String::new());
    let busy = RwSignal::new(false);

    Effect::new(move |_| {
        if !organization_picker_open.get() {
            return;
        }
        let query = debounced_organization_query.get();
        organization_search_generation.update(|generation| *generation += 1);
        let generation = organization_search_generation.get_untracked();
        spawn_local(async move {
            if let Ok(list) = search_active_organizations(query).await {
                if organization_search_generation.get_untracked() == generation {
                    organization_results.set(list);
                }
            }
        });
    });

    let submit = move |_| {
        if busy.get_untracked() {
            return;
        }
        let input = ContactInput {
            first_name: first_name.get_untracked(),
            last_name: last_name.get_untracked(),
            preferred_name: preferred_name.get_untracked(),
            email: email.get_untracked(),
            phone: phone.get_untracked(),
            mobile: mobile.get_untracked(),
            address: address.get_untracked(),
            job_title: job_title.get_untracked(),
            credentials: credentials.get_untracked(),
            secondary_email: secondary_email.get_untracked(),
            organization_id: organization_id.get_untracked(),
            types: types.get_untracked(),
            source: source.get_untracked(),
            description: description.get_untracked(),
            do_not_contact: do_not_contact.get_untracked(),
        };
        // Fail locally first so an obvious mistake does not need a round trip.
        if let Err(message) = input.validate() {
            error.set(message);
            return;
        }
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            let result = match editing.get_value() {
                Some(id) => update_contact(id.clone(), input).await.map(|()| id),
                None => create_contact(input).await,
            };
            match result {
                Ok(id) => on_saved.run(id),
                Err(e) => error.set(err_text(e)),
            }
            busy.set(false);
        });
    };

    let text_field =
        move |label: &'static str, signal: RwSignal<String>, placeholder: &'static str| {
            view! {
                <label class="block">
                    <span class=LABEL>{label}</span>
                    <input
                        class=INPUT
                        placeholder=placeholder
                        prop:value=move || signal.get()
                        on:input=move |e| signal.set(event_target_value(&e))
                    />
                </label>
            }
        };

    let mut on_organization_search = debounce(
        std::time::Duration::from_millis(300),
        move |value: String| debounced_organization_query.set(value),
    );

    view! {
        <div class="space-y-4">
            {account_identity}
            <div class="grid gap-3 sm:grid-cols-2">
                {(!account_owned_identity).then(|| view! {
                    {text_field("Account first name", first_name, "")}
                    {text_field("Account last name", last_name, "")}
                })}
                {text_field("Preferred name", preferred_name, "")}
                {text_field("Credentials", credentials, "MD, JD, LMSW\u{2026} shown after the name")}
                {(!account_owned_identity).then(|| text_field("Sign-in email", email, ""))}
                {text_field("Secondary email", secondary_email, "A second address, such as a personal one")}
                {(!account_owned_identity).then(|| text_field("Account phone", phone, ""))}
                {text_field("Mobile", mobile, "")}
                {text_field("Job title", job_title, "")}
                {text_field("Source", source, "How we met them")}
            </div>

            <div class="relative">
                <label class="block">
                    <span class=LABEL>"Organization"</span>
                    <input
                        type="search"
                        role="combobox"
                        aria-autocomplete="list"
                        aria-expanded=move || organization_picker_open.get().to_string()
                        class=INPUT
                        placeholder="Search active organizations"
                        prop:value=move || organization_query.get()
                        on:focus=move |_| organization_picker_open.set(true)
                        on:input=move |event| {
                            organization_id.set(String::new());
                            let value = event_target_value(&event);
                            organization_query.set(value.clone());
                            on_organization_search(value);
                            organization_picker_open.set(true);
                        }
                        on:keydown=move |event: leptos::ev::KeyboardEvent| {
                            if event.key() == "Escape" {
                                organization_picker_open.set(false);
                            }
                        }
                    />
                </label>
                <Show when=move || organization_picker_open.get()>
                    <div role="listbox" class="absolute z-10 mt-1 max-h-52 w-full overflow-y-auto rounded-xl border border-slate-700 bg-slate-900">
                        <button
                            type="button"
                            class="block w-full px-3 py-2 text-left text-sm text-slate-400 hover:bg-slate-800"
                            on:click=move |_| {
                                organization_id.set(String::new());
                                organization_query.set(String::new());
                                organization_picker_open.set(false);
                            }
                        >
                            "No organization"
                        </button>
                        {move || organization_results.get().into_iter().map(|organization| {
                            let id = organization.id.clone();
                            let name = organization.name.clone();
                            view! {
                                <button
                                    type="button"
                                    role="option"
                                    class="block w-full px-3 py-2 text-left text-sm text-slate-200 hover:bg-slate-800"
                                    on:click=move |_| {
                                        organization_id.set(id.clone());
                                        organization_query.set(name.clone());
                                        organization_picker_open.set(false);
                                    }
                                >
                                    {organization.name} " · " {organization.kind.label()}
                                </button>
                            }
                        }).collect_view()}
                    </div>
                </Show>
                <Show when=move || selected_organization_archived && !organization_id.get().is_empty()>
                    <p class="mt-1 text-xs text-amber-300">"This existing organization is archived. It can remain, but cannot be selected for a new link."</p>
                </Show>
            </div>

            {(!account_owned_identity).then(|| text_field("Account address", address, ""))}

            <ContactTypeSelector
                selected=Signal::derive(move || types.get())
                on_toggle=Callback::new(move |contact_type| {
                    types.update(|items| {
                        if let Some(index) = items.iter().position(|item| *item == contact_type) {
                            items.remove(index);
                        } else if items.len() < MAX_TYPES {
                            items.push(contact_type);
                        }
                    });
                })
            />

            <label class="block">
                <span class=LABEL>"Notes"</span>
                <textarea
                    class=INPUT
                    rows="3"
                    prop:value=move || description.get()
                    on:input=move |e| description.set(event_target_value(&e))
                />
            </label>

            <label class="flex items-center gap-2 text-sm text-slate-300">
                <input
                    type="checkbox"
                    class="h-4 w-4 rounded border-slate-700 bg-slate-950"
                    prop:checked=move || do_not_contact.get()
                    on:change=move |e| do_not_contact.set(event_target_checked(&e))
                />
                "Do not contact"
            </label>

            <Show when=move || !error.get().is_empty()>
                <p class="text-sm text-rose-300" role="alert">{move || error.get()}</p>
            </Show>

            <button
                type="button"
                on:click=submit
                prop:disabled=move || busy.get()
                class="rounded-full bg-primary-500 px-4 py-2 text-sm font-semibold text-white hover:bg-primary-600 disabled:opacity-50"
            >
                {move || {
                    if busy.get() {
                        "Saving\u{2026}"
                    } else if existing_id.is_some() {
                        "Save changes"
                    } else {
                        "Create contact"
                    }
                }}
            </button>
        </div>
    }
}

#[component]
fn AccountIdentity(contact: Contact) -> impl IntoView {
    let state = expect_context::<AppState>();
    let viewer_id = state
        .current_user_summary
        .with_untracked(|user| user.as_ref().map(|user| user.id.clone()))
        .unwrap_or_default();
    let is_own = !viewer_id.is_empty()
        && (contact.user_id == viewer_id || contact.openable_profile_id == viewer_id);
    let can_manage_users = state.has_operations_admin_permissions() && !contact.user_id.is_empty();
    let first = if contact.first_name.trim().is_empty() {
        "this person".to_string()
    } else {
        contact.first_name.trim().to_string()
    };
    let explanation = if is_own {
        "These come from your CRM account, so they can't be changed here. Change your name, phone, and address on your profile.".to_string()
    } else {
        format!("These come from {first}'s CRM account, so they can't be changed here. Only {first} can change their name, phone, and address, on their own profile.")
    };
    let heading = if is_own { "From your CRM account" } else { "From their CRM account" };
    let link = if is_own {
        Some(("/profile".to_string(), "Edit on your profile"))
    } else if can_manage_users {
        Some((format!("/admin/users/{}", contact.user_id), "Change sign-in email in Manage users"))
    } else {
        None
    };
    let fields = [
        ("Account first name", contact.first_name),
        ("Account last name", contact.last_name),
        ("Sign-in email", contact.email),
        ("Account phone", contact.phone),
        ("Account address", contact.address),
    ];
    view! {
        <section class="rounded-xl border border-slate-800 bg-slate-950/60 p-3" aria-labelledby="account-identity-heading">
            <div class="flex flex-wrap items-start justify-between gap-2">
                <h3 id="account-identity-heading" class="text-sm font-medium text-slate-200">{heading}</h3>
                {link.map(|(href, label)| view! {
                    <A href=href attr:class="text-xs font-medium text-primary-300 hover:text-primary-200">{label}</A>
                })}
            </div>
            <p class="mt-1 text-xs text-slate-500">{explanation}</p>
            <dl class="mt-3 grid gap-3 sm:grid-cols-2">
                {fields
                    .into_iter()
                    .map(|(label, value)| {
                        let shown = if value.trim().is_empty() { "\u{2014}".to_string() } else { value };
                        view! {
                            <div class="min-w-0">
                                <dt class=LABEL>{label}</dt>
                                <dd class="mt-1 break-words text-sm text-slate-100">{shown}</dd>
                            </div>
                        }
                    })
                    .collect_view()}
            </dl>
        </section>
    }
}

use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::components::A;

use crate::components::design::{icon, Icon, BTN, BTN_PRIMARY, BTN_SM, FIELD, HINT, INPUT, LBL};
use crate::server_fns::case_contacts::{
    add_case_contact, add_new_case_contact, check_case_contact, AccountMatch, CaseContactRole,
    ContactCheck, MatchedBy, NewCaseContact, NOTE_LIMIT,
};
use crate::server_fns::contacts::{search_active_contacts, ActiveContactSummary};
use crate::server_fns::err_text;
use crate::server_fns::users::AccountRole;

const PRIMARY_SM: &str = "inline-flex min-h-[34px] items-center justify-center whitespace-nowrap rounded-full border border-primary-600 bg-primary-600 px-3.5 text-[13.5px] font-semibold leading-none text-white hover:bg-primary-700 disabled:opacity-55";
const CHIP: &str = "inline-flex min-h-10 cursor-pointer items-center gap-1.5 rounded-full border px-3.5 text-sm font-semibold";
const CHIP_OFF: &str = "border-[#e4d8c6] bg-white text-slate-200";
const CHIP_ON: &str = "border-[#f5b041] bg-[#fdf0e1] text-[#92400e]";
const CLOSE: &str = "inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-full border border-slate-700 bg-white text-slate-200 hover:bg-sand-100";
const MATCH_H3: &str = "font-sans text-[15.5px] font-bold text-slate-200";
const MIN_QUERY: usize = 3;

#[derive(Clone, Copy, PartialEq)]
enum QueryKind {
    Name,
    Email,
    Phone,
}

fn query_kind(query: &str) -> QueryKind {
    let query = query.trim();
    if query.contains('@') {
        QueryKind::Email
    } else if query.chars().filter(char::is_ascii_digit).count() >= 7
        && !query.chars().any(char::is_alphabetic)
    {
        QueryKind::Phone
    } else {
        QueryKind::Name
    }
}

fn role_noun(role: AccountRole) -> &'static str {
    match role {
        AccountRole::OperationsAdmin => "an operations admin",
        AccountRole::SiteAdmin => "a site admin",
        _ => "a volunteer",
    }
}

fn staff_noun(role: AccountRole) -> &'static str {
    match role {
        AccountRole::OperationsAdmin => "a Mommy's Heart operations admin",
        AccountRole::SiteAdmin => "a Mommy's Heart site admin",
        _ => "a Mommy's Heart volunteer",
    }
}

fn access_phrase(access: &str) -> &'static str {
    match access {
        "Full access" => "with ",
        _ => "as a ",
    }
}

#[component]
pub fn AddContactDrawer(
    case_id: String,
    open: RwSignal<bool>,
    on_added: Callback<()>,
    #[prop(optional)] on_see_team: Option<Callback<()>>,
    #[prop(optional)] on_add_to_team: Option<Callback<(String, String)>>,
) -> impl IntoView {
    let case_id = StoredValue::new(case_id);
    let query = RwSignal::new(String::new());
    let settled = RwSignal::new(String::new());
    let debounce = RwSignal::new(0u64);
    let check = RwSignal::new(None::<ContactCheck>);
    let checked_for = RwSignal::new(String::new());
    let suggestions = RwSignal::new(Vec::<ActiveContactSummary>::new());
    let picked = RwSignal::new(None::<ActiveContactSummary>);
    let dismissed = RwSignal::new(false);
    let role = RwSignal::new(None::<CaseContactRole>);
    let name = RwSignal::new(String::new());
    let who = RwSignal::new(String::new());
    let phone = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let lookup = RwSignal::new(0u64);

    let reset = move || {
        query.set(String::new());
        settled.set(String::new());
        check.set(None);
        checked_for.set(String::new());
        suggestions.set(Vec::new());
        picked.set(None);
        dismissed.set(false);
        role.set(None);
        name.set(String::new());
        who.set(String::new());
        phone.set(String::new());
        note.set(String::new());
        error.set(String::new());
    };
    let close = move || {
        if busy.get_untracked() {
            return;
        }
        open.set(false);
        reset();
    };

    Effect::new(move |_| {
        if open.get() {
            set_timeout(
                || {
                    #[cfg(feature = "hydrate")]
                    {
                        use wasm_bindgen::JsCast;
                        if let Some(input) = document()
                            .get_element_by_id("add-contact-query")
                            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
                        {
                            let _ = input.focus();
                        }
                    }
                },
                std::time::Duration::from_millis(30),
            );
        }
    });

    Effect::new(move |_| {
        let value = query.get();
        debounce.update(|n| *n += 1);
        let generation = debounce.get_untracked();
        set_timeout(
            move || {
                if debounce.try_get_untracked() == Some(generation) {
                    let _ = settled.try_set(value.trim().to_string());
                }
            },
            std::time::Duration::from_millis(300),
        );
    });

    Effect::new(move |_| {
        let value = settled.get();
        if !open.get_untracked() {
            return;
        }
        lookup.update(|n| *n += 1);
        let generation = lookup.get_untracked();
        if value.chars().count() < MIN_QUERY {
            check.set(None);
            checked_for.set(String::new());
            suggestions.set(Vec::new());
            return;
        }
        spawn_local(async move {
            let found = check_case_contact(case_id.get_value(), value.clone()).await;
            let similar = search_active_contacts(value.clone()).await;
            if lookup.try_get_untracked() != Some(generation) {
                return;
            }
            match found {
                Ok(found) => {
                    let linked = found
                        .account
                        .as_ref()
                        .map(|a| a.contact_id.clone())
                        .unwrap_or_default();
                    check.set(Some(found));
                    suggestions.set(
                        similar
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|c| c.id != linked)
                            .take(4)
                            .collect(),
                    );
                    error.set(String::new());
                }
                Err(e) => {
                    check.set(None);
                    suggestions.set(Vec::new());
                    error.set(err_text(e));
                }
            }
            checked_for.set(value);
            dismissed.set(false);
        });
    });

    Effect::new(move |_| {
        let value = query.get();
        if query_kind(&value) == QueryKind::Phone {
            phone.set(value.trim().to_string());
        }
    });

    let account = move || {
        if picked.with(Option::is_some) || checked_for.get() != query.get().trim() {
            return None;
        }
        check.get().and_then(|c| c.account)
    };
    let blocking = move || !dismissed.get() && account().is_some();

    let submit = move |_| {
        if busy.get_untracked() {
            return;
        }
        let Some(chosen_role) = role.get_untracked() else {
            error.set("Choose their role on this case.".into());
            return;
        };
        let typed = query.get_untracked().trim().to_string();
        let kind = query_kind(&typed);
        let existing = picked.get_untracked().map(|c| c.id);
        let person = NewCaseContact {
            name: if kind == QueryKind::Name { typed.clone() } else { name.get_untracked() },
            email: if kind == QueryKind::Email { typed.clone() } else { String::new() },
            phone: phone.get_untracked(),
            job_title: who.get_untracked(),
            role: chosen_role,
            note: note.get_untracked(),
        };
        if existing.is_none() && person.name.trim().is_empty() {
            error.set("Enter their name.".into());
            return;
        }
        busy.set(true);
        error.set(String::new());
        spawn_local(async move {
            let result = match existing {
                Some(contact_id) => {
                    add_case_contact(case_id.get_value(), contact_id, chosen_role, person.note, false).await
                }
                None => add_new_case_contact(case_id.get_value(), person).await,
            };
            busy.set(false);
            match result {
                Ok(()) => {
                    on_added.run(());
                    open.set(false);
                    reset();
                }
                Err(e) => error.set(err_text(e)),
            }
        });
    };

    let status_line = move || {
        let typed = query.get();
        if picked.with(Option::is_some) || account().is_some() || checked_for.get() != typed.trim() {
            return None;
        }
        let checked = check.with(|c| c.as_ref().is_some_and(|c| c.accounts_checked));
        let has_similar = suggestions.with(|s| !s.is_empty());
        (checked && !has_similar).then(|| view! {
            <p class="-mt-1.5 flex items-center gap-1.5 text-[13.5px] font-semibold text-[#11633f]">
                {icon(Icon::Check, "h-4 w-4")}
                "No Mommy's Heart login found. This is a new contact."
            </p>
        })
    };

    let similar_list = move || {
        if picked.with(Option::is_some) || blocking() {
            return None;
        }
        let list = suggestions.get();
        (!list.is_empty()).then(|| view! {
            <div class="-mt-1.5 rounded-xl border border-[#ebe1d1] bg-[#f6f1e8] px-3 py-2.5">
                <p class="text-[13px] font-semibold text-[#5b4f43]">"Already in Contacts? Pick them so they aren't added twice."</p>
                <ul class="mt-1.5 space-y-1">
                    {list
                        .into_iter()
                        .map(|c| {
                            let label = c.label.clone();
                            view! {
                                <li>
                                    <button
                                        type="button"
                                        class="w-full truncate rounded-lg px-2 py-1 text-left text-sm font-semibold text-slate-200 hover:bg-white"
                                        on:click=move |_| {
                                            phone.set(String::new());
                                            picked.set(Some(c.clone()));
                                        }
                                    >
                                        {label}
                                    </button>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            </div>
        })
    };

    let match_card = move || {
        if dismissed.get() {
            return None;
        }
        let found: AccountMatch = account()?;
        let first = if found.first_name.trim().is_empty() { found.name.clone() } else { found.first_name.clone() };
        let first_sv = StoredValue::new(first.clone());
        let how = match (found.matched_by, found.email.is_empty()) {
            (MatchedBy::Email, _) => format!("Matched by email ({}).", found.email),
            (MatchedBy::Name, true) => "Matched by name.".to_string(),
            (MatchedBy::Name, false) => format!("Matched by name ({}).", found.email),
        };
        let card = if found.on_team {
            let heading = if found.role.is_site_admin() {
                format!("{} can already open this case", found.name)
            } else {
                format!("{} is already on the Case team", found.name)
            };
            let note_href = format!("/cases/{}/notes/new", case_id.get_value());
            view! {
                <h3 class=MATCH_H3>{heading}</h3>
                <p class="mt-1 text-[13.5px] text-[#5b4a2c]">
                    {format!(
                        "{first} is {} with a CRM login, and can already open this case {}",
                        staff_noun(found.role),
                        access_phrase(&found.access),
                    )}
                    <b>{found.access.clone()}</b>
                    ". There's nothing to add here."
                </p>
                <div class="mt-3 flex flex-wrap gap-2">
                    <button type="button" class=PRIMARY_SM on:click=move |_| close()>"Done"</button>
                    {on_see_team.map(|see| view! {
                        <button
                            type="button"
                            class=BTN_SM
                            on:click=move |_| {
                                close();
                                see.run(());
                            }
                        >
                            "See Case team"
                        </button>
                    })}
                </div>
                <p class="mt-3 text-[13.5px] text-[#5b4a2c]">
                    {format!("Leaving {first} a handoff message? ")}
                    <A href=note_href attr:class="text-primary-300 underline underline-offset-[3px]">"Write a case note"</A>
                    " so it's saved with the case history."
                </p>
            }
            .into_any()
        } else {
            let user_id = found.user_id.clone();
            let search = if found.email.is_empty() { found.name.clone() } else { found.email.clone() };
            let can_assign = !found.role.is_site_admin();
            view! {
                <h3 class=MATCH_H3>{format!("{} has a Mommy's Heart login", found.name)}</h3>
                <p class="mt-1 text-[13.5px] text-[#5b4a2c]">
                    {format!("{first} is {}. Contacts can't open the case, so adding them here won't let them work on it. To give them access, add them to the Case team.", role_noun(found.role))}
                </p>
                <div class="mt-3 flex flex-wrap gap-2">
                    {on_add_to_team.filter(|_| can_assign).map(|add| {
                        let user_id = user_id.clone();
                        let search = search.clone();
                        view! {
                            <button
                                type="button"
                                class=PRIMARY_SM
                                on:click=move |_| {
                                    close();
                                    add.run((user_id.clone(), search.clone()));
                                }
                            >
                                {format!("Add {} to Case team", first_sv.get_value())}
                            </button>
                        }
                    })}
                    <button type="button" class=BTN_SM on:click=move |_| close()>"Cancel"</button>
                </div>
                {(on_add_to_team.is_some() && can_assign).then(|| view! {
                    <p class=format!("mt-2 {HINT}")>"Next you'll choose their access level: Viewer, Contributor or Manager."</p>
                })}
            }
            .into_any()
        };
        let after = if found.on_team {
            view! {
                <p class="mt-2.5 text-[13.5px] text-slate-500">
                    {how}
                    {if found.matched_by == MatchedBy::Name { " Different person with the same name? " } else { " Need them in the address book anyway? " }}
                    <button type="button" class="text-primary-300 underline underline-offset-[3px]" on:click=move |_| dismissed.set(true)>
                        "Add as a contact anyway"
                    </button>
                </p>
            }
            .into_any()
        } else {
            let linked = (!found.contact_id.is_empty()).then(|| ActiveContactSummary {
                id: found.contact_id.clone(),
                label: found.name.clone(),
                ..ActiveContactSummary::default()
            });
            view! {
                <p class="mt-2.5 text-[13.5px] text-slate-500">
                    {format!("Is {first} in your address book for another reason, like a family member of the client? ")}
                    <button
                        type="button"
                        class="text-primary-300 underline underline-offset-[3px]"
                        on:click=move |_| {
                            if linked.is_some() {
                                picked.set(linked.clone());
                            }
                            dismissed.set(true);
                        }
                    >
                        "Add as a contact anyway"
                    </button>
                    ". They still won't be able to open the case."
                </p>
            }
            .into_any()
        };
        Some(view! {
            <div class="rounded-2xl border border-[#fcd34d] bg-[#fffdf5] p-4" role="status">
                <div class="flex items-start gap-2.5">
                    <span class="mt-px text-[#7a4a06]">{icon(Icon::Info, "h-5 w-5")}</span>
                    <div class="min-w-0">{card}</div>
                </div>
            </div>
            {after}
            <div class="flex flex-col gap-1 border-t border-[#efe6d8] pt-4 text-[#8a7e72]">
                <p class="text-[13.5px] font-bold">"Role, phone and note"</p>
                <p class="text-[13.5px]">"These open once you've dealt with the match above."</p>
            </div>
        })
    };

    let role_chips = move || {
        CaseContactRole::PICKER
            .into_iter()
            .map(|item| {
                let checked = move || {
                    role.get().is_some_and(|r| {
                        r == item || (item == CaseContactRole::Other && CaseContactRole::SPECIFIC.contains(&r))
                    })
                };
                view! {
                    <label class=move || format!("{CHIP} {}", if checked() { CHIP_ON } else { CHIP_OFF })>
                        <input
                            type="radio"
                            name="add-contact-role"
                            class="accent-[#b45309]"
                            prop:checked=checked
                            on:change=move |_| role.set(Some(item))
                        />
                        {item.label()}
                    </label>
                }
            })
            .collect_view()
    };

    let specific_role = move || {
        let current = role.get()?;
        (current == CaseContactRole::Other || CaseContactRole::SPECIFIC.contains(&current)).then(|| view! {
            <div class=format!("{FIELD} mt-2.5")>
                <label class=LBL for="add-contact-kind">
                    "More specific role " <span class="font-medium text-slate-500">"(optional)"</span>
                </label>
                <select
                    id="add-contact-kind"
                    class=INPUT
                    prop:value=move || role.get().map(|r| r.slug().to_string()).unwrap_or_default()
                    on:change=move |ev| role.set(CaseContactRole::from_slug(&event_target_value(&ev)))
                >
                    <option value="other">"Other"</option>
                    {CaseContactRole::SPECIFIC
                        .into_iter()
                        .map(|r| view! { <option value=r.slug()>{r.label()}</option> })
                        .collect_view()}
                </select>
            </div>
        })
    };

    let fields = move || {
        if blocking() {
            return None;
        }
        let kind = query_kind(&query.get());
        let existing = picked.get();
        let note_href = format!("/cases/{}/notes/new", case_id.get_value());
        Some(view! {
            {existing.clone().map(|c| view! {
                <p class="-mt-1.5 flex flex-wrap items-center gap-x-2 text-[13.5px] text-[#5b4f43]">
                    <span>
                        <b>{c.label}</b>
                        " is already in Contacts. Their phone and details stay on their contact record."
                    </span>
                    <button type="button" class="font-semibold text-primary-300 underline underline-offset-[3px]" on:click=move |_| picked.set(None)>
                        "Change"
                    </button>
                </p>
            })}
            {(existing.is_none() && kind != QueryKind::Name).then(|| view! {
                <div class=FIELD>
                    <label class=LBL for="add-contact-name">"Name"</label>
                    <input
                        id="add-contact-name"
                        class=INPUT
                        prop:value=move || name.get()
                        on:input=move |ev| name.set(event_target_value(&ev))
                    />
                </div>
            })}
            <fieldset class="m-0 border-0 p-0">
                <legend class=format!("{LBL} mb-2")>"Role on this case"</legend>
                <div class="flex flex-wrap gap-2">{role_chips}</div>
                {specific_role}
            </fieldset>
            {existing.is_none().then(|| view! {
                <div class=FIELD>
                    <label class=LBL for="add-contact-who">
                        "Who they are " <span class="font-medium text-slate-500">"(optional)"</span>
                    </label>
                    <input
                        id="add-contact-who"
                        class=INPUT
                        placeholder="Like Paralegal, Riverside Legal Aid"
                        prop:value=move || who.get()
                        on:input=move |ev| who.set(event_target_value(&ev))
                    />
                </div>
                <div class=FIELD>
                    <label class=LBL for="add-contact-phone">"Phone"</label>
                    <input
                        id="add-contact-phone"
                        type="tel"
                        class=INPUT
                        prop:value=move || phone.get()
                        on:input=move |ev| phone.set(event_target_value(&ev))
                    />
                </div>
            })}
            <div class=FIELD>
                <label class=LBL for="add-contact-note">
                    "Short note " <span class="font-medium text-slate-500">"(optional)"</span>
                </label>
                <textarea
                    id="add-contact-note"
                    class=format!("{INPUT} min-h-[72px] resize-y leading-[1.45]")
                    maxlength=NOTE_LIMIT.to_string()
                    prop:value=move || note.get()
                    on:input=move |ev| note.set(event_target_value(&ev))
                ></textarea>
                <p class=format!("{HINT} flex justify-between gap-2.5")>
                    <span>
                        "A line or two, like the best time to call. Updates and handoff messages go in a "
                        <A href=note_href attr:class="text-primary-300 underline underline-offset-[3px]">"case note"</A>
                        "."
                    </span>
                    <span class="shrink-0">{move || format!("{} / {NOTE_LIMIT}", note.with(|n| n.chars().count()))}</span>
                </p>
            </div>
            <div class="mt-1 flex justify-end gap-2">
                <button type="button" class=BTN on:click=move |_| close()>"Cancel"</button>
                <button type="button" class=BTN_PRIMARY prop:disabled=move || busy.get() on:click=submit>
                    {move || if busy.get() { "Adding\u{2026}" } else { "Add contact" }}
                </button>
            </div>
        })
    };

    view! {
        <Show when=move || open.get()>
            <div
                class="fixed inset-0 z-40 bg-[rgba(43,38,34,.42)]"
                on:click=move |_| close()
                aria-hidden="true"
            ></div>
            <div
                role="dialog"
                aria-modal="true"
                aria-labelledby="add-contact-heading"
                class="fixed inset-y-0 right-0 z-50 flex w-full max-w-[480px] flex-col gap-4 overflow-y-auto bg-[#fffdf9] px-5 py-[26px] shadow-[-10px_0_30px_rgba(60,40,20,.15)] sm:px-7"
                on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                    if ev.key() == "Escape" {
                        close();
                    }
                }
            >
                <div class="flex items-start justify-between gap-3">
                    <div class="flex items-center gap-2.5">
                        <span class="inline-flex h-9 w-9 items-center justify-center rounded-full bg-[#f3ece1] text-[#6b6157]">
                            {icon(Icon::AddressBook, "h-4 w-4")}
                        </span>
                        <h2 id="add-contact-heading" class="font-serif text-2xl font-semibold text-slate-200">"Add a contact"</h2>
                    </div>
                    <button type="button" class=CLOSE aria-label="Close" on:click=move |_| close()>
                        {icon(Icon::Cross, "h-[18px] w-[18px]")}
                    </button>
                </div>
                <p class="text-[14.5px] text-slate-500">
                    "For people outside Mommy's Heart, like family or a caseworker at another agency. Contacts can't log in or see the case."
                </p>
                <div class=FIELD>
                    <label class=LBL for="add-contact-query">"Name, email or phone"</label>
                    <input
                        id="add-contact-query"
                        class=move || {
                            if blocking() {
                                format!("{INPUT} border-[#f5b041] shadow-[0_0_0_3px_#fef3c7]")
                            } else {
                                INPUT.to_string()
                            }
                        }
                        autocomplete="off"
                        prop:value=move || query.get()
                        prop:disabled=move || busy.get() || picked.with(Option::is_some)
                        on:input=move |ev| query.set(event_target_value(&ev))
                    />
                </div>
                {status_line}
                {similar_list}
                {match_card}
                {fields}
                <Show when=move || !error.get().is_empty()>
                    <p class="text-sm font-semibold text-rose-300" role="alert">{move || error.get()}</p>
                </Show>
            </div>
        </Show>
    }
}

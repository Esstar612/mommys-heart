use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::components::A;

use crate::components::admin_case_team::CaseTeam;
use crate::components::ai_case::{AiNeedsYouItem, AiOverview, AiPlanCard, AiSummaryCard};
use crate::components::case_contacts::{person_row_dom_id, CaseContactsPanel};
use crate::components::case_needs_you::{
    tasks_for, Due, SharedPlan, YourTasks, TILE, TILE_BUTTON, TILE_ICON, TILE_TEXT, TILE_TITLE,
};
use crate::components::case_plan::CasePlanCard;
use crate::components::case_questionnaires::intake_status;
use crate::components::case_add_contact::AddContactDrawer;
use crate::components::design::{icon, Icon, BTN, BTN_PRIMARY, BTN_SM};
use crate::helpers::format::{
    access_label, initials, is_long_answer, reflow_pasted_text,
};
pub(crate) use crate::helpers::format::month_day;
use crate::helpers::visibility::Visibility;
use crate::server_fns::case_contacts::{list_case_contacts, CaseContact, CaseContactRole};
use crate::server_fns::case_notes::{
    list_case_notes, CaseNoteListFilters, CaseNoteListItem, CaseNoteState,
};
use crate::server_fns::case_properties::CaseProperty;
use crate::server_fns::closing_notes::{list_closing_notes, ClosingNoteSummary, NoteState};
use crate::server_fns::legal_memos::{list_legal_memos, LegalMemoSummary, MemoStatus};
use crate::server_fns::case_team::load_case_team;
use crate::server_fns::cases::list_case_team;
use crate::server_fns::users::AccountRole;
use crate::server_fns::err_text;
use crate::state::AppState;

const CARD: &str =
    "rounded-card border border-slate-800 bg-slate-900 px-[22px] pt-5 pb-[22px] shadow-card";
const CARD_HEAD: &str =
    "-mx-[22px] flex items-center justify-between gap-2 border-b border-slate-800 px-[22px] pb-3.5";
const LINK: &str = "text-sm font-semibold text-primary-300 underline-offset-2 hover:underline";
const RECENT_LIMIT: usize = 4;
const MAX_TILES: usize = 3;
const DRAFT_PAGE: i64 = 100;

#[derive(Clone, PartialEq)]
struct DraftItem {
    href: String,
    line: String,
    title: String,
    text: &'static str,
    at: String,
}

#[derive(Clone)]
struct TeamRow {
    user_id: String,
    name: String,
    capabilities: Vec<crate::server_fns::capabilities::CaseCapability>,
    role: AccountRole,
}

#[component]
pub fn CaseOverview(
    case_id: String,
    properties: Signal<Vec<CaseProperty>>,
    client_first_name: String,
    show_intake: bool,
    show_case_info: bool,
    show_people: bool,
    show_team: bool,
    can_edit_people: bool,
    show_plan: bool,
    show_legal_drafts: bool,
    can_edit_plan: bool,
    can_note_plan: bool,
    accepts_changes: bool,
    on_open_intake: Callback<()>,
    on_open_notes: Callback<()>,
) -> impl IntoView {
    let state = expect_context::<AppState>();
    let viewer_id = StoredValue::new(
        state
            .current_user_summary
            .with_untracked(|user| user.as_ref().map(|user| user.id.clone()))
            .unwrap_or_default(),
    );
    let case_sv = StoredValue::new(case_id.clone());
    let notes = RwSignal::new(Vec::<CaseNoteListItem>::new());
    let drafts = RwSignal::new(Vec::<CaseNoteListItem>::new());
    let notes_loading = RwSignal::new(true);
    let notes_error = RwSignal::new(String::new());
    let contacts = RwSignal::new(Vec::<CaseContact>::new());
    let contacts_error = RwSignal::new(String::new());
    let managing_people = RwSignal::new(false);
    let adding_contact = RwSignal::new(false);
    let contacts_version = RwSignal::new(0u32);
    let team_preselect = RwSignal::new(None::<(String, String)>);
    let focused_person = RwSignal::new(None::<String>);
    let open_people_panel = move |person: Option<String>| {
        let target = person.as_deref().map(person_row_dom_id);
        focused_person.set(person);
        managing_people.set(true);
        reveal_when_ready(target.unwrap_or_else(|| PEOPLE_PANEL_ID.to_string()), 0);
    };
    let ai = show_plan.then(|| AiOverview::new(case_id.clone()));
    let plan = show_plan.then(|| SharedPlan::new(case_id.clone()));
    let my_tasks = Memo::new(move |_| {
        plan.filter(|_| accepts_changes)
            .map(|plan| plan.actions.with(|a| tasks_for(a, &viewer_id.get_value())))
            .unwrap_or_default()
    });
    let memo_drafts = RwSignal::new(Vec::<LegalMemoSummary>::new());
    let closing_drafts = RwSignal::new(Vec::<ClosingNoteSummary>::new());
    let drafts_loading = RwSignal::new(show_legal_drafts);
    let drafts_error = RwSignal::new(String::new());
    if show_legal_drafts {
        let case_id = case_id.clone();
        spawn_local(async move {
            match list_legal_memos(case_id.clone()).await {
                Ok(found) => {
                    let _ = memo_drafts.try_set(found);
                }
                Err(e) => {
                    let _ = drafts_error.try_set(err_text(e));
                }
            }
            match list_closing_notes(case_id).await {
                Ok(found) => {
                    let _ = closing_drafts.try_set(found.notes);
                }
                Err(e) => {
                    let _ = drafts_error.try_set(err_text(e));
                }
            }
            let _ = drafts_loading.try_set(false);
        });
    }

    {
        let case_id = case_id.clone();
        spawn_local(async move {
            let recent =
                list_case_notes(case_id.clone(), CaseNoteListFilters::default(), 0, 20).await;
            let own_drafts = own_note_drafts(case_id).await;
            let _ = notes_loading.try_set(false);
            match (recent, own_drafts) {
                (Ok(recent), Ok(own_drafts)) => {
                    let _ = notes.try_set(recent.items);
                    let _ = drafts.try_set(own_drafts);
                }
                (Err(e), _) | (_, Err(e)) => {
                    let _ = notes_error.try_set(err_text(e));
                }
            }
        });
    }
    let load_contacts = move || {
        let case_id = case_sv.get_value();
        spawn_local(async move {
            match list_case_contacts(case_id).await {
                Ok(found) => {
                    let _ = contacts.try_set(found);
                    let _ = contacts_error.try_set(String::new());
                }
                Err(e) => {
                    let _ = contacts_error.try_set(err_text(e));
                }
            }
        });
    };
    if show_people {
        load_contacts();
        // The summary reflects changes made in the full list once it closes.
        Effect::new(move |was_open: Option<bool>| {
            let open = managing_people.get();
            if was_open == Some(true) && !open {
                load_contacts();
            }
            open
        });
    }

    let team = RwSignal::new(Vec::<TeamRow>::new());
    let team_loading = RwSignal::new(show_team);
    let team_error = RwSignal::new(String::new());
    let team_reload = RwSignal::new(0u32);
    // Reactive so the Edit button appears if the role loads after mount.
    let can_edit_team = move || show_team && state.has_operations_admin_permissions();
    let is_site_admin = untrack(|| state.is_site_admin());
    let editing_team = RwSignal::new(false);
    let team_notice = RwSignal::new(String::new());
    let editor_reload = RwSignal::new(0u32);
    if show_team {
        Effect::new(move |_| {
            let generation = team_reload.get();
            // Admins read the editor's source so both views list the same people.
            let full = can_edit_team();
            spawn_local(async move {
                let case_id = case_sv.get_value();
                let result = if full {
                    load_case_team(case_id).await.map(|members| {
                        members
                            .into_iter()
                            .map(|m| TeamRow {
                                name: m.full_name(),
                                user_id: m.user_id,
                                capabilities: m.capabilities,
                                role: m.role,
                            })
                            .collect::<Vec<_>>()
                    })
                } else {
                    list_case_team(case_id).await.map(|members| {
                        members
                            .into_iter()
                            .map(|m| TeamRow {
                                user_id: m.user_id,
                                name: m.name,
                                capabilities: m.capabilities,
                                role: m.role,
                            })
                            .collect::<Vec<_>>()
                    })
                };
                if team_reload.try_get_untracked() != Some(generation) {
                    return;
                }
                let _ = team_loading.try_set(false);
                match result {
                    Ok(members) => {
                        let _ = team.try_set(members);
                        let _ = team_error.try_set(String::new());
                    }
                    Err(e) => {
                        let _ = team_error.try_set(err_text(e));
                    }
                }
            });
        });
    }
    let close_team_editor = Callback::new(move |saved: Option<String>| {
        editing_team.set(false);
        team_preselect.set(None);
        if let Some(message) = saved {
            team_notice.set(message);
            team_reload.update(|value| *value += 1);
        }
    });
    let explain_access = RwSignal::new(false);
    let team_client = if client_first_name.is_empty() {
        "the client's".to_string()
    } else {
        format!("{client_first_name}'s")
    };
    let team_summary = move || {
        if !show_team {
            return ().into_any();
        }
        let team_client = team_client.clone();
        view! {
            <section id=TEAM_CARD_ID tabindex="-1" class=format!("{CARD} scroll-mt-24 focus:outline-none") aria-labelledby="team-heading">
                <div class=CARD_HEAD>
                    <div class="flex min-w-0 items-center gap-2.5">
                        <span class="inline-flex h-[30px] w-[30px] shrink-0 items-center justify-center rounded-full bg-[#fde7cf] text-[#b45309]">
                            {icon(Icon::Lock, "h-4 w-4")}
                        </span>
                        <h2 id="team-heading" class="whitespace-nowrap font-serif text-[19px] font-semibold">"Case team"</h2>
                    </div>
                    {move || can_edit_team().then(|| view! {
                        <button
                            type="button"
                            class=BTN_SM
                            aria-label="Edit case team"
                            aria-expanded=move || editing_team.get().to_string()
                            on:click=move |_| {
                                team_notice.set(String::new());
                                team_preselect.set(None);
                                editing_team.update(|open| *open = !*open);
                            }
                        >
                            {icon(Icon::Pencil, "h-4 w-4")}
                            "Edit"
                        </button>
                    })}
                </div>
                <p class=format!("{STRIP} border-[#f5cfa3] bg-[#fdf0e1] text-[#7c2d12]")>
                    <b>"Mommy's Heart staff and volunteers"</b>
                </p>
                <Show when=move || !team_notice.get().is_empty()>
                    <p class="mt-3 text-sm text-emerald-300" role="status">{move || team_notice.get()}</p>
                </Show>
                {move || {
                    if team_loading.get() {
                        return view! { <p class="mt-3 text-sm text-slate-500">"Loading\u{2026}"</p> }.into_any();
                    }
                    if !team_error.get().is_empty() {
                        return view! { <p class="mt-3 text-sm text-rose-400">{team_error.get()}</p> }.into_any();
                    }
                    let members: Vec<TeamRow> = team
                        .get()
                        .into_iter()
                        .filter(|m| m.role.has_volunteer_privileges())
                        .collect();
                    if members.is_empty() {
                        return view! { <p class="mt-3 text-sm text-slate-500">"No one is assigned to this case yet."</p> }.into_any();
                    }
                    let admin_view = can_edit_team();
                    view! {
                        <ul>
                            {members
                                .into_iter()
                                .map(|member| {
                                    let access = access_label(&member.capabilities).map(|(label, _)| label);
                                    let href = if admin_view {
                                        format!("/admin/users/{}", member.user_id)
                                    } else {
                                        format!("/profile/{}", member.user_id)
                                    };
                                    let is_you = viewer_id.with_value(|v| *v == member.user_id);
                                    view! {
                                        <li class=ROW>
                                            <span
                                                aria-hidden="true"
                                                class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-[#f3ece1] text-sm font-bold text-[#5b4f43]"
                                            >
                                                {initials(&member.name)}
                                            </span>
                                            <div class="min-w-0 flex-1">
                                                <p class="font-bold leading-[1.3] wrap-anywhere">
                                                    <A href=href attr:class="hover:text-primary-300">{member.name}</A>
                                                    {is_you.then(|| view! { <span class="font-medium text-slate-500">" (you)"</span> })}
                                                </p>
                                                <p class="mt-[3px] flex flex-wrap items-center gap-1.5 text-[13.5px] text-slate-500">
                                                    {member.role.label()}
                                                    {access.map(|label| view! {
                                                        <span class=format!("inline-flex items-center gap-[5px] whitespace-nowrap rounded-full px-[9px] py-px text-[12.5px] font-bold leading-5 {}", access_pill(label))>
                                                            {icon(Icon::Lock, "h-3 w-3")}
                                                            {label}
                                                        </span>
                                                    })}
                                                </p>
                                            </div>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                        .into_any()
                }}
                <div class=FOOT>
                    <p>
                        {format!("Only people on this list, and admins, can open this case and see {team_client} private information. ")}
                        <button
                            type="button"
                            class=FOOT_LINK
                            aria-expanded=move || explain_access.get().to_string()
                            on:click=move |_| explain_access.update(|open| *open = !*open)
                        >
                            "What each access level can do"
                        </button>
                    </p>
                    <Show when=move || explain_access.get()>
                        <dl class="mt-2 space-y-1.5">
                            {ACCESS_LEVELS
                                .iter()
                                .map(|(level, what)| view! {
                                    <div>
                                        <dt class="inline font-bold text-slate-200">{*level}</dt>
                                        <dd class="inline">{format!(": {what}")}</dd>
                                    </div>
                                })
                                .collect_view()}
                        </dl>
                    </Show>
                </div>
            </section>
        }
        .into_any()
    };

    let intake = Memo::new(move |_| properties.with(|all| intake_status(all)));
    let intake_item = move || {
        let (intake_active, intake_summary) = intake.get();
        (show_intake && intake_active > 0).then(|| {
            view! {
                <div class=format!("{TILE} border-[#fcd34d] bg-[#fffdf5]")>
                    <span class=format!("{TILE_ICON} bg-[#fef3c7] text-[#b45309]")>
                        <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="6" y="4" width="12" height="17" rx="2"></rect><path d="M9 4h6v3H9z"></path><path d="M9 12h6M9 16h4"></path></svg>
                    </span>
                    <p class=format!("{TILE_TITLE} flex flex-wrap items-center gap-1")>
                        "Case intake"
                        <span class="rounded-full bg-[#fef3c7] px-2 text-xs font-semibold leading-5 text-[#7a4a06]">
                            {format!("{intake_active} active")}
                        </span>
                    </p>
                    <p class=format!("{TILE_TEXT} text-slate-500")>{intake_summary.clone()}</p>
                    <A
                        href=format!("/cases/{}/intake", case_sv.get_value())
                        attr:class=format!("{TILE_BUTTON} {BTN_PRIMARY}")
                    >
                        "Open intake"
                    </A>
                </div>
            }
        })
    };

    let my_drafts = Memo::new(move |_| {
        if !accepts_changes {
            return Vec::new();
        }
        let case_id = case_sv.get_value();
        let viewer = viewer_id.get_value();
        let mut items: Vec<DraftItem> = drafts
            .get()
            .into_iter()
            .map(|n| DraftItem {
                href: format!("/cases/{case_id}/notes/{}", n.id),
                line: format!("Case note from {}", month_day(&n.activity_date)),
                title: format!("Your note from {} is still a draft", month_day(&n.activity_date)),
                text: "Only you and admins can see it until it's finalized.",
                at: n.created_at,
            })
            .collect();
        items.extend(
            memo_drafts
                .get()
                .into_iter()
                .filter(|m| {
                    m.author_id == viewer
                        && matches!(m.status, MemoStatus::Draft | MemoStatus::RevisionsRequested)
                })
                .map(|m| {
                    let revise = m.status == MemoStatus::RevisionsRequested;
                    DraftItem {
                        href: format!("/cases/{case_id}/legal-memos/{}", m.id),
                        line: format!("Legal memo: {}", m.title),
                        title: if revise {
                            format!("Your legal memo \u{201c}{}\u{201d} needs revisions", m.title)
                        } else {
                            format!("Your legal memo \u{201c}{}\u{201d} is still a draft", m.title)
                        },
                        text: if revise {
                            "The attorney asked for changes before approving it."
                        } else {
                            "Finish it and send it for attorney review."
                        },
                        at: m.created_at.clone(),
                    }
                }),
        );
        items.extend(
            closing_drafts
                .get()
                .into_iter()
                .filter(|c| c.author_id == viewer && c.state == NoteState::Draft)
                .map(|c| DraftItem {
                    href: format!("/cases/{case_id}/closing-notes/{}", c.id),
                    line: "Closing note".to_string(),
                    title: "Your closing note is still a draft".to_string(),
                    text: "Finish it to close or decline the case.",
                    at: c.created_at,
                }),
        );
        items.sort_by(|a, b| a.at.cmp(&b.at));
        items
    });

    let draft_tile = |body: AnyView| {
        view! {
            <div class=format!("{TILE} border-[#efe6d8] bg-white")>
                <span class=format!("{TILE_ICON} bg-[#f3ece1] text-[#5b4f43]")>
                    {icon(Icon::Pencil, "h-[19px] w-[19px]")}
                </span>
                {body}
            </div>
        }
    };
    let ai_waiting = move || ai.is_some_and(|ai| ai.undecided() > 0);
    let intake_waiting = move || show_intake && intake.with(|(active, _)| *active > 0);
    let drafts_tile = move || {
        let items = my_drafts.get();
        let free = MAX_TILES - usize::from(intake_waiting()) - usize::from(ai_waiting());
        if items.len() <= free {
            return items
                .into_iter()
                .map(|d| draft_tile(view! {
                    <p class=TILE_TITLE>{d.title}</p>
                    <p class=format!("{TILE_TEXT} text-slate-500")>{d.text}</p>
                    <A href=d.href attr:class=format!("{TILE_BUTTON} {BTN}")>"Open draft"</A>
                }.into_any()))
                .collect_view()
                .into_any();
        }
        let oldest = items[0].href.clone();
        draft_tile(view! {
            <p class=TILE_TITLE>{format!("You have {} drafts on this case", items.len())}</p>
            <ul class=format!("{TILE_TEXT} space-y-1")>
                {items
                    .into_iter()
                    .map(|d| view! {
                        <li class="truncate"><A href=d.href attr:class=LINK>{d.line}</A></li>
                    })
                    .collect_view()}
            </ul>
            <A href=oldest attr:class=format!("{TILE_BUTTON} {BTN}")>"Open oldest draft"</A>
        }.into_any())
        .into_any()
    };

    let other_count = move || {
        my_drafts.with(Vec::len) + usize::from(intake_waiting()) + usize::from(ai_waiting())
    };
    let overdue_count =
        move || my_tasks.with(|t| t.iter().filter(|t| matches!(t.due, Due::Overdue(_))).count());
    let today_count = move || my_tasks.with(|t| t.iter().filter(|t| t.due == Due::Today).count());
    let needs_count = move || other_count() + my_tasks.with(Vec::len);
    let needs_summary = move || {
        let mut parts = Vec::new();
        let overdue = overdue_count();
        if overdue > 0 {
            parts.push(format!("{overdue} overdue"));
        }
        let today = today_count();
        if today > 0 {
            parts.push(format!("{today} due today"));
        }
        let rest = needs_count() - overdue - today;
        if rest > 0 {
            let word = if parts.is_empty() { "" } else { "other " };
            parts.push(match rest {
                1 => format!("1 {word}item"),
                n => format!("{n} {word}items"),
            });
        }
        parts.join(" \u{b7} ")
    };

    let needs_loading = move || {
        notes_loading.get()
            || drafts_loading.get()
            || plan.is_some_and(|plan| plan.loading.get())
            || ai.is_some_and(|ai| ai.data.with(Option::is_none) && ai.load_error.with(String::is_empty))
    };
    let needs_error = move || {
        [
            Some(notes_error),
            Some(drafts_error),
            plan.map(|plan| plan.error),
            ai.map(|ai| ai.load_error),
        ]
            .into_iter()
            .flatten()
            .map(|error| error.get())
            .find(|error| !error.is_empty())
            .unwrap_or_default()
    };
    let needs_you = view! {
        <section aria-labelledby="needs-you-heading">
            <h2 id="needs-you-heading" class="font-serif text-2xl font-semibold text-slate-200">"What needs you today"</h2>
            <Show
                when=move || { !needs_loading() && needs_count() > 0 }
                fallback=move || {
                    let message = if needs_loading() {
                        "Loading\u{2026}".to_string()
                    } else if !needs_error().is_empty() {
                        needs_error()
                    } else {
                        "Nothing needs you on this case right now.".to_string()
                    };
                    view! { <p class="mt-1 text-sm text-slate-500">{message}</p> }
                }
            >
                <p class="mt-0.5 text-slate-500">{needs_summary}</p>
                <Show when=move || !needs_error().is_empty()>
                    <p role="alert" class="mt-1 text-sm text-rose-300">{needs_error}</p>
                </Show>
                <div class="mt-3.5 space-y-3.5">
                    {plan.map(|plan| view! {
                        <Show when=move || my_tasks.with(|t| !t.is_empty())>
                            <YourTasks tasks=my_tasks plan=plan can_complete={can_edit_plan || can_note_plan} />
                        </Show>
                    })}
                    <Show when=move || { other_count() > 0 }>
                        <div class="grid grid-cols-[repeat(auto-fit,minmax(min(220px,100%),1fr))] gap-3.5">
                            {intake_item}
                            {ai.map(|ai| view! { <AiNeedsYouItem ai=ai /> })}
                            {drafts_tile}
                        </div>
                    </Show>
                </div>
            </Show>
        </section>
    };

    let people_summary = move || {
        if !show_people {
            return ().into_any();
        }
        view! {
            <section class=CARD aria-labelledby="people-heading">
                <div class=CARD_HEAD>
                    <div class="flex min-w-0 items-center gap-2.5">
                        <span class="inline-flex h-[30px] w-[30px] shrink-0 items-center justify-center rounded-full bg-[#f3ece1] text-[#6b6157]">
                            {icon(Icon::AddressBook, "h-4 w-4")}
                        </span>
                        <h2 id="people-heading" class="whitespace-nowrap font-serif text-[19px] font-semibold">"Contacts"</h2>
                    </div>
                    {can_edit_people.then(|| view! {
                        <button type="button" on:click=move |_| adding_contact.set(true) class=BTN_SM>
                            {icon(Icon::Plus, "h-4 w-4")}
                            "Add"
                        </button>
                    })}
                </div>
                <p class=format!("{STRIP} border-[#ebe1d1] bg-[#f6f1e8] text-[#5b4f43]")>
                    <span>
                        <b>"Address book for this case."</b>
                        " Family, referrers and outside workers. They can't log in or see the case."
                    </span>
                </p>
                <Show when=move || !contacts_error.get().is_empty()>
                    <p class="mt-3 text-sm text-rose-400">{move || contacts_error.get()}</p>
                </Show>
                <ul>
                    {move || {
                        let list = contacts.get();
                        if list.is_empty() && contacts_error.with(String::is_empty) {
                            return view! { <li class="py-3 text-sm text-slate-500">"No contacts on this case yet."</li> }.into_any();
                        }
                        list.into_iter()
                            .map(|c| {
                                let link_id = c.id.clone();
                                let manage_label = format!("Manage {} on this case", c.contact_name);
                                let contact_href = format!("/contacts/{}", c.contact_id);
                                let who = contact_who(&c);
                                let reach = if !c.phone.trim().is_empty() {
                                    Some((format!("tel:{}", c.phone.trim()), c.phone.trim().to_string()))
                                } else if !c.email.trim().is_empty() {
                                    Some((format!("mailto:{}", c.email.trim()), c.email.trim().to_string()))
                                } else {
                                    None
                                };
                                let note = c.note.trim().to_string();
                                let staff_tag = if c.on_case_team {
                                    Some(("On Case team", "This person has a CRM login and is already on the Case team."))
                                } else if c.has_staff_login {
                                    Some(("Has CRM login", "This person has a Mommy's Heart login. To let them open the case, add them to the Case team."))
                                } else {
                                    None
                                };
                                view! {
                                    <li class="border-t border-[#f3ece1] py-3 first:border-t-0">
                                        <div class="flex items-start justify-between gap-2.5">
                                            <span class="min-w-0 pt-1">
                                                <A href=contact_href attr:class="block font-bold leading-[1.3] wrap-anywhere hover:text-primary-300">{c.contact_name}</A>
                                                <span class=format!("mt-[3px] inline-block rounded-full px-2 text-xs font-bold leading-[19px] {}", c.role.tag_classes())>
                                                    {c.role.label()}
                                                </span>
                                                {staff_tag.map(|(label, title)| view! {
                                                    <span title=title class="ml-1.5 mt-[3px] inline-block rounded-full bg-[#fef3c7] px-2 text-xs font-bold leading-[19px] text-[#7a4a06]">
                                                        {label}
                                                    </span>
                                                })}
                                            </span>
                                            {can_edit_people.then(|| view! {
                                                <button
                                                    type="button"
                                                    on:click=move |_| open_people_panel(Some(link_id.clone()))
                                                    aria-label=manage_label
                                                    class=format!("{BTN_SM} shrink-0 px-3")
                                                >
                                                    "Manage"
                                                </button>
                                            })}
                                        </div>
                                        {(!who.is_empty()).then(|| view! { <p class="mt-1 text-[13.5px] text-slate-500">{who}</p> })}
                                        {reach.map(|(href, text)| view! {
                                            <p class="mt-1.5 text-[13.5px]">
                                                <a href=href class="whitespace-nowrap text-slate-200 no-underline">{text}</a>
                                            </p>
                                        })}
                                        {(!note.is_empty()).then(|| view! { <ContactNote note=note /> })}
                                    </li>
                                }
                            })
                            .collect_view()
                            .into_any()
                    }}
                </ul>
                <p class=FOOT>
                    {show_team.then(|| view! {
                        "Adding someone from Mommy's Heart? Use "
                        <button type="button" class=FOOT_LINK on:click=move |_| reveal_when_ready(TEAM_CARD_ID.to_string(), 0)>
                            "Case team"
                        </button>
                        " instead. \u{b7} "
                    })}
                    <button
                        type="button"
                        class=FOOT_LINK
                        aria-expanded=move || managing_people.get().to_string()
                        on:click=move |_| {
                            if managing_people.get_untracked() {
                                managing_people.set(false);
                            } else {
                                open_people_panel(None);
                            }
                        }
                    >
                        {move || if managing_people.get() { "Hide all contacts" } else { "All contacts" }}
                    </button>
                </p>
            </section>
        }
        .into_any()
    };

    let client_label = if client_first_name.is_empty() {
        "The client can see these".to_string()
    } else {
        format!("{client_first_name} can see these")
    };
    // Client details, with intake safety notes; only loaded when `show_people` is true.
    let client_details = move || {
        let client = contacts.with(|all| {
            all.iter()
                .filter(|c| c.role == CaseContactRole::Client && !c.contact_archived)
                .max_by_key(|c| c.is_primary)
                .cloned()
        })?;
        let safety = properties.with(|all| {
            let mut safety = crate::helpers::client_safety::ClientSafety::default();
            for p in all
                .iter()
                .filter(|p| p.visibility == Visibility::VolunteerOnly)
                .filter(|p| p.section == crate::helpers::case_questionnaires::GENERAL_QUESTIONNAIRE.section)
            {
                safety.add_answer(&p.key, &p.value);
            }
            safety
        });
        let warnings = safety.warnings();
        let safe_line = safety.safe_line();
        let row = |label: &'static str, value: String| {
            (!value.trim().is_empty()).then(|| {
                view! {
                    <div class="flex justify-between gap-3">
                        <dt class="text-slate-500">{label}</dt>
                        <dd class="min-w-0 text-right break-words">{value}</dd>
                    </div>
                }
            })
        };
        Some(view! {
            <div class="mt-3.5 rounded-[14px] border border-slate-800 px-4 py-3">
                <p class="text-sm font-semibold text-slate-400">"Client"</p>
                <A
                    href=format!("/contacts/{}", client.contact_id)
                    attr:class="mt-1 block font-bold hover:text-primary-300"
                >
                    {client.contact_name}
                </A>
                <dl class="mt-2 space-y-1 text-[14.5px]">
                    {row("Phone", client.phone)}
                    {row("Email", client.email)}
                </dl>
                {(!warnings.is_empty()).then(|| view! {
                    <p class="mt-2 text-sm font-semibold text-rose-400">{warnings.join(" \u{b7} ")}</p>
                })}
                {safe_line.map(|line| view! { <p class="mt-1 text-sm text-slate-500">{line}</p> })}
            </div>
        })
    };
    let case_info = view! {
        <section class=CARD aria-labelledby="case-info-heading">
            <div class=CARD_HEAD>
                <h2 id="case-info-heading" class="text-[19px] font-semibold">"Case information"</h2>
            </div>
            {client_details}
            <p class="mt-3.5 flex items-center gap-1.5 text-sm font-semibold text-slate-400">
                <svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z"></path><circle cx="12" cy="12" r="3"></circle></svg>
                {client_label}
            </p>
            <dl class="mt-2 space-y-2 text-[14.5px]">
                {move || properties
                    .get()
                    .into_iter()
                    .filter(|p| p.visibility == Visibility::Shared)
                    .filter(|p| !p.value.trim().is_empty())
                    .map(|p| {
                        // A long answer, such as pasted intake notes, reads as a
                        // paragraph under its name instead of a narrow
                        // right-aligned column beside it.
                        let long = is_long_answer(&p.value);
                        let value = reflow_pasted_text(&p.value);
                        view! {
                            <div class=if long { "flex flex-col gap-1" } else { "flex justify-between gap-3" }>
                                <dt class="text-slate-500">{p.key}</dt>
                                <dd class=if long {
                                    "min-w-0 wrap-anywhere whitespace-pre-wrap"
                                } else {
                                    "text-right"
                                }>{value}</dd>
                            </div>
                        }
                    })
                    .collect::<Vec<_>>()}
            </dl>
            {move || {
                let legal = properties.with(|all| legal_case_answers(all));
                (!legal.is_empty()).then(|| view! {
                    <p class="mt-4 text-sm font-semibold text-slate-400">"Legal case (volunteers only)"</p>
                    <dl class="mt-2 space-y-2 text-[14.5px]">
                        {legal
                            .into_iter()
                            .map(|(label, value)| {
                                let long = is_long_answer(&value);
                                let value = reflow_pasted_text(&value);
                                view! {
                                    <div class=if long { "flex flex-col gap-1" } else { "flex justify-between gap-3" }>
                                        <dt class="shrink-0 text-slate-500">{label}</dt>
                                        <dd class=if long {
                                            "min-w-0 wrap-anywhere whitespace-pre-wrap"
                                        } else {
                                            "min-w-0 text-right break-words"
                                        }>{value}</dd>
                                    </div>
                                }
                            })
                            .collect_view()}
                    </dl>
                })
            }}
            {move || {
                let restricted_sections = properties.with(|all| {
                    let restricted: Vec<CaseProperty> = all
                        .iter()
                        .filter(|p| p.visibility != Visibility::Shared)
                        .cloned()
                        .collect();
                    section_fill_counts(&restricted)
                });
                (!restricted_sections.is_empty()).then(|| {
                let last = restricted_sections.len() - 1;
                view! {
                    <div class="mt-4 rounded-[14px] border border-[#fcd34d] bg-[#fffdf5] px-4 py-3.5">
                        <p class="flex items-center gap-1.5 text-sm font-semibold text-[#7a4a06]">
                            <svg class="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="5" y="11" width="14" height="10" rx="2"></rect><path d="M8 11V7a4 4 0 0 1 8 0v4"></path></svg>
                            "Volunteers only"
                        </p>
                        <p class="mt-1 text-sm text-[#5b4a2c]">
                            {restricted_sections
                                .into_iter()
                                .enumerate()
                                .map(|(i, (name, filled, total))| view! {
                                    <button
                                        type="button"
                                        on:click=move |_| on_open_intake.run(())
                                        class="font-semibold text-primary-300 underline underline-offset-2"
                                    >
                                        {name}
                                    </button>
                                    {format!(" {filled} of {total} filled in")}
                                    {(i < last).then_some(" \u{b7} ")}
                                })
                                .collect::<Vec<_>>()}
                        </p>
                    </div>
                }
                })
            }}
        </section>
    };

    let recent_activity = view! {
        <section class=CARD aria-labelledby="activity-heading">
            <div class=CARD_HEAD>
                <h2 id="activity-heading" class="text-[19px] font-semibold">"Recent activity"</h2>
            </div>
            {move || {
                let mut entries: Vec<(String, String, &'static str)> = notes
                    .get()
                    .into_iter()
                    .filter(|n| n.state != CaseNoteState::Discarded)
                    .take(RECENT_LIMIT)
                    .map(|n| {
                        let mine = viewer_id.with_value(|v| n.author_user_id == *v);
                        let kind = n
                            .primary_interaction
                            .map(|kind| format!("{} note", kind.label()))
                            .unwrap_or_else(|| "Note".to_string());
                        let (what, dot) = if n.state == CaseNoteState::Draft {
                            let who = if mine { "You".to_string() } else { n.author.clone() };
                            (format!("{who} started a draft note"), "bg-amber-500")
                        } else {
                            (format!("{kind} finalized by {}", n.author), "bg-slate-700")
                        };
                        (n.activity_date, what, dot)
                    })
                    .collect();
                if let Some((at, what)) = ai.and_then(|ai| ai.activity()) {
                    entries.push((at, what, "bg-[#8fc1ea]"));
                    entries.sort_by(|a, b| b.0.get(..10).cmp(&a.0.get(..10)));
                    entries.truncate(RECENT_LIMIT);
                }
                let items: Vec<_> = entries
                    .into_iter()
                    .map(|(at, what, dot)| view! {
                        <li class="relative">
                            <span class=format!("absolute -left-[25px] top-1.5 h-3 w-3 rounded-full border-2 border-slate-900 {dot}")></span>
                            <p class="text-sm text-slate-500">{month_day(&at)}</p>
                            <p>{what}</p>
                        </li>
                    })
                    .collect();
                if items.is_empty() {
                    let message = if notes_loading.get() {
                        "Loading\u{2026}".to_string()
                    } else if !notes_error.get().is_empty() {
                        notes_error.get()
                    } else {
                        "No notes on this case yet.".to_string()
                    };
                    view! { <p class="mt-4 text-sm text-slate-500">{message}</p> }.into_any()
                } else {
                    view! {
                        <ol class="mt-4 ml-1.5 space-y-3.5 border-l-2 border-slate-800 pl-[18px]">{items}</ol>
                    }
                    .into_any()
                }
            }}
            <button type="button" on:click=move |_| on_open_notes.run(()) class=format!("mt-3.5 {LINK}")>
                "See all activity"
            </button>
        </section>
    };

    view! {
        <div class="grid items-start gap-7 xl:grid-cols-[minmax(0,1fr)_300px]">
            <div class="min-w-0 space-y-6">
                {needs_you}
                {plan.map(|plan| view! { <CasePlanCard case_id=case_sv.get_value() plan=plan can_edit=can_edit_plan can_note=can_note_plan /> })}
                {ai.map(|ai| view! {
                    <AiSummaryCard ai=ai />
                    <AiPlanCard ai=ai />
                })}
                <Show when=move || managing_people.get()>
                    <div
                        id=PEOPLE_PANEL_ID
                        tabindex="-1"
                        role="region"
                        aria-label="Manage people on this case"
                        class="scroll-mt-24 focus:outline-none"
                    >
                        <CaseContactsPanel
                            case_id=case_sv.get_value()
                            can_edit=can_edit_people
                            highlight=focused_person
                            refresh=contacts_version
                            on_add=Callback::new(move |_| adding_contact.set(true))
                        />
                    </div>
                </Show>
                <Show when=move || editing_team.get()>
                    <div id=TEAM_EDITOR_ID tabindex="-1" class="scroll-mt-24 focus:outline-none">
                        <CaseTeam
                            case_id=case_sv.get_value()
                            is_site_admin=is_site_admin
                            reload=editor_reload
                            on_close=close_team_editor
                            preselect=team_preselect.get_untracked()
                        />
                    </div>
                </Show>
                {show_case_info.then_some(case_info)}
            </div>
            <aside class="space-y-6" aria-label="Case at a glance">
                {people_summary}
                {team_summary}
                {recent_activity}
            </aside>
            {(show_people && can_edit_people).then(|| view! {
                <AddContactDrawer
                    case_id=case_sv.get_value()
                    open=adding_contact
                    on_added=Callback::new(move |_| {
                        load_contacts();
                        contacts_version.update(|n| *n += 1);
                    })
                    on_see_team=Callback::new(move |_| reveal_when_ready(TEAM_CARD_ID.to_string(), 0))
                    on_add_to_team=Callback::new(move |pick: (String, String)| {
                        team_notice.set(String::new());
                        team_preselect.set(Some(pick));
                        editing_team.set(false);
                        editing_team.set(true);
                        reveal_when_ready(TEAM_EDITOR_ID.to_string(), 0);
                    })
                />
            })}
        </div>
    }
}

async fn own_note_drafts(case_id: String) -> Result<Vec<CaseNoteListItem>, ServerFnError> {
    let filters = CaseNoteListFilters {
        state: Some(CaseNoteState::Draft),
        mine_only: true,
        ..CaseNoteListFilters::default()
    };
    let mut items = Vec::new();
    let mut offset = 0;
    loop {
        let page = list_case_notes(case_id.clone(), filters.clone(), offset, DRAFT_PAGE).await?;
        let fetched = i64::try_from(page.items.len()).unwrap_or(DRAFT_PAGE);
        items.extend(page.items);
        offset += fetched;
        if fetched < DRAFT_PAGE || offset >= page.total {
            return Ok(items);
        }
    }
}

pub(crate) fn avatar_classes(role: CaseContactRole) -> &'static str {
    match role {
        CaseContactRole::Client => "bg-[#e3f5ec] text-[#11633f]",
        CaseContactRole::Attorney => "bg-[#e3effa] text-[#1a5d99]",
        CaseContactRole::EmergencyContact => "bg-[#fbe4e1] text-[#9b2c22]",
        _ => "bg-[#f3ece1] text-[#5b4f43]",
    }
}

fn contact_who(contact: &CaseContact) -> String {
    let title = contact.job_title.trim();
    let org = contact.organization_name.trim();
    match (title.is_empty(), org.is_empty()) {
        (true, _) => org.to_string(),
        (false, true) => title.to_string(),
        (false, false) if title.to_lowercase().contains(&org.to_lowercase()) => title.to_string(),
        (false, false) => format!("{title}, {org}"),
    }
}

fn access_pill(label: &str) -> &'static str {
    match label {
        "Contributor" => "bg-[#e3effa] text-[#1a5d99] shadow-[inset_0_0_0_1px_#cfe3f5]",
        "Viewer" => "bg-[#f3ece1] text-[#5b4f43] shadow-[inset_0_0_0_1px_#e4d8c6]",
        _ => "bg-[#fdf0e1] text-[#92400e] shadow-[inset_0_0_0_1px_#f5cfa3]",
    }
}

const NOTE_CLAMP_CHARS: usize = 80;

#[component]
fn ContactNote(note: String) -> impl IntoView {
    let long = note.chars().count() > NOTE_CLAMP_CHARS || note.lines().count() > 2;
    let expanded = RwSignal::new(false);
    view! {
        <div class="mt-1.5 border-l-2 border-[#ebe1d1] pl-2.5 text-[13.5px] text-slate-500">
            <p class=move || {
                if long && !expanded.get() { "line-clamp-2 whitespace-pre-line wrap-anywhere" } else { "whitespace-pre-line wrap-anywhere" }
            }>
                {note}
            </p>
            {long.then(|| view! {
                <button
                    type="button"
                    class="mt-0.5 text-[13px] font-bold text-primary-300"
                    aria-expanded=move || expanded.get().to_string()
                    on:click=move |_| expanded.update(|open| *open = !*open)
                >
                    {move || if expanded.get() { "Show less" } else { "Show full note" }}
                </button>
            })}
        </div>
    }
}

fn section_fill_counts(properties: &[CaseProperty]) -> Vec<(String, usize, usize)> {
    let mut sections: Vec<(String, usize, usize)> = Vec::new();
    for p in properties {
        if p.section.trim().is_empty() || p.section.starts_with("Questionnaire") {
            continue;
        }
        let filled = usize::from(!p.value.trim().is_empty());
        match sections.iter_mut().find(|(name, _, _)| *name == p.section) {
            Some(entry) => {
                entry.1 += filled;
                entry.2 += 1;
            }
            None => sections.push((p.section.clone(), filled, 1)),
        }
    }
    sections
}

/// The family law intake answers staff look for first, with the labels the
/// Overview shows. Blank answers are left out.
const LEGAL_CASE_FIELDS: &[(&str, &str)] = &[
    ("Legal issue type", "Legal issue"),
    ("Case already filed", "Litigation status"),
    ("Desired relief", "Action sought"),
    ("Court type", "Court"),
    ("Court location", "Court location"),
    ("Index or docket number", "Index / docket number"),
    ("Judge or referee", "Judge / referee"),
    ("Next court date", "Next court date"),
    ("Current counsel status", "Counsel"),
    ("Current lawyer", "Client's lawyer"),
];

fn legal_case_answers(properties: &[CaseProperty]) -> Vec<(&'static str, String)> {
    let section = crate::helpers::case_questionnaires::FAMILY_QUESTIONNAIRE.section;
    LEGAL_CASE_FIELDS
        .iter()
        .filter_map(|(key, label)| {
            properties
                .iter()
                .find(|p| p.section == section && p.key == *key && !p.value.trim().is_empty())
                .map(|p| (*label, p.value.trim().to_string()))
        })
        .collect()
}

const PEOPLE_PANEL_ID: &str = "case-people-panel";
const TEAM_CARD_ID: &str = "case-team";
const TEAM_EDITOR_ID: &str = "case-team-editor";
const STRIP: &str = "mt-3.5 mb-1 flex items-start gap-2 rounded-xl border px-3 py-2.5 text-[13px] leading-[1.45]";
const ROW: &str = "flex items-start gap-3 border-t border-[#f3ece1] py-3 first:border-t-0";
const FOOT: &str = "mt-1.5 border-t border-[#efe6d8] pt-3 text-[13.5px] text-slate-500";
const FOOT_LINK: &str = "text-left text-primary-300 underline underline-offset-[3px] hover:text-primary-800";
const ACCESS_LEVELS: &[(&str, &str)] = &[
    ("Viewer", "opens the case and reads its notes and documents."),
    ("Contributor", "also adds notes, uploads documents and sends messages."),
    ("Manager", "also edits the case, its contacts and its plan."),
    ("Full access", "everything, including deleting documents and managing message channels."),
];

fn reveal_when_ready(target_id: String, attempt: u32) {
    #[cfg(feature = "hydrate")]
    {
        use wasm_bindgen::JsCast;
        const MAX_ATTEMPTS: u32 = 30;
        let found = document()
            .get_element_by_id(&target_id)
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
        match found {
            Some(element) => {
                element.scroll_into_view();
                let _ = element.focus();
            }
            None if attempt < MAX_ATTEMPTS => set_timeout(
                move || reveal_when_ready(target_id, attempt + 1),
                std::time::Duration::from_millis(100),
            ),
            None if target_id != PEOPLE_PANEL_ID => reveal_when_ready(PEOPLE_PANEL_ID.to_string(), 0),
            None => {}
        }
    }
    #[cfg(not(feature = "hydrate"))]
    let _ = (target_id, attempt);
}

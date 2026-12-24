use leptos::prelude::*;
use leptos::task::spawn_local;

use leptos_router::components::A;

use crate::components::ai_case::{
    focus_by_id, nothing_new, plan_history_href, AiBadge, AiOverview, AiSuggestions, BTN_SOFT,
    SUGGESTIONS_ID,
};
use crate::components::case_needs_you::{due_of, source_line, Due, SharedPlan};
use crate::components::design::{icon, Icon, BTN_SM, FIELD, HINT, INPUT, LBL};
use crate::helpers::format::month_day;
use crate::server_fns::case_plan::{
    add_plan_action, list_plan_assignees, log_task_attempt, record_task_outcome, AttemptResult,
    CasePlanAction, CaseTask, PlanAssignee, TaskOutcome,
};
use crate::server_fns::ai_case::{AiPart, AiRunStatus};
use crate::server_fns::err_text;
use crate::state::{now_stamp, AppState};

const CARD: &str =
    "scroll-mt-4 rounded-card border border-slate-800 bg-white px-[18px] pt-[22px] pb-[18px] shadow-card sm:px-6";
const PILL: &str =
    "inline-flex items-center gap-1.5 whitespace-nowrap rounded-full px-[11px] py-[3px] text-[12.5px] font-semibold leading-5";
const ADD_SM: &str = "inline-flex min-h-[34px] items-center justify-center gap-[7px] whitespace-nowrap rounded-full border border-primary-600 bg-primary-600 px-3.5 text-[13.5px] font-semibold leading-none text-white hover:bg-primary-700 disabled:cursor-not-allowed disabled:opacity-55";
const GREEN_SM: &str = "inline-flex min-h-[34px] items-center justify-center gap-[7px] whitespace-nowrap rounded-full border border-[#11633f] bg-[#11633f] px-3.5 text-[13.5px] font-semibold leading-none text-white hover:bg-[#0d4f32] disabled:cursor-not-allowed disabled:opacity-55";
const BOX: &str = "mt-px inline-flex h-[26px] w-[26px] flex-none items-center justify-center rounded-lg border-2 p-0 text-white";
const BOX_OFF: &str = "border-[#c9bba6] bg-white";
const BOX_ON: &str = "border-[#11633f] bg-[#11633f]";
const ROW: &str = "grid grid-cols-[32px_minmax(0,1fr)] items-start gap-x-3 gap-y-1 border-t border-[#f3ece1] py-3.5 sm:grid-cols-[32px_minmax(0,1fr)_auto]";
const PANEL_SPAN: &str = "col-span-full sm:col-span-2 sm:col-start-2";
const TITLE: &str = "text-base font-bold leading-[1.35]";
const META: &str = "mt-[3px] text-[13.5px] text-slate-500";
const CHOICE: &str = "inline-flex min-h-10 cursor-pointer items-center gap-1.5 rounded-full border bg-white px-3.5 text-sm font-semibold has-[:focus-visible]:outline has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-[#1a66a8]";
const CHOICE_ON: &str = "border-[#11633f]";
const CHOICE_OFF: &str = "border-[#d9ccb8]";
const CHIP: &str = "inline-flex min-h-[38px] items-center gap-1.5 rounded-full border border-dashed border-[#d9b98f] bg-[#fffaf3] px-3.5 text-sm font-semibold text-[#7c3a0a] hover:bg-[#fdf0e1]";
const AI_STRIP: &str = "flex flex-wrap items-center gap-x-3.5 gap-y-2.5 rounded-[14px] border border-[#cfe3f5] bg-[#f3f8fd] px-3.5 py-3";
const ADD_TITLE_ID: &str = "todo-what";
const QUIET_LINK: &str = "cursor-pointer text-[13.5px] font-semibold text-info-700 underline underline-offset-[3px] hover:text-info-600 disabled:cursor-default disabled:opacity-60";

#[derive(Clone, Copy)]
struct SuggestState {
    count: usize,
    generating: bool,
    failed: bool,
    has_plan: bool,
    configured: bool,
    can_start: bool,
    has_news: bool,
}

#[derive(Clone)]
struct Client(String);

impl Client {
    fn name(&self) -> &str {
        if self.0.is_empty() {
            "the client"
        } else {
            &self.0
        }
    }

    fn subject(&self) -> String {
        if self.0.is_empty() {
            "The client".to_string()
        } else {
            self.0.clone()
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct TodoRow {
    title: String,
    from: String,
    task: CaseTask,
}

fn from_line(action: &CasePlanAction) -> String {
    let from = source_line(action);
    if action.why.is_empty() {
        from
    } else {
        format!("{from} \u{b7} {}", action.why)
    }
}

fn attempt_words(result: AttemptResult) -> &'static str {
    match result {
        AttemptResult::CouldNotReach => "no answer",
        AttemptResult::LeftMessage => "left a message",
        AttemptResult::TalkedNotDone => "talked, not done yet",
        AttemptResult::WaitingOnOthers => "waiting on someone else",
    }
}

fn outcome_choice(outcome: TaskOutcome, client: &Client) -> String {
    match outcome {
        TaskOutcome::Completed => "Done".to_string(),
        TaskOutcome::DeclinedByClient => format!("{} said no", client.subject()),
        TaskOutcome::NoLongerNeeded => "Not needed anymore".to_string(),
    }
}

fn plus_icon() -> AnyView {
    icon(Icon::Plus, "h-4 w-4 flex-none")
}

fn lock_line(client: &Client) -> impl IntoView {
    view! {
        <p class="mt-2.5 flex items-center gap-1.5 text-[13.5px] text-slate-500">
            {icon(Icon::Lock, "h-[13px] w-[13px] flex-none")}
            {format!("Only the case team can see this list. {} can't.", client.subject())}
        </p>
    }
}

#[component]
pub fn CasePlanCard(
    case_id: String,
    plan: SharedPlan,
    ai: Option<AiOverview>,
    client_first_name: String,
    can_edit: bool,
    can_note: bool,
) -> impl IntoView {
    let state = expect_context::<AppState>();
    let viewer_id = StoredValue::new(
        state
            .current_user_summary
            .with_untracked(|user| user.as_ref().map(|user| user.id.clone()))
            .unwrap_or_default(),
    );
    let viewer_name = StoredValue::new(
        state
            .current_user_summary
            .with_untracked(|user| user.as_ref().map(|user| user.full_name()))
            .unwrap_or_default(),
    );
    let just_checked = RwSignal::new(Vec::<String>::new());
    let client = StoredValue::new(Client(client_first_name));
    let case_sv = StoredValue::new(case_id);
    let assignees = RwSignal::new(Vec::<PlanAssignee>::new());
    let adding = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let loading = plan.loading;
    let load_error = plan.error;
    let error = RwSignal::new(String::new());
    let add_error = RwSignal::new(String::new());
    let today = StoredValue::new(now_stamp()[..10].to_string());

    let title = RwSignal::new(String::new());
    let why = RwSignal::new(String::new());
    let assignee = RwSignal::new(String::new());
    let due = RwSignal::new(String::new());

    let changed = move || plan.reload();
    if can_edit {
        let case_id = case_sv.get_value();
        spawn_local(async move {
            match list_plan_assignees(case_id).await {
                Ok(found) => {
                    let viewer = viewer_id.get_value();
                    if found.iter().any(|a| a.id == viewer) && assignee.get_untracked().is_empty() {
                        let _ = assignee.try_set(viewer);
                    }
                    let _ = assignees.try_set(found);
                }
                Err(e) => {
                    let _ = error.try_set(err_text(e));
                }
            }
        });
    }

    let rows = Memo::new(move |_| {
        let mut open = Vec::new();
        let mut done = Vec::new();
        for action in plan.actions.get() {
            let from = from_line(&action);
            for task in action.tasks {
                let row = TodoRow {
                    title: action.title.clone(),
                    from: from.clone(),
                    task,
                };
                if row.task.outcome.is_some() {
                    done.push(row);
                } else {
                    open.push(row);
                }
            }
        }
        let today = today.get_value();
        open.sort_by_key(|row| {
            let due = &row.task.follow_up_on;
            let overdue = !due.is_empty() && *due < today;
            (!overdue, due.is_empty(), due.clone())
        });
        done.sort_by(|a, b| b.task.outcome_recorded_on.cmp(&a.task.outcome_recorded_on));
        (open, done)
    });
    let open_count = move || rows.with(|(open, _)| open.len());
    let done_count = move || rows.with(|(_, done)| done.len());
    let total = move || open_count() + done_count();

    let start_adding = move |prefill: String| {
        title.set(prefill);
        add_error.set(String::new());
        adding.set(true);
        request_animation_frame(|| focus_by_id(ADD_TITLE_ID));
    };

    let save = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if saving.get_untracked() {
            return;
        }
        saving.set(true);
        let request = add_plan_action(
            case_sv.get_value(),
            title.get_untracked(),
            why.get_untracked(),
            assignee.get_untracked(),
            due.get_untracked(),
        );
        spawn_local(async move {
            let result = request.await;
            let _ = saving.try_set(false);
            match result {
                Ok(()) => {
                    let _ = title.try_set(String::new());
                    let _ = why.try_set(String::new());
                    let _ = due.try_set(String::new());
                    let _ = add_error.try_set(String::new());
                    let _ = adding.try_set(false);
                    changed();
                }
                Err(e) => {
                    let _ = add_error.try_set(err_text(e));
                }
            }
        });
    };

    let add_form = move || {
        let viewer = viewer_id.get_value();
        view! {
            <form on:submit=save aria-label="Add a to-do" class="mt-3.5 grid gap-3 rounded-2xl border border-[#f5cfa3] bg-[#fffaf3] p-4 sm:grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)_minmax(0,0.75fr)] sm:items-end">
                <div class=format!("{FIELD} col-span-full")>
                    <label class=LBL for=ADD_TITLE_ID>"What needs doing?"</label>
                    <input id=ADD_TITLE_ID class=format!("{INPUT} min-h-[46px] text-base") required bind:value=title />
                    <p class=HINT>"Start with a verb, like Call, Send, Confirm or Follow up."</p>
                </div>
                <div class=FIELD>
                    <label class=LBL for="todo-why">"Why? " <span class="font-medium text-slate-500">"(optional)"</span></label>
                    <input id="todo-why" class=INPUT bind:value=why placeholder="Agency B asked for her documents" />
                </div>
                <div class=FIELD>
                    <label class=LBL for="todo-who">"Who's doing it?"</label>
                    <select id="todo-who" class=INPUT required bind:value=assignee>
                        <option value="">"Choose someone"</option>
                        {move || {
                            assignees
                                .get()
                                .into_iter()
                                .map(|a| {
                                    let name = if a.id == viewer { format!("{} (you)", a.name) } else { a.name };
                                    view! { <option value=a.id.clone() selected=a.id == assignee.get_untracked()>{name}</option> }
                                })
                                .collect::<Vec<_>>()
                        }}
                    </select>
                </div>
                <div class=FIELD>
                    <label class=LBL for="todo-due">"Due"</label>
                    <input id="todo-due" type="date" min=today.get_value() class=INPUT bind:value=due />
                </div>
                <Show when=move || !add_error.get().is_empty()>
                    <p role="alert" class="col-span-full text-sm text-rose-300">{move || add_error.get()}</p>
                </Show>
                <div class="col-span-full flex justify-end gap-2">
                    <button type="button" class=BTN_SM on:click=move |_| adding.set(false)>"Cancel"</button>
                    <button type="submit" class=ADD_SM prop:disabled=move || saving.get()>
                        {plus_icon()}
                        {move || if saving.get() { "Adding\u{2026}" } else { "Add to the list" }}
                    </button>
                </div>
            </form>
        }
    };

    let on_saved = Callback::new(move |_| changed());
    let on_outcome = Callback::new(move |(task_id, outcome, notes): (String, TaskOutcome, String)| {
        just_checked.update(|ids| ids.push(task_id.clone()));
        plan.outcome_saved(&task_id, outcome, &notes, &viewer_name.get_value());
    });
    let on_outcome_failed = Callback::new(move |message: String| {
        error.set(message);
        changed();
    });
    let item = move |row: TodoRow| {
        let mine = viewer_id.with_value(|v| *v == row.task.assignee_id);
        view! {
            <TodoItem
                row=row
                client=client.get_value()
                mine=mine
                today=today.get_value()
                can_update=can_edit || (can_note && mine)
                on_saved=on_saved
                on_outcome=on_outcome
                on_outcome_failed=on_outcome_failed
            />
        }
    };

    let progress = move || {
        let total = total();
        let done = done_count();
        let width = (done * 100).checked_div(total).unwrap_or(0);
        view! {
            <div class="mt-3.5 flex items-center gap-3">
                <div class="h-1.5 flex-1 overflow-hidden rounded-full bg-[#efe6d8]" role="progressbar" aria-label="To-dos done" aria-valuemin="0" aria-valuemax=total.to_string() aria-valuenow=done.to_string()>
                    <span class="block h-full rounded-full bg-[#11633f]" style=format!("width: {width}%")></span>
                </div>
                <span class="whitespace-nowrap text-[13.5px] font-bold">{format!("{done} of {total} done")}</span>
            </div>
        }
    };

    if let Some(ai) = ai {
        let handled = StoredValue::new(false);
        Effect::new(move |_| {
            if ai.data.with(Option::is_none) || handled.get_value() {
                return;
            }
            handled.set_value(true);
            if window().location().hash().is_ok_and(|hash| hash == format!("#{SUGGESTIONS_ID}")) {
                ai.show_suggestions();
            }
        });
    }
    let suggestions = move |empty: bool| {
        let ai = ai?;
        let state = ai.data.with(|data| {
            let ov = data.as_ref()?;
            let latest = ov.plan.as_ref().map(|p| p.status);
            let shown = ov.plan_shown.as_ref();
            let count = shown
                .filter(|p| !p.restricted)
                .map(|p| p.actions.iter().filter(|a| a.decision.is_none()).count())
                .unwrap_or(0);
            let can_start = ov.can_edit && ov.ai_configured && ov.summary_shown.is_some();
            let summary_busy = ov.summary.as_ref().is_some_and(|s| s.status == AiRunStatus::Generating);
            Some(SuggestState {
                count,
                generating: latest == Some(AiRunStatus::Generating),
                failed: latest == Some(AiRunStatus::Failed),
                has_plan: shown.is_some(),
                configured: ov.ai_configured,
                can_start: can_start && !summary_busy,
                has_news: !nothing_new(ov, AiPart::Plan),
            })
        })?;
        if !state.has_plan && !state.generating && !state.configured {
            return None;
        }
        let count = state.count;
        let text = match (count, empty) {
            (0, _) if state.generating => "AI is suggesting to-dos from this case's records. Nothing joins the list until someone approves it.".to_string(),
            (0, _) if state.failed => "AI couldn't suggest to-dos this time.".to_string(),
            (0, _) if !state.has_plan => "AI can suggest to-dos from this case's records. They join the list only after someone approves them.".to_string(),
            (0, _) => "No AI suggestions are waiting for review.".to_string(),
            (1, true) => "1 to-do suggested from recent notes. It joins the list only after someone approves it.".to_string(),
            (1, false) => "1 more to-do suggested from recent notes. It joins the list only after someone approves it.".to_string(),
            (n, true) => format!("{n} to-dos suggested from recent notes. They join the list only after someone approves them."),
            (n, false) => format!("{n} more to-dos suggested from recent notes. They join the list only after someone approves them."),
        };
        let open = ai.suggestions_open;
        let starting = ai.starting;
        let quiet_start = (count == 0 && !state.generating && state.can_start)
            .then_some(match (state.has_plan, state.failed, state.has_news) {
                (_, true, _) => Some(("Try again", state.has_plan)),
                (false, false, _) => Some(("Suggest to-dos", false)),
                (true, false, true) => Some(("Refresh suggestions", true)),
                (true, false, false) => None,
            })
            .flatten()
            .map(|(label, refresh)| view! {
                <button type="button" class=QUIET_LINK prop:disabled=move || starting.get() on:click=move |_| ai.start(AiPart::Plan, refresh)>
                    {move || if starting.get() { "Starting\u{2026}" } else { label }}
                </button>
            });
        let history = (count == 0 && state.has_plan).then(|| {
            view! { <A href=plan_history_href(&case_sv.get_value()) attr:class=QUIET_LINK>"Past suggestions"</A> }
        });
        let start_error = move || {
            let message = ai.start_error.get();
            (!message.is_empty()).then(|| view! { <p role="alert" class="mt-2 text-[13.5px] text-rose-300">{message}</p> })
        };
        let toggle = (count > 0).then(|| view! {
            <button type="button" class=BTN_SOFT aria-expanded=move || open.get().to_string() aria-controls="ai-suggestions-panel" on:click=move |_| open.update(|o| *o = !*o)>
                {move || if open.get() { "Hide suggestions" } else { "Review suggestions" }}
            </button>
        });
        let panel_open = move || open.get() && count > 0;
        let spacing = if empty { "mt-3.5" } else { "mt-1.5 mb-3.5" };
        Some(view! {
            <div id=SUGGESTIONS_ID class=format!("scroll-mt-24 {spacing}")>
                <div class=move || format!("{AI_STRIP} {}", if panel_open() { "rounded-b-none" } else { "" })>
                    <AiBadge label="Suggested" />
                    <span class="flex-[1_1_240px] text-[14.5px] text-[#1a4f7d]">{text}</span>
                    {toggle}
                    {(quiet_start.is_some() || history.is_some()).then(|| view! {
                        <span class="flex flex-wrap items-center gap-3">{quiet_start}{history}</span>
                    })}
                </div>
                {start_error}
                <Show when=panel_open>
                    <div id="ai-suggestions-panel" aria-label="Suggested to-dos" role="region" class="rounded-b-[14px] border border-t-0 border-[#cfe3f5] bg-[#f8fbfe] px-4 py-3.5">
                        <AiSuggestions ai=ai />
                    </div>
                </Show>
            </div>
        })
    };

    let done_list = move || {
        (done_count() > 0).then(|| {
            view! {
                <details open class="border-t border-[#efe6d8] pt-3">
                    <summary class="flex min-h-10 cursor-pointer list-none items-center font-bold [&::-webkit-details-marker]:hidden">
                        {format!("Done ({})", done_count())}
                    </summary>
                    <ul>
                        <For each=move || rows.get().1 key=|row| row.clone() let:row>
                            <DoneItem
                                just_now=just_checked.with_untracked(|ids| ids.contains(&row.task.id))
                                you=viewer_name.with_value(|name| *name == row.task.outcome_recorded_by)
                                row=row
                                client=client.get_value()
                            />
                        </For>
                    </ul>
                </details>
            }
        })
    };

    let empty_state = move || {
        let who = client.with_value(|c| c.name().to_string());
        let chips = [
            format!("Call {who}"),
            "Follow up on a referral".to_string(),
            "Confirm an appointment".to_string(),
            format!("Send {who} a document"),
            "Check on a court date".to_string(),
        ];
        let call = chips[0].clone();
        view! {
            <div class="mt-4 rounded-2xl border border-dashed border-[#e4d8c6] bg-[#fdfaf5] p-[22px] text-center">
                <span class="inline-flex h-[52px] w-[52px] items-center justify-center rounded-full bg-[#fde7cf] text-[#b45309]">
                    {icon(Icon::Checklist, "h-[26px] w-[26px] flex-none")}
                </span>
                <p class="mt-2.5 font-serif text-xl font-semibold">{format!("Plan the next steps for {who}")}</p>
                {if can_edit {
                    view! {
                        <p class="mx-auto mt-1 max-w-[520px] text-[15px] text-slate-500">
                            "Add each thing that needs doing, give it to someone, and check it off when it's done. Start with one of these:"
                        </p>
                        <div class="mt-3.5 flex flex-wrap justify-center gap-2">
                            {chips
                                .into_iter()
                                .map(|chip| {
                                    let prefill = if chip == call { format!("{chip} about ") } else { chip.clone() };
                                    view! {
                                        <button type="button" class=CHIP on:click=move |_| start_adding(prefill.clone())>
                                            {plus_icon()}
                                            {chip}
                                        </button>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                    .into_any()
                } else {
                    view! {
                        <p class="mx-auto mt-1 max-w-[520px] text-[15px] text-slate-500">
                            "Nothing is on the list yet. Someone who can edit this case adds each step and who's doing it."
                        </p>
                    }
                    .into_any()
                }}
            </div>
        }
    };

    let body = move || {
        if loading.get() && total() == 0 {
            return view! { <p class="py-4 text-sm text-slate-500" role="status">"Loading\u{2026}"</p> }.into_any();
        }
        if total() == 0 {
            if !load_error.get().is_empty() {
                return view! { <p role="alert" class="py-4 text-sm text-rose-300">{load_error.get()}</p> }.into_any();
            }
            return view! {
                {move || if adding.get() { add_form().into_any() } else { empty_state().into_any() }}
                {move || suggestions(true)}
                {lock_line(&client.get_value())}
            }
            .into_any();
        }
        view! {
            {progress}
            <Show when=move || !load_error.get().is_empty()>
                <p role="alert" class="mt-3 text-sm text-rose-300">{move || load_error.get()}</p>
            </Show>
            <Show
                when=move || adding.get()
                fallback=move || view! {
                    <ul class="mt-2">
                        <For each=move || rows.get().0 key=|row| row.clone() children=item />
                    </ul>
                    {move || suggestions(false)}
                    {done_list}
                }
            >
                {add_form}
                <ul class="mt-2">
                    <For each=move || rows.get().0.into_iter().take(1) key=|row| row.clone() children=item />
                </ul>
                {move || {
                    let more = open_count().saturating_sub(1);
                    (more > 0).then(|| view! {
                        <p class="border-t border-[#f3ece1] pt-2.5 text-[13.5px] text-slate-500">
                            {if more == 1 { "+ 1 more to-do".to_string() } else { format!("+ {more} more to-dos") }}
                        </p>
                    })
                }}
            </Show>
            {lock_line(&client.get_value())}
        }
        .into_any()
    };

    let subtitle = move || {
        (total() > 0).then(|| {
            let who = client.with_value(|c| c.name().to_string());
            view! {
                <p class="mt-1 text-[15px] text-slate-500">
                    {format!("Every step to help {who}: what needs doing, who's doing it and by when. Check things off as you go.")}
                </p>
            }
        })
    };

    view! {
        <section class=CARD aria-labelledby="case-plan-heading">
            <div class="flex flex-wrap items-start justify-between gap-3">
                <div class="min-w-0 flex-[1_1_260px]">
                    <h2 id="case-plan-heading" class="font-serif text-2xl font-semibold">"Case to-do list"</h2>
                    {subtitle}
                </div>
                {can_edit.then(|| view! {
                    <button type="button" class=ADD_SM on:click=move |_| start_adding(String::new())>
                        {plus_icon()}
                        "Add to-do"
                    </button>
                })}
            </div>
            <Show when=move || !error.get().is_empty()>
                <p role="alert" class="mt-3 text-sm text-rose-300">{move || error.get()}</p>
            </Show>
            {body}
        </section>
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Closed,
    CheckOff,
    Attempt,
}

#[allow(clippy::too_many_arguments)]
#[component]
fn TodoItem(
    row: TodoRow,
    client: Client,
    mine: bool,
    today: String,
    can_update: bool,
    on_saved: Callback<()>,
    on_outcome: Callback<(String, TaskOutcome, String)>,
    on_outcome_failed: Callback<String>,
) -> impl IntoView {
    let TodoRow { title, from, task } = row;
    let panel = RwSignal::new(Panel::Closed);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let attempt_result = RwSignal::new(AttemptResult::CouldNotReach);
    let next_try = RwSignal::new(String::new());
    let attempt_note = RwSignal::new(String::new());
    let outcome = RwSignal::new(TaskOutcome::Completed);
    let outcome_notes = RwSignal::new(String::new());
    let task_id = StoredValue::new(task.id.clone());
    let ids = StoredValue::new(format!("todo-{}", task.id));
    let title_sv = StoredValue::new(title.clone());
    let today_sv = StoredValue::new(today.clone());
    let client = StoredValue::new(client);

    let open_panel = move |which: Panel| {
        error.set(String::new());
        panel.update(|p| *p = if *p == which { Panel::Closed } else { which });
    };
    let save_attempt = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let request = log_task_attempt(
            task_id.get_value(),
            attempt_result.get_untracked(),
            attempt_note.get_untracked(),
            next_try.get_untracked(),
        );
        spawn_local(async move {
            let result = request.await;
            let _ = busy.try_set(false);
            match result {
                Ok(()) => {
                    let _ = on_saved.try_run(());
                }
                Err(e) => {
                    let _ = error.try_set(err_text(e));
                }
            }
        });
    };
    let save_outcome = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let id = task_id.get_value();
        let chosen = outcome.get_untracked();
        let notes = outcome_notes.get_untracked();
        let request = record_task_outcome(id.clone(), chosen, notes.clone());
        spawn_local(async move {
            let result = request.await;
            let _ = busy.try_set(false);
            match result {
                Ok(()) => {
                    let _ = on_outcome.try_run((id, chosen, notes));
                }
                Err(e) => {
                    let _ = on_outcome_failed.try_run(err_text(e));
                }
            }
        });
    };

    let due_on = task.follow_up_on.clone();
    let pill = match due_of(&due_on, &today) {
        Due::Overdue(_) => Some(("bg-[#fbe4e1] text-[#9b2c22]", format!("Overdue since {}", month_day(&due_on)))),
        Due::Today => Some(("bg-[#fef3c7] text-[#7a4a06]", "Due today".to_string())),
        Due::Later => Some(("bg-[#f3ece1] text-[#5b4f43]", format!("Due {}", month_day(&due_on)))),
        Due::None => None,
    }
    .map(|(tone, text)| view! { <span class=format!("{PILL} {tone}")>{text}</span> });

    let assignee = if mine {
        format!("{} (you)", task.assignee_name)
    } else {
        task.assignee_name.clone()
    };
    let attempts = task.last_attempt.as_ref().map(|last| {
        let count = task.attempt_count.max(1);
        let noun = if count == 1 { "attempt" } else { "attempts" };
        let mut text = format!(
            "{count} {noun} so far: {}, {}",
            attempt_words(last.result),
            month_day(&last.recorded_on)
        );
        if !last.note.is_empty() {
            text.push_str(&format!(" \u{b7} {}", last.note));
        }
        view! {
            <p class=format!("{META} flex items-start gap-1.5")>
                <svg class="mt-[3px] h-3.5 w-3.5 flex-none" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 4h4l2 5-2.5 1.5a11 11 0 0 0 5 5L15 13l5 2v4a1 1 0 0 1-1 1A16 16 0 0 1 4 5a1 1 0 0 1 1-1z"></path></svg>
                <span>{text}</span>
            </p>
        }
    });

    let check_off_form = move || {
        let name = format!("{}-outcome", ids.get_value());
        view! {
            <form on:submit=save_outcome aria-label=format!("Check off: {}", title_sv.get_value()) class=format!("{PANEL_SPAN} mt-2.5 flex flex-col gap-3 rounded-[14px] border border-[#bfe3cf] bg-[#f1faf5] px-4 py-3.5")>
                <p class="font-bold">"How did it go?"</p>
                <div class="flex flex-wrap gap-2" role="radiogroup" aria-label="How did it go?">
                    {TaskOutcome::ALL
                        .iter()
                        .map(|&choice| {
                            let name = name.clone();
                            view! {
                                <label class=move || format!("{CHOICE} {}", if outcome.get() == choice { CHOICE_ON } else { CHOICE_OFF })>
                                    <input
                                        type="radio"
                                        class="accent-[#11633f]"
                                        name=name
                                        prop:checked=move || outcome.get() == choice
                                        on:change=move |_| outcome.set(choice)
                                    />
                                    {client.with_value(|c| outcome_choice(choice, c))}
                                </label>
                            }
                        })
                        .collect::<Vec<_>>()}
                </div>
                <div class=FIELD>
                    <label class=LBL for=format!("{}-what", ids.get_value())>
                        "What happened? " <span class="font-medium text-slate-500">"(optional)"</span>
                    </label>
                    <textarea id=format!("{}-what", ids.get_value()) rows="2" class=format!("{INPUT} min-h-[72px] resize-y") bind:value=outcome_notes></textarea>
                </div>
                <div class="flex flex-wrap gap-2">
                    <button type="submit" class=GREEN_SM prop:disabled=move || busy.get()>
                        {icon(Icon::Check, "h-4 w-4 flex-none")}
                        {move || if busy.get() { "Saving\u{2026}" } else { "Check it off" }}
                    </button>
                    <button type="button" class=BTN_SM on:click=move |_| panel.set(Panel::Closed)>"Cancel"</button>
                </div>
                <p class=HINT>
                    {client.with_value(|c| format!("Couldn't reach {}? Use \u{201c}Log an attempt\u{201d} instead, so it stays on the list.", c.name()))}
                </p>
            </form>
        }
    };

    let attempt_form = move || {
        let name = format!("{}-result", ids.get_value());
        view! {
            <form on:submit=save_attempt aria-label=format!("Log an attempt: {}", title_sv.get_value()) class=format!("{PANEL_SPAN} mt-2.5 grid gap-3 rounded-[14px] border border-[#efe6d8] bg-[#fdfaf5] px-4 py-3.5 sm:grid-cols-2")>
                <fieldset class="col-span-full">
                    <legend class="font-bold">"What happened?"</legend>
                    <div class="mt-2 flex flex-wrap gap-2">
                        {AttemptResult::ALL
                            .iter()
                            .map(|&choice| {
                                let name = name.clone();
                                view! {
                                    <label class=move || format!("{CHOICE} {}", if attempt_result.get() == choice { "border-[#b45309]" } else { CHOICE_OFF })>
                                        <input
                                            type="radio"
                                            class="accent-[#b45309]"
                                            name=name
                                            prop:checked=move || attempt_result.get() == choice
                                            on:change=move |_| attempt_result.set(choice)
                                        />
                                        {choice.label()}
                                    </label>
                                }
                            })
                            .collect::<Vec<_>>()}
                    </div>
                </fieldset>
                <div class=FIELD>
                    <label class=LBL for=format!("{}-next", ids.get_value())>
                        "Try again on " <span class="text-[#9b2c22]">"*"</span>
                    </label>
                    <input id=format!("{}-next", ids.get_value()) type="date" required min=today_sv.get_value() class=INPUT bind:value=next_try />
                </div>
                <div class=FIELD>
                    <label class=LBL for=format!("{}-note", ids.get_value())>
                        "Note " <span class="font-medium text-slate-500">"(optional)"</span>
                    </label>
                    <input id=format!("{}-note", ids.get_value()) class=INPUT bind:value=attempt_note />
                </div>
                <div class="col-span-full flex flex-wrap gap-2">
                    <button type="submit" class=ADD_SM prop:disabled=move || busy.get()>
                        {move || if busy.get() { "Saving\u{2026}" } else { "Save attempt" }}
                    </button>
                    <button type="button" class=BTN_SM on:click=move |_| panel.set(Panel::Closed)>"Cancel"</button>
                </div>
                <p class=format!("{HINT} col-span-full")>"It stays on the list, due on the new date. Check it off when it's done."</p>
            </form>
        }
    };

    let checkbox = if can_update {
        view! {
            <button
                type="button"
                class=move || format!("{BOX} cursor-pointer {}", if panel.get() == Panel::CheckOff { BOX_ON } else { BOX_OFF })
                aria-label=format!("Check off: {title}")
                aria-expanded=move || (panel.get() == Panel::CheckOff).to_string()
                on:click=move |_| open_panel(Panel::CheckOff)
            >
                <Show when=move || panel.get() == Panel::CheckOff>{icon(Icon::Check, "h-4 w-4 flex-none")}</Show>
            </button>
        }
        .into_any()
    } else {
        view! { <span class=format!("{BOX} {BOX_OFF}") aria-hidden="true"></span> }.into_any()
    };

    view! {
        <li class=ROW>
            {checkbox}
            <div class="min-w-0">
                <p class=TITLE>{title_sv.get_value()}</p>
                <p class=META>{assignee}</p>
                <p class="mt-px text-[13.5px] text-slate-500">{from}</p>
                {attempts}
            </div>
            <div class="col-start-2 flex flex-wrap items-center gap-2 sm:col-start-3 sm:row-start-1 sm:flex-col sm:items-end">
                {pill}
                {can_update.then(|| view! {
                    <button type="button" class=BTN_SM aria-expanded=move || (panel.get() == Panel::Attempt).to_string() on:click=move |_| open_panel(Panel::Attempt)>
                        "Log an attempt"
                    </button>
                })}
            </div>
            <Show when=move || panel.get() == Panel::CheckOff>{check_off_form}</Show>
            <Show when=move || panel.get() == Panel::Attempt>{attempt_form}</Show>
            <Show when=move || !error.get().is_empty()>
                <p role="alert" class=format!("{PANEL_SPAN} text-sm text-rose-300")>{move || error.get()}</p>
            </Show>
        </li>
    }
}

#[component]
fn DoneItem(row: TodoRow, client: Client, just_now: bool, you: bool) -> impl IntoView {
    let TodoRow { title, task, .. } = row;
    let completed = task.outcome == Some(TaskOutcome::Completed);
    let mut parts = Vec::new();
    if just_now {
        parts.push("Checked off just now".to_string());
    }
    if let Some(outcome) = task.outcome.filter(|o| *o != TaskOutcome::Completed) {
        parts.push(outcome_choice(outcome, &client));
    }
    if !task.outcome_notes.trim().is_empty() {
        parts.push(task.outcome_notes.trim().to_string());
    }
    let by = task.outcome_recorded_by.trim();
    if !by.is_empty() {
        parts.push(if you { format!("{by} (you)") } else { by.to_string() });
    }
    if !just_now && !task.outcome_recorded_on.is_empty() {
        parts.push(month_day(&task.outcome_recorded_on));
    }
    let (box_tone, mark, title_tone) = if completed {
        (BOX_ON, icon(Icon::Check, "h-4 w-4 flex-none"), "line-through text-slate-500")
    } else {
        ("border-[#c9bba6] bg-[#f3ece1] text-[#5b4f43]", icon(Icon::Cross, "h-3.5 w-3.5 flex-none"), "text-slate-500")
    };
    view! {
        <li class="grid grid-cols-[32px_minmax(0,1fr)] gap-x-3 gap-y-1 py-3">
            <span class=format!("{BOX} {box_tone}") aria-hidden="true">{mark}</span>
            <div class="min-w-0">
                <p class=format!("{TITLE} {title_tone}")>
                    <span class="sr-only">{if completed { "Done: " } else { "Closed: " }}</span>
                    {title}
                </p>
                <p class=META>{parts.join(" \u{b7} ")}</p>
            </div>
        </li>
    }
}

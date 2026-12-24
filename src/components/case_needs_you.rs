use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::components::change_log::days_from_civil;
use crate::components::design::{icon, Icon};
use crate::helpers::dates::parse_iso;
use crate::helpers::format::month_day;
use crate::server_fns::case_plan::{
    list_case_plan, record_task_outcome, CasePlanAction, PlanSource, TaskOutcome,
};
use crate::server_fns::err_text;
use crate::state::now_stamp;

pub const TILE: &str = "flex min-w-0 flex-col gap-2.5 rounded-[20px] border p-5";
pub const TILE_ICON: &str = "inline-flex h-[42px] w-[42px] items-center justify-center rounded-full";
pub const TILE_TITLE: &str = "text-base font-bold leading-[1.55] text-slate-200";
pub const TILE_TEXT: &str = "text-[13.5px] leading-[21px]";
pub const TILE_BUTTON: &str = "mt-auto self-start";
const BADGE: &str = "inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap rounded-full px-2.5 py-1 text-[12.5px] font-semibold";

#[derive(Clone, Copy)]
pub struct SharedPlan {
    case_id: StoredValue<String>,
    pub actions: RwSignal<Vec<CasePlanAction>>,
    pub loading: RwSignal<bool>,
    pub error: RwSignal<String>,
    generation: StoredValue<u64>,
}

impl SharedPlan {
    pub fn new(case_id: String) -> Self {
        let plan = Self {
            case_id: StoredValue::new(case_id),
            actions: RwSignal::new(Vec::new()),
            loading: RwSignal::new(true),
            error: RwSignal::new(String::new()),
            generation: StoredValue::new(0),
        };
        plan.reload();
        plan
    }

    pub fn reload(self) {
        let Some(case_id) = self.case_id.try_get_value() else {
            return;
        };
        self.generation.update_value(|n| *n += 1);
        let generation = self.generation.get_value();
        spawn_local(async move {
            let found = list_case_plan(case_id).await;
            if self.generation.try_get_value() != Some(generation) {
                return;
            }
            let _ = self.loading.try_set(false);
            match found {
                Ok(found) => {
                    let _ = self.actions.try_set(found);
                    let _ = self.error.try_set(String::new());
                }
                Err(e) => {
                    let _ = self.error.try_set(err_text(e));
                }
            }
        });
    }

    pub fn outcome_saved(self, task_id: &str, outcome: TaskOutcome, notes: &str) {
        let today = now_stamp()[..10].to_string();
        let _ = self.actions.try_update(|actions| {
            if let Some(task) = actions
                .iter_mut()
                .flat_map(|action| action.tasks.iter_mut())
                .find(|task| task.id == task_id)
            {
                task.outcome = Some(outcome);
                task.outcome_notes = notes.trim().to_string();
                task.outcome_recorded_on = today;
            }
        });
        self.reload();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Due {
    Overdue(i64),
    Today,
    Later,
    None,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct MyTask {
    id: String,
    title: String,
    from: String,
    due_on: String,
    pub due: Due,
}

fn day_number(date: &str) -> Option<i64> {
    let (y, m, d) = parse_iso(date)?;
    Some(days_from_civil(i64::from(y), i64::from(m), i64::from(d)))
}

pub fn due_of(date: &str, today: &str) -> Due {
    match (day_number(date), day_number(today)) {
        (Some(due), Some(now)) if due < now => Due::Overdue(now - due),
        (Some(due), Some(now)) if due == now => Due::Today,
        (Some(_), Some(_)) => Due::Later,
        _ => Due::None,
    }
}

pub fn source_line(action: &CasePlanAction) -> String {
    let added = month_day(&action.added_on);
    match action.source {
        PlanSource::AiPlan => format!("From the AI plan, approved by {}, {added}", action.added_by_name),
        _ if !action.source_label.is_empty() => action.source_label.clone(),
        _ => format!("Added by {}, {added}", action.added_by_name),
    }
}

pub fn tasks_for(plan: &[CasePlanAction], viewer_id: &str) -> Vec<MyTask> {
    let today = now_stamp()[..10].to_string();
    let today = today.as_str();
    let mut tasks: Vec<MyTask> = plan
        .iter()
        .flat_map(|action| {
            let from = source_line(action);
            action
                .tasks
                .iter()
                .filter(|t| t.outcome.is_none() && t.assignee_id == viewer_id)
                .map(move |t| MyTask {
                    id: t.id.clone(),
                    title: action.title.clone(),
                    from: from.clone(),
                    due: due_of(&t.follow_up_on, today),
                    due_on: t.follow_up_on.clone(),
                })
                .collect::<Vec<_>>()
        })
        .collect();
    tasks.sort_by(|a, b| {
        let rank = |t: &MyTask| match t.due {
            Due::Overdue(days) => (0, -days),
            Due::Today => (1, 0),
            Due::Later => (2, 0),
            Due::None => (3, 0),
        };
        rank(a).cmp(&rank(b)).then_with(|| a.due_on.cmp(&b.due_on))
    });
    tasks
}

#[component]
pub fn YourTasks(
    tasks: Memo<Vec<MyTask>>,
    plan: SharedPlan,
    can_complete: bool,
) -> impl IntoView {
    let busy = RwSignal::new(None::<String>);
    let error = RwSignal::new(String::new());
    let complete = move |id: String| {
        if busy.get_untracked().is_some() {
            return;
        }
        busy.set(Some(id.clone()));
        error.set(String::new());
        spawn_local(async move {
            let result =
                record_task_outcome(id.clone(), TaskOutcome::Completed, String::new()).await;
            let _ = busy.try_set(None);
            match result {
                Ok(()) => plan.outcome_saved(&id, TaskOutcome::Completed, ""),
                Err(e) => {
                    let _ = error.try_set(err_text(e));
                    plan.reload();
                }
            }
        });
    };

    view! {
        <section class="rounded-[20px] border border-[#f5cfa3] bg-white px-5 pt-4 pb-2" aria-labelledby="your-tasks-heading">
            <div class="flex flex-wrap items-center justify-between gap-2">
                <h3 id="your-tasks-heading" class="text-base font-bold">"Your tasks on this case"</h3>
                <span class="text-sm text-slate-500">"Overdue and due today first"</span>
            </div>
            <ul class="mt-2">
                <For each=move || tasks.get() key=|t| t.clone() let:task>
                    {
                        let id = task.id.clone();
                        let checkbox_id = format!("my-task-{}", task.id);
                        let when = match task.due {
                            Due::Overdue(_) => format!(" \u{b7} was due {}", month_day(&task.due_on)),
                            _ => String::new(),
                        };
                        let badge = match task.due {
                            Due::Overdue(days) => Some(view! {
                                <span class=format!("{BADGE} bg-[#fbe4e1] text-[#9b2c22]")>
                                    {icon(Icon::Warning, "h-3.5 w-3.5")}
                                    {if days == 1 { "1 day overdue".to_string() } else { format!("{days} days overdue") }}
                                </span>
                            }.into_any()),
                            Due::Today => Some(view! {
                                <span class=format!("{BADGE} bg-[#fef3c7] text-[#7a4a06]")>
                                    {icon(Icon::Clock, "h-3.5 w-3.5")}
                                    "Due today"
                                </span>
                            }.into_any()),
                            Due::Later => Some(view! {
                                <span class=format!("{BADGE} bg-[#f3ece1] text-[#5b4f43]")>
                                    {icon(Icon::Clock, "h-3.5 w-3.5")}
                                    {format!("Due {}", month_day(&task.due_on))}
                                </span>
                            }.into_any()),
                            Due::None => None,
                        };
                        let pending = {
                            let id = id.clone();
                            move || busy.with(|b| b.as_deref() == Some(id.as_str()))
                        };
                        view! {
                            <li class="flex items-start gap-3 border-t border-[#f3ece1] py-3">
                                {can_complete.then(|| view! {
                                    <input
                                        id=checkbox_id.clone()
                                        type="checkbox"
                                        class="mt-[3px] h-5 w-5 flex-none cursor-pointer accent-[#b45309]"
                                        prop:checked=pending
                                        disabled=move || busy.get().is_some()
                                        on:change=move |_| complete(id.clone())
                                    />
                                })}
                                <label for=checkbox_id class=if can_complete { "min-w-0 flex-1 cursor-pointer" } else { "min-w-0 flex-1" }>
                                    <span class="block font-semibold">{task.title.clone()}</span>
                                    <span class="mt-0.5 block text-[13.5px] text-slate-500">{format!("{}{when}", task.from)}</span>
                                </label>
                                {badge}
                            </li>
                        }
                    }
                </For>
            </ul>
            {move || {
                let message = error.get();
                (!message.is_empty()).then(|| view! {
                    <p class="border-t border-[#f3ece1] py-3 text-sm text-[#9b2c22]" role="alert">{message}</p>
                })
            }}
        </section>
    }
}

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::components::change_log::days_from_civil;
use crate::helpers::dates::parse_iso;
use crate::helpers::format::month_day;
use crate::server_fns::case_plan::{
    list_case_plan, CasePlanAction, PlanSource, TaskOutcome,
};
use crate::server_fns::err_text;
use crate::state::now_stamp;

pub const TILE: &str = "flex min-w-0 flex-col gap-2.5 rounded-[20px] border p-5";
pub const TILE_ICON: &str = "inline-flex h-[42px] w-[42px] items-center justify-center rounded-full";
pub const TILE_TITLE: &str = "text-base font-bold leading-[1.55] text-slate-200";
pub const TILE_TEXT: &str = "text-[13.5px] leading-[21px]";
pub const TILE_BUTTON: &str = "mt-auto self-start";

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

    pub fn outcome_saved(self, task_id: &str, outcome: TaskOutcome, notes: &str, by: &str) {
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
                task.outcome_recorded_by = by.to_string();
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

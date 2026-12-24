use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::use_navigate;

use super::{
    action_href, copy_with_status, AiBadge, CardMenu, MoreMenu, eligibility_label, has_deadline,
    month_day, newer_breakdown, newer_fact, pill, plan_badge, previous_decision_note,
    priority_tone, quoted, restricted_notice, source_label,
    status_pill, when, when_long, with_role, ActionStatus, AiOverview, MenuItem,
    BTN_BLUE, NOTICE, NOTICE_RED, NOTICE_YELLOW,
};
use crate::components::design::{icon, Icon, Tone};
use crate::server_fns::ai_case::{
    ActionDecision, ActionView, AiPart, AiRunStatus, CaseAiOverview, PlanView, AI_NOT_CONFIGURED,
    SUMMARY_FIRST,
};

const LINK_SM: &str = "text-[13.5px] font-semibold text-primary-300 underline-offset-[3px] hover:underline";

pub fn plan_history_href(case_id: &str) -> String {
    format!("/cases/{case_id}/ai/plan-history")
}

pub fn title_key(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    New,
    Changed,
    Carried,
    Dropped,
}

impl ChangeKind {
    fn to_review(self) -> bool {
        matches!(self, ChangeKind::New | ChangeKind::Changed)
    }
}

#[derive(Clone)]
pub struct PlanChange {
    pub kind: ChangeKind,
    pub decided: bool,
    pub title: String,
    pub detail: String,
    pub action_id: Option<String>,
}

pub fn decided_line(action: &ActionView) -> String {
    match &action.decision {
        Some(d) => format!("{} {}", d.decision.label(), month_day(&d.decided_at)),
        None => "Not decided".to_string(),
    }
}

fn earlier_version<'a>(action: &ActionView, previous: &'a PlanView) -> Option<&'a ActionView> {
    let key = title_key(&action.title);
    previous
        .actions
        .iter()
        .find(|a| action.carried_from_action_id.as_ref() == Some(&a.id))
        .or_else(|| previous.actions.iter().find(|a| title_key(&a.title) == key))
}

fn changed_parts(action: &ActionView, before: &ActionView) -> Vec<&'static str> {
    let mut parts = Vec::new();
    if action.step.trim() != before.step.trim() {
        parts.push("the step");
    }
    if action.team_assignments != before.team_assignments {
        parts.push("team assignments");
    }
    parts
}

pub fn plan_changes(current: &PlanView, previous: &PlanView) -> Vec<PlanChange> {
    let now: Vec<String> = current.actions.iter().map(|a| title_key(&a.title)).collect();
    let previous_version = previous.version_no.unwrap_or_default();
    let mut changes = Vec::new();
    for action in &current.actions {
        let before = earlier_version(action, previous);
        let parts = before.map(|b| changed_parts(action, b)).unwrap_or_default();
        let kind = match before {
            None => ChangeKind::New,
            Some(_) if !parts.is_empty() => ChangeKind::Changed,
            Some(_) => ChangeKind::Carried,
        };
        let detail = match (&action.decision, kind) {
            (Some(d), ChangeKind::Carried) if d.carried_forward => {
                format!("Decision kept: {} {}", d.decision.label(), month_day(&d.decided_at))
            }
            (Some(d), _) => format!("Decided in this version: {} {}", d.decision.label(), month_day(&d.decided_at)),
            (None, ChangeKind::New) => format!("New in version {}.", current.version_no.unwrap_or_default()),
            (None, ChangeKind::Changed) => {
                let changed = format!("Changed since version {previous_version}: {}.", super::join_and(&parts.iter().map(|p| p.to_string()).collect::<Vec<_>>()));
                match &action.previous_decision {
                    Some(d) => format!(
                        "{changed} Previously {} by {}. Needs a new decision.",
                        d.decision.label().to_lowercase(),
                        with_role(&d.decided_by_name, &d.decided_by_role)
                    ),
                    None => changed,
                }
            }
            (None, _) => match &action.previous_decision {
                Some(d) => format!(
                    "{}. Proposed again. Still needs a decision.",
                    previous_decision_note(d, carried_version(action, previous)).trim_end_matches('.')
                ),
                None => "Proposed again. Still needs a decision.".to_string(),
            },
        };
        changes.push(PlanChange {
            kind,
            decided: action.decision.is_some(),
            title: format!("{}. {}", action.ord, action.title),
            detail,
            action_id: Some(action.id.clone()),
        });
    }
    for action in &previous.actions {
        if now.contains(&title_key(&action.title)) {
            continue;
        }
        let detail = match ActionStatus::of(action) {
            ActionStatus::Completed => "Completed. It stays on the case to-do list.".to_string(),
            ActionStatus::Declined => format!("{}. Not proposed again because staff rejected it.", decided_line(action)),
            ActionStatus::Pending => "Not proposed again. It was never decided.".to_string(),
            _ => format!("{}. It stays as decided.", decided_line(action)),
        };
        changes.push(PlanChange {
            kind: ChangeKind::Dropped,
            decided: true,
            title: action.title.clone(),
            detail,
            action_id: None,
        });
    }
    changes
}

fn carried_version(action: &ActionView, previous: &PlanView) -> Option<i32> {
    let from = action.carried_from_action_id.as_ref()?;
    previous
        .actions
        .iter()
        .any(|a| &a.id == from)
        .then_some(previous.version_no)
        .flatten()
}

pub fn changes_to_review(changes: &[PlanChange]) -> Vec<PlanChange> {
    changes.iter().filter(|c| c.kind.to_review() && !c.decided).cloned().collect()
}

pub fn decision_tally(plan: &PlanView) -> String {
    let count = |kind: ActionDecision| {
        plan.actions
            .iter()
            .filter(|a| a.decision.as_ref().is_some_and(|d| d.decision == kind))
            .count()
    };
    let mut parts = Vec::new();
    for (kind, word) in [
        (ActionDecision::Approved, "approved"),
        (ActionDecision::Deferred, "deferred"),
        (ActionDecision::Rejected, "declined"),
    ] {
        let n = count(kind);
        if n > 0 {
            parts.push(format!("{n} {word}"));
        }
    }
    parts.join(", ")
}

pub fn plan_text(plan: &PlanView) -> String {
    let mut out = format!(
        "AI Proposed Action Plan (version {}, generated {})\n{}\n",
        plan.version_no.unwrap_or_default(),
        when_long(&plan.finished_at),
        plan_badge(plan)
    );
    for action in &plan.actions {
        let status = match ActionStatus::of(action) {
            ActionStatus::Pending if action.required_reviewer_role.is_empty() => "Approval pending".to_string(),
            ActionStatus::Pending => format!("Approval pending (suggested reviewer: {})", action.required_reviewer_role),
            other => other.label().to_string(),
        };
        out.push_str(&format!(
            "\n{}. {}\n   {} \u{b7} {} \u{b7} {status}\n",
            action.ord,
            action.title,
            action.priority.label(),
            action.area.label()
        ));
        if !action.client_need_quote.is_empty() {
            out.push_str(&format!("   Responds to: {}\n", quoted(&action.client_need_quote)));
        }
        if !action.step.is_empty() {
            out.push_str(&format!("   Step: {}\n", action.step));
        }
    }
    out.push_str("\nNothing becomes a task until a reviewer approves it.\n");
    out
}

fn compact_line(action: &ActionView) -> String {
    let priority = action.priority.label().trim_end_matches(" priority").to_string();
    let middle = if has_deadline(action) {
        format!("Deadline {}", action.deadline_note)
    } else if let Some(label) = eligibility_label(action) {
        let short = label.trim_start_matches("Eligibility: ");
        let short = short.split(',').next().unwrap_or(short);
        let mut chars = short.chars();
        chars
            .next()
            .map(|c| c.to_uppercase().chain(chars).collect())
            .unwrap_or_default()
    } else {
        action.area.label().to_string()
    };
    let status = match ActionStatus::of(action) {
        ActionStatus::Pending => "Approval pending".to_string(),
        other => other.label().to_string(),
    };
    format!("{priority} \u{b7} {middle} \u{b7} {status}")
}

fn status_rank(action: &ActionView) -> u8 {
    match ActionStatus::of(action) {
        ActionStatus::Completed => 0,
        ActionStatus::InProgress => 1,
        ActionStatus::Approved => 2,
        ActionStatus::Closed => 3,
        ActionStatus::Pending => 4,
        ActionStatus::Deferred => 5,
        ActionStatus::Declined => 6,
    }
}

fn task_assigned(action: &ActionView) -> bool {
    action.decision.as_ref().is_some_and(|d| d.decision == ActionDecision::Approved)
        && action.progress.as_ref().is_some_and(|p| p.open_tasks > 0)
}

fn action_row(
    case_id: &str,
    plan: &PlanView,
    previous: Option<&PlanView>,
    action: &ActionView,
    expanded: RwSignal<bool>,
) -> AnyView {
    let need = source_label(&plan.sources, &action.need_source);
    let responds = (!action.client_need_quote.is_empty()).then(|| {
        let source = need.map(|label| format!(" \u{b7} {label}")).unwrap_or_default();
        format!("Responds to: {}{source}", quoted(&action.client_need_quote))
    });
    let for_line = (!action.client_need_quote.is_empty()).then(|| format!("For: {}", quoted(&action.client_need_quote)));
    let status = ActionStatus::of(action);
    let decision_note = action.decision.as_ref().and_then(|d| match status {
        ActionStatus::Deferred | ActionStatus::Declined => Some(format!(
            "Reason: {} {}, {}",
            d.reason,
            d.decided_by_name,
            month_day(&d.decided_at)
        )),
        ActionStatus::Completed => action.progress.as_ref().map(|p| {
            let notes = if p.last_outcome_notes.is_empty() {
                String::new()
            } else {
                format!("Outcome: {} ", p.last_outcome_notes)
            };
            format!("{notes}Completed {}", month_day(&p.last_outcome_on))
        }),
        _ => None,
    });
    let earlier = action.previous_decision.as_ref().map(|d| {
        previous_decision_note(d, previous.and_then(|p| carried_version(action, p)))
    });
    let eligibility = eligibility_label(action);
    let muted = matches!(status, ActionStatus::Declined | ActionStatus::Deferred);
    let ord = action.ord;
    let title = action.title.clone();
    let step = action.step.clone();
    let compact = compact_line(action);
    let pills = view! {
        {pill(action.priority.label(), priority_tone(action), None)}
        {pill(action.area.label(), Tone::Sand, None)}
        {eligibility.map(|label| pill(label, Tone::Yellow, None))}
        {has_deadline(action).then(|| pill(format!("Deadline: {}", action.deadline_note), Tone::Yellow, None))}
        {status_pill(action)}
        {(status == ActionStatus::Pending).then(|| pill("Proposed", Tone::Sand, None))}
        {task_assigned(action).then(|| pill("In progress \u{b7} task assigned", Tone::Sand, None))}
    }
    .into_any();
    view! {
        <li>
            <A
                href=action_href(case_id, &action.id)
                attr:class="group flex items-start gap-3 rounded-[18px] border border-slate-800 px-4 py-3.5 text-slate-200 no-underline hover:border-info-200 hover:bg-[#f8fbfe] sm:items-center sm:gap-3.5 sm:px-[22px] sm:py-4"
            >
                <span aria-hidden="true" class="inline-flex h-8 w-8 flex-none items-center justify-center rounded-full bg-info-50 font-bold text-info-700 sm:h-[34px] sm:w-[34px]">
                    {ord}
                </span>
                <span class="min-w-0 flex-1">
                    <span class=format!("block text-base font-bold {}", if muted { "text-slate-500" } else { "" })>
                        <span class="sr-only">{format!("Action {ord}: ")}</span>
                        {title}
                    </span>
                    {responds.map(|text| view! { <span class="mt-0.5 hidden text-[13.5px] text-slate-500 sm:block">{text}</span> })}
                    {for_line.map(|text| view! { <span class="mt-0.5 block text-[13.5px] text-slate-500 sm:hidden">{text}</span> })}
                    <span class=move || if expanded.get() { "hidden" } else { "block text-[13.5px] text-slate-500 sm:hidden" }>{compact}</span>
                    <span class=move || if expanded.get() { "mt-2 flex flex-wrap gap-1.5" } else { "mt-2 hidden flex-wrap gap-1.5 sm:flex" }>{pills}</span>
                    {(!step.is_empty()).then(|| view! {
                        <span class=move || if expanded.get() { "mt-2 block text-[14.5px] text-slate-300" } else { "hidden" }>{step}</span>
                    })}
                    {earlier.map(|note| view! { <span class="mt-1.5 block text-[13.5px] text-slate-400">{note}</span> })}
                    {decision_note.map(|note| view! { <span class="mt-1.5 block text-[13.5px] text-slate-400">{note}</span> })}
                </span>
                <span class="hidden whitespace-nowrap text-[13.5px] font-semibold text-primary-300 group-hover:underline sm:inline">"Open details"</span>
                <span class="sr-only sm:hidden">"Open details"</span>
                {icon(Icon::ChevronRight, "mt-1 h-5 w-5 flex-none text-primary-300 sm:mt-0")}
            </A>
        </li>
    }
    .into_any()
}

pub const SUGGESTIONS_ID: &str = "ai-plan";

#[component]
pub fn AiSuggestions(ai: AiOverview) -> impl IntoView {
    let expanded = RwSignal::new(false);
    let copied = RwSignal::new(String::new());
    move || match ai.data.get() {
        Some(ov) => plan_card(ai, ov, expanded, copied),
        None => {
            let error = ai.load_error.get();
            let text = if error.is_empty() { "Loading\u{2026}".to_string() } else { error };
            view! { <p role="status" class="text-[13.5px] text-slate-500">{text}</p> }.into_any()
        }
    }
}

fn plan_card(
    ai: AiOverview,
    ov: CaseAiOverview,
    expanded: RwSignal<bool>,
    copied: RwSignal<String>,
) -> AnyView {
    let case_id = ai.case_id.get_value();
    let latest = ov.plan.clone();
    let shown = ov.plan_shown.clone();
    let summary_generating = ov
        .summary
        .as_ref()
        .is_some_and(|s| s.status == AiRunStatus::Generating);
    let has_summary = ov.summary_shown.is_some();
    let generating = latest.as_ref().is_some_and(|p| p.status == AiRunStatus::Generating);
    let failed = latest.as_ref().is_some_and(|p| p.status == AiRunStatus::Failed);
    let can_start = ov.can_edit && ov.ai_configured;
    let newer = ov.plan_newer.clone();
    let out_of_date = newer.count > 0 && !generating;
    let restricted = shown.as_ref().is_some_and(|p| p.restricted);
    let changes = match (&shown, ai.previous_plan.get()) {
        (Some(current), Some(previous)) if !current.restricted && !previous.restricted => {
            plan_changes(current, &previous)
        }
        _ => Vec::new(),
    };
    let to_review = if failed || generating { Vec::new() } else { changes_to_review(&changes) };
    let pending = to_review.len();

    let total = shown.as_ref().map(|p| p.actions.len()).unwrap_or(0);
    let decided = shown
        .as_ref()
        .map(|p| p.actions.iter().filter(|a| a.decision.is_some()).count())
        .unwrap_or(0);
    let badge = match (&shown, generating) {
        (_, true) => "Generating".to_string(),
        (Some(p), false) => plan_badge(p),
        (None, false) => "Not generated yet".to_string(),
    };
    let state = if generating {
        ("Generating".to_string(), Tone::Blue, Some(Icon::Spinner))
    } else if failed {
        let label = if shown.is_some() { "Refresh failed" } else { "Generation failed" };
        (label.to_string(), Tone::Red, Some(Icon::Alert))
    } else if shown.is_none() {
        ("Not generated".to_string(), Tone::Sand, None)
    } else if restricted {
        ("Restricted".to_string(), Tone::Sand, Some(Icon::Lock))
    } else if out_of_date {
        ("Out of date".to_string(), Tone::Yellow, Some(Icon::Warning))
    } else if pending > 0 {
        ("Changes to review".to_string(), Tone::Yellow, Some(Icon::Warning))
    } else if decided == total {
        (format!("{decided} of {total} decided"), Tone::Green, Some(Icon::Check))
    } else {
        (format!("{decided} of {total} decided"), Tone::Yellow, Some(Icon::Clock))
    };
    let records = super::plural(ov.records_available, "record", "records");
    let facts = match (&shown, &latest) {
        (_, Some(run)) if generating => vec![
            ("Started", when(&run.started_at)),
            ("Covering", super::covering(&ov)),
            ("Review", "Not yet".to_string()),
            ("Newer info", "Included".to_string()),
        ],
        (Some(p), _) => {
            let review = if p.restricted {
                "Not shown".to_string()
            } else if pending > 0 {
                format!("{} pending", super::plural(pending as i64, "change", "changes"))
            } else if decided == total && total > 0 {
                decision_tally(p)
            } else {
                format!("{decided} of {total} decided")
            };
            let label = if failed {
                "Shown version"
            } else if p.version_no.unwrap_or(1) > 1 {
                "Refreshed"
            } else {
                "Generated"
            };
            vec![
                (label, when(&p.finished_at)),
                (
                    "Covered",
                    format!(
                        "{} to {}",
                        super::plural(p.source_count, "record", "records"),
                        month_day(&p.records_through)
                    ),
                ),
                ("Review", review),
                ("Newer info", newer_fact(&newer)),
            ]
        }
        (None, _) => vec![
            ("Generated", "Never".to_string()),
            ("Covered", format!("{records} available")),
            ("Review", "Not applicable".to_string()),
            ("Newer info", "Not applicable".to_string()),
        ],
    };

    let first_change = to_review.iter().find_map(|c| c.action_id.clone()).map(|id| action_href(&case_id, &id));
    let menu = shown.clone().filter(|_| !generating).map(|p| {
        let text = plan_text(&p);
        let mut items = vec![
            MenuItem {
                label: super::refresh_label(&ov, AiPart::Plan),
                disabled: !can_start || summary_generating || super::nothing_new(&ov, AiPart::Plan),
                run: Callback::new(move |_| ai.start(AiPart::Plan, true)),
            },
        ];
        if !p.restricted {
            items.push(MenuItem {
                label: "Copy".to_string(),
                disabled: false,
                run: Callback::new(move |_| copy_with_status(text.clone(), copied)),
            });
            items.push(MenuItem {
                label: if expanded.get_untracked() { "Collapse".to_string() } else { "Expand".to_string() },
                disabled: p.actions.is_empty(),
                run: Callback::new(move |_| expanded.update(|e| *e = !*e)),
            });
            let navigate = use_navigate();
            let target = first_change.clone();
            items.push(MenuItem {
                label: if pending == 0 {
                    "Review proposed changes (none)".to_string()
                } else {
                    format!("Review proposed changes ({pending})")
                },
                disabled: target.is_none(),
                run: Callback::new(move |_| {
                    if let Some(href) = &target {
                        navigate(href, Default::default());
                    }
                }),
            });
        }
        CardMenu { id: "ai-plan", label: "More plan actions", items }
    });

    let sources_href = (shown.is_some() && !generating).then(|| super::sources_href(&case_id));
    let history_href = plan_history_href(&case_id);
    let quiet_state = decided_state(&state.0, decided, total);
    let state_pill = (!quiet_state).then(|| {
        let (label, tone, kind) = state.clone();
        view! { <span role="status" id="ai-plan-heading-status" tabindex="-1" class="rounded-full focus:outline-2 focus:outline-offset-2 focus:outline-info-600">{pill(label, tone, kind)}</span> }
    });
    let compact = facts
        .iter()
        .map(|(label, value)| {
            let (kind, text) = super::compact_fact(label, value);
            view! {
                <li class="flex min-w-0 items-start gap-1.5">
                    {icon(kind, "mt-0.5 h-3.5 w-3.5 flex-none text-slate-500")}
                    <span>{text}</span>
                </li>
            }
        })
        .collect_view();
    let header = view! {
        <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-2">
            <div class="flex min-w-0 flex-wrap items-center gap-2">
                <AiBadge label=badge />
                {state_pill}
            </div>
            <div class="flex flex-wrap items-center gap-3">
                {sources_href.map(|href| view! { <A href=href attr:class=LINK_SM>"View sources"</A> })}
                {shown.is_some().then(|| view! { <A href=history_href attr:class=LINK_SM>"Plan history"</A> })}
                {menu.map(|m| view! { <MoreMenu id=m.id label=m.label items=m.items /> })}
            </div>
        </div>
        <ul aria-label="About this plan" class="mt-2.5 flex flex-col gap-1 text-[13.5px] text-[#4b5563] sm:flex-row sm:flex-wrap sm:gap-x-[18px]">{compact}</ul>
    };

    let start_button = move |label: &'static str, refresh: bool| {
        view! {
            <button
                type="button"
                class=BTN_BLUE
                prop:disabled=move || ai.starting.get() || summary_generating
                on:click=move |_| ai.start(AiPart::Plan, refresh)
            >
                {move || if ai.starting.get() { "Starting\u{2026}" } else { label }}
            </button>
        }
    };

    let notice = if generating {
        let text =
            format!("Proposing actions from {records}. Existing decisions on earlier actions are kept.");
        Some(
            view! {
                <div role="status" class="flex flex-col gap-2.5">
                    <p>{text}</p>
                    <div aria-hidden="true" class="flex flex-col gap-2">
                        <div class="h-2.5 w-[88%] animate-pulse rounded-[5px] bg-[#e8eef5] motion-reduce:animate-none"></div>
                        <div class="h-2.5 w-[64%] animate-pulse rounded-[5px] bg-[#e8eef5] motion-reduce:animate-none"></div>
                    </div>
                </div>
            }
            .into_any(),
        )
    } else if failed {
        let message = if shown.is_some() {
            "The plan couldn't be refreshed. Decisions and assigned tasks are unchanged."
        } else {
            "The plan couldn't be generated. Nothing was lost."
        };
        let refresh = shown.is_some();
        Some(
            view! {
                <div role="alert" class=format!("{NOTICE} {NOTICE_RED}")>
                    {icon(Icon::Alert, "mt-0.5 h-[18px] w-[18px] flex-none")}
                    <div>
                        <p>{message}</p>
                        {can_start.then(|| view! { <p class="mt-2.5">{start_button("Try again", refresh)}</p> })}
                    </div>
                </div>
            }
            .into_any(),
        )
    } else if out_of_date && shown.is_some() {
        let since = shown.as_ref().map(|p| month_day(&p.finished_at)).unwrap_or_default();
        let message = format!(
            "This plan doesn't include {} made since {since}: {}.",
            super::plural(newer.count, "update", "updates"),
            newer_breakdown(&newer)
        );
        Some(
            view! {
                <div class=format!("{NOTICE} {NOTICE_YELLOW}")>
                    {icon(Icon::Warning, "mt-0.5 h-[18px] w-[18px] flex-none")}
                    <div>
                        <p>{message}</p>
                        {can_start.then(|| view! { <p class="mt-2.5">{start_button("Refresh plan", true)}</p> })}
                    </div>
                </div>
            }
            .into_any(),
        )
    } else {
        None
    };

    let never = shown.is_none() && !generating && !failed;
    let empty_body = never.then(|| {
        let action = if !ov.ai_configured {
            view! { <p class="text-slate-500">{AI_NOT_CONFIGURED}</p> }.into_any()
        } else if !has_summary {
            view! { <p class="text-slate-500">{SUMMARY_FIRST}</p> }.into_any()
        } else if ov.can_edit {
            view! { <p>{start_button("Generate action plan", false)}</p> }.into_any()
        } else {
            view! { <p class="text-slate-500">"Someone who can edit this case can generate it."</p> }.into_any()
        };
        view! {
            <p>"No AI suggestions yet. Nothing joins the to-do list until someone approves it."</p>
            {action}
        }
    });

    let changes_panel = (pending > 0 && shown.is_some()).then(|| {
        let previous_version = ai
            .previous_plan
            .with_untracked(|p| p.as_ref().and_then(|p| p.version_no))
            .unwrap_or_default();
        let change_row = |case_id: &str, change: PlanChange| {
            let (label, tone) = match change.kind {
                ChangeKind::New => ("New", Tone::Blue),
                ChangeKind::Changed => ("Changed", Tone::Sand),
                ChangeKind::Carried => ("Carried over", Tone::Sand),
                ChangeKind::Dropped => ("Not proposed again", Tone::Sand),
            };
            let title = match change.action_id {
                Some(id) => view! {
                    <A href=action_href(case_id, &id) attr:class="font-semibold text-slate-200 underline-offset-[3px] hover:text-primary-300 hover:underline">
                        {change.title}
                    </A>
                }
                .into_any(),
                None => view! { <span class="font-semibold">{change.title}</span> }.into_any(),
            };
            view! {
                <li class="flex flex-wrap items-start gap-x-2.5 gap-y-1">
                    {pill(label, tone, None)}
                    <span class="min-w-0 flex-[1_1_220px]">
                        {title}
                        <span class="block text-[13.5px] text-slate-500">{change.detail}</span>
                    </span>
                </li>
            }
        };
        let listed = to_review.into_iter().map(|c| change_row(&case_id, c)).collect_view();
        let others: Vec<PlanChange> = changes.into_iter().filter(|c| !c.kind.to_review() || c.decided).collect();
        let other_rows = (!others.is_empty()).then(|| {
            let count = others.len();
            let rows = others.into_iter().map(|c| change_row(&case_id, c)).collect_view();
            view! {
                <details class="group">
                    <summary class="flex min-h-9 cursor-pointer list-none items-center gap-1.5 text-[13.5px] font-semibold text-slate-400 [&::-webkit-details-marker]:hidden">
                        {icon(Icon::ChevronRight, "h-4 w-4 flex-none transition-transform group-open:rotate-90 motion-reduce:transition-none")}
                        {format!("Other changes since version {previous_version} ({count})")}
                    </summary>
                    <ul class="mt-2 flex flex-col gap-2.5">{rows}</ul>
                </details>
            }
        });
        let review = first_change.clone().map(|href| view! {
            <p>
                <A href=href attr:class=BTN_BLUE>
                    {icon(Icon::Checklist, "h-4 w-4 flex-none")}
                    {format!("Review proposed changes ({pending})")}
                </A>
            </p>
        });
        view! {
            <section aria-label="Changes to review" class="flex flex-col gap-2.5">
                <p class="text-[13.5px] text-slate-500">"Approved actions stay as they are until you accept a change."</p>
                <ul class="flex flex-col gap-2">{listed}</ul>
                {review}
                {other_rows}
            </section>
        }
    });

    let list = shown.clone().map(|p| {
        let possibly_outdated = (failed || generating).then(|| {
            let label = if failed { "Possibly outdated" } else { "Previous version" };
            view! {
                <p class="flex flex-wrap items-center gap-2">
                    {pill(label, Tone::Sand, None)}
                    <span class="text-[13.5px] text-slate-500">{format!("{} version", month_day(&p.finished_at))}</span>
                </p>
            }
        });
        if p.restricted {
            return view! { {possibly_outdated} {restricted_notice(&p.restricted_message)} }.into_any();
        }
        let previous = ai.previous_plan.get_untracked();
        let mut ordered: Vec<&ActionView> = p.actions.iter().collect();
        if ordered.iter().all(|a| a.decision.is_some()) {
            ordered.sort_by_key(|a| (status_rank(a), a.ord));
        }
        let rows = ordered
            .into_iter()
            .map(|action| action_row(&case_id, &p, previous.as_ref(), action, expanded))
            .collect_view();
        let empty = p.actions.is_empty().then(|| view! { <p class="text-slate-500">"This version proposes no actions."</p> });
        view! {
            {possibly_outdated}
            {empty}
            <ol class="flex flex-col gap-3" aria-label="Suggested to-dos">{rows}</ol>
        }
        .into_any()
    });

    let undecided = total > decided;
    let footer = (shown.is_some() && !restricted && undecided && !failed && !generating).then(|| {
        view! {
            <p class="text-[12.5px] text-slate-500">
                "Open one to see why it was suggested. It joins the to-do list once the right person approves it there."
            </p>
        }
    });

    view! {
        <div class="flex flex-col gap-3.5" aria-busy=generating.to_string()>
            {header}
            {notice}
            {empty_body}
            {changes_panel}
            {list}
            <p class="text-[13.5px] font-semibold text-ok-700 empty:hidden" role="status" aria-live="polite">{move || copied.get()}</p>
            {footer}
        </div>
    }
    .into_any()
}

fn decided_state(label: &str, decided: usize, total: usize) -> bool {
    label == format!("{decided} of {total} decided")
}

use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::use_navigate;

use super::{
    action_href, card_header, copy_with_status, eligibility_label, has_deadline, loading_card,
    month_day, newer_breakdown, newer_fact, pill, plan_badge, previous_decision_note,
    priority_tone, quoted, restricted_notice, source_label,
    status_pill, when, when_long, ActionStatus, AiOverview, CardHeader, MenuItem, MoreMenu,
    AI_BODY, AI_CARD, AI_FOOT, BTN_BLUE, BTN_SOFT, NOTICE, NOTICE_RED, NOTICE_YELLOW,
};
use crate::components::design::{icon, Icon, Tone};
use crate::server_fns::ai_case::{
    ActionDecision, ActionView, AiRunStatus, CaseAiOverview, PlanView, AI_NOT_CONFIGURED,
};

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
    Carried,
    Dropped,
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

pub fn plan_changes(current: &PlanView, previous: &PlanView) -> Vec<PlanChange> {
    let before: Vec<String> = previous.actions.iter().map(|a| title_key(&a.title)).collect();
    let now: Vec<String> = current.actions.iter().map(|a| title_key(&a.title)).collect();
    let mut changes = Vec::new();
    for action in &current.actions {
        let known = action.carried_from_action_id.is_some() || before.contains(&title_key(&action.title));
        let detail = match (&action.decision, known) {
            (Some(d), true) if d.carried_forward => {
                format!("Decision kept: {} {}", d.decision.label(), month_day(&d.decided_at))
            }
            (Some(d), _) => format!("Decided in this version: {} {}", d.decision.label(), month_day(&d.decided_at)),
            (None, true) => match &action.previous_decision {
                Some(d) => format!(
                    "{}. Proposed again. Still needs a decision.",
                    previous_decision_note(d, carried_version(action, previous))
                ),
                None => "Proposed again. Still needs a decision.".to_string(),
            },
            (None, false) => format!("New in version {}. Still needs a decision.", current.version_no.unwrap_or_default()),
        };
        changes.push(PlanChange {
            kind: if known { ChangeKind::Carried } else { ChangeKind::New },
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
            ActionStatus::Completed => "Completed. It stays in the Approved case plan.".to_string(),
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

pub fn listed_changes(changes: &[PlanChange]) -> usize {
    changes.iter().filter(|c| c.kind != ChangeKind::Carried).count()
}

pub fn pending_changes(changes: &[PlanChange]) -> usize {
    changes.iter().filter(|c| c.kind == ChangeKind::New && !c.decided).count()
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
            ActionStatus::Pending => format!("Approval pending: {}", action.required_reviewer_role),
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

fn action_row(
    case_id: &str,
    plan: &PlanView,
    previous: Option<&PlanView>,
    action: &ActionView,
) -> AnyView {
    let need = source_label(&plan.sources, &action.need_source);
    let responds = (!action.client_need_quote.is_empty()).then(|| {
        let source = need.map(|label| format!(" \u{b7} {label}")).unwrap_or_default();
        format!("Responds to: {}{source}", quoted(&action.client_need_quote))
    });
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
    let pills = view! {
        {pill(action.priority.label(), priority_tone(action), None)}
        {pill(action.area.label(), Tone::Sand, None)}
        {eligibility.map(|label| pill(label, Tone::Yellow, None))}
        {has_deadline(action).then(|| pill(format!("Deadline: {}", action.deadline_note), Tone::Yellow, None))}
        {status_pill(action)}
    }
    .into_any();
    view! {
        <li>
            <A
                href=action_href(case_id, &action.id)
                attr:class="group flex items-center gap-3.5 rounded-[18px] border border-slate-800 px-4 py-4 text-slate-200 no-underline hover:border-info-200 hover:bg-[#f8fbfe] sm:px-[22px]"
            >
                <span aria-hidden="true" class="inline-flex h-[34px] w-[34px] flex-none items-center justify-center rounded-full bg-info-50 font-bold text-info-700">
                    {ord}
                </span>
                <span class="min-w-0 flex-1">
                    <span class=format!("block text-base font-bold {}", if muted { "text-slate-500" } else { "" })>
                        <span class="sr-only">{format!("Action {ord}: ")}</span>
                        {title}
                    </span>
                    {responds.map(|text| view! { <span class="mt-0.5 block text-[13.5px] text-slate-500">{text}</span> })}
                    <span class="mt-2 flex flex-wrap gap-1.5">{pills}</span>
                    {earlier.map(|note| view! { <span class="mt-1.5 block text-[13.5px] text-slate-400">{note}</span> })}
                    {decision_note.map(|note| view! { <span class="mt-1.5 block text-[13.5px] text-slate-400">{note}</span> })}
                </span>
                <span class="hidden whitespace-nowrap text-[13.5px] font-semibold text-primary-300 group-hover:underline sm:inline">"Open details"</span>
                <span class="sr-only sm:hidden">"Open details"</span>
                {icon(Icon::ChevronRight, "h-5 w-5 flex-none text-primary-300")}
            </A>
        </li>
    }
    .into_any()
}

#[component]
pub fn AiPlanCard(ai: AiOverview) -> impl IntoView {
    let reviewing_changes = RwSignal::new(false);
    let copied = RwSignal::new(String::new());
    move || match ai.data.get() {
        Some(ov) => plan_card(ai, ov, reviewing_changes, copied),
        None => loading_card("AI Proposed Action Plan", ai),
    }
}

fn plan_card(
    ai: AiOverview,
    ov: CaseAiOverview,
    reviewing_changes: RwSignal<bool>,
    copied: RwSignal<String>,
) -> AnyView {
    let case_id = ai.case_id.get_value();
    let latest = ov.plan.clone();
    let shown = ov.plan_shown.clone();
    let summary_generating = ov
        .summary
        .as_ref()
        .is_some_and(|s| s.status == AiRunStatus::Generating);
    let generating = latest.as_ref().is_some_and(|p| p.status == AiRunStatus::Generating);
    let failed = latest.as_ref().is_some_and(|p| p.status == AiRunStatus::Failed);
    let can_start = ov.can_edit && ov.ai_configured;
    let out_of_date = ov.newer_info.count > 0 && !generating;
    let restricted = shown.as_ref().is_some_and(|p| p.restricted);
    let changes = match (&shown, ai.previous_plan.get()) {
        (Some(current), Some(previous)) if !current.restricted && !previous.restricted => {
            plan_changes(current, &previous)
        }
        _ => Vec::new(),
    };
    let pending = pending_changes(&changes);
    let listed = listed_changes(&changes);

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
    let state = if generating && summary_generating {
        ("Waiting for summary".to_string(), Tone::Blue, Some(Icon::Spinner))
    } else if generating {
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
            ("Covering", records.clone()),
            ("Review", "Not yet".to_string()),
            ("Newer info", "Included".to_string()),
        ],
        (Some(p), _) => {
            let review = if p.restricted {
                "Not shown".to_string()
            } else if decided == total && total > 0 {
                decision_tally(p)
            } else {
                format!("{decided} of {total} actions")
            };
            let review = if pending > 0 && !failed {
                format!("{review} \u{b7} {} pending", super::plural(pending as i64, "change", "changes"))
            } else {
                review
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
                ("Newer info", newer_fact(&ov.newer_info)),
            ]
        }
        (None, _) => vec![
            ("Generated", "Never".to_string()),
            ("Covered", format!("{records} available")),
            ("Review", "Not applicable".to_string()),
            ("Newer info", "Not applicable".to_string()),
        ],
    };

    let actions = shown.clone().map(|p| {
        let navigate = use_navigate();
        let history = plan_history_href(&case_id);
        let text = plan_text(&p);
        let changes_label = if listed == 0 {
            "Review proposed changes (none)".to_string()
        } else {
            format!("Review proposed changes ({listed})")
        };
        let mut items = vec![
            MenuItem {
                label: "View plan history".to_string(),
                disabled: false,
                run: Callback::new(move |_| navigate(&history, Default::default())),
            },
            MenuItem {
                label: super::refresh_label(&ov),
                disabled: !can_start || generating || super::nothing_new(&ov),
                run: Callback::new(move |_| ai.start(true)),
            },
        ];
        if !p.restricted {
            items.push(MenuItem {
                label: "Copy".to_string(),
                disabled: false,
                run: Callback::new(move |_| copy_with_status(text.clone(), copied)),
            });
            items.push(MenuItem {
                label: changes_label,
                disabled: listed == 0,
                run: Callback::new(move |_| reviewing_changes.set(true)),
            });
        }
        view! {
            <A href=super::sources_href(&case_id) attr:class=BTN_SOFT>
                {icon(Icon::Link, "h-4 w-4 flex-none")}
                "View sources"
            </A>
            <MoreMenu id="ai-plan" label="More plan actions" items=items />
        }
        .into_any()
    });

    let header = card_header(CardHeader {
        heading_id: "ai-plan-heading",
        title: "AI Proposed Action Plan",
        badge,
        state,
        facts,
        facts_label: "About this plan",
        actions,
    });

    let start_button = move |label: &'static str, refresh: bool| {
        view! {
            <button
                type="button"
                class=BTN_BLUE
                prop:disabled=move || ai.starting.get()
                on:click=move |_| ai.start(refresh)
            >
                {move || if ai.starting.get() { "Starting\u{2026}" } else { label }}
            </button>
        }
    };

    let notice = if generating {
        let text = if summary_generating {
            "The plan starts once the summary is ready. Existing decisions on earlier actions are kept.".to_string()
        } else {
            format!("Proposing actions from {records}. Existing decisions on earlier actions are kept.")
        };
        Some(view! { <p role="status">{text}</p> }.into_any())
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
            super::plural(ov.newer_info.count, "update", "updates"),
            newer_breakdown(&ov.newer_info)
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
        } else if ov.can_edit {
            view! { <p>{start_button("Generate action plan", false)}</p> }.into_any()
        } else {
            view! { <p class="text-slate-500">"Someone who can edit this case can generate it."</p> }.into_any()
        };
        view! {
            <p>"No proposed actions yet. Proposals never become tasks until a reviewer approves them."</p>
            {action}
        }
    });

    let changes_panel = (listed > 0 && shown.is_some()).then(|| {
        let previous_version = ai
            .previous_plan
            .with_untracked(|p| p.as_ref().and_then(|p| p.version_no))
            .unwrap_or_default();
        let case_for_rows = case_id.clone();
        let rows = changes
            .into_iter()
            .map(|change| {
                let (label, tone) = match change.kind {
                    ChangeKind::New => ("New", Tone::Blue),
                    ChangeKind::Carried => ("Carried over", Tone::Sand),
                    ChangeKind::Dropped => ("Not proposed again", Tone::Sand),
                };
                let title = match change.action_id {
                    Some(id) => view! {
                        <A href=action_href(&case_for_rows, &id) attr:class="font-semibold text-slate-200 underline-offset-[3px] hover:text-primary-300">
                            {change.title}
                        </A>
                    }
                    .into_any(),
                    None => view! { <span class="font-semibold">{change.title}</span> }.into_any(),
                };
                view! {
                    <li class="flex flex-wrap items-start gap-x-2.5 gap-y-1 rounded-[14px] border border-slate-800 px-3 py-2.5">
                        {pill(label, tone, None)}
                        <span class="min-w-0 flex-[1_1_220px]">
                            {title}
                            <span class="block text-[13.5px] text-slate-500">{change.detail}</span>
                        </span>
                    </li>
                }
            })
            .collect_view();
        view! {
            <div class="flex flex-col gap-2.5">
                <p class="text-[13.5px] text-slate-500">"Approved actions stay as they are. Decisions made on earlier versions carry over when the same action is proposed again."</p>
                <p>
                    <button
                        type="button"
                        class=BTN_BLUE
                        aria-expanded=move || reviewing_changes.get().to_string()
                        aria-controls="ai-plan-changes"
                        on:click=move |_| reviewing_changes.update(|open| *open = !*open)
                    >
                        {icon(Icon::Checklist, "h-4 w-4 flex-none")}
                        {format!("Review proposed changes ({listed})")}
                    </button>
                </p>
                <div id="ai-plan-changes" class=move || if reviewing_changes.get() { "flex flex-col gap-2" } else { "hidden" }>
                    <h3 class="font-sans text-[15px] font-bold">{format!("Changes since version {previous_version}")}</h3>
                    <ul class="flex flex-col gap-2">{rows}</ul>
                </div>
            </div>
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
        let rows = p
            .actions
            .iter()
            .map(|action| action_row(&case_id, &p, previous.as_ref(), action))
            .collect_view();
        let empty = p.actions.is_empty().then(|| view! { <p class="text-slate-500">"This version proposes no actions."</p> });
        view! {
            {possibly_outdated}
            {empty}
            <ol class="flex flex-col gap-3" aria-label="Proposed actions">{rows}</ol>
        }
        .into_any()
    });

    let footer = shown.is_some().then(|| {
        let note = if ov.can_edit && !restricted {
            "Nothing becomes a task until a reviewer approves it. Open an action to approve, edit, defer or reject it."
        } else {
            "Nothing becomes a task until a reviewer approves it."
        };
        view! {
            <div class=AI_FOOT>
                <p class="text-[13.5px] text-slate-500">{note}</p>
                <p class="text-[13.5px] font-semibold text-ok-700" role="status" aria-live="polite">{move || copied.get()}</p>
            </div>
        }
    });

    view! {
        <section id="ai-plan" class=AI_CARD aria-labelledby="ai-plan-heading" aria-busy=generating.to_string()>
            {header}
            <div class=AI_BODY>
                {notice}
                {empty_body}
                {changes_panel}
                {list}
            </div>
            {footer}
        </section>
    }
    .into_any()
}

use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::components::A;
use leptos_router::hooks::use_navigate;

use super::{
    card_header, copy_with_status, loading_card, month_day, newer_breakdown, newer_fact, pill,
    restricted_notice, source_chips, source_label, summary_badge, when, when_long, AiOverview,
    CardHeader, MenuItem, MoreMenu, AI_BODY, AI_CARD, AI_FOOT, ALERT_TEXT, BTN_BLUE, BTN_SOFT,
    NOTICE, NOTICE_RED, NOTICE_YELLOW,
};
use crate::components::design::{icon, Icon, Tone, BTN, ERRMSG, FIELD, HINT, INPUT, LBL, LINK};
use crate::server_fns::ai_case::{
    review_summary, AiRunStatus, AiStatement, CaseAiOverview, SummaryEditInput,
    SummaryReviewStatus, SummarySection, SummaryView, AI_NOT_CONFIGURED,
};
use crate::server_fns::err_text;

const UP_FRONT: [SummarySection; 2] = [SummarySection::StillNeeded, SummarySection::ProfessionalEye];
const EXPANDED: [SummarySection; 6] = [
    SummarySection::NeedsGoals,
    SummarySection::Background,
    SummarySection::CurrentStatus,
    SummarySection::DoneSoFar,
    SummarySection::RecentDevelopments,
    SummarySection::MissingConflicting,
];
pub const UNVERIFIED_NOTE: &str =
    "Client and third-party statements are attributed, not verified. Check each point against its source.";

pub fn summary_history_href(case_id: &str) -> String {
    format!("/cases/{case_id}/ai/summary-history")
}

fn section_box(section: SummarySection) -> &'static str {
    match section {
        SummarySection::StillNeeded => "rounded-2xl border border-slate-800 bg-white px-[18px] py-4",
        SummarySection::ProfessionalEye => "rounded-2xl border border-[#fecaca] bg-danger-50 px-[18px] py-4",
        SummarySection::MissingConflicting => "rounded-2xl border border-caution-300 bg-caution-50 px-[18px] py-4",
        _ => "",
    }
}

type ShownStatement = (AiStatement, Option<String>);

fn reviewed_statements(summary: &SummaryView, section: SummarySection) -> Vec<ShownStatement> {
    let mut shown: Vec<ShownStatement> = summary
        .content
        .as_ref()
        .map(|c| c.section(section).iter().cloned().map(|s| (s, None)).collect())
        .unwrap_or_default();
    for edit in summary.edits.iter().filter(|e| e.section == section) {
        let lines = |text: &str| -> Vec<String> {
            text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
        };
        let removed = lines(&edit.removed);
        let mut added = lines(&edit.added).into_iter();
        let editor = Some(edit.edited_by_name.clone());
        let mut next = Vec::new();
        for (statement, by) in shown {
            if by.is_none() && removed.iter().any(|r| r == statement.text.trim()) {
                if let Some(text) = added.next() {
                    next.push((AiStatement { text, ..statement }, editor.clone()));
                }
            } else {
                next.push((statement, by));
            }
        }
        next.extend(added.map(|text| {
            (AiStatement { date: String::new(), text, sources: Vec::new() }, editor.clone())
        }));
        shown = next;
    }
    shown
}

fn edited_marker(history: &str, by: Option<&str>) -> Option<AnyView> {
    let label = format!("Edited by {}", by?);
    let href = history.to_string();
    Some(
        view! {
            " "
            <A
                href=href
                attr:class="inline-flex items-center gap-1 whitespace-nowrap rounded-full border border-info-200 bg-white px-2 align-baseline text-[12.5px] font-semibold leading-[20px] text-info-700 no-underline hover:bg-info-25"
            >
                {icon(Icon::Pencil, "h-3 w-3 flex-none")}
                {label}
                <span class="sr-only">". See the original wording in summary history."</span>
            </A>
        }
        .into_any(),
    )
}

fn section_body(
    case_id: &str,
    section: SummarySection,
    statements: &[ShownStatement],
    sources: &[crate::server_fns::ai_case::SourceRecordView],
) -> AnyView {
    if statements.is_empty() {
        return view! { <p class="text-slate-500">"Nothing recorded."</p> }.into_any();
    }
    let history = summary_history_href(case_id);
    if section == SummarySection::RecentDevelopments {
        return view! {
            <ul class="flex flex-col gap-1">
                {statements
                    .iter()
                    .map(|(s, by)| view! {
                        <li>
                            {(!s.date.is_empty()).then(|| view! { <strong>{month_day(&s.date)}</strong>" \u{b7} " })}
                            {s.text.clone()}
                            {source_chips(case_id, &s.sources, sources)}
                            {edited_marker(&history, by.as_deref())}
                        </li>
                    })
                    .collect_view()}
            </ul>
        }
        .into_any();
    }
    view! {
        <p>
            {statements
                .iter()
                .enumerate()
                .map(|(i, (s, by))| view! {
                    {(i > 0).then_some(" ")}
                    {s.text.clone()}
                    {source_chips(case_id, &s.sources, sources)}
                    {edited_marker(&history, by.as_deref())}
                })
                .collect_view()}
        </p>
    }
    .into_any()
}

fn section_view(case_id: &str, section: SummarySection, summary: &SummaryView) -> AnyView {
    let statements = reviewed_statements(summary, section);
    view! {
        <div class=section_box(section)>
            <h3 class="mb-1 font-sans text-[15px] font-bold text-slate-200">{section.label()}</h3>
            <div class="text-[15px] leading-relaxed">{section_body(case_id, section, &statements, &summary.sources)}</div>
        </div>
    }
    .into_any()
}

pub fn summary_text(summary: &SummaryView) -> String {
    let mut out = format!(
        "AI Case Summary (version {}, generated {})\n{}\n",
        summary.version_no.unwrap_or_default(),
        when_long(&summary.finished_at),
        summary_badge(summary)
    );
    for section in UP_FRONT.iter().chain(EXPANDED.iter()) {
        out.push_str(&format!("\n{}\n", section.label()));
        let statements = reviewed_statements(summary, *section);
        if statements.is_empty() {
            out.push_str("- Nothing recorded.\n");
        }
        for (s, by) in &statements {
            let date = if s.date.is_empty() {
                String::new()
            } else {
                format!("{} \u{b7} ", month_day(&s.date))
            };
            let refs: Vec<String> = s
                .sources
                .iter()
                .filter_map(|r| source_label(&summary.sources, r))
                .collect();
            let cited = if refs.is_empty() {
                String::new()
            } else {
                format!(" ({})", refs.join("; "))
            };
            let edited = by.as_ref().map(|name| format!(" [Edited by {name}]")).unwrap_or_default();
            out.push_str(&format!("- {date}{}{cited}{edited}\n", s.text));
        }
    }
    out.push_str(&format!("\n{UNVERIFIED_NOTE}\n"));
    out
}

fn clock_of(stamp: &str) -> String {
    when(stamp).split_once(", ").map(|(_, t)| t.to_string()).unwrap_or_default()
}

fn review_fact(summary: &SummaryView) -> String {
    match summary.review_status {
        SummaryReviewStatus::NotReviewed => "Not reviewed".to_string(),
        SummaryReviewStatus::Reviewed => format!("Reviewed {}", month_day(&summary.reviewed_at)),
        SummaryReviewStatus::ReviewedWithEdits => {
            format!("Reviewed with edits {}", month_day(&summary.reviewed_at))
        }
    }
}

#[component]
pub fn AiSummaryCard(ai: AiOverview) -> impl IntoView {
    let expanded = RwSignal::new(false);
    let reviewing = RwSignal::new(false);
    let copied = RwSignal::new(String::new());
    move || match ai.data.get() {
        Some(ov) => summary_card(ai, ov, expanded, reviewing, copied),
        None => loading_card("AI Case Summary", ai),
    }
}

fn summary_card(
    ai: AiOverview,
    ov: CaseAiOverview,
    expanded: RwSignal<bool>,
    reviewing: RwSignal<bool>,
    copied: RwSignal<String>,
) -> AnyView {
    let case_id = ai.case_id.get_value();
    let latest = ov.summary.clone();
    let shown = ov.summary_shown.clone();
    let generating = latest.as_ref().is_some_and(|s| s.status == AiRunStatus::Generating);
    let failed = latest.as_ref().is_some_and(|s| s.status == AiRunStatus::Failed);
    let can_start = ov.can_edit && ov.ai_configured;
    let out_of_date = ov.newer_info.count > 0 && !generating;
    let restricted = shown.as_ref().is_some_and(|s| s.restricted);

    let badge = match (&shown, generating) {
        (_, true) => "Generating".to_string(),
        (Some(s), false) => summary_badge(s),
        (None, false) => "Not generated yet".to_string(),
    };
    let state = if generating {
        ("Generating".to_string(), Tone::Blue, Some(Icon::Spinner))
    } else if failed {
        let label = if shown.is_some() { "Refresh failed" } else { "Generation failed" };
        (label.to_string(), Tone::Red, Some(Icon::Alert))
    } else if let Some(s) = &shown {
        if s.restricted {
            ("Restricted".to_string(), Tone::Sand, Some(Icon::Lock))
        } else if out_of_date {
            ("Out of date".to_string(), Tone::Yellow, Some(Icon::Warning))
        } else {
            match s.review_status {
                SummaryReviewStatus::NotReviewed => ("Not reviewed".to_string(), Tone::Yellow, Some(Icon::Clock)),
                SummaryReviewStatus::Reviewed => ("Reviewed".to_string(), Tone::Green, Some(Icon::Check)),
                SummaryReviewStatus::ReviewedWithEdits => {
                    ("Reviewed with edits".to_string(), Tone::Green, Some(Icon::Check))
                }
            }
        }
    } else {
        ("Not generated".to_string(), Tone::Sand, None)
    };
    let records = super::plural(ov.records_available, "record", "records");
    let facts = match (&shown, &latest) {
        (_, Some(run)) if generating => vec![
            ("Started", when(&run.started_at)),
            ("Covering", records.clone()),
            ("Review", "Not yet".to_string()),
            ("Newer info", "Included".to_string()),
        ],
        (Some(s), _) => vec![
            (if failed { "Shown version" } else { "Generated" }, when(&s.finished_at)),
            (
                "Covered",
                format!(
                    "{} to {}",
                    super::plural(s.source_count, "record", "records"),
                    month_day(&s.records_through)
                ),
            ),
            ("Review", review_fact(s)),
            ("Newer info", newer_fact(&ov.newer_info)),
        ],
        (None, _) => vec![
            ("Generated", "Never".to_string()),
            ("Covered", format!("{records} available")),
            ("Review", "Not applicable".to_string()),
            ("Newer info", "Not applicable".to_string()),
        ],
    };

    let actions = shown.clone().map(|s| {
        let navigate = use_navigate();
        let history = summary_history_href(&case_id);
        let text = summary_text(&s);
        let mut items = vec![
            MenuItem {
                label: "View summary history".to_string(),
                disabled: false,
                run: Callback::new(move |_| navigate(&history, Default::default())),
            },
            MenuItem {
                label: super::refresh_label(&ov),
                disabled: !can_start || generating || super::nothing_new(&ov),
                run: Callback::new(move |_| ai.start(true)),
            },
        ];
        if !s.restricted {
            items.push(MenuItem {
                label: "Copy".to_string(),
                disabled: false,
                run: Callback::new(move |_| copy_with_status(text.clone(), copied)),
            });
        }
        view! {
            <A href=super::sources_href(&case_id) attr:class=BTN_SOFT>
                {icon(Icon::Link, "h-4 w-4 flex-none")}
                "View sources"
            </A>
            <MoreMenu id="ai-summary" label="More summary actions" items=items />
        }
        .into_any()
    });

    let header = card_header(CardHeader {
        heading_id: "ai-summary-heading",
        title: "AI Case Summary",
        badge,
        state,
        facts,
        facts_label: "About this summary",
        actions,
    });

    let start_error = move || {
        let error = ai.start_error.get();
        (!error.is_empty()).then(|| view! { <p role="alert" class=ALERT_TEXT>{error}</p> })
    };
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

    let status_notice = if generating {
        Some(
            view! {
                <div role="status" class="flex flex-col gap-2.5">
                    <p>
                        {format!(
                            "Reading {records}. This usually takes under a minute, and you can leave this page."
                        )}
                    </p>
                    <div aria-hidden="true" class="flex flex-col gap-2">
                        <div class="h-2.5 w-[92%] animate-pulse rounded-[5px] bg-[#e8eef5]"></div>
                        <div class="h-2.5 w-[78%] animate-pulse rounded-[5px] bg-[#e8eef5]"></div>
                        <div class="h-2.5 w-[64%] animate-pulse rounded-[5px] bg-[#e8eef5]"></div>
                    </div>
                </div>
            }
            .into_any(),
        )
    } else if failed {
        let run_at = latest.as_ref().map(|r| r.started_at.clone()).unwrap_or_default();
        let (date, time) = (month_day(&run_at), clock_of(&run_at));
        let message = match &shown {
            Some(s) if s.finished_at.get(..10) == run_at.get(..10) => format!(
                "The refresh on {date} at {time} didn't finish. Nothing was lost. Below is the earlier version from {}.",
                clock_of(&s.finished_at)
            ),
            Some(s) => format!(
                "The refresh on {date} at {time} didn't finish. Nothing was lost. Below is the {} version.",
                month_day(&s.finished_at)
            ),
            None => format!("The summary started on {date} at {time} didn't finish. Nothing was lost."),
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
        let since = shown.as_ref().map(|s| month_day(&s.finished_at)).unwrap_or_default();
        let count = super::plural(ov.newer_info.count, "update", "updates");
        let message = format!(
            "This summary doesn't include {count} made since {since}: {}.",
            newer_breakdown(&ov.newer_info)
        );
        Some(
            view! {
                <div class=format!("{NOTICE} {NOTICE_YELLOW}")>
                    {icon(Icon::Warning, "mt-0.5 h-[18px] w-[18px] flex-none")}
                    <div>
                        <p>{message}</p>
                        {can_start.then(|| view! { <p class="mt-2.5">{start_button("Refresh summary", true)}</p> })}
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
            view! { <p>{start_button("Generate summary", false)}</p> }.into_any()
        } else {
            view! { <p class="text-slate-500">"Someone who can edit this case can generate it."</p> }.into_any()
        };
        view! {
            <p>
                "No summary yet. It will be built only from this case's records, labeled as AI-generated, and must be reviewed before anyone relies on it."
            </p>
            {action}
        }
    });

    let content = shown.clone().map(|s| {
        let possibly_outdated = (failed || generating).then(|| {
            let label = if failed { "Possibly outdated" } else { "Previous version" };
            view! {
                <p class="flex flex-wrap items-center gap-2">
                    {pill(label, Tone::Sand, None)}
                    <span class="text-[13.5px] text-slate-500">{format!("{} version", month_day(&s.finished_at))}</span>
                </p>
            }
        });
        if s.restricted {
            return view! { {possibly_outdated} {restricted_notice(&s.restricted_message)} }.into_any();
        }
        let up_front = UP_FRONT
            .iter()
            .map(|section| section_view(&case_id, *section, &s))
            .collect_view();
        let rest = EXPANDED
            .iter()
            .map(|section| section_view(&case_id, *section, &s))
            .collect_view();
        view! {
            {possibly_outdated}
            <div class="grid gap-x-6 gap-y-4 [grid-template-columns:repeat(auto-fit,minmax(min(280px,100%),1fr))]">{up_front}</div>
            <div>
                <button
                    type="button"
                    class=BTN_SOFT
                    aria-expanded=move || expanded.get().to_string()
                    aria-controls="ai-summary-sections"
                    on:click=move |_| expanded.update(|open| *open = !*open)
                >
                    {move || if expanded.get() { "Show fewer sections" } else { "Expand to see all 8 sections" }}
                    <span class=move || if expanded.get() { "rotate-180" } else { "" }>
                        {icon(Icon::ChevronDown, "h-4 w-4 flex-none")}
                    </span>
                </button>
                <div
                    id="ai-summary-sections"
                    class=move || {
                        if expanded.get() {
                            "mt-[18px] grid gap-x-8 gap-y-5 [grid-template-columns:repeat(auto-fit,minmax(min(280px,100%),1fr))]"
                        } else {
                            "hidden"
                        }
                    }
                >
                    {rest}
                </div>
            </div>
        }
        .into_any()
    });

    let footer = shown.clone().map(|s| {
        let can_review = ov.can_edit && !restricted && s.review_status == SummaryReviewStatus::NotReviewed;
        let reviewed_line = (!restricted && s.review_status != SummaryReviewStatus::NotReviewed).then(|| {
            let line_count = |text: &str| text.lines().filter(|l| !l.trim().is_empty()).count();
            let edits: usize = s
                .edits
                .iter()
                .map(|e| line_count(&e.removed).max(line_count(&e.added)))
                .sum();
            let detail = if edits == 0 {
                "No edits were made during review.".to_string()
            } else {
                format!(
                    "The reviewer changed {} before marking the whole summary reviewed. Their wording is shown and marked.",
                    super::plural(edits as i64, "statement", "statements")
                )
            };
            let history = summary_history_href(&case_id);
            view! {
                <p class="text-[13.5px] text-slate-400">
                    {detail}
                    {(edits > 0).then(|| view! { " " <A href=history attr:class=LINK>"See the original wording in summary history"</A> })}
                </p>
            }
        });
        let summary_sv = StoredValue::new(s.clone());
        view! {
            <div class=AI_FOOT>
                <div class="flex min-w-0 flex-[1_1_320px] flex-col gap-1">
                    <p class="text-[13.5px] text-slate-500">{UNVERIFIED_NOTE}</p>
                    {reviewed_line}
                    <p class="text-[13.5px] font-semibold text-ok-700" role="status" aria-live="polite">{move || copied.get()}</p>
                </div>
                {can_review.then(|| view! {
                    <button
                        type="button"
                        class=BTN_BLUE
                        aria-expanded=move || reviewing.get().to_string()
                        aria-controls="ai-summary-review"
                        on:click=move |_| reviewing.update(|open| *open = !*open)
                    >
                        {icon(Icon::Check, "h-4 w-4 flex-none")}
                        "Mark summary as reviewed"
                    </button>
                })}
            </div>
            {can_review.then(|| view! {
                <Show when=move || reviewing.get()>
                    <ReviewForm ai=ai summary=summary_sv.get_value() open=reviewing />
                </Show>
            })}
        }
    });

    view! {
        <section id="ai-summary" class=AI_CARD aria-labelledby="ai-summary-heading" aria-busy=generating.to_string()>
            {header}
            <div class=AI_BODY>
                {start_error}
                {status_notice}
                {empty_body}
                {content}
            </div>
            {footer}
        </section>
    }
    .into_any()
}

fn statement_lines(statements: &[AiStatement]) -> String {
    statements
        .iter()
        .map(|s| s.text.trim().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

fn line_diff(before: &str, after: &str) -> (String, String) {
    let lines = |text: &str| -> Vec<String> {
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect()
    };
    let (old, new) = (lines(before), lines(after));
    let removed: Vec<String> = old.iter().filter(|l| !new.contains(l)).cloned().collect();
    let added: Vec<String> = new.iter().filter(|l| !old.contains(l)).cloned().collect();
    (removed.join("\n"), added.join("\n"))
}

#[component]
fn ReviewForm(ai: AiOverview, summary: SummaryView, open: RwSignal<bool>) -> impl IntoView {
    let with_edits = RwSignal::new(false);
    let reason = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let reason_error = RwSignal::new(String::new());
    let content = summary.content.clone().unwrap_or_default();
    let originals: Vec<(SummarySection, String)> = SummarySection::ALL
        .iter()
        .map(|s| (*s, statement_lines(content.section(*s))))
        .collect();
    let drafts: Vec<RwSignal<String>> = originals
        .iter()
        .map(|(_, text)| RwSignal::new(text.clone()))
        .collect();
    let originals_sv = StoredValue::new(originals.clone());
    let drafts_sv = StoredValue::new(drafts.clone());
    let summary_id = StoredValue::new(summary.id.clone());

    let collect_edits = move || -> Vec<SummaryEditInput> {
        originals_sv.with_value(|originals| {
            drafts_sv.with_value(|drafts| {
                originals
                    .iter()
                    .zip(drafts.iter())
                    .filter_map(|((section, before), draft)| {
                        let (removed, added) = line_diff(before, &draft.get_untracked());
                        (!removed.is_empty() || !added.is_empty()).then_some(SummaryEditInput {
                            section: *section,
                            removed,
                            added,
                        })
                    })
                    .collect()
            })
        })
    };

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        error.set(String::new());
        reason_error.set(String::new());
        let edits_mode = with_edits.get_untracked();
        let edits = if edits_mode { collect_edits() } else { Vec::new() };
        let why = reason.get_untracked().trim().to_string();
        if edits_mode && edits.is_empty() {
            error.set("Change at least one statement, or choose \u{201c}Reviewed\u{201d}.".to_string());
            return;
        }
        if edits_mode && why.is_empty() {
            reason_error.set("Give a reason for the edits.".to_string());
            return;
        }
        let status = if edits_mode {
            SummaryReviewStatus::ReviewedWithEdits
        } else {
            SummaryReviewStatus::Reviewed
        };
        busy.set(true);
        let request = review_summary(summary_id.get_value(), status, why, edits);
        spawn_local(async move {
            let result = request.await;
            let _ = busy.try_set(false);
            match result {
                Ok(()) => {
                    let _ = open.try_set(false);
                    ai.reload();
                }
                Err(e) => {
                    let _ = error.try_set(err_text(e));
                }
            }
        });
    };

    let choice = move |label: &'static str, value: bool| {
        view! {
            <label class=move || {
                format!(
                    "inline-flex min-h-10 cursor-pointer items-center gap-2 rounded-full border px-4 text-[14px] font-semibold has-[:focus-visible]:outline has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-info-600 {}",
                    if with_edits.get() == value { "border-info-600 bg-info-50 text-info-700" } else { "border-slate-700 bg-white text-ink-600" },
                )
            }>
                <input
                    type="radio"
                    name="ai-review-result"
                    class="h-4 w-4 accent-[#1a66a8]"
                    prop:checked=move || with_edits.get() == value
                    on:change=move |_| with_edits.set(value)
                />
                {label}
            </label>
        }
    };

    let section_editors = originals
        .into_iter()
        .zip(drafts)
        .map(|((section, before), draft)| {
            let id = format!("ai-review-{}", section.slug());
            let rows = before.lines().count().max(2) + 1;
            let changed = move || draft.with(|d| {
                let (r, a) = line_diff(&before, d);
                !r.is_empty() || !a.is_empty()
            });
            view! {
                <details class="rounded-xl border border-slate-800 bg-white px-3.5 py-2">
                    <summary class="flex min-h-9 items-center justify-between gap-2 font-semibold">
                        {section.label()}
                        {move || changed().then(|| pill("Edited", Tone::Blue, Some(Icon::Pencil)))}
                    </summary>
                    <div class=format!("{FIELD} mt-2 pb-1.5")>
                        <label for=id.clone() class=LBL>{format!("Statements in {}", section.label())}</label>
                        <textarea id=id rows=rows.to_string() class=INPUT bind:value=draft></textarea>
                    </div>
                </details>
            }
        })
        .collect_view();

    view! {
        <form
            id="ai-summary-review"
            on:submit=submit
            aria-label="Review the AI case summary"
            class="flex flex-col gap-4 border-t border-info-50 bg-sand-50 px-[18px] py-5 sm:px-[26px]"
        >
            <fieldset>
                <legend class=LBL>"Review result"</legend>
                <div class="mt-2 flex flex-wrap gap-2">
                    {choice("Reviewed", false)}
                    {choice("Reviewed with edits", true)}
                </div>
                <p class=format!("{HINT} mt-2")>
                    "The summary has one review status. It applies to the whole summary, not to single statements."
                </p>
            </fieldset>
            <div class=move || if with_edits.get() { "flex flex-col gap-2" } else { "hidden" }>
                <p class=LBL>"Edit sections"</p>
                <p class=HINT>
                    "One statement per line. Removed and added lines are recorded with your name in the summary history."
                </p>
                {section_editors}
            </div>
            <div class=FIELD>
                <label for="ai-review-reason" class=LBL>
                    {move || if with_edits.get() { "Reason (required when you edit)" } else { "Reason (optional)" }}
                </label>
                <textarea
                    id="ai-review-reason"
                    rows="2"
                    class=INPUT
                    bind:value=reason
                    aria-invalid=move || (!reason_error.get().is_empty()).to_string()
                    aria-describedby="ai-review-reason-error"
                ></textarea>
                <p id="ai-review-reason-error" class=ERRMSG aria-live="polite">{move || reason_error.get()}</p>
            </div>
            <Show when=move || !error.get().is_empty()>
                <p role="alert" class=ERRMSG>{move || error.get()}</p>
            </Show>
            <div class="flex flex-wrap gap-2">
                <button type="submit" class=BTN_BLUE prop:disabled=move || busy.get()>
                    {move || if busy.get() { "Saving\u{2026}" } else { "Save review" }}
                </button>
                <button type="button" class=BTN on:click=move |_| open.set(false)>"Cancel"</button>
            </div>
        </form>
    }
}

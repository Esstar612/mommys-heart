use std::collections::HashSet;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use super::inputs::{self, escape, truncate, CaseInputs};
use super::prompts::{
    PLAN_PROMPT_VERSION, PLAN_SYSTEM_PROMPT, SUMMARY_PROMPT_VERSION, SUMMARY_SYSTEM_PROMPT,
};
use crate::helpers::dates::parse_iso;
use crate::server::config::{AiBudget, AzureConfig};
use crate::server::db::ai_case::{self, Completion, NewAiAction, NewGeneration, PriorDecided};
use crate::server::db::ai_usage::{self, UsageRecord};
use crate::server::notifications::{notify_case, Audience};
use crate::server::rag::azure::{chat_json_reply, ChatError, ChatReply, ChatTurn, ChatUsage};
use crate::server_fns::ai_case::{
    ActionArea, ActionDecision, ActionPriority, AiPart, AiStatement, AiTrigger, EligibilityCriterion,
    EligibilityStatus, FactKind, PlanView, SummaryContent, SummarySection, TeamAssignment, WhyFact,
    AI_BUDGET_USED_UP, AI_NOT_CONFIGURED, ELIGIBILITY_ESTABLISHED, POTENTIALLY_ELIGIBLE,
};
use crate::server_fns::settings::NotificationKind;

const MAX_OUTPUT_TOKENS: u32 = 12_000;
const CALL_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const STALE_AFTER_MINUTES: i32 = 15;
const SWEEP_INTERVAL: Duration = Duration::from_secs(5 * 60);
const NOTIFY_ACTOR: &str = "The AI assistant";
const PLAN_CHANGED_DETAIL: &str =
    "refreshed the proposed action plan, which has changes to review,";
const MAX_STATEMENTS: usize = 12;
const MAX_ACTIONS: usize = 4;
const MAX_LIST_ITEMS: usize = 10;
const MAX_STATEMENT_CHARS: usize = 600;
const MAX_TITLE_CHARS: usize = 200;
const MAX_FIELD_CHARS: usize = 1_500;
const MAX_SHORT_CHARS: usize = 300;
const MAX_PRIOR_DECISIONS: usize = 30;
const MAX_SUMMARY_PROMPT_CHARS: usize = 15_000;
const REFUSED: &str =
    "The AI service declined to process these records. Try again later or contact an admin.";
const TOO_LONG: &str =
    "This case has too many records for one summary. An admin needs to raise the limit.";

const READ_FAILED: &str = "The case records couldn't be read. Try again.";
const SAVE_FAILED: &str = "The AI output couldn't be saved. Try again.";
const BUDGET_CHECK_FAILED: &str = "The AI budget couldn't be checked. Try again.";
const TOKENS_PER_TURN: i64 = 16;
const TOKENS_PER_REQUEST: i64 = 64;

pub struct Starter<'a> {
    pub trigger: AiTrigger,
    pub actor_user_id: &'a str,
    pub actor: &'a str,
}

pub async fn start_generation(case_id: &str, part: AiPart, starter: Starter<'_>) -> Result<(), String> {
    let cfg = AzureConfig::from_env();
    if !cfg.is_configured() {
        return Err(AI_NOT_CONFIGURED.into());
    }
    let generation = NewGeneration {
        case_id,
        trigger: starter.trigger,
        prompt_version: match part {
            AiPart::Summary => SUMMARY_PROMPT_VERSION,
            AiPart::Plan => PLAN_PROMPT_VERSION,
        },
        actor_user_id: starter.actor_user_id,
        actor: starter.actor,
    };
    let started = match part {
        AiPart::Summary => ai_case::start_summary(generation).await.map(Job::Summary),
        AiPart::Plan => ai_case::start_plan(generation).await.map(|p| Job::Plan {
            plan_id: p.plan_id,
            summary: p.summary.reviewed_content(),
        }),
    };
    let job = started.map_err(|error| match error {
        sqlx::Error::Protocol(message) => message,
        other => {
            tracing::warn!("starting AI generation for {case_id} failed: {other}");
            "The AI run couldn't be started. Try again.".to_string()
        }
    })?;
    let case_id = case_id.to_string();
    let actor_id = starter.actor_user_id.to_string();
    tokio::spawn(async move { run(cfg, case_id, actor_id, job).await });
    Ok(())
}

enum Job {
    Summary(String),
    Plan { plan_id: String, summary: SummaryContent },
}

pub fn start_stale_generation_sweep() {
    tokio::spawn(async {
        let mut older_than_minutes = 0;
        loop {
            match ai_case::fail_stale_generations(older_than_minutes).await {
                Ok(0) => {}
                Ok(n) => tracing::info!("marked {n} stalled AI generations as failed"),
                Err(e) => tracing::warn!("AI generation sweep failed: {e}"),
            }
            older_than_minutes = STALE_AFTER_MINUTES;
            tokio::time::sleep(SWEEP_INTERVAL).await;
        }
    });
}

async fn run(cfg: AzureConfig, case_id: String, actor_id: String, job: Job) {
    let case_id = case_id.as_str();
    let inputs = match inputs::gather(case_id).await {
        Ok(inputs) => inputs,
        Err(e) => {
            tracing::warn!("gathering AI inputs for {case_id} failed: {e}");
            match &job {
                Job::Summary(id) => fail_summary(id, READ_FAILED).await,
                Job::Plan { plan_id, .. } => fail_plan(plan_id, READ_FAILED).await,
            }
            return;
        }
    };
    match job {
        Job::Summary(summary_id) => run_summary(&cfg, case_id, &summary_id, &inputs).await,
        Job::Plan { plan_id, summary } => {
            run_plan(&cfg, case_id, &actor_id, &plan_id, &summary, &inputs).await
        }
    }
}

async fn run_summary(cfg: &AzureConfig, case_id: &str, summary_id: &str, inputs: &CaseInputs) {
    let (content, model) = match summarize(cfg, case_id, inputs).await {
        Ok(done) => done,
        Err(message) => {
            fail_summary(summary_id, &message).await;
            return;
        }
    };
    let saved = ai_case::complete_summary(
        summary_id,
        &content,
        Completion {
            model: &model,
            uses_legal_memos: inputs.uses_legal_memos(),
            records_through: inputs.records_through,
            sources: &inputs.sources(),
        },
    )
    .await;
    if let Err(e) = saved {
        tracing::warn!("saving AI summary {summary_id} failed: {e}");
        fail_summary(summary_id, SAVE_FAILED).await;
    }
}

async fn run_plan(
    cfg: &AzureConfig,
    case_id: &str,
    actor_id: &str,
    plan_id: &str,
    summary: &SummaryContent,
    inputs: &CaseInputs,
) {
    let prior = match ai_case::prior_decided_actions(case_id).await {
        Ok(prior) => prior,
        Err(e) => {
            tracing::warn!("loading prior AI decisions for {case_id} failed: {e}");
            fail_plan(plan_id, READ_FAILED).await;
            return;
        }
    };
    let (actions, model) = match propose(cfg, case_id, inputs, summary, &prior).await {
        Ok(done) => done,
        Err(message) => {
            fail_plan(plan_id, &message).await;
            return;
        }
    };
    let previous = ai_case::latest_ready_plan(case_id).await.ok().flatten();
    let prior_uses_memos = prior
        .iter()
        .take(MAX_PRIOR_DECISIONS)
        .any(|p| p.uses_legal_memos);
    let saved = ai_case::complete_plan(
        plan_id,
        &actions,
        Completion {
            model: &model,
            uses_legal_memos: inputs.uses_legal_memos() || prior_uses_memos,
            records_through: inputs.records_through,
            sources: &inputs.sources(),
        },
    )
    .await;
    match saved {
        Err(e) => {
            tracing::warn!("saving AI plan {plan_id} failed: {e}");
            fail_plan(plan_id, SAVE_FAILED).await;
        }
        Ok(_) if previous.as_ref().is_some_and(|p| plan_changed(p, &actions)) => notify_case(
            case_id.to_string(),
            actor_id.to_string(),
            NOTIFY_ACTOR.to_string(),
            NotificationKind::CaseData,
            PLAN_CHANGED_DETAIL.to_string(),
            Audience::StaffOnly,
        ),
        Ok(_) => {}
    }
}

fn plan_changed(previous: &PlanView, actions: &[NewAiAction]) -> bool {
    let before: HashSet<String> = previous.actions.iter().map(|a| match_key(&a.title)).collect();
    let now: HashSet<String> = actions.iter().map(|a| a.match_key.clone()).collect();
    before != now
}

async fn fail_summary(summary_id: &str, message: &str) {
    if let Err(e) = ai_case::fail_summary(summary_id, message).await {
        tracing::warn!("marking AI summary {summary_id} failed: {e}");
    }
}

async fn fail_plan(plan_id: &str, message: &str) {
    if let Err(e) = ai_case::fail_plan(plan_id, message).await {
        tracing::warn!("marking AI plan {plan_id} failed: {e}");
    }
}

async fn call(
    cfg: &AzureConfig,
    case_id: &str,
    part: AiPart,
    system: &str,
    user: String,
) -> Result<ChatReply, String> {
    let turns = [ChatTurn::system(system), ChatTurn::user(user)];
    let deployment = &cfg.case_ai_deployment;
    let budget = AiBudget::from_env();
    let max_input = max_input_tokens(&turns);
    let max_output = i64::from(MAX_OUTPUT_TOKENS);
    let reservation = ai_usage::reserve(
        UsageRecord {
            case_id,
            part,
            model: deployment,
            input_tokens: max_input,
            output_tokens: max_output,
            cost_usd: budget.cost_usd(max_input, max_output),
        },
        budget.monthly_usd,
    )
    .await;
    let reservation = match reservation {
        Ok(Some(id)) => id,
        Ok(None) => return Err(AI_BUDGET_USED_UP.into()),
        Err(e) => {
            tracing::warn!("reserving AI budget for {case_id} failed: {e}");
            return Err(BUDGET_CHECK_FAILED.into());
        }
    };
    let reply = tokio::time::timeout(
        CALL_TIMEOUT,
        chat_json_reply(cfg, deployment, &turns, MAX_OUTPUT_TOKENS),
    )
    .await;
    let reconciled = match &reply {
        Ok((_, ChatUsage::NotSent)) => ai_usage::release(reservation).await,
        Ok((result, ChatUsage::Reported(usage))) if usage.input + usage.output > 0 => {
            let model = result
                .as_ref()
                .map(|r| r.model.trim())
                .ok()
                .filter(|m| !m.is_empty())
                .unwrap_or(deployment.as_str());
            let cost_usd = budget.cost_usd(usage.input, usage.output);
            ai_usage::settle(reservation, model, usage.input, usage.output, cost_usd).await
        }
        _ => ai_usage::keep_reservation(reservation).await,
    };
    if let Err(e) = reconciled {
        tracing::warn!("reconciling AI usage for {case_id} failed: {e}");
    }
    let reply = reply.map(|(result, _)| result);
    match reply {
        Err(_) => Err("The AI service took too long to respond. Try again.".into()),
        Ok(Ok(reply)) => Ok(reply),
        Ok(Err(ChatError::Refused(detail))) => {
            tracing::warn!("AI case call refused: {detail}");
            Err(REFUSED.into())
        }
        Ok(Err(ChatError::TooLong(detail))) => {
            tracing::warn!("AI case input exceeded the model's context: {detail}");
            Err(TOO_LONG.into())
        }
        Ok(Err(ChatError::Truncated)) => {
            Err("The AI response was cut off before it finished. Try again.".into())
        }
        Ok(Err(ChatError::Empty)) => {
            Err("The AI service returned an empty response. Try again.".into())
        }
        Ok(Err(ChatError::Failed(detail) | ChatError::NotSent(detail))) => {
            tracing::warn!("AI case call failed: {detail}");
            Err("The AI service couldn't be reached. Try again later.".into())
        }
    }
}

fn max_input_tokens(turns: &[ChatTurn]) -> i64 {
    let bytes: usize = turns.iter().map(|t| t.role.len() + t.content.len()).sum();
    bytes as i64 + TOKENS_PER_TURN * turns.len() as i64 + TOKENS_PER_REQUEST
}

fn model_name(cfg: &AzureConfig, reply: &ChatReply) -> String {
    if reply.model.trim().is_empty() {
        cfg.case_ai_deployment.clone()
    } else {
        reply.model.trim().to_string()
    }
}

fn unreadable(error: serde_json::Error) -> String {
    tracing::warn!(
        "AI case reply was not usable JSON: {:?} at line {} column {}",
        error.classify(),
        error.line(),
        error.column()
    );
    "The AI response couldn't be read. Try again.".into()
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct StatementReply {
    date: Option<String>,
    text: Option<String>,
    sources: Option<Vec<Value>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SummaryReply {
    needs_goals: Option<Vec<StatementReply>>,
    background: Option<Vec<StatementReply>>,
    current_status: Option<Vec<StatementReply>>,
    done_so_far: Option<Vec<StatementReply>>,
    recent_developments: Option<Vec<StatementReply>>,
    missing_conflicting: Option<Vec<StatementReply>>,
    still_needed: Option<Vec<StatementReply>>,
    professional_eye: Option<Vec<StatementReply>>,
}

async fn summarize(
    cfg: &AzureConfig,
    case_id: &str,
    inputs: &CaseInputs,
) -> Result<(SummaryContent, String), String> {
    let reply = call(cfg, case_id, AiPart::Summary, SUMMARY_SYSTEM_PROMPT, inputs.render()).await?;
    let parsed: SummaryReply = serde_json::from_str(&reply.content).map_err(unreadable)?;
    let section = |items: Option<Vec<StatementReply>>, dated: bool| {
        items
            .unwrap_or_default()
            .into_iter()
            .filter_map(|item| clean_statement(item, dated, inputs))
            .take(MAX_STATEMENTS)
            .collect::<Vec<_>>()
    };
    let mut recent = section(parsed.recent_developments, true);
    recent.sort_by(|a, b| (a.date.is_empty(), &a.date).cmp(&(b.date.is_empty(), &b.date)));
    let content = SummaryContent {
        needs_goals: section(parsed.needs_goals, false),
        background: section(parsed.background, false),
        current_status: section(parsed.current_status, false),
        done_so_far: section(parsed.done_so_far, false),
        recent_developments: recent,
        missing_conflicting: section(parsed.missing_conflicting, false),
        still_needed: section(parsed.still_needed, false),
        professional_eye: section(parsed.professional_eye, false),
    };
    let empty = [
        &content.needs_goals,
        &content.background,
        &content.current_status,
        &content.done_so_far,
        &content.recent_developments,
        &content.missing_conflicting,
        &content.still_needed,
        &content.professional_eye,
    ]
    .iter()
    .all(|s| s.is_empty());
    if empty {
        return Err("The AI returned a summary with no supported statements. Try again.".into());
    }
    Ok((content, model_name(cfg, &reply)))
}

fn clean_statement(item: StatementReply, dated: bool, inputs: &CaseInputs) -> Option<AiStatement> {
    let text = clean(item.text, MAX_STATEMENT_CHARS);
    let sources = clean_refs(item.sources, inputs);
    if text.is_empty() || sources.is_empty() {
        return None;
    }
    let date = item
        .date
        .map(|d| d.trim().to_string())
        .filter(|d| dated && parse_iso(d).is_some())
        .unwrap_or_default();
    Some(AiStatement {
        date,
        text,
        sources,
    })
}

fn clean(value: Option<String>, max: usize) -> String {
    let flat = value
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    truncate(&flat, max)
}

fn clean_ref(value: &str) -> String {
    value
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim()
        .to_string()
}

fn clean_refs(values: Option<Vec<Value>>, inputs: &CaseInputs) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_str)
        .map(clean_ref)
        .filter(|r| inputs.has_ref(r) && seen.insert(r.clone()))
        .collect()
}

fn clean_list(values: Option<Vec<Value>>, max_chars: usize) -> Vec<String> {
    values
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_str)
        .map(|s| truncate(s.trim(), max_chars))
        .filter(|s| !s.is_empty())
        .take(MAX_LIST_ITEMS)
        .collect()
}

pub fn match_key(title: &str) -> String {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct WhyReply {
    fact: Option<String>,
    kind: Option<String>,
    sources: Option<Vec<Value>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TeamReply {
    role: Option<String>,
    task: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ActionReply {
    title: Option<String>,
    client_need_quote: Option<String>,
    need_source: Option<String>,
    step: Option<String>,
    why: Option<Vec<WhyReply>>,
    priority: Option<String>,
    priority_reason: Option<String>,
    area: Option<String>,
    required_reviewer_role: Option<String>,
    suggested_follow_up: Option<String>,
    deadline_note: Option<String>,
    clarify: Option<Vec<Value>>,
    documents: Option<Vec<Value>>,
    team_assignments: Option<Vec<TeamReply>>,
    eligibility: Option<Vec<EligibilityReply>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct EligibilityReply {
    criterion: Option<String>,
    status: Option<String>,
    documents_needed: Option<Vec<Value>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PlanReply {
    actions: Option<Vec<ActionReply>>,
}

fn prior_text(prior: &[PriorDecided]) -> String {
    if prior.is_empty() {
        return "None. This case has no decided actions yet.".into();
    }
    prior
        .iter()
        .take(MAX_PRIOR_DECISIONS)
        .map(|p| {
            let state = match (p.past.decision, p.past.completed) {
                (ActionDecision::Approved, true) => "completed",
                (ActionDecision::Approved, false) => "approved, still in progress",
                (ActionDecision::Deferred, _) => "deferred",
                (ActionDecision::Rejected, _) => "rejected",
            };
            let reason = if p.past.reason.trim().is_empty() {
                String::new()
            } else {
                format!(" Reason: {}", truncate(p.past.reason.trim(), MAX_SHORT_CHARS))
            };
            format!(
                "- \"{}\" ({state}, plan version {}).{reason}",
                p.past.title, p.past.plan_version
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn summary_text(summary: &SummaryContent) -> String {
    let mut lines = Vec::new();
    for section in SummarySection::ALL {
        let statements = summary.section(*section);
        if statements.is_empty() {
            continue;
        }
        lines.push(format!("{}:", section.label()));
        for statement in statements {
            let date = if statement.date.is_empty() {
                String::new()
            } else {
                format!("{} \u{b7} ", statement.date)
            };
            lines.push(format!("- {date}{}", statement.text));
        }
    }
    truncate(&lines.join("\n"), MAX_SUMMARY_PROMPT_CHARS)
}

async fn propose(
    cfg: &AzureConfig,
    case_id: &str,
    inputs: &CaseInputs,
    summary: &SummaryContent,
    prior: &[PriorDecided],
) -> Result<(Vec<NewAiAction>, String), String> {
    let user = format!(
        "{}\n\n<<<AI SUMMARY>>>\n{}\n<<<END AI SUMMARY>>>\n\n<<<PRIOR DECISIONS>>>\n{}\n<<<END PRIOR DECISIONS>>>\n",
        inputs.render(),
        escape(&inputs.redact(&summary_text(summary))),
        escape(&inputs.redact(&prior_text(prior)))
    );
    let reply = call(cfg, case_id, AiPart::Plan, PLAN_SYSTEM_PROMPT, user).await?;
    let parsed: PlanReply = serde_json::from_str(&reply.content).map_err(unreadable)?;

    let closed: HashSet<&str> = prior
        .iter()
        .filter(|p| {
            p.past.decision == ActionDecision::Rejected
                || (p.past.decision == ActionDecision::Approved && p.past.completed)
        })
        .map(|p| p.match_key.as_str())
        .collect();
    let mut keys = HashSet::new();
    let actions: Vec<NewAiAction> = parsed
        .actions
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| clean_action(a, inputs))
        .filter(|a| !closed.contains(a.match_key.as_str()) && keys.insert(a.match_key.clone()))
        .take(MAX_ACTIONS)
        .collect();
    if actions.is_empty() {
        return Err("The AI didn't propose any usable actions. Try again.".into());
    }
    Ok((actions, model_name(cfg, &reply)))
}

fn clean_action(reply: ActionReply, inputs: &CaseInputs) -> Option<NewAiAction> {
    let title = clean(reply.title, MAX_TITLE_CHARS);
    let match_key = match_key(&title);
    if match_key.is_empty() {
        return None;
    }
    let need_source = reply.need_source.map(|s| clean_ref(&s)).filter(|s| inputs.has_ref(s))?;
    let client_need_quote = clean(reply.client_need_quote, MAX_STATEMENT_CHARS);
    if client_need_quote.is_empty() {
        return None;
    }
    let why: Vec<WhyFact> = reply
        .why
        .unwrap_or_default()
        .into_iter()
        .filter_map(|w| {
            let fact = clean(w.fact, MAX_STATEMENT_CHARS);
            let sources = clean_refs(w.sources, inputs);
            if fact.is_empty() || sources.is_empty() {
                return None;
            }
            let kind = w
                .kind
                .as_deref()
                .map(str::trim)
                .and_then(FactKind::from_slug)
                .unwrap_or(FactKind::ClientReport);
            Some(WhyFact {
                fact,
                kind,
                sources,
            })
        })
        .take(MAX_LIST_ITEMS)
        .collect();
    if why.is_empty() {
        return None;
    }
    let team_assignments = reply
        .team_assignments
        .unwrap_or_default()
        .into_iter()
        .filter_map(|t| {
            let role = clean(t.role, MAX_SHORT_CHARS);
            let task = clean(t.task, MAX_FIELD_CHARS);
            (!role.is_empty() && !task.is_empty()).then_some(TeamAssignment { role, task })
        })
        .take(MAX_LIST_ITEMS)
        .collect();
    let deadline_note = clean(reply.deadline_note, MAX_SHORT_CHARS);
    let eligibility: Vec<EligibilityCriterion> = reply
        .eligibility
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| {
            let criterion = clean(e.criterion, MAX_SHORT_CHARS);
            (!criterion.is_empty()).then(|| EligibilityCriterion {
                criterion,
                status: e
                    .status
                    .as_deref()
                    .map(|s| s.trim().to_lowercase())
                    .and_then(|s| EligibilityStatus::from_slug(&s))
                    .unwrap_or(EligibilityStatus::Unknown),
                documents_needed: clean_list(e.documents_needed, MAX_SHORT_CHARS),
            })
        })
        .take(MAX_LIST_ITEMS)
        .collect();
    let eligibility_note = eligibility_note(&eligibility);
    Some(NewAiAction {
        match_key,
        title,
        client_need_quote,
        need_source,
        step: clean(reply.step, MAX_FIELD_CHARS),
        why,
        priority: reply
            .priority
            .as_deref()
            .map(|p| p.trim().to_lowercase())
            .and_then(|p| ActionPriority::from_slug(&p))
            .unwrap_or(ActionPriority::Medium),
        priority_reason: clean(reply.priority_reason, MAX_STATEMENT_CHARS),
        area: reply
            .area
            .as_deref()
            .map(|a| a.trim().to_lowercase())
            .and_then(|a| ActionArea::from_slug(&a))
            .unwrap_or(ActionArea::Other),
        required_reviewer_role: clean(reply.required_reviewer_role, MAX_SHORT_CHARS),
        suggested_follow_up: clean(reply.suggested_follow_up, MAX_SHORT_CHARS),
        deadline_note: if deadline_note.is_empty() {
            "None recorded".into()
        } else {
            deadline_note
        },
        clarify: clean_list(reply.clarify, MAX_STATEMENT_CHARS),
        documents: clean_list(reply.documents, MAX_SHORT_CHARS),
        team_assignments,
        eligibility,
        eligibility_note,
    })
}

fn eligibility_note(criteria: &[EligibilityCriterion]) -> String {
    if criteria.is_empty() {
        String::new()
    } else if criteria.iter().all(|c| c.status == EligibilityStatus::Met) {
        ELIGIBILITY_ESTABLISHED.into()
    } else {
        POTENTIALLY_ELIGIBLE.into()
    }
}

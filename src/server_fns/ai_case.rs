use serde::{Deserialize, Serialize};

use crate::server_fns::case_plan::PlanAssignee;
use crate::server_fns::crm::coded_enum;

coded_enum!(AiRunStatus {
    Generating => ("generating", "Generating"),
    Ready => ("ready", "Ready"),
    Failed => ("failed", "Failed"),
});

coded_enum!(AiTrigger {
    Manual => ("manual", "First generation, started manually"),
    Refresh => ("refresh", "Refresh"),
    Auto => ("auto", "Automatic update"),
});

coded_enum!(SummaryReviewStatus {
    NotReviewed => ("not_reviewed", "Not reviewed"),
    Reviewed => ("reviewed", "Reviewed"),
    ReviewedWithEdits => ("reviewed_with_edits", "Reviewed with edits"),
});

coded_enum!(SummarySection {
    NeedsGoals => ("needs_goals", "Client's needs and goals"),
    Background => ("background", "Background and case history"),
    CurrentStatus => ("current_status", "Current legal and social service status"),
    DoneSoFar => ("done_so_far", "Done so far"),
    RecentDevelopments => ("recent_developments", "Recent developments"),
    MissingConflicting => ("missing_conflicting", "Missing or conflicting information"),
    StillNeeded => ("still_needed", "Still needed"),
    ProfessionalEye => ("professional_eye", "Worth a professional's eye"),
});

coded_enum!(FactKind {
    ClientReport => ("client_report", "Client report"),
    ThirdParty => ("third_party", "Third-party statement"),
    CaseRecord => ("case_record", "Case record"),
});

coded_enum!(ActionPriority {
    High => ("high", "High priority"),
    Medium => ("medium", "Medium priority"),
    Low => ("low", "Low priority"),
});

coded_enum!(ActionArea {
    Legal => ("legal", "Legal"),
    SocialServices => ("social_services", "Social services"),
    MentalHealth => ("mental_health", "Mental health"),
    Housing => ("housing", "Housing"),
    Benefits => ("benefits", "Benefits"),
    Employment => ("employment", "Employment"),
    Immigration => ("immigration", "Immigration"),
    Other => ("other", "Other"),
});

coded_enum!(ActionDecision {
    Approved => ("approved", "Approved"),
    Deferred => ("deferred", "Deferred"),
    Rejected => ("rejected", "Rejected"),
});

coded_enum!(SourceKind {
    Note => ("note", "Case notes"),
    LegacyNote => ("legacy_note", "Legacy notes"),
    CaseInfo => ("case_info", "Case information"),
    People => ("people", "People on this case"),
    StatusHistory => ("status_history", "Case status history"),
    Task => ("task", "Approved case plan"),
    Intake => ("intake", "Intake answers"),
    LegalMemo => ("legal_memo", "Legal memos"),
});

coded_enum!(EligibilityStatus {
    Met => ("met", "Met"),
    PotentiallyUnmet => ("potentially_unmet", "Potentially unmet"),
    Unknown => ("unknown", "Still unknown"),
});

pub const AI_NOT_CONFIGURED: &str = "AI isn't configured on this server.";
pub const POTENTIALLY_ELIGIBLE: &str = "Potentially eligible, verification required";
pub const ELIGIBILITY_ESTABLISHED: &str = "Criteria met according to documents on record";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiStatement {
    pub date: String,
    pub text: String,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SummaryContent {
    pub needs_goals: Vec<AiStatement>,
    pub background: Vec<AiStatement>,
    pub current_status: Vec<AiStatement>,
    pub done_so_far: Vec<AiStatement>,
    pub recent_developments: Vec<AiStatement>,
    pub missing_conflicting: Vec<AiStatement>,
    pub still_needed: Vec<AiStatement>,
    pub professional_eye: Vec<AiStatement>,
}

impl SummaryContent {
    pub fn section(&self, section: SummarySection) -> &[AiStatement] {
        match section {
            SummarySection::NeedsGoals => &self.needs_goals,
            SummarySection::Background => &self.background,
            SummarySection::CurrentStatus => &self.current_status,
            SummarySection::DoneSoFar => &self.done_so_far,
            SummarySection::RecentDevelopments => &self.recent_developments,
            SummarySection::MissingConflicting => &self.missing_conflicting,
            SummarySection::StillNeeded => &self.still_needed,
            SummarySection::ProfessionalEye => &self.professional_eye,
        }
    }

    pub fn section_mut(&mut self, section: SummarySection) -> &mut Vec<AiStatement> {
        match section {
            SummarySection::NeedsGoals => &mut self.needs_goals,
            SummarySection::Background => &mut self.background,
            SummarySection::CurrentStatus => &mut self.current_status,
            SummarySection::DoneSoFar => &mut self.done_so_far,
            SummarySection::RecentDevelopments => &mut self.recent_developments,
            SummarySection::MissingConflicting => &mut self.missing_conflicting,
            SummarySection::StillNeeded => &mut self.still_needed,
            SummarySection::ProfessionalEye => &mut self.professional_eye,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceRecordView {
    pub ref_id: String,
    pub kind: SourceKind,
    pub record_id: String,
    pub label: String,
    pub version_label: String,
    pub as_of: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SummaryEditView {
    pub section: SummarySection,
    pub removed: String,
    pub added: String,
    pub edited_by_name: String,
    pub edited_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SummaryView {
    pub id: String,
    pub case_id: String,
    pub version_no: Option<i32>,
    pub status: AiRunStatus,
    pub trigger: AiTrigger,
    pub trigger_note: String,
    pub started_by_name: String,
    pub started_at: String,
    pub finished_at: String,
    pub error: String,
    pub prompt_version: String,
    pub model: String,
    pub records_through: String,
    pub source_count: i32,
    pub content: Option<SummaryContent>,
    pub review_status: SummaryReviewStatus,
    pub reviewed_by_name: String,
    pub reviewed_at: String,
    pub review_reason: String,
    pub edits: Vec<SummaryEditView>,
    pub sources: Vec<SourceRecordView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WhyFact {
    pub fact: String,
    pub kind: FactKind,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TeamAssignment {
    pub role: String,
    pub task: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EligibilityCriterion {
    pub criterion: String,
    pub status: EligibilityStatus,
    pub documents_needed: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DecisionEdit {
    pub field: String,
    pub removed: String,
    pub added: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ApprovedTask {
    pub role: String,
    pub task: String,
    pub assignee_id: String,
    pub assignee_name: String,
    pub follow_up_on: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionView {
    pub decision: ActionDecision,
    pub reason: String,
    pub decided_by_name: String,
    pub decided_at: String,
    pub edits: Vec<DecisionEdit>,
    pub tasks: Vec<ApprovedTask>,
    pub case_plan_action_id: Option<String>,
    pub carried_forward: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlanProgress {
    pub open_tasks: i64,
    pub closed_tasks: i64,
    pub completed_tasks: i64,
    pub last_outcome_notes: String,
    pub last_outcome_on: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionView {
    pub id: String,
    pub ord: i32,
    pub title: String,
    pub client_need_quote: String,
    pub need_source: String,
    pub step: String,
    pub why: Vec<WhyFact>,
    pub priority: ActionPriority,
    pub priority_reason: String,
    pub area: ActionArea,
    pub required_reviewer_role: String,
    pub suggested_follow_up: String,
    pub deadline_note: String,
    pub clarify: Vec<String>,
    pub documents: Vec<String>,
    pub team_assignments: Vec<TeamAssignment>,
    pub eligibility: Vec<EligibilityCriterion>,
    pub eligibility_note: String,
    pub carried_from_action_id: Option<String>,
    pub decision: Option<DecisionView>,
    pub progress: Option<PlanProgress>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanView {
    pub id: String,
    pub case_id: String,
    pub summary_id: String,
    pub version_no: Option<i32>,
    pub status: AiRunStatus,
    pub trigger: AiTrigger,
    pub trigger_note: String,
    pub started_by_name: String,
    pub started_at: String,
    pub finished_at: String,
    pub error: String,
    pub prompt_version: String,
    pub model: String,
    pub records_through: String,
    pub source_count: i32,
    pub actions: Vec<ActionView>,
    pub sources: Vec<SourceRecordView>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NewerInfo {
    pub count: i64,
    pub notes: i64,
    pub contacts: i64,
    pub status_changes: i64,
    pub legal_memos: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AiOverview {
    pub summary: Option<SummaryView>,
    pub summary_shown: Option<SummaryView>,
    pub plan: Option<PlanView>,
    pub plan_shown: Option<PlanView>,
    pub records_available: i64,
    pub newer_info: NewerInfo,
    pub ai_configured: bool,
    pub can_edit: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AiRunState {
    pub id: String,
    pub status: AiRunStatus,
    pub started_at: String,
    pub error: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AiGenerationStatus {
    pub generating: bool,
    pub summary: Option<AiRunState>,
    pub plan: Option<AiRunState>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SummaryEditInput {
    pub section: SummarySection,
    pub removed: String,
    pub added: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApprovalTaskInput {
    pub role: String,
    pub task: String,
    pub assignee_id: String,
    pub follow_up_on: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceUsage {
    pub record: SourceRecordView,
    pub in_summary: bool,
    pub in_plan: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceGroup {
    pub kind: SourceKind,
    pub records: Vec<SourceUsage>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AiSources {
    pub summary_version: Option<i32>,
    pub plan_version: Option<i32>,
    pub generated_at: String,
    pub groups: Vec<SourceGroup>,
    pub draft_notes: i64,
    pub folders_not_connected: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PastAction {
    pub action_id: String,
    pub title: String,
    pub plan_version: i32,
    pub decision: ActionDecision,
    pub reason: String,
    pub decided_at: String,
    pub completed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionDetail {
    pub case_id: String,
    pub plan_id: String,
    pub plan_version: i32,
    pub plan_is_latest: bool,
    pub position: usize,
    pub total: usize,
    pub prev_action_id: Option<String>,
    pub next_action_id: Option<String>,
    pub action: ActionView,
    pub sources: Vec<SourceRecordView>,
    pub past_actions: Vec<PastAction>,
    pub assignees: Vec<PlanAssignee>,
    pub can_decide: bool,
}

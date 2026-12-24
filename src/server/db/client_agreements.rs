//! The signed Service Agreement a client accepted at signup: their electronic
//! signature, contact and emergency contact, and the services they asked for.
//!
//! The client twin of the signature columns on [`super::volunteers`]. Written
//! once, inside the transaction that creates the account and case, so the
//! signature and what it was given for commit together or not at all.

use crate::helpers::client_details::ClientAgreementDetails;

/// The name the Service Agreement for `case_id` was electronically signed with,
/// if one was recorded. Shown beside the acceptance date on the case.
pub async fn signer_for_case(case_id: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT signature_name FROM client_agreements
         WHERE case_id = $1 AND signature_name <> ''
         LIMIT 1",
    )
    .bind(case_id)
    .fetch_optional(crate::server::db::pool())
    .await
}

/// Signup details used to prefill the general intake.
#[derive(sqlx::FromRow)]
pub struct IntakePrefill {
    pub first_name: String,
    pub last_name: String,
    pub date_of_birth: String,
    pub phone: String,
    pub email: String,
}

pub async fn intake_prefill_for_case(
    case_id: &str,
) -> Result<Option<IntakePrefill>, sqlx::Error> {
    sqlx::query_as(
        "SELECT COALESCE(u.first_name, '') AS first_name, COALESCE(u.last_name, '') AS last_name,
                COALESCE(to_char(a.date_of_birth, 'YYYY-MM-DD'), '') AS date_of_birth,
                a.phone, COALESCE(u.email, a.email) AS email
         FROM client_agreements a LEFT JOIN users u ON u.id = a.user_id
         WHERE a.case_id = $1
         ORDER BY a.signed_at DESC
         LIMIT 1",
    )
    .bind(case_id)
    .fetch_optional(crate::server::db::pool())
    .await
}

/// Record a signed agreement inside the caller's transaction.
pub async fn insert_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: &str,
    case_id: Option<&str>,
    terms_version: &str,
    details: &ClientAgreementDetails,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO client_agreements
             (user_id, case_id, terms_version, legal_name, signature_name, email, date_of_birth,
              phone, emergency_name, emergency_relationship, emergency_phone, services_requested,
              electronic_consent, minor_name, guardian_name, guardian_relationship,
              guardian_signature, guardian_email)
         VALUES ($1, $2, $3, $4, $5, $6, NULLIF($7, '')::date, $8, $9, $10, $11, $12, $13, $14,
                 $15, $16, $17, $18)
         ON CONFLICT DO NOTHING",
    )
    .bind(user_id)
    .bind(case_id)
    .bind(terms_version)
    .bind(&details.legal_name)
    .bind(&details.signature_name)
    .bind(&details.email)
    .bind(&details.date_of_birth)
    .bind(&details.phone)
    .bind(&details.emergency_name)
    .bind(&details.emergency_relationship)
    .bind(&details.emergency_phone)
    .bind(details.services_line())
    .bind(details.electronic_consent)
    .bind(&details.minor_name)
    .bind(&details.guardian_name)
    .bind(&details.guardian_relationship)
    .bind(&details.guardian_signature)
    .bind(&details.guardian_email)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Everything the client signed with, for the case Overview and the
/// downloadable copy of the agreement.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ClientAgreementRecord {
    pub id: i64,
    pub user_id: Option<String>,
    pub account_email: String,
    pub terms_version: String,
    pub legal_name: String,
    pub signature_name: String,
    pub email: String,
    pub date_of_birth: String,
    pub phone: String,
    pub emergency_name: String,
    pub emergency_relationship: String,
    pub emergency_phone: String,
    pub services_requested: String,
    pub electronic_consent: bool,
    pub minor_name: String,
    pub guardian_name: String,
    pub guardian_relationship: String,
    pub guardian_signature: String,
    pub guardian_email: String,
    /// `YYYY-MM-DD HH:MM ET`, in Mommy's Heart's time zone (see
    /// [`ORGANIZATION_TIME_ZONE`]), whatever the database session's zone is.
    pub signed_at: String,
}

/// The time zone signing times are shown in. Mommy's Heart works in New York,
/// and the database session's own zone is UTC in some environments.
pub const ORGANIZATION_TIME_ZONE: &str = "America/New_York";

/// The Service Agreement signed for `case_id`, if the client signed one online.
pub async fn for_case(case_id: &str) -> Result<Option<ClientAgreementRecord>, sqlx::Error> {
    sqlx::query_as(
        "SELECT a.id, a.user_id, COALESCE(u.email, '') AS account_email, a.terms_version, a.legal_name,
                a.signature_name, a.email,
                COALESCE(to_char(a.date_of_birth, 'YYYY-MM-DD'), '') AS date_of_birth,
                a.phone, a.emergency_name, a.emergency_relationship, a.emergency_phone,
                a.services_requested, a.electronic_consent, a.minor_name, a.guardian_name,
                a.guardian_relationship, a.guardian_signature, a.guardian_email,
                to_char(a.signed_at AT TIME ZONE $2, 'YYYY-MM-DD HH24:MI') || ' ET' AS signed_at
         FROM client_agreements a LEFT JOIN users u ON u.id = a.user_id
         WHERE a.case_id = $1
         ORDER BY a.signed_at DESC
         LIMIT 1",
    )
    .bind(case_id)
    .bind(ORGANIZATION_TIME_ZONE)
    .fetch_optional(crate::server::db::pool())
    .await
}

pub async fn insert_for_case_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    case_id: &str,
    user_id: Option<&str>,
    contact_id: Option<&str>,
    terms_version: &str,
    details: &ClientAgreementDetails,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO client_agreements
             (user_id, contact_id, case_id, terms_version, legal_name, signature_name, email,
              date_of_birth, phone, emergency_name, emergency_relationship, emergency_phone,
              services_requested, electronic_consent, minor_name, guardian_name,
              guardian_relationship, guardian_signature, guardian_email)
         VALUES ($1, $2, $3, $4, $5, $6, $7, NULLIF($8, '')::date, $9, $10, $11, $12, $13, $14,
                 $15, $16, $17, $18, $19)",
    )
    .bind(user_id)
    .bind(contact_id)
    .bind(case_id)
    .bind(terms_version)
    .bind(&details.legal_name)
    .bind(&details.signature_name)
    .bind(&details.email)
    .bind(&details.date_of_birth)
    .bind(&details.phone)
    .bind(&details.emergency_name)
    .bind(&details.emergency_relationship)
    .bind(&details.emergency_phone)
    .bind(details.services_line())
    .bind(details.electronic_consent)
    .bind(&details.minor_name)
    .bind(&details.guardian_name)
    .bind(&details.guardian_relationship)
    .bind(&details.guardian_signature)
    .bind(&details.guardian_email)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn unfiled(
    kind: &str,
    only_case: Option<&str>,
    after_id: i64,
    limit: i64,
) -> Result<Vec<(i64, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT a.id, a.case_id
         FROM client_agreements a
         JOIN cases c ON c.id = a.case_id
         WHERE NOT EXISTS (SELECT 1 FROM case_record_files f
                           WHERE f.kind = $1 AND f.case_id = a.case_id)
           AND c.drive_item_id <> ''
           AND c.status IN ('pending_review', 'open', 'monitor', 'closed')
           AND ($2::text IS NULL OR a.case_id = $2)
           AND a.id > $3
         ORDER BY a.id
         LIMIT $4",
    )
    .bind(kind)
    .bind(only_case)
    .bind(after_id)
    .bind(limit)
    .fetch_all(crate::server::db::pool())
    .await
}

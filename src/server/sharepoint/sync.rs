//! Provisioning a case's folder, and keeping the library's sharing invitations
//! in step with the app's own permissions.
//!
//! Two operations live here, and between them they are the only things that
//! write to the library's *structure* or its *access*:
//!
//! * [`ensure_case_folder`] — create a case's folder and its standing
//!   sub-folders, idempotently.
//! * [`sync_case_access`] — make the invitations on those folders match the
//!   capabilities recorded in `case_assignments`.
//!
//! # Why reconcile rather than grant and revoke in place
//!
//! Case access changes in six different places (assignment, a single capability
//! toggle, a batch save, unassignment, an approved access request, account
//! deactivation). Issuing an invitation at each of them would mean six chances
//! to forget the matching revoke. Instead every one of those places calls
//! [`sync_case_access`], which computes what access *should* look like and
//! changes only the difference. Granting and revoking are then the same code
//! path, and a call that fails is repaired by the next one rather than leaving
//! access permanently wrong.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use tokio::sync::Mutex;

use crate::helpers::new_case_folders::{folder_paths, LEGACY_FOLDERS, NEW_CASE_FOLDERS};
use crate::server::db::{case_documents as db, cases};
use crate::server::sharepoint::{case_folder_name, store, DocumentRole};

/// Create a case's folder and the standing tree inside it, and record where it
/// landed. Returns the folder reference.
///
/// Idempotent in both directions: a folder that already exists is adopted rather
/// than duplicated, so this is safe to call again after a failure, on a case
/// created before the feature existed, or from the "Set up documents folder"
/// button on the case page.
pub async fn ensure_case_folder(case_id: &str) -> Result<db::CaseFolderRef, String> {
    // The same per-case lock the reconcile takes, so two requests arriving
    // together for an unprovisioned case cannot both walk the creation path.
    let case_lock = lock_for(case_id).await;
    let _guard = case_lock.lock().await;

    let store = store()?;

    let case_name = cases::name(case_id)
        .await
        .map_err(|e| format!("database error: {e}"))?
        .ok_or_else(|| "that case no longer exists".to_string())?;

    // An existing folder is reused: the id is what identifies it, so a case
    // renamed since provisioning keeps the folder it already has.
    let existing = db::folder_ref(case_id)
        .await
        .map_err(|e| format!("database error: {e}"))?;
    let case_folder = if existing.is_ready() {
        crate::server::sharepoint::FolderRef {
            item_id: existing.item_id.clone(),
            web_url: existing.web_url.clone(),
        }
    } else {
        let root = store.ensure_root().await?;
        let folder = store
            .ensure_folder(&root.item_id, &case_folder_name(case_id, &case_name))
            .await?;
        db::set_folder_ref(case_id, &folder.item_id, &folder.web_url)
            .await
            .map_err(|e| format!("database error: {e}"))?;
        folder
    };

    copy_template(store, &case_folder.item_id).await?;
    db::mark_template_applied(case_id)
        .await
        .map_err(|e| format!("database error: {e}"))?;
    crate::server::case_records::service_agreement::file_in_background(case_id.to_string());

    Ok(db::CaseFolderRef {
        item_id: case_folder.item_id,
        web_url: case_folder.web_url,
    })
}

const TEMPLATE_CACHE_FOR: std::time::Duration = std::time::Duration::from_secs(600);
const MAX_TEMPLATE_FOLDERS: usize = 400;

type TemplatePaths = Vec<Vec<String>>;

struct TemplateCache {
    read: Option<(std::time::Instant, TemplatePaths)>,
    refreshing: bool,
}

static TEMPLATE: std::sync::Mutex<TemplateCache> = std::sync::Mutex::new(TemplateCache {
    read: None,
    refreshing: false,
});
static FIRST_TEMPLATE_READ: Mutex<()> = Mutex::const_new(());

pub fn is_template_folder(folder_name: &str) -> bool {
    let cfg = crate::server::config::SharePointConfig::from_env();
    !cfg.template_folder.is_empty() && cfg.template_folder.eq_ignore_ascii_case(folder_name)
}

fn template_cache() -> std::sync::MutexGuard<'static, TemplateCache> {
    TEMPLATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn cached_template(store: &'static dyn super::DocumentStore) -> Option<TemplatePaths> {
    let mut cache = template_cache();
    let (read_at, paths) = cache.read.as_ref()?;
    let stale = read_at.elapsed() >= TEMPLATE_CACHE_FOR;
    let paths = paths.clone();
    if stale && !cache.refreshing {
        cache.refreshing = true;
        tokio::spawn(async move {
            let fresh = read_template(store).await;
            let mut cache = template_cache();
            let paths = fresh
                .or_else(|| cache.read.take().map(|(_, paths)| paths))
                .unwrap_or_else(built_in_template);
            cache.read = Some((std::time::Instant::now(), paths));
            cache.refreshing = false;
        });
    }
    Some(paths)
}

async fn read_template(store: &dyn super::DocumentStore) -> Option<TemplatePaths> {
    match read_live_template(store).await {
        Ok(paths) if !paths.is_empty() => Some(paths),
        Ok(_) => Some(built_in_template()),
        Err(e) => {
            tracing::warn!("could not read the client folder template: {e}");
            None
        }
    }
}

async fn template_paths(store: &'static dyn super::DocumentStore) -> TemplatePaths {
    if let Some(paths) = cached_template(store) {
        return paths;
    }
    let _first = FIRST_TEMPLATE_READ.lock().await;
    if let Some(paths) = cached_template(store) {
        return paths;
    }
    let paths = read_template(store).await.unwrap_or_else(built_in_template);
    template_cache().read = Some((std::time::Instant::now(), paths.clone()));
    paths
}

pub async fn standing_folders() -> Result<TemplatePaths, String> {
    let mut paths = template_paths(store()?).await;
    paths.extend(built_in_template());
    paths.extend(
        LEGACY_FOLDERS
            .iter()
            .map(|path| path.split('/').map(str::to_string).collect()),
    );
    Ok(paths)
}

pub fn is_standing_folder(standing: &[Vec<String>], segments: &[String]) -> bool {
    standing.iter().any(|path| {
        path.len() == segments.len()
            && path
                .iter()
                .zip(segments)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
}

fn built_in_template() -> TemplatePaths {
    folder_paths(NEW_CASE_FOLDERS)
        .into_iter()
        .map(|path| path.into_iter().map(str::to_string).collect())
        .collect()
}

async fn read_live_template(store: &dyn super::DocumentStore) -> Result<TemplatePaths, String> {
    let cfg = crate::server::config::SharePointConfig::from_env();
    if cfg.template_folder.is_empty() {
        return Ok(Vec::new());
    }
    let root = store.ensure_root().await?;
    let Some(template_id) = store
        .resolve_path(&root.item_id, &cfg.template_folder)
        .await?
    else {
        return Ok(Vec::new());
    };
    let mut paths = Vec::new();
    let mut pending = vec![(template_id, Vec::<String>::new())];
    while let Some((item_id, prefix)) = pending.pop() {
        if prefix.len() >= super::MAX_DEPTH - 1 {
            continue;
        }
        for entry in store.list_children(&item_id).await? {
            if !entry.is_folder || super::clean_name(&entry.name).is_err() {
                continue;
            }
            if paths.len() >= MAX_TEMPLATE_FOLDERS {
                return Err("the template has too many folders".to_string());
            }
            let mut path = prefix.clone();
            path.push(entry.name);
            paths.push(path.clone());
            pending.push((entry.item_id, path));
        }
    }
    paths.sort();
    Ok(paths)
}

async fn copy_template(
    store: &'static dyn super::DocumentStore,
    case_item_id: &str,
) -> Result<(), String> {
    let mut created: HashMap<Vec<String>, String> = HashMap::new();
    for path in template_paths(store).await {
        let Some((name, parent)) = path.split_last() else {
            continue;
        };
        let parent_id = if parent.is_empty() {
            case_item_id.to_string()
        } else {
            match created.get(parent) {
                Some(id) => id.clone(),
                None => continue,
            }
        };
        let folder = store.ensure_folder(&parent_id, name).await?;
        created.insert(path, folder.item_id);
    }
    Ok(())
}

pub async fn link_case_folder(case_id: &str, folder_name: &str) -> Result<String, String> {
    let store = store()?;
    let segments = super::clean_relative_path(folder_name)?;
    let [name] = segments.as_slice() else {
        return Err("choose a folder directly inside the client library".to_string());
    };
    if is_volunteer_root(name) {
        return Err("the volunteers folder cannot be linked to a case".to_string());
    }
    if is_template_folder(name) {
        return Err("the client folder template cannot be linked to a case".to_string());
    }

    let _link_guard = LINK_LOCK.lock().await;
    let (revoke_failure, web_url) = {
        let case_lock = lock_for(case_id).await;
        let _guard = case_lock.lock().await;

        cases::name(case_id)
            .await
            .map_err(|e| format!("database error: {e}"))?
            .ok_or_else(|| "that case no longer exists".to_string())?;

        let root = store.ensure_root().await?;
        let target = store
            .list_children(&root.item_id)
            .await?
            .into_iter()
            .find(|entry| entry.is_folder && entry.name == *name)
            .ok_or_else(|| format!("there is no folder named '{name}'"))?;
        let item_id = store
            .resolve_path(&root.item_id, name)
            .await?
            .ok_or_else(|| format!("there is no folder named '{name}'"))?;

        let owner = db::case_using_folder(&item_id)
            .await
            .map_err(|e| format!("database error: {e}"))?;
        if let Some(other) = owner.filter(|other| other != case_id) {
            return Err(format!("that folder is already linked to case {other}"));
        }

        let old = db::folder_ref(case_id)
            .await
            .map_err(|e| format!("database error: {e}"))?;
        let mut revoke_failure = None;
        if old.is_ready() && old.item_id != item_id {
            let recorded = db::recorded_grants(case_id)
                .await
                .map_err(|e| format!("database error: {e}"))?;
            for grant in &recorded {
                if let Err(e) = revoke_grant(store, case_id, &old.item_id, grant, &recorded).await {
                    revoke_failure = Some(e);
                    break;
                }
            }
        }

        if revoke_failure.is_none() {
            db::relink_folder_ref(case_id, &item_id, &target.web_url)
                .await
                .map_err(|e| format!("database error: {e}"))?;
        }
        (revoke_failure, target.web_url)
    };

    if let Some(e) = revoke_failure {
        if let Err(restore) = reconcile(case_id).await {
            tracing::warn!("could not restore document access for case {case_id}: {restore}");
        }
        return Err(e);
    }
    Ok(web_url)
}

pub fn is_volunteer_root(folder_name: &str) -> bool {
    let cfg = crate::server::config::SharePointConfig::from_env();
    let volunteers = cfg.volunteer_root_folder.trim_matches('/');
    let under_case_root = if cfg.root_folder.is_empty() {
        Some(volunteers)
    } else {
        volunteers.strip_prefix(&format!("{}/", cfg.root_folder))
    };
    under_case_root
        .and_then(|path| path.split('/').next())
        .is_some_and(|top| top.eq_ignore_ascii_case(folder_name))
}

pub async fn finish_linked_case_folder(case_id: &str) -> Result<db::CaseFolderRef, String> {
    let folder = ensure_case_folder(case_id).await?;
    reconcile(case_id).await?;
    Ok(folder)
}

async fn revoke_grant(
    store: &dyn super::DocumentStore,
    case_id: &str,
    old_folder_id: &str,
    grant: &db::RecordedGrant,
    recorded: &[db::RecordedGrant],
) -> Result<(), String> {
    revoke_recorded(store, old_folder_id, grant, recorded).await?;
    db::forget_grant(case_id, &grant.user_id, &grant.folder_name)
        .await
        .map_err(|e| format!("database error: {e}"))
}

async fn revoke_recorded(
    store: &dyn super::DocumentStore,
    case_folder_id: &str,
    grant: &db::RecordedGrant,
    recorded: &[db::RecordedGrant],
) -> Result<(), String> {
    let item_id = match &grant.item_id {
        Some(id) => Some(id.clone()),
        None => top_folder_id(store, case_folder_id, &grant.folder_name).await?,
    };
    if let Some(id) = item_id {
        return store.revoke(&id, &grant.permission_id).await;
    }
    let tracked: Vec<&str> = recorded
        .iter()
        .filter(|other| other.permission_id != grant.permission_id)
        .map(|other| other.permission_id.as_str())
        .collect();
    let mut items = vec![case_folder_id.to_string()];
    items.extend(
        store
            .list_children(case_folder_id)
            .await?
            .into_iter()
            .filter(|entry| entry.is_folder)
            .map(|entry| entry.item_id),
    );
    for item_id in items {
        for permission in store.list_permissions(&item_id).await? {
            let matches = permission.permission_id == grant.permission_id
                || permission
                    .emails
                    .iter()
                    .any(|email| email.eq_ignore_ascii_case(&grant.email));
            if matches
                && !permission.inherited
                && !tracked.contains(&permission.permission_id.as_str())
            {
                store.revoke(&item_id, &permission.permission_id).await?;
            }
        }
    }
    Ok(())
}

/// The case's folder, creating it if the case does not have one yet.
///
/// This is what every document request resolves through, so a case that predates
/// the SharePoint feature — or whose provisioning failed when it was created —
/// gets its standing folders the first time somebody opens its Documents panel,
/// rather than showing an error nobody can act on.
///
/// It also recovers a case whose folder exists in the library but whose stored
/// pointer was lost (a database restored from an older backup, say):
/// [`ensure_case_folder`] adopts the folder that is already there by name rather
/// than creating a second one.
pub async fn ensure_folder_ref(case_id: &str) -> Result<db::CaseFolderRef, String> {
    let existing = db::folder_ref(case_id)
        .await
        .map_err(|e| format!("database error: {e}"))?;
    if existing.is_ready() {
        return Ok(existing);
    }

    tracing::info!("case {case_id} has no documents folder; creating it now");
    let folder = ensure_case_folder(case_id).await?;
    // The new folders need their sharing invitations. Spawned, so opening the
    // panel does not wait on it.
    sync_case_access(case_id.to_string());
    Ok(folder)
}

/// Make the library's sharing invitations for a case match the app's own
/// permissions. Best-effort: errors are logged, never returned to the caller.
///
/// Spawned rather than awaited by its callers, exactly like
/// [`crate::server::notifications::notify_case`], so a slow or unreachable
/// library never delays a permission change in the CRM.
pub fn sync_case_access(case_id: String) {
    tokio::spawn(async move {
        match reconcile(&case_id).await {
            Ok(true) => {}
            Ok(false) => {
                tracing::warn!("document access for case {case_id} is incomplete; retrying later")
            }
            Err(e) => tracing::warn!("could not sync document access for case {case_id}: {e}"),
        }
    });
}

/// One lock per case, so two reconciles of the same case never interleave.
///
/// Without this, two overlapping runs both read "nothing granted yet" and both
/// issue an invitation; the second overwrites the first's row and the first
/// permission is left live in the library with its id recorded nowhere — access
/// that can never be revoked. Several call sites fire at once (a batch save
/// spawns one task per case, two admins can edit the same case), so the overlap
/// is ordinary rather than exotic.
static CASE_LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
static LINK_LOCK: Mutex<()> = Mutex::const_new(());

pub(crate) async fn lock_for(case_id: &str) -> Arc<Mutex<()>> {
    let locks = CASE_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = locks.lock().await;
    map.entry(case_id.to_string())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

/// The reconciliation itself, awaited. Separate from [`sync_case_access`] so the
/// one-shot check command and the startup reconciler can wait for the outcome
/// and report it.
pub async fn reconcile(case_id: &str) -> Result<bool, String> {
    let case_lock = lock_for(case_id).await;
    let _guard = case_lock.lock().await;

    let store = store()?;
    let outcome = reconcile_locked(store, case_id).await;
    if let Err(e) = db::set_access_sync_incomplete(case_id, !matches!(outcome, Ok(true))).await {
        tracing::warn!("could not record the document access state of case {case_id}: {e}");
    }
    outcome
}

async fn reconcile_locked(store: &dyn super::DocumentStore, case_id: &str) -> Result<bool, String> {
    let folder = db::folder_ref(case_id)
        .await
        .map_err(|e| format!("database error: {e}"))?;
    if !folder.is_ready() {
        // Nothing to grant access *to* yet. Provisioning will call back here.
        return Ok(true);
    }

    let desired = db::desired_grants(case_id)
        .await
        .map_err(|e| format!("database error: {e}"))?;
    let recorded = db::recorded_grants(case_id)
        .await
        .map_err(|e| format!("database error: {e}"))?;

    let staff: Vec<_> = desired
        .iter()
        .filter(|grant| grant.sees_volunteer_only)
        .collect();
    let top_folders: Vec<super::DocumentEntry> = if staff.is_empty() {
        Vec::new()
    } else {
        store
            .list_children(&folder.item_id)
            .await?
            .into_iter()
            .filter(|entry| entry.is_folder)
            .collect()
    };
    let mut complete = true;
    let mut wanted: Vec<(String, String, DocumentRole, String, String)> = Vec::new();
    for grant in staff {
        for top in &top_folders {
            wanted.push((
                grant.user_id.clone(),
                top.name.clone(),
                grant.role,
                grant.email.clone(),
                top.item_id.clone(),
            ));
        }
    }

    // Withdraw anything recorded that is no longer wanted, or whose role or
    // address has changed (re-granted below with the new one).
    //
    // One failure must not abort the pass: a revoke that cannot be completed now
    // would otherwise skip every remaining revoke *and* every grant, and would
    // keep doing so on each later attempt — turning one stuck permission into a
    // case whose access never updates again.
    for existing in &recorded {
        let still_wanted = wanted
            .iter()
            .find(|(user_id, folder_name, role, email, _)| {
                *user_id == existing.user_id
                    && *folder_name == existing.folder_name
                    && role.slug() == existing.role
                    && email.eq_ignore_ascii_case(&existing.email)
            });
        if let Some((_, _, _, _, item_id)) = still_wanted {
            if existing.item_id.as_deref() != Some(item_id.as_str()) {
                db::set_grant_item_id(case_id, &existing.user_id, &existing.folder_name, item_id)
                    .await
                    .map_err(|e| format!("database error: {e}"))?;
            }
            continue;
        }
        if let Err(e) = revoke_recorded(store, &folder.item_id, existing, &recorded).await {
            tracing::warn!(
                "could not revoke document access for {} on case {case_id} folder '{}': {e}",
                existing.user_id,
                existing.folder_name
            );
            complete = false;
            continue;
        }
        db::forget_grant(case_id, &existing.user_id, &existing.folder_name)
            .await
            .map_err(|e| format!("database error: {e}"))?;
        tracing::info!(
            "revoked document access for {} on case {case_id} folder '{}'",
            existing.user_id,
            existing.folder_name
        );
    }

    // Issue anything wanted that is not already recorded exactly as wanted.
    for (user_id, folder_name, role, email, item_id) in &wanted {
        let already = recorded.iter().any(|existing| {
            existing.user_id == *user_id
                && existing.folder_name == *folder_name
                && existing.role == role.slug()
                && existing.email.eq_ignore_ascii_case(email)
        });
        if already {
            continue;
        }
        match store.invite(item_id, email, *role).await {
            Ok(permission) => {
                db::record_grant(
                    case_id,
                    user_id,
                    folder_name,
                    item_id,
                    &permission.permission_id,
                    *role,
                    email,
                )
                .await
                .map_err(|e| format!("database error: {e}"))?;
                tracing::info!(
                    "granted {} document access to {email} on case {case_id} folder '{folder_name}'",
                    role.slug()
                );
            }
            // One address the tenant will not share with (commonly an external
            // recipient where external sharing is off) must not stop the rest.
            Err(e) => {
                tracing::warn!(
                    "could not invite {email} to case {case_id} folder '{folder_name}': {e}"
                );
                complete = false;
            }
        }
    }

    Ok(complete)
}

/// The library id of one of a case's top-level folders, or `None` when it is
/// not there — which happens only if provisioning was interrupted.
async fn top_folder_id(
    store: &dyn super::DocumentStore,
    case_item_id: &str,
    folder_name: &str,
) -> Result<Option<String>, String> {
    store.resolve_path(case_item_id, folder_name).await
}

/// Finish provisioning for cases that have no documents folder yet.
///
/// Runs once in the background at startup. A case created while the library was
/// unreachable gets its folder here rather than waiting for somebody to notice
/// and press a button.
pub fn start_provisioning_backfill() {
    tokio::spawn(async move {
        // Wait a moment so startup logging is not interleaved with this.
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        provision_missing().await;
        retry_incomplete_access().await;
    });
}

const ACCESS_RETRY: std::time::Duration = std::time::Duration::from_secs(15 * 60);

async fn retry_incomplete_access() {
    loop {
        apply_template_to_existing().await;
        crate::server::case_records::service_agreement::file_pending().await;
        match db::cases_needing_access_retry().await {
            Ok(case_ids) => {
                for case_id in &case_ids {
                    match reconcile(case_id).await {
                        Ok(true) => {}
                        Ok(false) => tracing::warn!(
                            "document access for case {case_id} is still incomplete; retrying later"
                        ),
                        Err(e) => {
                            tracing::warn!("could not sync document access for case {case_id}: {e}")
                        }
                    }
                }
            }
            Err(e) => tracing::warn!("could not look for document access to retry: {e}"),
        }
        tokio::time::sleep(ACCESS_RETRY).await;
    }
}

async fn apply_template_to_existing() {
    let case_ids = match db::cases_without_template(i64::MAX).await {
        Ok(ids) => ids,
        Err(e) => {
            tracing::warn!("could not look for case folders missing the template: {e}");
            return;
        }
    };
    if case_ids.is_empty() {
        return;
    }
    tracing::info!(
        "adding the client folder template to {} case folder(s)",
        case_ids.len()
    );
    for case_id in case_ids {
        if let Err(e) = ensure_case_folder(&case_id).await {
            tracing::warn!("could not add the template to the folder for {case_id}: {e}");
        }
        if let Err(e) = reconcile(&case_id).await {
            tracing::warn!("could not sync access for case {case_id}: {e}");
        }
    }
}

async fn provision_missing() {
    let case_ids = match db::unprovisioned_case_ids(50).await {
        Ok(ids) => ids,
        Err(e) => {
            tracing::warn!("could not look for unprovisioned case folders: {e}");
            return;
        }
    };
    if case_ids.is_empty() {
        return;
    }
    tracing::info!(
        "creating document folders for {} case(s) that had none",
        case_ids.len()
    );
    for case_id in case_ids {
        match ensure_case_folder(&case_id).await {
            Ok(_) => {
                if let Err(e) = reconcile(&case_id).await {
                    tracing::warn!("could not sync access for case {case_id}: {e}");
                }
            }
            Err(e) => {
                tracing::warn!("could not create the document folder for {case_id}: {e}");
                return;
            }
        }
    }
}

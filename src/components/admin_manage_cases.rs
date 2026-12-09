use leptos::prelude::*;

use crate::components::admin_cases::CaseRequests;
use crate::components::admin_requests::AdminRequestCenter;
use crate::components::possible_duplicates::PossibleDuplicates;
use crate::pages::cases::{CaseScope, CaseWorkspace};
use crate::server_fns::admin_requests::AdminRequestKind;

#[component]
pub fn ManageCases(
    is_site_admin: bool,
    reload: RwSignal<u32>,
    selected_case_id: Option<String>,
) -> impl IntoView {
    view! {
        <CaseWorkspace
            scope=CaseScope::All
            initial_case=selected_case_id
            reload=reload
            sidebar_top=move || view! {
                <section class="space-y-3">
                    <h2 class="text-sm font-semibold text-slate-200">"Pending case requests"</h2>
                    <CaseRequests reload=reload />
                </section>
            }
            idle_pane=move || view! {
                <div class="space-y-10">
                    <AdminRequestCenter
                        kind=AdminRequestKind::CaseCapabilities
                        is_site_admin=is_site_admin
                        reload=reload
                    />
                    <PossibleDuplicates />
                </div>
            }
        />
    }
}

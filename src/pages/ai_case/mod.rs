mod action;
mod history;
mod sources;

use std::future::Future;

use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_params_map;

use crate::components::ai_case::AiBadge;
use crate::components::case_tabs::CaseTab;
use crate::components::design::{PageHeader, VolunteersOnlyBadge, CARD, CARD_HEAD, MUTED};
use crate::components::guard::require_login;
use crate::components::layout::Layout;
use crate::components::loading::Loading;
use crate::server_fns::cases::load_case;
use crate::server_fns::err_text;
use crate::state::AppState;

pub use action::AiActionPage;
pub use history::{PlanHistoryPage, SummaryHistoryPage};
pub use sources::AiSourcesPage;

pub(super) const H1: &str = "font-serif text-[28px] font-semibold leading-tight text-slate-200 sm:text-[36px]";
pub(super) const H2: &str = "font-serif text-[19px] font-semibold text-slate-200";
pub(super) const SECTION: &str = "rounded-card border border-slate-800 bg-white px-[18px] pt-5 pb-[22px] shadow-card sm:px-[22px]";
pub(super) const TAG: &str = "mr-1.5 inline-block rounded-md px-1.5 align-[1px] text-[11.5px] font-bold uppercase leading-[18px] tracking-[.04em] text-white no-underline";
pub(super) const INS: &str = "border-b-2 border-ok-700 bg-ok-50 px-0.5 py-px no-underline";
pub(super) const DEL: &str = "bg-danger-100 px-0.5 py-px text-[#7f1d1d] line-through";
pub(super) const KV: &str = "mt-3.5 grid gap-x-5 gap-y-3 [grid-template-columns:repeat(auto-fit,minmax(min(220px,100%),1fr))]";

pub(super) fn added(text: impl Into<String>) -> AnyView {
    view! {
        <ins class=INS><span class=format!("{TAG} bg-ok-700")>"Added"</span>{text.into()}</ins>
    }
    .into_any()
}

pub(super) fn removed(text: impl Into<String>) -> AnyView {
    view! {
        <del class=DEL><span class=format!("{TAG} bg-danger-700")>"Removed"</span>{text.into()}</del>
    }
    .into_any()
}

pub(super) fn diff_legend(new_version: i32, old_version: i32) -> AnyView {
    view! {
        <p class="flex flex-wrap gap-3 text-[13.5px]">
            {added(format!("in version {new_version}"))}
            {removed(format!("from version {old_version}"))}
        </p>
    }
    .into_any()
}

pub(super) fn kv(label: &'static str, value: String) -> AnyView {
    view! {
        <div>
            <dt class="text-[13px] text-slate-500">{label}</dt>
            <dd class="font-semibold">{if value.is_empty() { "\u{2014}".to_string() } else { value }}</dd>
        </div>
    }
    .into_any()
}

pub(super) fn card(heading_id: &'static str, title: String, aside: Option<AnyView>, body: AnyView) -> AnyView {
    view! {
        <section class=SECTION aria-labelledby=heading_id>
            <div class=format!("{CARD_HEAD} -mx-[18px] px-[18px] sm:-mx-[22px] sm:px-[22px]")>
                <h2 id=heading_id class=H2>{title}</h2>
                {aside}
            </div>
            {body}
        </section>
    }
    .into_any()
}

pub(super) fn case_param() -> Memo<String> {
    let params = use_params_map();
    Memo::new(move |_| params.with(|p| p.get("case_id").unwrap_or_default()))
}

pub(super) fn load_into<T, F, Fut>(key: Memo<String>, target: RwSignal<Option<Result<T, String>>>, fetch: F)
where
    T: Send + Sync + 'static,
    F: Fn(String) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<T, ServerFnError>> + 'static,
{
    let state = expect_context::<AppState>();
    let generation = RwSignal::new(0u32);
    Effect::new(move |_| {
        let id = key.get();
        if !state.is_authenticated() || id.is_empty() {
            return;
        }
        generation.update(|g| *g += 1);
        let mine = generation.get_untracked();
        spawn_local(async move {
            let result = fetch(id).await.map_err(err_text);
            if generation.try_get_untracked() == Some(mine) {
                let _ = target.try_set(Some(result));
            }
        });
    });
}

pub(super) fn case_name(case_id: Memo<String>) -> RwSignal<String> {
    let name = RwSignal::new(String::new());
    let found = RwSignal::new(None::<Result<Option<String>, String>>);
    load_into(case_id, found, |id| async move {
        load_case(id).await.map(|c| c.map(|c| c.name))
    });
    Effect::new(move |_| {
        if let Some(Ok(Some(n))) = found.get() {
            name.set(n);
        }
    });
    name
}

pub(super) fn back_to_case(case_id: &str, name: &str) -> (String, String) {
    let label = if name.is_empty() {
        "Back to case".to_string()
    } else {
        format!("Back to {name}")
    };
    (CaseTab::Overview.href(case_id), label)
}

#[component]
pub(super) fn AiPageShell(
    #[prop(into)] title: String,
    #[prop(into)] intro: Signal<String>,
    case_id: Memo<String>,
    #[prop(into)] badge: String,
    #[prop(optional)] actions: Option<ViewFn>,
    #[prop(optional)] narrow: bool,
    children: ChildrenFn,
) -> impl IntoView {
    let state = expect_context::<AppState>();
    let name = case_name(case_id);
    let title_sv = StoredValue::new(title);
    let badge_sv = StoredValue::new(badge);
    let children = StoredValue::new(children);
    let actions = StoredValue::new(actions);
    require_login(state, move || {
        view! {
            <Layout title=title_sv.get_value() hide_heading=true>
                <div class=if narrow { "mx-auto flex w-full max-w-[1040px] flex-col gap-6" } else { "flex flex-col gap-6" }>
                    {move || {
                        if !state.is_volunteer_or_admin() {
                            return staff_only(&case_id.get());
                        }
                        let (href, label) = back_to_case(&case_id.get(), &name.get());
                        let actions = actions.get_value().map(|a| Box::new(move || a.run().into_any()) as Children);
                        view! {
                            <PageHeader back_href=href back_label=label actions=actions.unwrap_or_else(|| Box::new(|| ().into_any()))>
                                <div class="flex flex-wrap items-center gap-2">
                                    <AiBadge label=badge_sv.get_value() />
                                    <VolunteersOnlyBadge />
                                </div>
                                <h1 class=format!("{H1} mt-2.5")>{title_sv.get_value()}</h1>
                                <p class=format!("{MUTED} mt-1 max-w-[760px]")>{move || intro.get()}</p>
                            </PageHeader>
                        }
                        .into_any()
                    }}
                    {move || state.is_volunteer_or_admin().then(|| children.with_value(|c| c()))}
                </div>
            </Layout>
        }
        .into_any()
    })
}

pub(super) fn staff_only(case_id: &str) -> AnyView {
    let (href, label) = back_to_case(case_id, "");
    view! {
        <PageHeader back_href=href back_label=label>
            <p role="alert" class="font-semibold text-danger-700">"This area is only available to staff accounts."</p>
        </PageHeader>
    }
    .into_any()
}

pub(super) fn load_state<T: Clone + Send + Sync + 'static>(
    data: RwSignal<Option<Result<T, String>>>,
    label: &'static str,
    ready: impl Fn(T) -> AnyView + Send + Sync + 'static,
) -> impl Fn() -> AnyView + Send + Sync + 'static {
    move || match data.get() {
        None => view! { <Loading label=label /> }.into_any(),
        Some(Err(error)) => view! {
            <p role="alert" class=format!("{CARD} px-5 py-4 font-semibold text-danger-700")>{error}</p>
        }
        .into_any(),
        Some(Ok(found)) => ready(found),
    }
}

// SPDX-License-Identifier: MIT

//! HTTP routes of the expenses module (concept doc `module-expenses`).
//!
//! Every route declares its [`Action`] (rule P1). Reading is `Read`; writing is `Act` and open to
//! every actor, the entries belong to the whole flat (rule EX9).

use std::collections::{HashMap, HashSet};

use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use flur_module_api::{
    Action, ApiError, ApiJson, InstanceCtx, ModuleError, ModuleRouter, ModuleRoutes, Page,
    PageParams, Problem, ResidentId, ResidentSummary, ValidationErrors,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ExpensesModule;
use crate::config::Config;
use crate::domain::{self, Category, Input, Kind, MAX_ENTRIES, Share, Split, Weight};
use crate::store::{self, Entry};

/// Errors of the module (codes are prefixed `expenses_`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ExpensesError {
    /// The instance already holds the most entries it may.
    #[error("this pot holds the most entries it may")]
    TooManyEntries,
}

impl ModuleError for ExpensesError {
    const MODULE_TYPE: &'static str = "expenses";

    fn code(&self) -> &'static str {
        match self {
            Self::TooManyEntries => "expenses_too_many_entries",
        }
    }

    fn status(&self) -> StatusCode {
        StatusCode::CONFLICT
    }
}

/// The balance of a resident.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = ExpensesBalance)]
pub struct BalanceView {
    /// The resident.
    pub resident_id: ResidentId,
    /// Display name of the resident.
    pub name: String,
    /// `true` when they do not live in the flat today: moved out, and listed only because their
    /// balance is not 0 (rule V3).
    pub moved_out: bool,
    /// Paid minus shares in minor units: positive gets money back, negative owes. An income
    /// counts the other way round.
    pub balance_cents: i64,
    /// Sum of the expenses they paid (transfers and incomes do not count).
    pub paid_cents: i64,
    /// Sum of their shares of expenses: what the expenses cost them.
    pub share_cents: i64,
}

/// A payment that evens out debts.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = ExpensesSettlement)]
pub struct SettlementView {
    /// Who pays.
    pub from_id: ResidentId,
    /// Who receives.
    pub to_id: ResidentId,
    /// Minor units, at least 1.
    pub amount_cents: i64,
}

/// Response of `GET /expenses/overview`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = ExpensesOverview)]
pub struct Overview {
    /// ISO 4217 currency of every amount.
    pub currency: String,
    /// Sum of the expenses (transfers do not count), in minor units.
    pub total_spent_cents: i64,
    /// Residents with entries who live in the flat today, and the others while their balance is
    /// not 0 (rule V3), ordered by resident id.
    pub balances: Vec<BalanceView>,
    /// The short list of payments that evens out all balances.
    pub settlements: Vec<SettlementView>,
}

/// One entry of the pot.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = ExpensesEntry)]
pub struct EntryView {
    /// Entry id.
    pub id: Uuid,
    /// Expense, transfer or income.
    pub kind: Kind,
    /// The text; optional for a transfer.
    pub title: Option<String>,
    /// The whole amount in minor units.
    pub amount_cents: i64,
    /// Who paid.
    pub payer_id: ResidentId,
    /// Display name of the payer, also after they moved out (rule V4).
    pub payer_name: String,
    /// The day, `YYYY-MM-DD`.
    pub spent_on: NaiveDate,
    /// How the amount was split.
    pub split: Split,
    /// Optional category of an expense or income.
    pub category: Option<Category>,
    /// The resolved shares; they add up to `amount_cents`.
    pub shares: Vec<ShareView>,
}

/// The resolved share of a resident.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = ExpensesEntryShare)]
pub struct ShareView {
    /// The resident.
    pub resident_id: ResidentId,
    /// Display name of the resident, also after they moved out (rule V4).
    pub name: String,
    /// Their part in minor units.
    pub amount_cents: i64,
    /// Their number of parts (`split: shares` only), so that the dialog reopens in that mode.
    pub weight: Option<i32>,
}

/// Body of `POST /expenses/entries` and `PUT /expenses/entries/{id}`.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ExpensesEntryBody)]
pub struct EntryBody {
    /// Expense, transfer or income; cannot change on an existing entry.
    pub kind: Kind,
    /// The text: 1–80 characters for an expense, optional for a transfer.
    #[serde(default)]
    pub title: Option<String>,
    /// The whole amount in minor units, 1 to 100 000 000.
    pub amount_cents: i64,
    /// Who paid; for an income the resident who received the money.
    pub payer_id: ResidentId,
    /// The day, `YYYY-MM-DD`.
    pub spent_on: NaiveDate,
    /// How the amount is split.
    pub split: Split,
    /// The residents sharing equally (`split: equal`), at least one.
    #[serde(default)]
    pub participants: Option<Vec<ResidentId>>,
    /// Exact amounts per resident (`split: amounts`); they add up to `amount_cents`.
    #[serde(default)]
    pub shares: Option<Vec<Share>>,
    /// Parts per resident (`split: shares`), each 1 to 100.
    #[serde(default)]
    pub weights: Option<Vec<Weight>>,
    /// Optional category of an expense or income.
    #[serde(default)]
    pub category: Option<Category>,
}

impl EntryBody {
    fn into_input(self) -> Input {
        Input {
            kind: self.kind,
            title: self.title,
            amount_cents: self.amount_cents,
            payer_id: self.payer_id,
            spent_on: self.spent_on,
            split: self.split,
            participants: self.participants,
            shares: self.shares,
            weights: self.weights,
            category: self.category,
        }
    }
}

/// Routes mounted under an instance.
#[must_use]
pub fn instance_routes() -> ModuleRoutes<ExpensesModule> {
    ModuleRouter::<ExpensesModule>::new()
        .get("/expenses/overview", Action::Read, overview)
        .get("/expenses/entries", Action::Read, list)
        .post("/expenses/entries", Action::Act, create)
        .put("/expenses/entries/{id}", Action::Act, update)
        .delete("/expenses/entries/{id}", Action::Act, remove)
        .build()
}

/// The resident ids in the order `(entry_date, id)` (rule EX4), moved-out residents included.
fn ordered(residents: &[ResidentSummary]) -> Vec<&ResidentSummary> {
    let mut list: Vec<&ResidentSummary> = residents.iter().collect();
    list.sort_by_key(|resident| (resident.entry_date, resident.id));
    list
}

/// Display names of every resident of the tenant, also those who moved out (rule V4).
type Names = HashMap<ResidentId, String>;

async fn names(ctx: &InstanceCtx<Config>) -> Result<Names, ApiError> {
    Ok(ctx
        .residents()
        .list()
        .await?
        .into_iter()
        .map(|resident| (resident.id, resident.display_name))
        .collect())
}

fn name_of(names: &Names, id: ResidentId) -> String {
    names.get(&id).cloned().unwrap_or_default()
}

fn entry_view(entry: Entry, names: &Names) -> EntryView {
    EntryView {
        id: entry.id,
        kind: entry.kind,
        title: entry.title,
        amount_cents: entry.amount_cents,
        payer_id: entry.payer_id,
        payer_name: name_of(names, entry.payer_id),
        spent_on: entry.spent_on,
        split: entry.split,
        category: entry.category,
        shares: entry
            .shares
            .into_iter()
            .map(|share| ShareView {
                resident_id: share.resident_id,
                name: name_of(names, share.resident_id),
                amount_cents: share.amount_cents,
                weight: share.weight,
            })
            .collect(),
    }
}

/// Rules EX7 and EX8.
#[utoipa::path(
    get,
    path = "/expenses/overview",
    operation_id = "expensesOverview",
    responses(
        (status = 200, description = "Balances and settlement suggestions", body = Overview),
        (status = 403, description = "Not allowed", body = Problem),
    ),
    tag = "expenses"
)]
async fn overview(ctx: InstanceCtx<Config>) -> Result<ApiJson<Overview>, ApiError> {
    let names = names(&ctx).await?;
    let present: HashSet<ResidentId> = ctx
        .residents()
        .active_on(ctx.today())
        .await?
        .into_iter()
        .map(|resident| resident.id)
        .collect();
    let (flows, total_spent_cents) = {
        let mut conn = ctx.tx().await?;
        let flows = store::flows(&mut conn, ctx.instance_id()).await?;
        let total = store::total_spent(&mut conn, ctx.instance_id()).await?;
        (flows, total)
    };
    let balances = domain::balances(&flows);
    let settlements = domain::settle(&balances);
    Ok(ApiJson(Overview {
        currency: ctx.config().currency.clone(),
        total_spent_cents,
        balances: balances
            .iter()
            .filter(|balance| domain::listed(balance, present.contains(&balance.resident)))
            .map(|balance| BalanceView {
                resident_id: balance.resident,
                name: name_of(&names, balance.resident),
                moved_out: !present.contains(&balance.resident),
                balance_cents: balance.cents,
                paid_cents: balance.paid,
                share_cents: balance.share,
            })
            .collect(),
        settlements: settlements
            .iter()
            .map(|payment| SettlementView {
                from_id: payment.from,
                to_id: payment.to,
                amount_cents: payment.cents,
            })
            .collect(),
    }))
}

/// Rule EX11.
#[utoipa::path(
    get,
    path = "/expenses/entries",
    operation_id = "expensesListEntries",
    params(PageParams),
    responses(
        (status = 200, description = "One page of entries, newest first", body = Page<EntryView>),
        (status = 403, description = "Not allowed", body = Problem),
        (status = 422, description = "Invalid page or page_size", body = Problem),
    ),
    tag = "expenses"
)]
async fn list(
    ctx: InstanceCtx<Config>,
    page: PageParams,
) -> Result<ApiJson<Page<EntryView>>, ApiError> {
    let names = names(&ctx).await?;
    let (total, items) = {
        let mut conn = ctx.tx().await?;
        let total = store::count(&mut conn, ctx.instance_id()).await?;
        let items = store::list(&mut conn, ctx.instance_id(), page.limit(), page.offset()).await?;
        (total, items)
    };
    let items = items
        .into_iter()
        .map(|item| entry_view(item, &names))
        .collect();
    Ok(ApiJson(Page::new(
        items,
        page,
        u64::try_from(total).unwrap_or(0),
    )))
}

async fn resolve(ctx: &InstanceCtx<Config>, body: EntryBody) -> Result<domain::Draft, ApiError> {
    let residents = ctx.residents().list().await?;
    let ids: Vec<ResidentId> = ordered(&residents)
        .iter()
        .map(|resident| resident.id)
        .collect();
    Ok(domain::resolve(body.into_input(), &ids)?)
}

/// Rules EX1–EX6, EX9 and EX11.
#[utoipa::path(
    post,
    path = "/expenses/entries",
    operation_id = "expensesCreateEntry",
    request_body = EntryBody,
    responses(
        (status = 201, description = "The new entry", body = EntryView),
        (status = 409, description = "expenses_too_many_entries", body = Problem),
        (status = 422, description = "Invalid entry", body = Problem),
    ),
    tag = "expenses"
)]
async fn create(
    ctx: InstanceCtx<Config>,
    ApiJson(body): ApiJson<EntryBody>,
) -> Result<(StatusCode, ApiJson<EntryView>), ApiError> {
    let draft = resolve(&ctx, body).await?;
    let entry = {
        let mut conn = ctx.tx().await?;
        let (tenant, instance) = (ctx.tenant_id(), ctx.instance_id());
        if store::count(&mut conn, instance).await? >= MAX_ENTRIES {
            return Err(ExpensesError::TooManyEntries.into());
        }
        let id = store::insert(&mut conn, tenant, instance, &draft).await?;
        store::get(&mut conn, instance, id)
            .await?
            .ok_or_else(|| ApiError::internal("stored entry is missing"))?
    };
    ctx.audit("expenses.entry.created", Some(entry.id), Some(draft.payer))
        .await?;
    ctx.publish_data_changed();
    Ok((
        StatusCode::CREATED,
        ApiJson(entry_view(entry, &names(&ctx).await?)),
    ))
}

/// Rules EX1–EX6, EX9 and EX10.
#[utoipa::path(
    put,
    path = "/expenses/entries/{id}",
    operation_id = "expensesReplaceEntry",
    params(("id" = Uuid, Path, description = "Entry id")),
    request_body = EntryBody,
    responses(
        (status = 200, description = "The replaced entry", body = EntryView),
        (status = 404, description = "No such entry", body = Problem),
        (status = 422, description = "Invalid entry or a changed kind", body = Problem),
    ),
    tag = "expenses"
)]
async fn update(
    ctx: InstanceCtx<Config>,
    Path(id): Path<Uuid>,
    ApiJson(body): ApiJson<EntryBody>,
) -> Result<ApiJson<EntryView>, ApiError> {
    let existing = {
        let mut conn = ctx.tx().await?;
        store::get(&mut conn, ctx.instance_id(), id).await?
    }
    .ok_or_else(ApiError::not_found)?;
    if body.kind != existing.kind {
        return Err(ValidationErrors::single("kind", "not_allowed").into());
    }
    let draft = resolve(&ctx, body).await?;
    let entry = {
        let mut conn = ctx.tx().await?;
        let (tenant, instance) = (ctx.tenant_id(), ctx.instance_id());
        if !store::replace(&mut conn, tenant, instance, id, &draft).await? {
            return Err(ApiError::not_found());
        }
        store::get(&mut conn, instance, id)
            .await?
            .ok_or_else(|| ApiError::internal("stored entry is missing"))?
    };
    ctx.audit("expenses.entry.updated", Some(id), Some(draft.payer))
        .await?;
    ctx.publish_data_changed();
    Ok(ApiJson(entry_view(entry, &names(&ctx).await?)))
}

/// Rules EX9 and EX10.
#[utoipa::path(
    delete,
    path = "/expenses/entries/{id}",
    operation_id = "expensesDeleteEntry",
    params(("id" = Uuid, Path, description = "Entry id")),
    responses(
        (status = 204, description = "The entry is gone"),
        (status = 404, description = "No such entry", body = Problem),
    ),
    tag = "expenses"
)]
async fn remove(ctx: InstanceCtx<Config>, Path(id): Path<Uuid>) -> Result<StatusCode, ApiError> {
    let existing = {
        let mut conn = ctx.tx().await?;
        let existing = store::get(&mut conn, ctx.instance_id(), id).await?;
        if existing.is_some() {
            store::delete(&mut conn, ctx.instance_id(), id).await?;
        }
        existing
    }
    .ok_or_else(ApiError::not_found)?;
    ctx.audit("expenses.entry.deleted", Some(id), Some(existing.payer_id))
        .await?;
    ctx.publish_data_changed();
    Ok(StatusCode::NO_CONTENT)
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(overview, list, create, update, remove),
    components(schemas(
        Overview,
        BalanceView,
        SettlementView,
        EntryView,
        EntryBody,
        Share,
        ShareView,
        Weight,
        Kind,
        Split,
        Category
    ))
)]
struct Doc;

/// OpenAPI description of the module's routes.
#[must_use]
pub fn openapi() -> utoipa::openapi::OpenApi {
    <Doc as utoipa::OpenApi>::openapi()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_codes_carry_the_module_prefix() {
        ExpensesError::TooManyEntries.assert_code_prefix();
        assert_eq!(ExpensesError::TooManyEntries.status(), StatusCode::CONFLICT);
    }
}

// SPDX-License-Identifier: MIT

//! OpenAPI assembly (concept doc `api-conventions`).
//!
//! The specification is generated from code with `utoipa`; the committed
//! snapshot `backend/openapi.json` must equal `flur-server openapi` (CI diff,
//! and the snapshot test below). Areas append their `paths(...)` and
//! `schemas(...)` entries here.

use axum::Json;
use utoipa::OpenApi as _;
use utoipa::openapi::path::{Parameter, ParameterBuilder, ParameterIn};
use utoipa::openapi::schema::{ObjectBuilder, Type};
use utoipa::openapi::tag::TagBuilder;
use utoipa::openapi::{OpenApi, RefOr, Required};

use flur_core::auth::me;
use flur_core::instances::{HELPER_MOUNT, INSTANCE_MOUNT};
use flur_module_api::Problem;

use crate::health;

/// The API description.
#[derive(utoipa::OpenApi)]
#[openapi(
    info(
        title = "FLUR API",
        description = "Backend of FLUR, the shared-flat web app. Errors are RFC 7807 problem documents with a stable `code`.",
        license(name = "MIT", identifier = "MIT"),
    ),
    paths(
        health::health,
        health::ready,
        health::system,
        me::me,
        flur_core::tenants::admin::create_tenant,
        flur_core::tenants::admin::list_tenants,
        flur_core::tenants::admin::get_tenant,
        flur_core::tenants::admin::update_tenant,
        flur_core::tenants::admin::list_users,
        flur_core::tenants::admin::update_user,
        flur_core::tenants::audit::list_platform,
        flur_core::tenants::tenant::get,
        flur_core::tenants::tenant::update,
        flur_core::tenants::members::list,
        flur_core::tenants::members::update,
        flur_core::tenants::members::remove,
        flur_core::tenants::members::leave,
        flur_core::tenants::invitations::list,
        flur_core::tenants::invitations::create,
        flur_core::tenants::invitations::revoke,
        flur_core::tenants::invitations::registration,
        flur_core::tenants::invitations::accept,
        flur_core::tenants::audit::list_tenant,
        flur_core::instances::routes::list_module_types,
        flur_core::instances::routes::admin_list_module_types,
        flur_core::instances::routes::admin_get_module_type,
        flur_core::instances::routes::admin_patch_module_type,
        flur_core::instances::routes::list_instances,
        flur_core::instances::routes::get_instance,
        flur_core::instances::routes::create_instance,
        flur_core::instances::routes::update_instance,
        flur_core::instances::routes::delete_instance,
        flur_core::instances::secrets::list_secrets,
        flur_core::instances::secrets::put_secret,
        flur_core::instances::secrets::delete_secret,
        flur_core::views::get_tenant_view,
        flur_core::views::put_tenant_view,
        flur_core::views::get_my_view,
        flur_core::views::put_my_view,
        flur_core::views::delete_my_view,
        flur_core::residents::routes::list_residents,
        flur_core::residents::routes::move_in,
        flur_core::residents::routes::move_in_again,
        flur_core::residents::routes::move_out,
        flur_core::residents::routes::patch_resident,
        flur_core::residents::routes::update_stays,
        flur_core::kiosk::devices::list_devices,
        flur_core::kiosk::devices::create_device,
        flur_core::kiosk::devices::new_pairing_code,
        flur_core::kiosk::devices::revoke_device,
        flur_core::kiosk::pairing::pair,
        flur_core::kiosk::pairing::kiosk_me,
    ),
    components(schemas(
        Problem, health::Health, health::Ready, health::Checks, health::CheckStatus, health::SystemStatus, me::Me, me::MeUser, me::MeMembership,
        flur_core::tenants::TenantView,
        flur_core::tenants::tenant::TenantUpdate,
        flur_core::tenants::admin::TenantCreate,
        flur_core::tenants::admin::AdminTenantUpdate,
        flur_core::tenants::admin::AdminUserView,
        flur_core::tenants::admin::UserSearch,
        flur_core::tenants::admin::UserUpdate,
        flur_core::tenants::audit::AuditEventView,
        flur_core::tenants::members::MemberView,
        flur_core::tenants::members::MemberUpdate,
        flur_core::tenants::invitations::InvitationView,
        flur_core::tenants::invitations::InvitationStatus,
        flur_core::tenants::invitations::InvitationCreate,
        flur_core::tenants::invitations::CreatedInvitation,
        flur_core::tenants::invitations::NewResidentName,
        flur_core::tenants::invitations::Registration,
        flur_core::tenants::invitations::AcceptResult,
        flur_module_api::Page<flur_core::tenants::TenantView>,
        flur_module_api::Page<flur_core::tenants::admin::AdminUserView>,
        flur_module_api::Page<flur_core::tenants::audit::AuditEventView>,
        flur_module_api::Page<flur_core::tenants::invitations::InvitationView>,
        flur_core::instances::routes::ModuleTypeDto,
        flur_core::instances::routes::AdminModuleTypeDto,
        flur_core::instances::routes::PatchModuleType,
        flur_core::instances::routes::CreateInstance,
        flur_core::instances::routes::UpdateInstance,
        flur_core::instances::routes::DryRunOk,
        flur_core::instances::InstanceDto,
        flur_core::instances::secrets::SecretItem,
        flur_core::secrets::PutSecret,
        flur_core::views::ViewDto,
        flur_core::views::ViewSource,
        flur_core::views::ViewDocument,
        flur_core::views::ViewItem,
        flur_core::views::KioskSettings,
        flur_core::views::Size,
        flur_core::views::Layout,
        flur_core::views::Theme,
        flur_core::residents::routes::ResidentView,
        flur_core::residents::routes::ResidentPatch,
        flur_core::residents::routes::MoveInInput,
        flur_core::residents::routes::MoveOutInput,
        flur_core::residents::routes::MoveInAgainInput,
        flur_core::residents::routes::StayView,
        flur_core::residents::routes::StayInput,
        flur_core::residents::routes::StaysInput,
        flur_core::kiosk::devices::DeviceView,
        flur_core::kiosk::devices::DeviceStatus,
        flur_core::kiosk::devices::DeviceCreate,
        flur_core::kiosk::devices::PairingCode,
        flur_core::kiosk::devices::CreatedDevice,
        flur_core::kiosk::pairing::PairRequest,
        flur_core::kiosk::pairing::Paired,
        flur_core::kiosk::pairing::KioskMe,
    )),
    tags(
        (name = "operations", description = "Liveness and readiness"),
        (name = "me", description = "The authenticated caller"),
        (name = "admin", description = "Platform administration (global admins)"),
        (name = "tenants", description = "Flat, members and tenant administration"),
        (name = "invitations", description = "Invitation links (registration and accept)"),
        (name = "audit", description = "Audit trail"),
        (name = "instances", description = "Module types and module instances"),
        (name = "views", description = "Tenant view and personal views"),
        (name = "residents", description = "Residents"),
        (name = "kiosk", description = "Kiosk devices and pairing")
    )
)]
pub struct ApiDoc;

/// The OpenAPI documents of the module crates that have HTTP routes, by module type.
///
/// Module paths are relative: instance routes to the instance mount point,
/// config helpers (paths starting with `/helpers`) to the module type's helper
/// mount point (`flur_core::instances::{INSTANCE_MOUNT, HELPER_MOUNT}`).
fn module_docs() -> Vec<(&'static str, OpenApi)> {
    vec![
        ("transit", flur_module_transit::openapi()),
        ("mvg", flur_module_mvg::openapi()),
        ("weather", flur_module_weather::openapi()),
        ("shopping", flur_module_shopping::openapi()),
        ("chores", flur_module_chores::openapi()),
        ("calendar", flur_module_calendar::openapi()),
        ("expenses", flur_module_expenses::openapi()),
        ("analytics", flur_module_analytics::openapi()),
    ]
}

fn path_parameter(name: &str, description: &str) -> RefOr<Parameter> {
    RefOr::T(
        ParameterBuilder::new()
            .name(name)
            .parameter_in(ParameterIn::Path)
            .required(Required::True)
            .description(Some(description))
            .schema(Some(ObjectBuilder::new().schema_type(Type::String)))
            .build(),
    )
}

/// The full path of a module route in the API.
fn mounted_path(module_type: &str, relative: &str) -> String {
    match relative.strip_prefix("/helpers") {
        Some(rest) => format!(
            "/api/v1{}{rest}",
            HELPER_MOUNT.replace("{module_type}", module_type)
        ),
        None => format!("/api/v1{INSTANCE_MOUNT}{relative}"),
    }
}

/// Merges the module documents under their mount points: every operation gets
/// the module type as tag and the tenant (and instance) path parameters.
fn merge_modules(api: &mut OpenApi, docs: Vec<(&'static str, OpenApi)>) {
    for (module_type, doc) in docs {
        for (relative, mut item) in doc.paths.paths {
            let helper = relative.starts_with("/helpers");
            let operations = [
                &mut item.get,
                &mut item.put,
                &mut item.post,
                &mut item.delete,
                &mut item.options,
                &mut item.head,
                &mut item.patch,
                &mut item.trace,
            ];
            for operation in operations.into_iter().flatten() {
                operation.tags = Some(vec![module_type.to_owned()]);
                let parameters = operation.parameters.get_or_insert_with(Vec::new);
                parameters.insert(0, path_parameter("tenant_id", "The flat"));
                if !helper {
                    parameters.insert(1, path_parameter("instance_id", "The module instance"));
                }
            }
            api.paths
                .paths
                .insert(mounted_path(module_type, &relative), item);
        }
        if let Some(components) = doc.components {
            api.components
                .get_or_insert_with(Default::default)
                .schemas
                .extend(components.schemas);
        }
        api.tags.get_or_insert_with(Vec::new).push(
            TagBuilder::new()
                .name(module_type)
                .description(Some(format!(
                    "Routes of module type `{module_type}` (per instance, plus config helpers)"
                )))
                .build(),
        );
    }
}

/// The complete API description: the core routes plus the module routes.
#[must_use]
pub fn openapi() -> OpenApi {
    let mut api = ApiDoc::openapi();
    merge_modules(&mut api, module_docs());
    api
}

/// The specification as pretty-printed JSON (what `flur-server openapi` prints).
///
/// # Errors
/// Serialization failure (a bug).
pub fn spec_json() -> Result<String, serde_json::Error> {
    openapi().to_pretty_json()
}

/// `GET /api/v1/openapi.json`.
pub async fn serve() -> Json<OpenApi> {
    Json(openapi())
}

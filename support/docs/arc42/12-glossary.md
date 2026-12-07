# 12. Glossary

| Term | Meaning |
|---|---|
| **Flat / WG** | Shared flat (German *Wohngemeinschaft*); the tenant from a user's point of view. |
| **Tenant** | Isolation unit; all domain data belongs to exactly one tenant. |
| **User** | Person with an IdP login (`app_user`); may be a member of several tenants. Also the name of the role `member`. |
| **Global admin** | Operator role; derived from the IdP group `OIDC_ADMIN_GROUP`. |
| **Tenant admin** | Manages one flat (`membership.role = tenant_admin`). |
| **Kiosk** | Paired device (usually a wall tablet) of a tenant; its own principal and an actor equal to a user; recorded by device id. |
| **Principal** | Who makes a request: user or kiosk. |
| **Membership** | Link user ↔ tenant with role and optional resident. |
| **Resident** | Domain person with period of residence; does not need an account. |
| **Subject** | The resident an action concerns; recorded in the audit event, never a permission. |
| **Actor** | Whoever uses the flat in a request: a user (with their linked resident) or a kiosk. All actors have the same rights for `Read` and `Act`; they differ in the audit trail and in what the context already tells a module. |
| **Action** | Kind of request for authorization: `Read`, `Act`, `Manage`, `Platform`. |
| **Module type** | Compiled-in feature, e.g. `mvg`; has a configuration schema. |
| **Module instance** | Use of a module type in a tenant with name, configuration and own data. |
| **Configuration** | Typed settings of an instance; JSON in the API, form or YAML in the UI. |
| **Secret** | Encrypted, named value of one module instance (a password, say); declared by the module type, write-only, never part of a configuration. |
| **View** | Widgets placed on the grid of a layout: tenant view (layout `kiosk`, default) or personal view (layout `phone` or `desktop`). |
| **Widget** | Rendering of a module instance in a view. |
| **Catch-up** | Completing a chore after its period ended, within the configured grace days. |
| **Hook** | Core-defined extension point through which modules react to core events. |
| **Thin event** | Realtime message without domain data, only type and IDs; triggers a re-fetch. |
| **Job lease** | Time-limited lock in Postgres so a scheduled job runs on one instance only. |
| **GUC** | Postgres session setting (`app.tenant_id`) read by RLS policies. |
| **BFF** | Backend for frontend: the Next.js server part that holds sessions and forwards to the API. |
| **Design token** | Named design value (color, spacing, font size); the only allowed source for styling. |
| **Message catalog** | JSON file with UI texts per locale and area/module. |

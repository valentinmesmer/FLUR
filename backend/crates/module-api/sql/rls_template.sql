-- SPDX-License-Identifier: MIT
--
-- Template for the tables of a module (rules MS5, M1, M6 in the concept docs
-- `module-system` and `multi-tenancy`).
--
-- Copy into the module's migration (`backend/modules/<type>/migrations/
-- <YYYYMMDDHHMMSS>_<name>.sql`) and replace the placeholders:
--   <type>    the module type, e.g. mvg
--   <entity>  the table suffix, e.g. assignment
--
-- Rules:
--   * the table is named m_<type>_<entity>;
--   * it carries tenant_id and a composite foreign key to module_instance, so
--     deleting an instance deletes its data and no row can point at another
--     tenant's instance;
--   * FORCE ROW LEVEL SECURITY with the policy below; access happens only
--     through the request transaction (TenantCtx::tx), never with a hand-written
--     `WHERE tenant_id = ...`;
--   * the application role flur_app needs no extra grants here: they are
--     re-applied by the core after every migration run.

create table m_<type>_<entity> (
  id           uuid primary key default gen_random_uuid(),
  tenant_id    uuid not null,
  instance_id  uuid not null,
  -- … module columns …
  created_at   timestamptz not null default now(),
  unique (tenant_id, id),
  foreign key (tenant_id, instance_id)
    references module_instance (tenant_id, id) on delete cascade
);

create index on m_<type>_<entity> (tenant_id, instance_id);

alter table m_<type>_<entity> enable row level security;
alter table m_<type>_<entity> force row level security;

create policy tenant_isolation on m_<type>_<entity>
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

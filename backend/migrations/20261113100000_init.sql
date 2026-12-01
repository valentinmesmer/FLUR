-- SPDX-License-Identifier: MIT OR Apache-2.0
--
-- Initial schema (concept docs multi-tenancy, identity-and-onboarding, kiosk, audit-log,
-- module-system, secrets, views, residents).
--
-- Platform tables (`app_user`, `tenant`, `membership`, `invitation`, `kiosk_device`,
-- `job_lease`, `platform_module_type`) are read before a tenant context exists and carry no
-- RLS; the core repositories filter them explicitly. Domain tables carry `tenant_id`, ENABLE +
-- FORCE row-level security and the `tenant_isolation` policy (rule M1); they are accessed only
-- through the request transaction.

create table app_user (
  id            uuid primary key default gen_random_uuid(),
  oidc_sub      text not null unique,
  email         text,
  display_name  text,
  locale        text,
  disabled_at   timestamptz,
  created_at    timestamptz not null default now(),
  last_login_at timestamptz
);

create table tenant (
  id          uuid primary key default gen_random_uuid(),
  slug        text not null unique check (slug ~ '^[a-z0-9-]{3,40}$'),
  name        text not null,
  timezone    text not null,
  locale      text not null default 'de',
  created_at  timestamptz not null default now(),
  archived_at timestamptz
);

create type tenant_role as enum ('tenant_admin', 'member');

create table resident (
  id          uuid primary key default gen_random_uuid(),
  tenant_id   uuid not null references tenant (id) on delete cascade,
  first_name  text not null check (length(trim(first_name)) > 0),
  last_name   text not null check (length(trim(last_name)) > 0),
  nickname    text,
  birth_date  date,
  entry_date  date not null,
  exit_date   date,                                  -- exclusive
  unique (tenant_id, id),
  check (exit_date is null or exit_date >= entry_date)
);

alter table resident enable row level security;
alter table resident force row level security;
create policy tenant_isolation on resident
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

create table membership (
  tenant_id   uuid not null references tenant (id) on delete cascade,
  user_id     uuid not null references app_user (id) on delete cascade,
  role        tenant_role not null default 'member',
  -- The residency link of a login (ADR-018): one resident per membership in a tenant.
  resident_id uuid,
  joined_at   timestamptz not null default now(),
  primary key (tenant_id, user_id),
  foreign key (tenant_id, resident_id) references resident (tenant_id, id)
);

create unique index membership_resident_unique
  on membership (tenant_id, resident_id) where resident_id is not null;
create index membership_user_idx on membership (user_id);

create table invitation (
  id          uuid primary key default gen_random_uuid(),
  tenant_id   uuid not null references tenant (id) on delete cascade,
  token_hash  bytea not null unique,                 -- SHA-256 only (rule I1)
  role        tenant_role not null default 'member',
  email       text not null,                         -- lowercased, only this account may accept
  resident_id uuid not null,
  created_by  uuid not null references app_user (id),
  created_at  timestamptz not null default now(),
  expires_at  timestamptz not null,
  used_at     timestamptz,                           -- single use (rule I2)
  revoked_at  timestamptz,
  foreign key (tenant_id, resident_id) references resident (tenant_id, id)
);

create index invitation_tenant_idx on invitation (tenant_id, created_at desc);

create table kiosk_device (
  id                 uuid primary key default gen_random_uuid(),
  tenant_id          uuid not null references tenant (id) on delete cascade,
  name               text not null,
  token_hash         bytea unique,
  pairing_code_hash  bytea unique,
  pairing_expires_at timestamptz,
  created_by         uuid not null references app_user (id),
  created_at         timestamptz not null default now(),
  paired_at          timestamptz,
  last_seen_at       timestamptz,
  revoked_at         timestamptz
);

create index kiosk_device_tenant_idx on kiosk_device (tenant_id);

-- Job leases (concept doc scheduled-jobs).
create table job_lease (
  job_name     text primary key,
  locked_until timestamptz not null,
  locked_by    text not null,
  last_run_at  timestamptz
);

-- Which compiled-in module types the platform operator enabled. Rows are upserted at startup;
-- existing flags are kept.
create table platform_module_type (
  module_type text primary key check (module_type ~ '^[a-z][a-z0-9_]*$'),
  enabled     boolean not null default true
);

-- Audit trail. Tenant events (`tenant_id` set) are visible and writable only inside that
-- tenant's transaction; platform events (`tenant_id is null`) only when no tenant is set, so a
-- tenant-scoped request can never read or forge platform events and vice versa.
create table audit_event (
  id          bigint generated always as identity primary key,
  tenant_id   uuid references tenant (id) on delete cascade,
  actor_type  text not null check (actor_type in ('user', 'kiosk', 'system')),
  actor_id    uuid,
  actor_role  text not null
    check (actor_role in ('global_admin', 'tenant_admin', 'member', 'kiosk', 'system')),
  subject_id  uuid,
  action      text not null check (action ~ '^[a-z0-9_]+\.[a-z0-9_]+\.[a-z0-9_]+$'),
  instance_id uuid,
  entity_id   uuid,
  created_at  timestamptz not null default now()
);

create index audit_event_tenant_created_idx on audit_event (tenant_id, created_at desc);

alter table audit_event enable row level security;
alter table audit_event force row level security;

create policy tenant_isolation on audit_event
  using (
    tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid
    or (tenant_id is null and nullif(current_setting('app.tenant_id', true), '') is null)
  )
  with check (
    tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid
    or (tenant_id is null and nullif(current_setting('app.tenant_id', true), '') is null)
  );

create table module_instance (
  id             uuid primary key default gen_random_uuid(),
  tenant_id      uuid not null references tenant (id) on delete cascade,
  module_type    text not null references platform_module_type (module_type),
  name           text not null check (char_length(name) between 1 and 60),
  enabled        boolean not null default true,
  config         jsonb not null,
  config_version int not null check (config_version >= 1),
  created_at     timestamptz not null default now(),
  updated_at     timestamptz not null default now(),
  unique (tenant_id, id),
  unique (tenant_id, name)
);

create index module_instance_type_idx on module_instance (tenant_id, module_type);

alter table module_instance enable row level security;
alter table module_instance force row level security;
create policy tenant_isolation on module_instance
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

create table instance_secret (
  tenant_id   uuid not null,
  instance_id uuid not null,
  name        text not null check (name ~ '^[a-z][a-z0-9_]{0,31}$'),
  nonce       bytea not null check (octet_length(nonce) = 24),
  ciphertext  bytea not null,
  updated_at  timestamptz not null default now(),
  primary key (instance_id, name),
  foreign key (tenant_id, instance_id)
    references module_instance (tenant_id, id) on delete cascade
);

alter table instance_secret enable row level security;
alter table instance_secret force row level security;
create policy tenant_isolation on instance_secret
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

create table view_layout (
  id         uuid primary key default gen_random_uuid(),
  tenant_id  uuid not null references tenant (id) on delete cascade,
  user_id    uuid references app_user (id) on delete cascade, -- null = tenant view
  document   jsonb not null default '{"items":[]}',
  updated_at timestamptz not null default now()
);

create unique index view_layout_tenant on view_layout (tenant_id) where user_id is null;
create unique index view_layout_user on view_layout (tenant_id, user_id) where user_id is not null;

alter table view_layout enable row level security;
alter table view_layout force row level security;
create policy tenant_isolation on view_layout
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

-- Grants for the application role (rule M5). Default privileges of the bootstrap
-- (support/dev/postgres/init-roles.sh) already cover DML; stated explicitly so they do not
-- depend on it, and the audit trail is narrowed to append/prune. The role may be absent on
-- databases used by a single role only (single-role test databases).
do $$
begin
  if exists (select from pg_roles where rolname = 'flur_app') then
    grant select, insert, update, delete on
      app_user, tenant, membership, invitation, kiosk_device, job_lease, platform_module_type,
      resident, module_instance, instance_secret, view_layout to flur_app;
    grant select, insert, delete on audit_event to flur_app;
    revoke update on audit_event from flur_app;
    grant usage, select on all sequences in schema public to flur_app;
  end if;
end
$$;

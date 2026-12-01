-- SPDX-License-Identifier: MIT OR Apache-2.0
--
-- Module `calendar` (concept doc `module-calendar`): the entries people create, one row each.
-- Derived kinds (birthdays) are not stored. `kind` is plain text checked by the application, so a
-- new stored kind needs no migration.
--
-- A series is the rule of a repeating entry (rules CA11-CA13); every occurrence is an ordinary row
-- of `m_calendar_entry` that points at it.

create table m_calendar_series (
  id             uuid primary key default gen_random_uuid(),
  tenant_id      uuid not null,
  instance_id    uuid not null,
  frequency      text not null check (frequency in ('daily', 'weekly', 'monthly')),
  interval_count smallint not null check (interval_count between 1 and 30),
  until          date,
  created_at     timestamptz not null default now(),
  unique (tenant_id, id),
  foreign key (tenant_id, instance_id)
    references module_instance (tenant_id, id) on delete cascade
);

alter table m_calendar_series enable row level security;
alter table m_calendar_series force row level security;

create policy tenant_isolation on m_calendar_series
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

create table m_calendar_entry (
  id          uuid primary key default gen_random_uuid(),
  tenant_id   uuid not null,
  instance_id uuid not null,
  kind        text not null,
  title       text,
  starts_on   date not null,
  ends_on     date not null,
  resident_id uuid,
  done_on     date,
  series_id   uuid,
  created_at  timestamptz not null default now(),
  unique (tenant_id, id),
  check (ends_on >= starts_on),
  foreign key (tenant_id, instance_id)
    references module_instance (tenant_id, id) on delete cascade,
  foreign key (tenant_id, series_id)
    references m_calendar_series (tenant_id, id) on delete cascade
);

create index on m_calendar_entry (tenant_id, instance_id, starts_on);
create index on m_calendar_entry (tenant_id, series_id, starts_on) where series_id is not null;

alter table m_calendar_entry enable row level security;
alter table m_calendar_entry force row level security;

create policy tenant_isolation on m_calendar_entry
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

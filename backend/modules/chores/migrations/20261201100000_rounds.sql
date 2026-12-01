-- SPDX-License-Identifier: MIT OR Apache-2.0
--
-- Module `chores` (concept doc `module-chores`): the dates of every materialized round, also of
-- rounds in which nothing was handed out, so a change of the rhythm cannot move them. Rounds
-- stored before this table exist only through their assignments; the module reads both.

create table m_chores_round (
  id           uuid primary key default gen_random_uuid(),
  tenant_id    uuid not null,
  instance_id  uuid not null,
  period_start date not null,
  period_end   date not null,
  created_at   timestamptz not null default now(),
  unique (tenant_id, id),
  unique (instance_id, period_start),
  check (period_end > period_start),
  foreign key (tenant_id, instance_id)
    references module_instance (tenant_id, id) on delete cascade
);

create index on m_chores_round (tenant_id, instance_id, period_start);

alter table m_chores_round enable row level security;
alter table m_chores_round force row level security;

create policy tenant_isolation on m_chores_round
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

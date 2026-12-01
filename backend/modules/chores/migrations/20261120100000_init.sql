-- SPDX-License-Identifier: MIT OR Apache-2.0
--
-- Module `chores` (concept doc `module-chores`): one row per task and round, handed to one
-- resident. The plan itself (tasks, rhythm) is the instance config. Rounds are materialized on
-- first read so that past rounds stay as they were when the flat or the config changes.

create table m_chores_assignment (
  id           uuid primary key default gen_random_uuid(),
  tenant_id    uuid not null,
  instance_id  uuid not null,
  task_key     text not null,
  period_start date not null,
  period_end   date not null,
  resident_id  uuid not null,
  done_on      date,
  done_at      timestamptz,
  created_at   timestamptz not null default now(),
  unique (tenant_id, id),
  unique (instance_id, task_key, period_start),
  check (period_end > period_start),
  check ((done_on is null) = (done_at is null)),
  foreign key (tenant_id, instance_id)
    references module_instance (tenant_id, id) on delete cascade
);

create index on m_chores_assignment (tenant_id, instance_id, period_start);

alter table m_chores_assignment enable row level security;
alter table m_chores_assignment force row level security;

create policy tenant_isolation on m_chores_assignment
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

-- SPDX-License-Identifier: MIT
--
-- Module `shopping` (concept doc `module-shopping`): the items of the shopping lists, one row each.
-- `done_on` is the day an item was ticked off; an item ticked on an earlier day is removed with
-- the next change. `bought_by` is the resident that ticked it off, `null` for a kiosk or an
-- unlinked user.

create table m_shopping_item (
  id          uuid primary key default gen_random_uuid(),
  tenant_id   uuid not null,
  instance_id uuid not null,
  name        text not null check (char_length(name) between 1 and 100),
  done_on     date,
  bought_by   uuid,
  created_at  timestamptz not null default now(),
  unique (tenant_id, id),
  foreign key (tenant_id, instance_id)
    references module_instance (tenant_id, id) on delete cascade
);

create index on m_shopping_item (tenant_id, instance_id, created_at);

alter table m_shopping_item enable row level security;
alter table m_shopping_item force row level security;

create policy tenant_isolation on m_shopping_item
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

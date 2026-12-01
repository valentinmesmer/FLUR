-- SPDX-License-Identifier: MIT OR Apache-2.0
--
-- Module `expenses` (concept doc `module-expenses`): one row per entry (expense, income or
-- transfer) and one row per share of a resident. `kind`, `split` and `category` are plain text
-- checked by the application, so a new kind, split or category needs no migration. A share keeps
-- its `weight` for split by shares, so the dialog can reopen in that mode. No foreign key to
-- residents (modules do not depend on core tables). Balances are computed per request, nothing
-- is stored that could drift.

create table m_expenses_entry (
  id           uuid primary key default gen_random_uuid(),
  tenant_id    uuid not null,
  instance_id  uuid not null,
  kind         text not null,
  title        text,
  amount_cents bigint not null check (amount_cents > 0),
  payer_id     uuid not null,
  spent_on     date not null,
  split        text not null,
  category     text,
  created_at   timestamptz not null default now(),
  updated_at   timestamptz not null default now(),
  unique (tenant_id, id),
  foreign key (tenant_id, instance_id)
    references module_instance (tenant_id, id) on delete cascade
);

create index on m_expenses_entry (tenant_id, instance_id, spent_on desc);

alter table m_expenses_entry enable row level security;
alter table m_expenses_entry force row level security;

create policy tenant_isolation on m_expenses_entry
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

create table m_expenses_share (
  tenant_id    uuid not null,
  entry_id     uuid not null,
  resident_id  uuid not null,
  amount_cents bigint not null check (amount_cents >= 0),
  weight       integer check (weight is null or weight between 1 and 100),
  primary key (entry_id, resident_id),
  foreign key (tenant_id, entry_id)
    references m_expenses_entry (tenant_id, id) on delete cascade
);

alter table m_expenses_share enable row level security;
alter table m_expenses_share force row level security;

create policy tenant_isolation on m_expenses_share
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

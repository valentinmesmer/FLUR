-- SPDX-License-Identifier: MIT
--
-- Release migration: the Bring! and clock modules are gone, views have one document per layout,
-- residents have several stays, and an invitation may grant access without a resident.
--
-- FORCE RLS hides every row from the table owner (no tenant GUC in a migration): it is lifted on
-- the tables that are converted below and restored at the end.
alter table module_instance no force row level security;
alter table view_layout no force row level security;
alter table resident no force row level security;

-- 1. Removed module types: their instances (secrets and module tables cascade), their widgets in
--    every stored view, and the platform rows.
update view_layout set document = jsonb_set(document, '{items}', coalesce((
  select jsonb_agg(item order by ord)
  from jsonb_array_elements(document->'items') with ordinality as t (item, ord)
  where (item->>'instance_id')::uuid not in (
    select id from module_instance where module_type in ('bring', 'clock'))), '[]'::jsonb));
delete from module_instance where module_type in ('bring', 'clock');
delete from platform_module_type where module_type in ('bring', 'clock');
alter table module_instance force row level security;

-- 2. View layouts
alter table view_layout add column layout text;
update view_layout set layout = case when user_id is null then 'kiosk' else 'desktop' end;
alter table view_layout alter column layout set not null;
alter table view_layout add constraint view_layout_layout check (
  (user_id is null and layout = 'kiosk') or (user_id is not null and layout in ('phone', 'desktop'))
);

drop index view_layout_tenant;
drop index view_layout_user;
create unique index view_layout_tenant on view_layout (tenant_id, layout) where user_id is null;
create unique index view_layout_user on view_layout (tenant_id, user_id, layout) where user_id is not null;

-- Old size names to `<w>x<h>`; a missing size was the medium one.
update view_layout set document = jsonb_set(document, '{items}', coalesce((
  select jsonb_agg(jsonb_set(item, '{size}', to_jsonb(
    case coalesce(item->>'size', 'medium')
      when 'small' then '1x1'
      when 'medium' then '2x1'
      when 'wide' then '4x1'
      when 'large' then '2x2'
      when 'full' then '4x2'
      else item->>'size'
    end)) order by ord)
  from jsonb_array_elements(document->'items') with ordinality as t (item, ord)), '[]'::jsonb));

-- A document with any widget without a position is stacked in one column, in its order.
update view_layout set document = jsonb_set(document, '{items}', coalesce((
  select jsonb_agg(item || jsonb_build_object('col', 0, 'row', start_row) order by ord)
  from (
    select item, ord,
           coalesce(sum(height) over (order by ord rows between unbounded preceding and 1 preceding), 0) as start_row
    from (
      select item, ord, split_part(item->>'size', 'x', 2)::int as height
      from jsonb_array_elements(document->'items') with ordinality as t (item, ord)
    ) sized
  ) stacked), '[]'::jsonb))
where exists (
  select 1 from jsonb_array_elements(document->'items') item where not (item ? 'col' and item ? 'row')
);

-- 3. Residencies: each stay is one row `[entry_date, exit_date)`.
create table residency (
  id          uuid primary key default gen_random_uuid(),
  tenant_id   uuid not null references tenant (id) on delete cascade,
  resident_id uuid not null,
  entry_date  date not null,
  exit_date   date,                                  -- exclusive
  foreign key (tenant_id, resident_id) references resident (tenant_id, id) on delete cascade,
  check (exit_date is null or exit_date >= entry_date)
);

create index residency_resident on residency (tenant_id, resident_id, entry_date);
-- At most one open stay per resident.
create unique index residency_open on residency (tenant_id, resident_id) where exit_date is null;

-- Copy the stays before RLS is switched on for the new table (the owner would be blocked by it).
insert into residency (tenant_id, resident_id, entry_date, exit_date)
  select tenant_id, id, entry_date, exit_date from resident;

alter table residency enable row level security;
alter table residency force row level security;
create policy tenant_isolation on residency
  using      (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid);

alter table resident drop column entry_date, drop column exit_date;

do $$
begin
  if exists (select from pg_roles where rolname = 'flur_app') then
    grant select, insert, update, delete on residency to flur_app;
  end if;
end
$$;

-- 4. Invitations without a resident (tenant admin only, enforced by the API).
alter table invitation alter column resident_id drop not null;

alter table view_layout force row level security;
alter table resident force row level security;

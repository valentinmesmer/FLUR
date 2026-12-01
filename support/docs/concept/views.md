# Views

Design notes for what is shown where. Code: `backend/crates/core/src/views/` (*implemented*), `frontend/components/view/` (*implemented*). Related: [module-system](module-system.md), [kiosk](kiosk.md).

## Mental model

| View | Edited by | Shown to |
|---|---|---|
| **Tenant view = kiosk view** (exactly one per tenant) | tenant admin (*Administration → Kiosk view*, the only view admins manage) | kiosk devices; default for users without a personal view |
| **Personal view** (at most one per user and tenant) | each user for themselves (*My profile*, section "My overview") | only that user |

A new user has no personal view and sees the kiosk view. Saving a personal view copies it once; from then on the two are independent (admin edits of the kiosk view do not touch personal views, and personal edits never touch the kiosk view). "Reset to default" deletes the personal view.

## View document

```json
{
  "items": [
    { "instance_id": "3f2c…", "size": "2x1", "col": 1, "row": 0 },
    { "instance_id": "91ab…", "size": "1x1", "col": 3, "row": 1 }
  ],
  "kiosk": { "theme": "auto", "dark_from": "22:00", "dark_to": "06:00" }
}
```

`items` are the widgets of the home screen, each in a `size` (`<width>x<height>` in cells: `1x1`, `2x1`, `3x1`, `4x1`, `1x2`, `2x2`, `3x2`, `4x2`; the pre-1.0 names `small`, `medium`, `wide`, `large`, `full` still read as `1x1`, `2x1`, `4x1`, `2x2`, `4x2`) the module offers (default `2x1`), at an optional free position on the four-column grid (`col` 0–3 and `row`, only together; `incomplete`, `invalid` when outside the grid, `overlap` when two widgets share a cell). Without a position the frontend places the widget in the first free spot after the others, so older documents keep their row-by-row order. `kiosk` exists only in the tenant view (`theme`: `auto` | `light` | `dark`; times in tenant time zone).

```sql
create table view_layout (
  id         uuid primary key default gen_random_uuid(),
  tenant_id  uuid not null references tenant on delete cascade,
  user_id    uuid references app_user on delete cascade,     -- null = tenant view
  document   jsonb not null default '{"items":[]}',
  updated_at timestamptz not null default now()
);
create unique index view_layout_tenant on view_layout (tenant_id) where user_id is null;
create unique index view_layout_user   on view_layout (tenant_id, user_id) where user_id is not null;
-- FORCE RLS
```

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/tenants/{t}/views/tenant` | Read |
| PUT | `/tenants/{t}/views/tenant` | Manage |
| GET | `/tenants/{t}/views/me` | Read (user) – personal view or tenant view, `source: personal \| tenant` |
| PUT/DELETE | `/tenants/{t}/views/me` | user only (kiosk 403) |

Responses are `{source: tenant | personal, document, skipped, updated_at}`:

- `skipped` lists the items whose instance is disabled or unavailable: they stay in the document but are not rendered (V2, V4).
- `updated_at` (null while the tenant never saved a view) lets the editor mark instances created later as *newly available* (V3, V6): `instance.created_at > view.updated_at`.
- `kiosk` is returned only in the tenant view and only to tenant readers that may use it: `GET /views/tenant` (always, with defaults `auto`, `22:00`, `06:00` when never saved) and the kiosk's `GET /views/me`. Users never see it in `/views/me`, so the document they edit can be saved back unchanged. Saving the tenant view without `kiosk` keeps the stored settings.
- `GET /views/me` by a kiosk answers the tenant view; `PUT`/`DELETE /views/me` by a kiosk are `403 forbidden` (R5: the endpoint needs a user).
- Validation errors (`422`) use the paths `items[i].instance_id` with `unknown_instance` (unknown here, including instances of another tenant; V3), `instance_disabled` (V1), `duplicate` (V7), `too_many` (more than 100 items, path `items`), and `kiosk` / `not_allowed` (personal view), `kiosk.dark_from|dark_to` / `invalid` (not `HH:MM`). Deleting an instance also removes it from all documents (V5).
- A disabled instance cannot be newly added, but a document that already contains it can be saved again (otherwise the editor could not save after a disable).
- `view.changed` (`{scope: tenant}`) is published after the commit when the tenant view changes; personal changes announce nothing. Writes are audited as `views.view.updated|deleted`.

## Rules

1. **V1** Items reference only enabled instances of the same tenant; each instance at most once.
2. **V2** Disabled instances are skipped when rendering but kept in the document; deleted instances are removed from all documents in the same transaction.
3. **V3** New instances do not appear automatically in personal views; the editor shows them as "newly available".
4. **V4** A widget opens its detail view on a tap, in every size; there is no collapsed state.
5. **V5** One editor component serves both view kinds. From `sm` the editor *is* the home screen grid: every widget shows its real content in its size, and can be picked up anywhere (long press on touch, drag with the mouse, Space and arrow keys) and dropped in any cell, with the size picker on its lower edge and a remove badge on its corner. Widgets in the way move down while one is held and slide to their new places (see *Responsive layout*); a gallery dialog adds widgets (one tap on a module's size). Sizes are only those the module offers (`defineModule({ sizes })`), drawn as to-scale outlines like a phone's widget gallery; a stored size the module does not offer falls back to the smallest it offers, and a new item starts with medium if offered. Below `sm` the same editor shows a list instead (see *Editing on the phone*).

## Responsive layout

One document, one grid, one breakpoint. The stored layout is the four-column grid; what changes with the screen is only how much of it is shown.

| Screen | Width | Home screen and kiosk | Editor |
| --- | --- | --- | --- |
| Phone, portrait | below `sm` (40 rem) | two columns: a widget one cell wide takes one, wider ones both, in reading order (top to bottom, left to right on the grid; a later small widget may fill a free half); two rows high where the size is | an ordered list: order, size, add, remove |
| Tablet, portrait | `sm` and up | the grid, four columns (cells about 150 px wide) | the grid editor |
| Tablet landscape, desktop, kiosk | wider | the grid, as designed | the grid editor |

* The grid editor and the home screen use the same grid (four columns, 11 rem rows, 1 rem gap), so a widget has the same size in both. The tile content adapts to the space it has (lists show as many rows as fit), not to the device.
* **Moving**: the widget is picked up anywhere (mouse: drag; touch: long press, the page still scrolls before; keyboard: Space, arrow keys move one cell, Space drops, Escape cancels). The cell under its top-left corner is the target, clamped to the columns. Widgets that would overlap it move down, in reading order and just far enough, and may push the ones below them in turn; the others stay. This is shown live, and a drop commits exactly that layout. Empty cells stay empty (a small widget can stand alone in its row).
* **Resizing** grows or shrinks a widget in place and pushes the same way.
* **Removing** leaves a gap; nothing moves up.
* **New widgets** go to the first free spot after the lowest widget.
* A document without positions flows row by row; the editor writes positions for all widgets on the first change.

## Editing on the phone

Below `sm` both view kinds can be edited, with fewer options (*implemented*). A hint says so.

* A flat list of the placed widgets in reading order, rows separated by hairlines: name (badge "ausgeschaltet" for an inactive instance), up and down, the size (only the module's sizes; left out if there is one) and remove. Adding uses the same gallery.
* **Order**: up and down swap a widget with its neighbour and lay all widgets out anew, row by row (as a document without positions). The reading order is then exactly the list order, but positions and free cells chosen on the grid are lost. Moving to a neighbour's cell (as dragging does) cannot guarantee the order for mixed widths.
* **Size** and **remove** behave as on the grid: positions stay, and a widget that grows pushes others down, which can change the reading order.
* Free positions can only be chosen from `sm`.
* The list order is approximate for the phone home screen: there a small widget can still move up beside an earlier small one.

## Golden test cases

| # | Given | Expected |
|---|---|---|
| V1 | user without personal view | `GET /views/me` → tenant view, `source: tenant` |
| V2 | user customizes | copy stored, `source: personal`; tenant view unchanged |
| V3 | item references an instance of another tenant | 422 |
| V4 | instance disabled | skipped in rendering, item kept; visible again after re-enabling |
| V5 | instance deleted | removed from all views |
| V6 | new instance created | not in personal views; editor marks it new |
| V7 | same instance twice | 422 |

## Source map (*implemented*)

| Topic | Path |
|---|---|
| API, storage | `backend/crates/core/src/views/mod.rs` |
| Pure rules V1–V3, V7, kiosk validation | `backend/crates/core/src/views/domain.rs` |
| Home screen (grid, detail view, per-widget error boundary, skips disabled/unavailable/unknown), used by dashboard and kiosk | `frontend/components/view/{HomeScreen,Dashboard,WidgetBoundary}.tsx`, `frontend/app/kiosk/view/KioskView.tsx` |
| Personal view (*implemented*, T24): the profile page `app/t/[slug]/profile` embeds the editor with `kind="personal"` | `frontend/components/profile/ProfileView.tsx` |
| Editor (grid with dnd-kit and keyboard support, ordered list on the phone, add/remove, size picker, "new" marker, kiosk theme for the tenant view, reset for personal) | `frontend/components/view/{ViewEditor,LayoutCanvas,LayoutList,WidgetGallery,SizePicker,TenantViewAdmin}.tsx`, `frontend/components/view/view-model.ts`; pages `app/t/[slug]/admin/view`; tests `view.test.tsx`, `size.test.tsx`, `ViewEditor.test.tsx` |

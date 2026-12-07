# Views

Design notes for what is shown where. Code: `backend/crates/core/src/views/` (*implemented*), `frontend/components/view/` (*implemented*). Related: [module-system](module-system.md), [kiosk](kiosk.md).

## Mental model

A view is stored once per **layout**: the arrangement of widgets on the grid of one kind of screen.

| Layout | Grid | For | Edited by |
|---|---|---|---|
| `kiosk` (the **tenant view**, exactly one per tenant) | 4 columns | kiosk devices; the start for every personal view | tenant admin (*Administration → Kiosk view*, the only view admins manage) |
| `phone` (**personal view**, at most one per user and tenant) | 2 columns | the person's phone (screen below `sm`, 40 rem) | each user for themselves (*My profile*, section "My overview"), on a phone |
| `desktop` (**personal view**, at most one per user and tenant) | 4 columns | the person's computer or tablet (`sm` and up) | each user for themselves, on a computer or tablet |

The editor always edits the layout of the device it runs on; there is no way to edit the phone layout from a computer. A person without a personal view for the device sees the tenant view, laid out on the device's grid (see *Responsive layout*). Saving a personal view copies it once; from then on the layouts are independent (admin edits of the kiosk view touch no personal view, and personal edits never touch the kiosk view or the person's other layout). "Reset to default" deletes the personal view of the current layout only.

A further kiosk layout (say, tablet portrait next to landscape) is one more `Layout` variant in the backend (`columns()`, `as_str()`, the check constraint on `view_layout.layout`) and a path value `/views/tenant/{layout}`; nothing else in the model changes.

## View document

```json
{
  "items": [
    { "instance_id": "3f2c…", "size": "2x1", "col": 0, "row": 0 },
    { "instance_id": "91ab…", "size": "1x1", "col": 3, "row": 1 }
  ],
  "kiosk": { "theme": "auto", "dark_from": "22:00", "dark_to": "06:00" }
}
```

`items` are the widgets of the home screen, each in a `size` (`<width>x<height>` in cells: `1x1`, `2x1`, `3x1`, `4x1`, `1x2`, `2x2`, `3x2`, `4x2`; default `2x1`) the module offers, at a position on the grid of the layout (`col` from 0 to the layout's columns minus one, `row`, both required). A widget has to lie inside the grid (`invalid`: on a phone only sizes up to two wide) and may not overlap another (`overlap`). `kiosk` exists only in the `kiosk` layout (`theme`: `auto` | `light` | `dark`; times in tenant time zone).

```sql
create table view_layout (
  id         uuid primary key default gen_random_uuid(),
  tenant_id  uuid not null references tenant on delete cascade,
  user_id    uuid references app_user on delete cascade,     -- null = tenant view
  layout     text not null,                                  -- 'kiosk' for the tenant view, 'phone' | 'desktop' for personal ones
  document   jsonb not null default '{"items":[]}',
  updated_at timestamptz not null default now()
);
create unique index view_layout_tenant on view_layout (tenant_id, layout) where user_id is null;
create unique index view_layout_user   on view_layout (tenant_id, user_id, layout) where user_id is not null;
-- FORCE RLS
```

## Endpoints

| Method | Path | Action |
|---|---|---|
| GET | `/tenants/{t}/views/tenant/{layout}` | Read (`layout` = `kiosk`; anything else 404) |
| PUT | `/tenants/{t}/views/tenant/{layout}` | Manage |
| GET | `/tenants/{t}/views/me/{layout}` | Read (user) – the personal view of `phone` or `desktop`, else the tenant view |
| PUT/DELETE | `/tenants/{t}/views/me/{layout}` | user only (kiosk 403; `kiosk` as layout 404) |

Responses are `{source: tenant | personal, layout, document, skipped, updated_at}`:

- `layout` is the layout of the returned document. A fallback answers `source: tenant`, `layout: kiosk`, so the client knows the grid differs from its own and lays the items out anew (*Responsive layout*).
- `skipped` lists the items whose instance is disabled or unavailable: they stay in the document but are not rendered (V2, V4).
- `updated_at` (null while the tenant never saved a view) lets the editor mark instances created later as *newly available* (V3, V6): `instance.created_at > view.updated_at`.
- `kiosk` is returned only in the tenant view (`GET /views/tenant/kiosk`, always, with defaults `auto`, `22:00`, `06:00` when never saved). Users never see it in `/views/me/…`, so the document they edit can be saved back unchanged. Saving the tenant view without `kiosk` keeps the stored settings.
- A kiosk reads `GET /views/tenant/kiosk`; every `/views/me/…` call by a kiosk is `403 forbidden` (R5: the endpoint needs a user).
- Validation errors (`422`) use the paths `items[i].instance_id` with `unknown_instance` (unknown here, including instances of another tenant; V3), `instance_disabled` (V1), `duplicate` (V7), `too_many` (more than 100 items, path `items`), `items[i]` with `invalid` (outside the grid) or `overlap`, and `kiosk` / `not_allowed` (any layout but `kiosk`), `kiosk.dark_from|dark_to` / `invalid` (not `HH:MM`).

## Rules

1. **V1** Items reference only enabled instances of the same tenant; each instance at most once per view.
2. **V2** Disabled instances are skipped when rendering but kept in the document; deleted instances are removed from all documents in the same transaction.
3. **V3** New instances do not appear automatically in personal views; the editor shows them as "newly available".
4. **V4** A widget opens its detail view on a tap, in every size; there is no collapsed state.
5. **V5** One editor component serves both view kinds. The editor *is* the home screen grid of the layout it edits: every widget shows its real content in its size, and can be picked up anywhere (long press on touch, drag with the mouse, Space and arrow keys) and dropped in any cell, with the size picker on its lower edge and a remove badge on its corner. Widgets in the way move down while one is held and slide to their new places (see *Responsive layout*); a gallery dialog adds widgets (one tap on a module's size). Sizes are only those the module offers (`defineModule({ sizes })`) and the grid has room for, drawn as to-scale outlines like a phone's widget gallery; a stored size the module does not offer falls back to the smallest it offers, and a new item starts with medium if offered. The kiosk view editor has a width preview (full width, tablet landscape, tablet portrait; a viewing aid, not stored); the personal editor has none, it shows the device's own screen.
6. **V6** A personal view of a layout never changes by edits of another layout.

## Responsive layout

One grid per layout, one breakpoint (`sm`, 40 rem) that decides the layout of a person's device: below it `phone`, from it `desktop` (tablets included). A kiosk is always `kiosk`.

| Screen | Layout shown | Grid | Editor |
|---|---|---|---|
| Phone | `phone` (else the tenant view, projected) | two columns | the grid editor, long press to move |
| Tablet, computer | `desktop` (else the tenant view) | four columns (cells about 150 px wide) | the grid editor |
| Kiosk | `kiosk` | four columns | *Administration → Kiosk view* |

* The grid editor and the home screen use the same grid (11 rem rows, 1 rem gap), so a widget has the same size in both. The tile content adapts to the space it has (lists show as many rows as fit), not to the device.
* **Projection**: when the layout of a stored view has other columns than the device (the tenant view on a phone), the items are taken in reading order (top to bottom, left to right), each at most as wide as the grid, and laid out row by row. The editor starts from this projection; the first save stores it as the person's own view of the layout.
* **Moving**: the widget is picked up anywhere (mouse: drag; touch: long press, the page still scrolls before; keyboard: Space, arrow keys move one cell, Space drops, Escape cancels). The cell under its top-left corner is the target, clamped to the columns. Widgets that would overlap it move down, in reading order and just far enough, and may push the ones below them in turn; the others stay. This is shown live, and a drop commits exactly that layout. Empty cells stay empty (a small widget can stand alone in its row).
* **Resizing** grows or shrinks a widget in place and pushes the same way.
* **Removing** leaves a gap; nothing moves up.
* **New widgets** go to the first free spot after the lowest widget, in the layout being edited only.
* A window that changes class while a draft is unsaved keeps editing the layout the draft was started on.

## Golden test cases

| # | Given | Expected |
|---|---|---|
| V1 | user without personal view for the device | `GET /views/me/{layout}` → tenant view, `source: tenant`, `layout: kiosk` |
| V2 | user customizes on a phone | copy stored as `phone`, `source: personal`; tenant view and `desktop` view unchanged |
| V3 | item references an instance of another tenant | 422 |
| V4 | instance disabled | skipped in rendering, item kept; visible again after re-enabling |
| V5 | instance deleted | removed from all views |
| V6 | new instance created | not in personal views; editor marks it new |
| V7 | same instance twice | 422 |
| V8 | `3x1` or `4x2` in the `phone` layout | 422 `items[i]` / `invalid` |
| V9 | tenant view with `kiosk` in a personal layout, or a kiosk layout in `/views/me` | 422 `not_allowed` / 404 |

## Source map (*implemented*)

| Topic | Path |
|---|---|
| API, storage | `backend/crates/core/src/views/mod.rs` |
| Pure rules V1–V3, V7–V9, `Layout`, kiosk validation | `backend/crates/core/src/views/domain.rs` |
| Home screen (grid, detail view, per-widget error boundary, skips disabled/unavailable/unknown), used by dashboard and kiosk | `frontend/components/view/{HomeScreen,Dashboard,WidgetBoundary}.tsx`, `frontend/app/kiosk/view/KioskView.tsx` |
| Personal view (*implemented*, T24): the profile page `app/t/[slug]/profile` embeds the editor with `kind="personal"` | `frontend/components/profile/ProfileView.tsx` |
| Editor (grid with dnd-kit and keyboard support, add/remove, size picker, "new" marker, kiosk theme for the tenant view, reset for personal) | `frontend/components/view/{ViewEditor,LayoutCanvas,WidgetGallery,SizePicker,TenantViewAdmin}.tsx`, `frontend/components/view/{view-model,use-layout}.ts`; pages `app/t/[slug]/admin/view`; tests `view.test.tsx`, `size.test.tsx`, `ViewEditor.test.tsx` |

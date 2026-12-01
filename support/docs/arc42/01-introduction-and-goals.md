# 1. Introduction and goals

## 1.1 Requirements overview

FLUR is the digital notice board of a shared flat (German: *WG*). It runs on a tablet in the hallway and on the flatmates' devices and brings together what a flat coordinates day to day: shopping list, public transport departures, the time and date.

FLUR is the successor of the private project *info-monitor* (one flat, no login, hard-wired configuration).

| Characteristic | Meaning |
|---|---|
| Multi-tenant | One deployment serves many flats (tenants), strictly isolated. |
| Modular | Features are modules. A flat creates any number of **instances** of a module, each with its own configuration (form or YAML). |
| Roles | Global admin, tenant admin, user, kiosk. |
| Views | The tenant admin maintains the tenant view (kiosk + default); every user can compose a personal view. |
| Internationalized | UI fully based on message catalogs; German ships first. |
| Open source | MIT, self-hostable via Docker images, also operated as a hosted service. |

## 1.2 Quality goals

| Prio | Quality goal | Motivation |
|---|---|---|
| 1 | **Tenant isolation & security** | A flat's data (names, birthdays) must never be visible to another flat; roles must not be bypassable. |
| 2 | **Extensibility** | New modules (also from the community) without touching the core and without coupling to other modules. |
| 3 | **Simplicity (KISS)** | One way per problem, no workarounds; a single maintainer must be able to oversee the system. |
| 4 | **Usability** | Plain, clear, readable in passing on the tablet, fast on the phone; a calm, distinctive design. |
| 5 | **Operability & scalability** | Horizontally and vertically scalable for the hosted service, yet self-hostable with `docker compose up`. |

Measurable scenarios: [chapter 10](10-quality-requirements.md).

## 1.3 Stakeholders

| Role | Expectation |
|---|---|
| Flatmates (users) | See at a glance what is due today; tick off their own chores quickly. |
| Tenant admin | Sets up modules, residents, kiosk and view without technical knowledge. |
| Global admin / operator | Creates flats, runs the platform reliably, upgrades without data loss. |
| Self-hoster | Runs FLUR from ready-made images and clear docs without knowing the code. |
| Contributor | Builds a module against a clear contract and guide. |
| Maintainer | Keeps architecture, quality and docs under control. |

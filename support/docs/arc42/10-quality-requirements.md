# 10. Quality requirements

## 10.1 Quality tree

```
Quality
├─ Security
│  ├─ Tenant isolation ............. Q1, Q2
│  └─ Roles & secrets .............. Q3, Q4
├─ Extensibility ................... Q5, Q6
├─ Simplicity / maintainability .... Q7, Q8
├─ Usability
│  ├─ Kiosk ........................ Q9, Q10
│  ├─ Mobile ....................... Q11
│  ├─ Consistent design ............ Q12
│  └─ Internationalization ......... Q17
└─ Operations
   ├─ Scalability .................. Q13, Q14
   ├─ Performance .................. Q15
   └─ Self-hosting ................. Q16
```

## 10.2 Quality scenarios

| ID | Scenario | Measure |
|---|---|---|
| Q1 | A user of flat A calls any route (core or module) with IDs from flat B. | Always 404. No automated test yet. |
| Q2 | A developer forgets the RLS policy on a new table. | Review catches it against the RLS template; no automated check yet. |
| Q3 | A user tries to complete another person's chore. | 403; role table (4 roles × action kinds) in CI. |
| Q4 | A tenant admin exports a configuration with module credentials. | The export contains no credentials at all; secrets are not part of a configuration. |
| Q5 | A contributor builds a new module. | No core change needed, only two registry lines; guide + checklist suffice. |
| Q6 | A module is left out when self-hosting. | Server starts with `FLUR_ENABLED_MODULES` without it; existing instances show as "unavailable". |
| Q7 | Someone new looks for where permissions are checked. | Exactly one place (`core::authz`), named in AGENTS.md and the concept doc. |
| Q8 | A configuration structure changes. | Schema, form and YAML validation follow without manual work; `migrate_config` + test exist. |
| Q9 | Someone completes a chore on their phone. | The kiosk shows the change in < 2 s. (not verified in MVP) |
| Q10 | Reading in passing. | Time, today's entries and own chore readable from 3 m (kiosk type scale, contrast ≥ 7:1 for key information). (not verified in MVP) |
| Q11 | Completing a chore on the phone. | ≤ 2 taps after opening the app, touch targets ≥ 44 px. (not verified in MVP) |
| Q12 | A community module is integrated. | Uses only `components/ui` and tokens (lint); component tests of the catalog green. |
| Q13 | Load doubles. | Adding a second API and frontend instance is enough; no configuration change besides instance count. (not verified in MVP) |
| Q14 | An instance dies during a job. | Lease expires, next run on another instance; idempotent jobs create no duplicates. |
| Q15 | Regular API request without external integration. | p95 < 150 ms at 50 concurrent users on 2 vCPU. (not verified in MVP; no load tests) |
| Q16 | A new operator installs FLUR. | Out of scope of this repository (not verified in MVP). |
| Q17 | A second UI language is added. | Only catalog files and `FLUR_LOCALES` change; lint finds missing keys. |

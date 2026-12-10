---
name: data-checks
description: Use when a question about the NetLicensing Rust client needs real API behaviour or data - how to query the NetLicensing API and the public demo account safely.
---

# Data checks: NetLicensing API

## Environments

- Production API: `https://go.netlicensing.io/core/v2/rest`. It is the only environment.
- The public demo account (username `demo`, password `demo`) is shared by everyone, including other clients'
  CI. Use it for live checks. Vendor accounts need the vendor's own credentials: ask the user to run the query,
  never to paste credentials into the chat.
- The schema is the OpenAPI spec: https://netlicensing.io/NetLicensing-API/v2.x/netlicensing.yaml (a local
  checkout may sit at `../../NetLicensing-API/v2.x/netlicensing.yaml`). `x-netlicensing-properties` lists the
  response properties of each item type, `x-netlicensing-roles` who may call what.

## Rules

- Reads (GET) are free to run. Use `-H 'Accept: application/json'`; the default is XML, which matters for
  signatures (only XML is signed).
- Writes only with numbers you generate (for example `RS-CHECK-<random>`), and delete them in the same session
  (`DELETE /product/<n>?forceCascade=true` removes modules, templates, licensees and licenses). Never delete or
  change an entity you did not create. Transactions cannot be deleted: create them only when needed.
- Form values with `%` or `;` (product discounts) must be URL-encoded: `curl --data-urlencode`.
- Fixtures other checks rely on; do not change them:
  - product `DEMO-PKJFLJW26`: Discount modules with promo code `aaa`;
  - product module `G36QQNFV-DEMO`: PricingTable licensing model.
- To test signed responses, create an `APIKEY` token whose `privateKey` is a freshly generated PKCS#8 PEM, use it,
  and delete it.

## Pitfalls

- A missing entity answers 400 (`NotFoundException`), not 404. XML error infos have `type="error"` in lower case.
- The pricing table for a module with another licensing model answers 400 with an HTML page: no error id.
- Lists return at most 100 items: page with `filter=page=<n>;items=100`.
- Transactions use `datecreated` and `dateclosed`, in lower case.
- Product discounts: leaving `discount` out keeps them, `discount=` (empty) removes them all, any values replace them.
- Licensee `aliases` is stored as sent on create; every later update removes it (checked 2026-12-10).
- Reports return one `Chart` item without properties: a nested list `Properties` and one list per data series,
  each with a `data` property holding a JSON array.
- Validation responses contain the `Licensee` item only with `forOfflineUse=true`.

## Reporting a result

Say what the query showed and that it holds for the demo account at query time; other users change it
constantly. Name the request (method, path, filter) so it can be repeated.

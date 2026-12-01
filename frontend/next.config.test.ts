// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { invitationHeaders } from "./next.config";

describe("invitation response headers (I9)", () => {
  it("keeps the token out of referrers, caches and search indexes", async () => {
    const rules = await invitationHeaders();
    const [rule] = rules;
    expect(rules).toHaveLength(1);
    expect(rule?.source).toBe("/invite/:path*");
    const headers = Object.fromEntries((rule?.headers ?? []).map((h) => [h.key, h.value]));
    expect(headers).toEqual({
      "Referrer-Policy": "no-referrer",
      "Cache-Control": "no-store",
      "X-Robots-Tag": "noindex, nofollow",
    });
  });
});

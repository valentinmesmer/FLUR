// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { parseLastTenant } from "./last-tenant";
import { endSessionUrl, safeCallbackUrl, signInUrl } from "./redirect";

describe("safeCallbackUrl", () => {
  it("keeps same-site paths", () => {
    expect(safeCallbackUrl("/t/flat-1?x=1")).toBe("/t/flat-1?x=1");
    expect(safeCallbackUrl(["/me", "/other"])).toBe("/me");
  });

  it.each(["https://evil.test", "//evil.test", "/\\evil.test", "", undefined, null])(
    "falls back to / for %j",
    (value) => {
      expect(safeCallbackUrl(value)).toBe("/");
    },
  );
});

describe("signInUrl", () => {
  it("encodes the callback", () => {
    expect(signInUrl("/t/a?b=c")).toBe("/sign-in?callbackUrl=%2Ft%2Fa%3Fb%3Dc");
    expect(signInUrl()).toBe("/sign-in");
  });
});

describe("parseLastTenant", () => {
  it("accepts slugs and rejects anything else", () => {
    expect(parseLastTenant("flat-1")).toBe("flat-1");
    expect(parseLastTenant("../x")).toBeNull();
    expect(parseLastTenant("A b")).toBeNull();
    expect(parseLastTenant(undefined)).toBeNull();
  });
});

describe("endSessionUrl", () => {
  it("points to the IdP end-session endpoint and names the way back", () => {
    expect(
      endSessionUrl("http://localhost:9000/application/o/flur/", "flur", "http://localhost:3000/"),
    ).toBe(
      "http://localhost:9000/application/o/flur/end-session/?client_id=flur&post_logout_redirect_uri=http%3A%2F%2Flocalhost%3A3000%2F",
    );
    expect(endSessionUrl("http://idp.test/o/flur", "flur", "http://x/")).toContain(
      "/o/flur/end-session/",
    );
  });
});

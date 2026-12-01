// SPDX-License-Identifier: MIT
import { describe, expect, it } from "vitest";
import { installWay } from "./install";

const IPHONE =
  "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1";
const IPAD_DESKTOP_UA =
  "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15";
const ANDROID =
  "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Mobile Safari/537.36";
const FIREFOX = "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";

describe("installWay", () => {
  it.each([
    ["installed app wins over everything", IPHONE, 5, true, true, "installed"],
    ["Chrome on Android with an install offer", ANDROID, 5, false, true, "prompt"],
    ["Chrome on Android without an offer (yet)", ANDROID, 5, false, false, "none"],
    ["Safari on iPhone", IPHONE, 5, false, false, "ios"],
    ["iPad reporting a Mac with touch", IPAD_DESKTOP_UA, 5, false, false, "ios"],
    ["a real Mac (no touch)", IPAD_DESKTOP_UA, 0, false, false, "none"],
    ["Firefox on Linux", FIREFOX, 0, false, false, "none"],
  ] as const)("%s", (_case, userAgent, maxTouchPoints, standalone, promptReady, expected) => {
    expect(installWay({ userAgent, maxTouchPoints, standalone, promptReady })).toBe(expected);
  });
});

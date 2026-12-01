// SPDX-License-Identifier: MIT
import { ImageResponse } from "next/og";
import { ICON_SIZES, MarkImage } from "@/lib/brand/mark-image";

/** Apple touch icon (home screen on iPhone and iPad): full bleed, iOS rounds the corners itself. */
export const size = { width: ICON_SIZES.touch, height: ICON_SIZES.touch };
export const contentType = "image/png";

export default function AppleIcon() {
  return new ImageResponse(<MarkImage size={ICON_SIZES.touch} shape="square" />, size);
}

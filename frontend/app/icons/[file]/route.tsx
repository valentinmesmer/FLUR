// SPDX-License-Identifier: MIT
import { ImageResponse } from "next/og";
import { APP_ICONS, MarkImage } from "@/lib/brand/mark-image";

/** PNG icons of the web app manifest (`APP_ICONS`), rendered from the one monogram at build time. */
export const dynamic = "force-static";
export const dynamicParams = false;

export function generateStaticParams() {
  return Object.keys(APP_ICONS).map((file) => ({ file }));
}

export async function GET(_request: Request, context: { params: Promise<{ file: string }> }) {
  const { file } = await context.params;
  const icon = APP_ICONS[file as keyof typeof APP_ICONS];
  if (!icon) return new Response(null, { status: 404 });
  return new ImageResponse(<MarkImage size={icon.size} shape={icon.shape} />, {
    width: icon.size,
    height: icon.size,
  });
}

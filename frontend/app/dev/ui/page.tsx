// SPDX-License-Identifier: MIT
import { notFound } from "next/navigation";
import { Catalog } from "./catalog";

/** Component catalog: development and CI only, or when `FLUR_DEV_UI=1`. */
export const dynamic = "force-dynamic";

export default function DevUiPage() {
  if (process.env.NODE_ENV === "production" && process.env.FLUR_DEV_UI !== "1") notFound();
  return <Catalog />;
}

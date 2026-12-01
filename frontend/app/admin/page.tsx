// SPDX-License-Identifier: MIT
import { redirect } from "next/navigation";

export default function PlatformIndex() {
  redirect("/admin/tenants");
}

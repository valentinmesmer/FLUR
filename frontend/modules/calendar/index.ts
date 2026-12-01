// SPDX-License-Identifier: MIT
import { CalendarDays } from "lucide-react";
import { defineModule } from "@/module-sdk";
import type { CalendarConfig } from "./config";
import { Tile } from "./Tile";
import { Widget } from "./Widget";

export default defineModule<CalendarConfig>({
  type: "calendar",
  icon: CalendarDays,
  Widget,
  sizes: ["1x1", "2x1", "3x1", "4x1", "1x2", "2x2", "3x2", "4x2"],
  Tile,
  messages: { de: () => import("./messages/de.json") },
});

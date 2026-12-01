// SPDX-License-Identifier: MIT
import { BrushCleaning } from "lucide-react";
import { defineModule } from "@/module-sdk";
import { ConfigForm } from "./ConfigForm";
import type { ChoresConfig } from "./config";
import { Tile } from "./Tile";
import { Widget } from "./Widget";

export default defineModule<ChoresConfig>({
  type: "chores",
  icon: BrushCleaning,
  Widget,
  sizes: ["1x1", "2x1", "3x1", "4x1", "1x2", "2x2", "3x2", "4x2"],
  Tile,
  ConfigForm,
  messages: { de: () => import("./messages/de.json") },
});

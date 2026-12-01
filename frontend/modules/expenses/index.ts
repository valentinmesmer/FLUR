// SPDX-License-Identifier: MIT
import { HandCoins } from "lucide-react";
import { defineModule } from "@/module-sdk";
import type { ExpensesConfig } from "./config";
import { Tile } from "./Tile";
import { Widget } from "./Widget";

export default defineModule<ExpensesConfig>({
  type: "expenses",
  icon: HandCoins,
  Widget,
  sizes: ["1x1", "2x1", "3x1", "4x1", "1x2", "2x2", "3x2", "4x2"],
  Tile,
  messages: { de: () => import("./messages/de.json") },
});

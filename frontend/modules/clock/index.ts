// SPDX-License-Identifier: MIT
import { Clock } from "lucide-react";
import { defineModule } from "@/module-sdk";
import { Tile } from "./Tile";
import { Widget } from "./Widget";

export default defineModule({
  type: "clock",
  icon: Clock,
  Widget,
  sizes: ["1x1", "2x1", "3x1", "4x1", "2x2"],
  Tile,
  messages: { de: () => import("./messages/de.json") },
});

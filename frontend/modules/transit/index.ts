// SPDX-License-Identifier: MIT
import { TramFront } from "lucide-react";
import { TILE_SIZE_ORDER } from "@/components/ui";
import { defineModule } from "@/module-sdk";
import { ConfigForm } from "./ConfigForm";
import type { TransitConfig } from "./config";
import { Tile } from "./Tile";
import { Widget } from "./Widget";

export default defineModule<TransitConfig>({
  type: "transit",
  icon: TramFront,
  Widget,
  sizes: TILE_SIZE_ORDER,
  Tile,
  ConfigForm,
  messages: { de: () => import("./messages/de.json") },
});

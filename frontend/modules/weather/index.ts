// SPDX-License-Identifier: MIT
import { CloudSun } from "lucide-react";
import { TILE_SIZE_ORDER } from "@/components/ui";
import { defineModule } from "@/module-sdk";
import { ConfigForm } from "./ConfigForm";
import type { WeatherConfig } from "./config";
import { Tile } from "./Tile";
import { Widget } from "./Widget";

export default defineModule<WeatherConfig>({
  type: "weather",
  icon: CloudSun,
  Widget,
  sizes: TILE_SIZE_ORDER,
  Tile,
  ConfigForm,
  messages: { de: () => import("./messages/de.json") },
});

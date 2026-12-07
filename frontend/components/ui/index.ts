// SPDX-License-Identifier: MIT
/**
 * FLUR design system: the only UI building blocks modules and pages may use.
 * Frozen contract (AGENTS.md); additions need a catalog entry and tests.
 */
export {
  NavGroups,
  type NavGroupsProps,
  type NavLinkItem,
  type NavSection,
  SectionStrip,
  type SectionStripProps,
  Sidebar,
  type SidebarProps,
  stripChipClass,
  TabBar,
  type TabBarProps,
  tabClass,
} from "./app-nav";
export { Badge, type BadgeProps } from "./badge";
export { Monogram, Wordmark } from "./brand";
export { Button, type ButtonProps, buttonVariants } from "./button";
export { CodeEditor, type CodeEditorMarker, type CodeEditorProps } from "./CodeEditor";
export { cn } from "./cn";
export {
  DataTable,
  type DataTableColumn,
  type DataTablePagination,
  type DataTableProps,
  type DataTableSort,
} from "./data-table";
export { DatePicker, type DatePickerProps } from "./date-picker";
export { ConfirmDialog, type ConfirmDialogProps, Dialog, type DialogProps } from "./dialog";
export { FormField, type FormFieldProps, useFieldControl } from "./form-field";
export { Icon, type IconProps } from "./icon";
export { IconButton, type IconButtonProps } from "./icon-button";
export { getInitials, Initials, type InitialsProps } from "./initials";
export {
  Checkbox,
  Input,
  RadioGroup,
  type RadioGroupProps,
  type RadioOption,
  Select,
  type SelectOption,
  type SelectProps,
  Switch,
  Textarea,
  TimeInput,
} from "./inputs";
export { List, ListRow, type ListRowProps } from "./list";
export { BackLink, PageHeader, type PageHeaderProps } from "./page-header";
export { Panel, PanelCollapseListener, PanelHostTitle, type PanelProps } from "./panel";
export { Sheet, type SheetProps } from "./sheet";
export { SKELETON_DELAY_MS, Skeleton, type SkeletonProps, SkeletonText } from "./skeleton";
export {
  EmptyState,
  type EmptyStateProps,
  ErrorState,
  type ErrorStateProps,
  StaleNotice,
  type StaleNoticeProps,
} from "./states";
export { Stepper, type StepperProps } from "./stepper";
export { Tabs, TabsContent, TabsList, TabsTrigger } from "./tabs";
export {
  type ScaleChoice,
  type ThemeChoice,
  ThemeProvider,
  type ThemeProviderProps,
  ThemeScript,
  useTheme,
} from "./theme-provider";
export {
  type FitLinesInput,
  fitLines,
  Tile,
  type TileContentProps,
  type TileDetail,
  type TileFigure,
  type TileGroupFill,
  type TileLine,
  type TileSceneShape,
  type TileScenes,
  TileSizeProvider,
  type TileSlot,
  TileToggle,
  type TileToggleProps,
  useTileSize,
} from "./tile";
export { TILE_SIZE_ORDER, TILE_SIZES, type TileSize } from "./tile-sizes";
export { type ToastOptions, ToastProvider, useToast } from "./toast";

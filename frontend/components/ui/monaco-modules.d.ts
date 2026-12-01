// SPDX-License-Identifier: MIT
// Monaco ships no types for its core bundle without languages; its API is `editor.api`.
declare module "monaco-editor/esm/vs/editor/edcore.main" {
  export * from "monaco-editor/esm/vs/editor/editor.api";
}
declare module "monaco-editor/esm/vs/basic-languages/yaml/yaml.contribution";

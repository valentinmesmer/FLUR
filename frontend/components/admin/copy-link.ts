// SPDX-License-Identifier: MIT
"use client";

/** Copies text to the clipboard; resolves to `false` where the browser refuses (no secure context). */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

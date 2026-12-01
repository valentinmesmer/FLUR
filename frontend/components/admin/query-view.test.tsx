// SPDX-License-Identifier: MIT
import type { UseQueryResult } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { NextIntlClientProvider } from "next-intl";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ToastProvider } from "@/components/ui";
import { ApiError } from "@/lib/api/errors";
import errors from "@/messages/de/errors.json";
import ui from "@/messages/de/ui.json";
import { QueryView } from "./query-view";

afterEach(cleanup);

function renderUi(element: React.ReactElement) {
  return render(
    <NextIntlClientProvider locale="de" messages={{ ui, errors }}>
      <ToastProvider>{element}</ToastProvider>
    </NextIntlClientProvider>,
  );
}

function result(
  partial: Partial<UseQueryResult<string[], unknown>>,
): UseQueryResult<string[], unknown> {
  return { data: undefined, isError: false, error: null, refetch: vi.fn(), ...partial } as never;
}

describe("QueryView states", () => {
  it("shows the translated error with a retry when there is no data", () => {
    const refetch = vi.fn();
    renderUi(
      <QueryView
        query={result({
          isError: true,
          error: new ApiError({ status: 403, code: "forbidden", detail: null, meta: null }),
          refetch,
        })}
      >
        {() => <p>content</p>}
      </QueryView>,
    );
    expect(screen.queryByText("content")).toBeNull();
    expect(screen.getByText(errors.forbidden)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Erneut versuchen" }));
    expect(refetch).toHaveBeenCalled();
  });

  it("keeps stale data visible with a notice when a refresh fails", () => {
    renderUi(
      <QueryView query={result({ data: ["Anna"], isError: true, error: new Error("net") })}>
        {(rows) => <p>{rows.join(",")}</p>}
      </QueryView>,
    );
    expect(screen.getByText("Anna")).toBeTruthy();
    expect(screen.getByRole("status").textContent).toContain("veraltet");
  });

  it("renders the data without a notice when all is well", () => {
    renderUi(
      <QueryView query={result({ data: ["Anna"] })}>{(rows) => <p>{rows.join(",")}</p>}</QueryView>,
    );
    expect(screen.getByText("Anna")).toBeTruthy();
    expect(screen.queryByRole("status")).toBeNull();
  });
});

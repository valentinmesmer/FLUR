// SPDX-License-Identifier: MIT
import { randomUUID } from "node:crypto";
import type { NextRequest } from "next/server";
import {
  backendPath,
  forwardRequestHeaders,
  forwardResponseHeaders,
  isOriginAllowed,
  problemResponse,
  requestHost,
  SAFE_METHODS,
  upstreamDeadline,
} from "@/lib/api/bff";
import { resolveCredentials } from "@/lib/session/tokens";

export const dynamic = "force-dynamic";

const NOT_FOUND = { status: 404, title: "Not Found", code: "not_found", detail: "Unknown path." };

function withCookies(response: Response, setCookies: readonly string[]): Response {
  for (const cookie of setCookies) response.headers.append("set-cookie", cookie);
  return response;
}

async function proxy(
  request: NextRequest,
  context: { params: Promise<{ path: string[] }> },
): Promise<Response> {
  const requestId = request.headers.get("x-request-id") || randomUUID();
  const { path } = await context.params;

  const target = backendPath(path);
  if (!target) return problemResponse(NOT_FOUND);

  if (
    !isOriginAllowed(request.method, request.headers.get("origin"), requestHost(request.headers))
  ) {
    return problemResponse({
      status: 403,
      title: "Forbidden",
      code: "forbidden",
      detail: "Cross-origin write rejected.",
    });
  }

  const credentials = await resolveCredentials(request);
  if (credentials.kind === "expired" || credentials.kind === "none") {
    return withCookies(
      problemResponse({
        status: 401,
        title: "Unauthorized",
        code: "unauthenticated",
        detail: "No valid session.",
      }),
      credentials.setCookies,
    );
  }

  const base = (process.env.API_INTERNAL_URL ?? "http://localhost:8080").replace(/\/$/, "");
  const hasBody = !SAFE_METHODS.has(request.method) && request.body !== null;
  const deadline = upstreamDeadline(request.signal);
  let upstream: Response;
  try {
    upstream = await fetch(`${base}${target}${request.nextUrl.search}`, {
      method: request.method,
      headers: forwardRequestHeaders(request.headers, credentials.authorization, requestId),
      body: hasBody ? request.body : undefined,
      redirect: "manual",
      signal: deadline.signal,
      cache: "no-store",
      // Required by Node when streaming a request body.
      ...(hasBody ? { duplex: "half" } : {}),
    } as RequestInit);
  } catch {
    deadline.cancel();
    if (deadline.expired()) {
      return withCookies(
        problemResponse(
          {
            status: 504,
            title: "Gateway Timeout",
            code: "gateway_timeout",
            detail: "Backend did not answer in time.",
          },
          new Headers({ "x-request-id": requestId }),
        ),
        credentials.setCookies,
      );
    }
    if (request.signal.aborted) return new Response(null, { status: 499 });
    return withCookies(
      problemResponse(
        { status: 502, title: "Bad Gateway", code: "bad_gateway", detail: "Backend unreachable." },
        new Headers({ "x-request-id": requestId }),
      ),
      credentials.setCookies,
    );
  }

  // Headers are here; from now on only the client can end a stream (SSE).
  deadline.cancel();
  const response = new Response(upstream.body, {
    status: upstream.status,
    headers: forwardResponseHeaders(upstream.headers, requestId),
  });
  return withCookies(response, credentials.setCookies);
}

export {
  proxy as DELETE,
  proxy as GET,
  proxy as HEAD,
  proxy as OPTIONS,
  proxy as PATCH,
  proxy as POST,
  proxy as PUT,
};

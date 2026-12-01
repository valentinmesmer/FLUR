// SPDX-License-Identifier: MIT

/** Fields of the Bring! configuration (backend `Config`). The password is an instance secret, never here. */
export interface BringConfig extends Record<string, unknown> {
  email: string;
  list_uuid: string;
  show_recently?: boolean;
}

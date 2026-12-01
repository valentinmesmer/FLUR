// SPDX-License-Identifier: MIT

/**
 * Remembers the invitation of a person who is registering at the IdP: the IdP can only send them
 * back to FLUR's start page, which then continues with this invitation.
 */
export const INVITE_COOKIE = "flur_invite";

/** Same lifetime as the IdP's registration link. */
export const INVITE_COOKIE_SECONDS = 60 * 60;

/** Invitation tokens are base64url; anything else never becomes part of a path. */
export function isInviteToken(value: string | undefined): value is string {
  return value !== undefined && /^[A-Za-z0-9_-]{1,128}$/.test(value);
}

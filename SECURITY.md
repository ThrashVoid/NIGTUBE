# Security Policy

## Reporting a vulnerability

Please do not report exploitable vulnerabilities in public issues or discussions.

Use GitHub's **Report a vulnerability** option on the repository's **Security** tab when it is available. If private vulnerability reporting is unavailable, contact the maintainer through the contact information on their GitHub profile. Include affected versions or commits, reproduction steps, and impact. Do not include account cookies, OAuth tokens, or other live credentials in a report.

There is no formal response-time guarantee. The maintainer will review reports and coordinate a fix and disclosure where practical.

## Supported versions

NIGTUBE is under active development. Security fixes are made against the current default branch. No release support window is established yet.

## Credential handling

- Never commit `oauth-client.json`, `.env` files, OAuth tokens, cookies, authorization headers, or provider credentials.
- Desktop OAuth client credentials cannot be kept confidential in a distributed native application. Do not use a desktop client ID or secret as a substitute for a protected server credential.
- NIGTUBE stores Google OAuth tokens and YouTube Music browser-session credentials in Windows Credential Manager.
- If a credential is exposed, revoke or rotate it with the provider immediately. Removing the value from the current branch does not remove it from Git history; assess history cleanup and notify anyone who may have cloned it.

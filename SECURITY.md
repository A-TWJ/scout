# Security policy

## Supported versions

Scout is young. Security fixes go into the latest release only, so please update before reporting.

| Version | Supported |
| ------- | --------- |
| latest release | Yes |
| older releases | No |

## Reporting a vulnerability

**Please do not open a public issue for security problems.**

Report privately through GitHub's
[private vulnerability reporting](https://github.com/scout-app/scout/security/advisories/new)
("Security" tab → "Report a vulnerability"). Include:

- what an attacker can do, and under which conditions,
- steps to reproduce or a proof of concept,
- the Scout version and operating system,
- any suggested fix.

We aim to acknowledge reports within 7 days and to agree on a disclosure date with you once a fix is ready.
We are happy to credit you in the advisory and the changelog unless you prefer to stay anonymous.

## Scope

Things we especially want to hear about:

- API keys, bot tokens, SMTP passwords or other secrets leaking into the database, logs, exports, error messages or notifications.
- Content from a fetched item (a paper, feed entry, post or README) that can run script in the Scout window, read local files or trigger actions without the user's consent.
- Ways a malicious feed, API response or document can crash Scout repeatedly or exhaust disk or memory.
- Problems in the release pipeline or installers.

Out of scope:

- What a third-party AI provider or notification service does with data you chose to send to it. See [docs/privacy.md](docs/privacy.md).
- Prompt injection that only changes the scores or summaries of the item that contains it. Scout treats item text as untrusted, and the Risk score and your own judgement are the safeguard. We still welcome reports where injected text affects other items, other topics or anything outside the AI output.
- Missing code signing on installers (a known limitation, documented in the README).

## How Scout handles secrets

- AI API keys and secret channel fields (tokens, passwords, webhook URLs marked as secret) are stored in the operating system keychain: Windows Credential Manager, macOS Keychain, or the Secret Service (GNOME Keyring, KWallet) on Linux.
- They are never included in topic or item exports or written to logs. Only if no keychain is available (for example headless Linux without a Secret Service) does Scout fall back to its local database, and it logs a warning when that happens.
- Everything else stays in Scout's local data folder. There is no Scout server and no telemetry.

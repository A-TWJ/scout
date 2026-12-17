# Notifications

Scout can tell you about the items that matter as soon as they are scored, once per scan, or in a daily or weekly digest, on any of these channels:

| Kind id | Channel | What you need |
| ------- | ------- | ------------- |
| `desktop` | [Desktop](#desktop) | Nothing |
| `telegram` | [Telegram](#telegram) | A bot token from @BotFather and a chat id |
| `discord` | [Discord](#discord) | A channel webhook URL |
| `slack` | [Slack](#slack) | An incoming webhook URL |
| `teams` | [Microsoft Teams](#microsoft-teams) | A Workflows webhook URL |
| `email` | [Email (SMTP)](#email-smtp) | An SMTP server and login |
| `ntfy` | [ntfy](#ntfy) | A topic name (and the ntfy app) |
| `gotify` | [Gotify](#gotify) | Your Gotify server and an app token |
| `pushover` | [Pushover](#pushover) | A user key and an application token |
| `matrix` | [Matrix](#matrix) | A homeserver, an access token and a room |
| `webhook` | [Webhook](#webhook) | Any URL that accepts HTTP requests |

## How it works

1. **Add a channel** in **Settings → Notifications**: pick the kind, fill in the fields, and press **Test** to send a sample message. You can add as many channels as you like, including several of the same kind (for example two Slack channels). The same setup instructions are shown in the app next to each form.
2. **Choose per topic** which channels to use and which items qualify, in the topic's notification settings:

   | Rule | Default | Meaning |
   | ---- | ------- | ------- |
   | Min Value | 60 | Only items with Value ≥ this. |
   | Max Risk | 60 | Only items with Risk ≤ this. |
   | Must-read only | off | Only items whose deep analysis marked them must-read. Items that were only triaged never qualify with this on. |
   | Mode | per scan | `instant`: one message per item as soon as it is scored. `per scan`: one message per scan listing all qualifying items. `daily` / `weekly`: a digest at the chosen hour (and weekday). |
   | AI briefing | off | Open digests with a short briefing. See [AI briefing](#ai-briefing). |

   Scores from the deep analysis are used when there is one, otherwise the triage scores.

3. **Global options** in Settings apply to every channel:

   - **Quiet hours** (for example 22:00 to 07:00, across midnight is fine): messages are held back and sent when the quiet period ends.
   - **Max notifications per hour** (default 20, 0 = unlimited), counted per channel. Items over the limit are queued and follow later instead of being dropped.
   - **Message template**: the title and the line used for each item. Placeholders: `{topic}` `{count}` `{title}` `{value}` `{risk}` `{priority}` `{tldr}` `{url}` `{source}`. The defaults are

     ```text
     Title:     Scout · {topic}: {count} new
     Item line: {title}
                Value {value} · Risk {risk} · {source}
                {tldr}
                {url}
     ```

Scout never notifies twice about the same item on the same channel. Secret fields (tokens, passwords, webhook URLs) are stored in the OS keychain and shown in the app only as "stored". Channels pick the richest format they support (HTML, Markdown or plain text) and long digests are shortened or split to fit each service's limits.

Notifications are sent while Scout runs, including in the tray, and by the [CLI](cli.md) (except desktop notifications).

## AI briefing

Turn on **Add an AI briefing to digests** in a topic's notification settings and its digests open with a few sentences (or bullets) written for you: the main themes, the one to three items that matter most and why, and anything that looks risky or overhyped.

- **Which messages**: daily and weekly digests with at least 2 items, and per-scan messages with at least 5 items. Instant notifications never get one.
- **How**: one call to the active provider's deep analysis model per digest, from each item's title, source, Value and Risk, read priority, TL;DR (or triage one-liner), tags and up to two red flags. At most 30 items are described (the most valuable first) and about 16,000 characters in total. Its cost is recorded against the topic in the usage meter. When the same items go to several channels, the briefing is written once.
- **Per channel**: Telegram, email, Matrix, Gotify, ntfy, Pushover and webhooks put it at the top of the message under a "Briefing" heading, escaped for HTML, Markdown or plain text. Discord puts it in the message text above the embeds, Slack in a section before the items, Teams in a highlighted block. Webhooks also get it as `briefing` (Scout JSON) and the `{briefing}` placeholder. Where a service limits the length (Discord, ntfy, Pushover, desktop), the briefing is shortened or left out first; the item list is never cut to make room for it. The desktop notification shows it only when the titles leave room.
- **In the app**: the latest briefing is shown at the top of the topic's inbox until you dismiss it.
- **If it fails**: when no AI provider is set up, the call fails or it takes longer than 2 minutes, the digest is sent as usual without a briefing and a warning is logged.

---

## Desktop

A native notification on this computer. Nothing to configure: add the channel and press **Test**.

- **Windows**: allow notifications for Scout in **Settings → System → Notifications**, and make sure Focus assist / Do not disturb is off.
- **macOS**: allow Scout in **System Settings → Notifications**. The first notification may ask for permission.
- **Linux**: a notification daemon must be running (all major desktop environments include one).

Desktop notifications are not sent in CLI mode.

## Telegram

Messages from your own Telegram bot to you, a group or a channel.

**Create the bot**

1. In Telegram, open a chat with **[@BotFather](https://t.me/BotFather)**, the official bot with a blue check mark.
2. Send `/newbot`. Choose a display name (e.g. "My Scout") and a username ending in `bot` (e.g. `my_scout_bot`).
3. BotFather replies with a **token** like `123456789:AAH...`. Paste it into **Bot token** in Scout.

**Find the chat id**

- **Messages to yourself**: open a chat with your new bot and send it any message first (bots cannot start conversations). Then open
  `https://api.telegram.org/bot<TOKEN>/getUpdates` in a browser (replace `<TOKEN>` with your token) and look for `"chat":{"id":123456789`. That number is your chat id. Alternatively, message **@userinfobot**, which replies with your user id.
- **A group**: add the bot to the group and send a message in the group, then check `getUpdates` as above. Group ids are negative, e.g. `-1001234567890`. If nothing shows up, either mention the bot in your message or turn off *Group Privacy* for it in BotFather (`/mybots` → your bot → **Bot Settings → Group Privacy → Turn off**).
- **A channel**: add the bot to the channel as an **administrator** allowed to post messages. For a public channel you can use `@channelname` as the chat id; for a private channel use its numeric id (starts with `-100`), which you can find by forwarding a channel post to @userinfobot or from `getUpdates`.

**Fields**

| Field | Required | Description |
| ----- | -------- | ----------- |
| Bot token | yes (secret) | The token from BotFather. |
| Chat ID | yes | Your user id, a group id (negative) or a public channel's `@username`. |
| Topic (thread) ID | no | For forum groups with topics: open the topic, copy its link (`https://t.me/c/1234567890/42`) and use the last number (`42`). |
| Disable link previews | no, default on | Keeps digests compact. |
| Send silently | no, default off | Deliver without a notification sound. |

Long digests are split into several messages automatically.

## Discord

Rich embeds posted to a Discord channel through a webhook. Each item becomes an embed colored by its scores.

1. In Discord, hover over the target channel and click the gear icon (**Edit Channel**). You need the *Manage Webhooks* permission on the server.
2. Go to **Integrations → Webhooks → New Webhook**.
3. Optionally rename it to "Scout" and give it an avatar.
4. Click **Copy Webhook URL** and paste it into **Webhook URL** in Scout.

| Field | Required | Description |
| ----- | -------- | ----------- |
| Webhook URL | yes (secret) | `https://discord.com/api/webhooks/...`. Anyone with this URL can post to the channel. |
| Bot name | no | Overrides the webhook's display name. |

Up to 10 items are shown as embeds per message; the rest are counted in the message text.

## Slack

Formatted messages in a Slack channel through an incoming webhook.

1. Go to [api.slack.com/apps](https://api.slack.com/apps) and click **Create New App → From scratch**. Name it "Scout" and pick your workspace.
2. In the app's settings open **Incoming Webhooks** and switch **Activate Incoming Webhooks** on.
3. Click **Add New Webhook to Workspace**, choose the channel and click **Allow**.
4. Copy the webhook URL (`https://hooks.slack.com/services/...`) and paste it into **Webhook URL** in Scout.

| Field | Required | Description |
| ----- | -------- | ----------- |
| Webhook URL | yes (secret) | Each webhook posts to the channel chosen when it was created. |

To post to another channel, add another webhook to the same Slack app and create a second Scout channel with it.

## Microsoft Teams

An Adaptive Card posted to a Teams channel or chat by a **Workflows** webhook. (Microsoft retired the old Office 365 connectors, so they are not used.)

1. In Teams, open the channel (or chat) and click **⋯ → Workflows**.
2. Pick the template **"Send webhook alerts to a channel"** (or **"Send webhook alerts to a chat"**).
3. Name it "Scout", sign in if asked, click **Next**, choose the team and channel, then **Add workflow**.
4. Copy the URL shown at the end and paste it into **Workflow webhook URL** in Scout.

| Field | Required | Description |
| ----- | -------- | ----------- |
| Workflow webhook URL | yes (secret) | The HTTP POST URL of the "When a Teams webhook request is received" trigger. |

You can find the URL again in the Workflows app: open the flow, then its trigger step. The workflow posts as the account that created it; if that flow is turned off or its owner leaves the organization, messages stop.

## Email (SMTP)

Email through any SMTP server you have access to, as HTML with a plain-text alternative.

1. Enter the **SMTP server**, pick the **Security** mode and leave **Port** empty to use the usual one.
2. Enter your **Username** (normally your email address) and **Password** (usually an app password, see below).
3. Add one or more **To** addresses and press **Test**.

| Provider | Server | Security | Port |
| -------- | ------ | -------- | ---- |
| Gmail | `smtp.gmail.com` | STARTTLS | 587 |
| Outlook / Microsoft 365 | `smtp.office365.com` | STARTTLS | 587 |
| iCloud | `smtp.mail.me.com` | STARTTLS | 587 |
| Yahoo | `smtp.mail.yahoo.com` | TLS | 465 |
| Fastmail | `smtp.fastmail.com` | TLS | 465 |

**App passwords.** Most providers refuse your normal account password over SMTP:

- **Gmail**: turn on 2-Step Verification, then create an app password at [myaccount.google.com/apppasswords](https://myaccount.google.com/apppasswords).
- **iCloud**: [appleid.apple.com](https://appleid.apple.com) → *Sign-In and Security → App-Specific Passwords*.
- **Yahoo**: *Account security → Generate app password*.
- **Microsoft 365**: an administrator must enable SMTP AUTH for the mailbox.

Transactional services such as Mailgun, SendGrid, Postmark or Amazon SES work too: use the SMTP credentials they give you.

| Field | Required | Description |
| ----- | -------- | ----------- |
| SMTP server | yes | e.g. `smtp.gmail.com`. |
| Security | default STARTTLS | `starttls` (usually port 587), `tls` (TLS/SSL, usually 465) or `none` (unencrypted, local servers only). |
| Port | no | Empty = the usual port for the security mode. |
| Username | no | Usually your full email address. Empty if the server needs no login. |
| Password | no (secret) | An app password for most providers. |
| From | no | e.g. `Scout <you@example.com>`. Defaults to the username. |
| To | yes | One or more recipient addresses. |

## ntfy

Push notifications to your phone or desktop with [ntfy](https://ntfy.sh), free and open source, on the public server or your own. No account is needed on ntfy.sh.

1. Install the ntfy app ([Android](https://play.google.com/store/apps/details?id=io.heckel.ntfy), [iOS](https://apps.apple.com/app/ntfy/id1625396347)) or open [ntfy.sh/app](https://ntfy.sh/app) in a browser.
2. Tap **+** / **Subscribe to topic** and enter a hard-to-guess topic name, e.g. `scout-7f3a9c2e`.
3. Enter the same name in **Topic** in Scout. Leave **Server** as `https://ntfy.sh`, or enter your own server's URL.
4. Press **Test**.

On the public server anyone who knows a topic name can read it, so pick something random. For protected topics (your own server with login, or a reserved topic on ntfy.sh), create an access token in the ntfy web app under **Account → Access tokens** and paste it into **Access token**; `username:password` also works.

| Field | Required | Description |
| ----- | -------- | ----------- |
| Server | default `https://ntfy.sh` | Your server's URL if self-hosted. |
| Topic | yes | The topic you subscribed to. |
| Access token | no (secret) | `tk_...` or `username:password`, only for protected topics. |
| Priority | default 3 | 1 Min, 2 Low, 3 Default, 4 High, 5 Urgent. Urgent bypasses Do Not Disturb on most phones; Min and Low stay silent. |
| Tags | no | Tags or emoji short codes shown with the notification, e.g. `mag`, `books`, `warning`. |
| Markdown formatting | default on | Rendered in the web app and desktop; the Android app shows plain text. |
| Click URL | no | Opened when the notification is tapped. Single-item messages use the item's link if empty. |

## Gotify

Push notifications through your self-hosted [Gotify](https://gotify.net) server.

1. Open your Gotify web UI and sign in.
2. Go to **Apps → Create Application**, name it "Scout" and save.
3. Click the eye icon next to the new app to reveal its **token** and paste it into **App token** in Scout.
4. Enter your server's address in **Server URL** (e.g. `https://gotify.example.com`) and press **Test**.
5. Install the Gotify Android app (or another client) and log in to the same server to receive notifications on your phone.

| Field | Required | Description |
| ----- | -------- | ----------- |
| Server URL | yes | e.g. `https://gotify.example.com`. |
| App token | yes (secret) | The token of an **application**, not a client token. |
| Priority | default 5 | 0-10. The Android app shows a pop-up for 4-7 and plays a sound for 8 and above by default. |
| Markdown formatting | default on | Render the message as Markdown in Gotify clients. |

## Pushover

Push notifications to iOS, Android and desktop through [Pushover](https://pushover.net) (a one-time purchase per platform after a free trial).

1. Sign in at [pushover.net](https://pushover.net). Your **User Key** is shown at the top right of the dashboard; paste it into **User key** in Scout.
2. Scroll down to **Your Applications** and click **Create an Application/API Token**.
3. Name it "Scout", accept the terms and click **Create Application**.
4. Copy the **API Token/Key** and paste it into **Application token**.
5. Install the Pushover app on your phone or desktop, log in and press **Test** in Scout.

| Field | Required | Description |
| ----- | -------- | ----------- |
| User key | yes (secret) | Your user key, or a group key. |
| Application token | yes (secret) | The API token of the application you created for Scout. |
| Priority | default Normal | -2 Lowest (no notification), -1 Low (quiet), 0 Normal, 1 High (bypasses the phone's quiet hours), 2 Emergency (repeats every minute for up to an hour until acknowledged). |
| Device | no | Send to one device only (its name in Pushover). Empty = all devices. |
| HTML formatting | default on | Bold titles and clickable links. |

## Matrix

Messages in a [Matrix](https://matrix.org) room, readable in Element and any other client. A separate bot account is recommended, but your own account works too.

1. Create (or sign in to) the sending account in [Element](https://app.element.io).
2. Get its access token: in Element open **Settings → Help & About → Advanced → Access Token** and copy it into **Access token** in Scout. Signing out of that Element session invalidates the token, so close the tab instead of signing out.
3. Enter the account's **Homeserver URL** (for matrix.org accounts: `https://matrix-client.matrix.org`).
4. Create a room (or use an existing one), invite the sending account and accept the invite with it.
5. In Element, find the room id under **Room settings → Advanced → Internal room ID** (looks like `!AbCdEf:matrix.org`) and paste it into **Room**. A public alias like `#scout:matrix.org` also works.
6. Press **Test**.

| Field | Required | Description |
| ----- | -------- | ----------- |
| Homeserver URL | yes, default `https://matrix-client.matrix.org` | The client API address of the sending account. |
| Access token | yes (secret) | `syt_...` |
| Room | yes | Room id (starts with `!`) or public alias (starts with `#`). |
| Send as notice | default on | Notices are the convention for bots: clients show them muted and other bots ignore them. |

End-to-end encrypted rooms are not supported; use an unencrypted room for Scout.

## Webhook

An HTTP request to any URL: home automation, n8n, Zapier, Make, Node-RED or your own server. Any 2xx response counts as success.

| Field | Required | Description |
| ----- | -------- | ----------- |
| URL | yes | e.g. `https://example.com/hooks/scout`. |
| Method | default POST | `POST`, `PUT` or `PATCH`. |
| Payload | default Scout JSON | `Scout JSON` (below) or `Custom template`. |
| Body template | for custom | Your own body with placeholders. |
| Content type | default `application/json` | Sent as `Content-Type`. |
| Extra headers | no | One `Name: Value` per line. |
| Auth header name | default `Authorization` | Header that carries the secret below. |
| Auth header value | no (secret) | e.g. `Bearer <token>`. Stored in the keychain. |

**Scout JSON payload**

```json
{
  "source": "scout",
  "version": 1,
  "topic": "Solid-state batteries",
  "title": "Scout · Solid-state batteries: 2 new",
  "count": 2,
  "text": "plain-text body",
  "markdown": "Markdown body",
  "html": "HTML body",
  "url": "https://... (only for a single item, otherwise null)",
  "items": [
    {
      "title": "...",
      "url": "...",
      "source": "arXiv",
      "value": 82,
      "risk": 15,
      "priority": "must-read",
      "tldr": "...",
      "published": "2026-01-31"
    }
  ]
}
```

**Custom template.** Write the body yourself and insert `{title}`, `{text}`, `{markdown}`, `{html}`, `{url}`, `{topic}`, `{count}` and `{items}` (the items as a JSON array). When the content type contains `json`, values are JSON-escaped so they can go inside quotes. The default template is:

```json
{"text": "{title}\n\n{text}"}
```

That shape works as-is with many chat webhooks that accept a `text` field (Mattermost, Rocket.Chat, Google Chat, Zulip's Slack-compatible endpoint).

---

Missing a channel? [Request it](../../../issues/new?template=feature_request.yml) or [add it](../CONTRIBUTING.md#adding-a-notification-channel).

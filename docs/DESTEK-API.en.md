# Support API and webhooks

Connects a support workspace to your own systems (a CRM, order tracking, your own app).
Türkçe: [DESTEK-API.md](DESTEK-API.md)

- **API:** your system calls the server: reads conversations, answers, assigns, labels.
- **Webhooks:** the server calls your address when something happens in Support.

Both are set up in the app under **Support → Manage → API and webhooks** (admins).

## 1. API

Base address: `https://your-server/api/support/v1`, with the key on every request:

```bash
curl https://chat.example.com/api/support/v1/me -H "Authorization: Bearer mgk_…"
```

### 1.1 Keys

- Shown once, when made. The server keeps only its SHA-256.
- **Read only** or **read and write**, optionally with an end date.
- A key belongs to one workspace and acts with the role its maker has **now**. When they leave the
  workspace or are suspended, the key stops.
- Members, channel settings, webhooks and keys cannot be managed through the API.
- Never put a key into code that runs in a browser or a mobile app: it belongs on your server.

### 1.2 Endpoints

| Method and path | What it does |
| --- | --- |
| `GET /me` | The key's workspace, access and person |
| `GET /inboxes` · `/members` · `/teams` | Channels, members, teams |
| `GET /conversations?status=&assignee=&team=&inbox=&label=&before=` | Conversations, latest activity first, 50 a page. `status`: `open` (default), `pending`, `snoozed`, `resolved`, `all`. `assignee`: `none` or a username |
| `GET /conversations/{id}` | One conversation |
| `GET /conversations/{id}/messages?before=` | Messages, oldest first, 50 a page |
| `POST /conversations/{id}/messages` | A reply: `{"text": "…"}`. A private note: `{"kind": "note", "text": "…"}`. A WhatsApp template: `{"kind": "template", "template": {"name", "language", "params": []}}` |
| `POST /conversations/{id}/assign` | `{"user": "name" \| null, "team": id \| null}` |
| `POST /conversations/{id}/status` | `{"status": "open" \| "pending" \| "snoozed" \| "resolved", "snooze_until"?: ms}` |
| `POST /conversations/{id}/priority` | `{"priority": "none" \| "low" \| "medium" \| "high" \| "urgent"}` |
| `POST /conversations/{id}/labels` | `{"add": ["shipping"], "remove": []}` |
| `GET /contacts?q=&before=` · `POST /contacts` | Find customers, add one: `{"name", "email", "phone", "lang", "attrs"}` |
| `GET /contacts/{id}` · `PATCH /contacts/{id}` | One customer; change them |
| `POST /inboxes/{id}/messages` | A customer's message from your own channel (§1.4) |
| `POST /messages/{id}/delivery` | How a reply fared on your own channel (§1.4) |

Times are milliseconds since 1970. Next page: when `more` is true, lists take the last item's
`updated,id` as `before=1767000000000,42`; messages take the answer's `before` as `before=123`.

Private notes are **not** read out. Messages written through the API show "API: key name" in the app.

### 1.3 Errors, limits, retries

- Errors: `{"error": {"code": "not_found", "message": "…"}}`. Codes: 400 `bad_request`, 401 `unauthorized`,
  403 `forbidden`, 404 `not_found`, 409 `conflict`, 413 `too_large`, 429 `rate_limited`.
- 10 requests a second per key (bursts of 60). On 429 wait for `Retry-After`. 64 KB per request.
- Send `Idempotency-Key: order-1042-shipped` with a reply: if the connection drops and the request is
  repeated, the message is not sent twice; the first one is returned.

### 1.4 Your own channel

To bring your own app's chat into Support, open a channel with **Channels → Add a channel → API**; its
line shows the channel id.

1. A customer writes: `POST /inboxes/{channel}/messages`
   `{"sender": "customer-7", "name": "Ayşe", "text": "Hello", "external_id": "message-123"}`.
   `sender` is the customer's lasting id on your side. A repeated `external_id` is ignored.
2. An agent answers: a `message.created` webhook with `message.kind` = `out`; who it is for is in
   `conversation.contact.external_id`.
3. Optionally report back: `POST /messages/{id}/delivery` `{"status": "delivered"}`
   (`sent`, `delivered`, `read`, or `failed` with `error`).

You cannot write in the name of a real channel's customers (WhatsApp, the site widget…).

## 2. Webhooks

The address must be `https://` and public; internal addresses are refused, redirects not followed.

### 2.1 Events

| Event | In `data` |
| --- | --- |
| `conversation.created` | `conversation` |
| `message.created` | `conversation`, `message` (in and out; private notes are **never** sent) |
| `conversation.assigned` | `conversation`, `user`, `team`, `by`, `rule` |
| `conversation.status` | `conversation`, `status`, `by`, `rule` |
| `csat.answered` | `conversation`, `rating`, `comment` |
| `sla.missed` | `conversation`, `kinds` (`first`, `next`, `resolve`) |
| `bot.handoff` | `conversation`, `why`: the bot handed over to a person |
| `rule` | `conversation`, `rule`: an automation rule's "Call a webhook" (needs no subscription) |
| `ping` | "Send a test" in the app |

The body is `{"id": "evt_…", "event", "created", "workspace": {"id", "name"}, "data"}`.

### 2.2 Check the signature

Every request has `X-Magnup-Signature: t=<seconds>,v1=<hex>`; `v1` is the HMAC-SHA256 of
`"<t>.<body>"` with your signing secret (`whsec_…`). Use the **raw body** and refuse a `t` older than
five minutes. Python and Node examples: [DESTEK-API.md §2.2](DESTEK-API.md).

### 2.3 Delivery

- Answer 2xx within 10 seconds; do long work later.
- Otherwise it is tried again after 1 min, 5 min, 30 min, 2 h, 6 h and 12 h. An event may come twice
  (use `id`) and out of order (use `created`).
- A 410 turns the webhook off. So do three days without success; the app says why.
- Recent deliveries can be seen and sent again in the app. Their contents are kept for 7 days at most
  and go when the customer is deleted.

Limits: 10 webhooks and 20 keys per workspace.

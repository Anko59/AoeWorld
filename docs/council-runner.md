# The Palace audience

With a councillor seated, choose **Open the Palace**. Send a message to
one adviser or the whole council. Reports, requests and the verdict on each order
appear here. Use the share slider to set the seat's spending limit. Costs are
shown as food, wood, gold and stone. Approve a request to allow that particular
order above its share. Release an officer to let the seat give the held order.

The Marshal directs armies and the Chancellor directs Governors. The High Admiral
orders ships and landings. The Spymaster sends Rangers to watch and scout.
The High Chaplain assigns Abbots and directs monks. The Master of Coin runs
trade routes and buys or sells a lot against a stock threshold. **Tribute
always asks the King**, including when there is enough in the seat’s share.
The request shows the recipient, amount and debit including fees. Refuse it
to cancel. Training unavailable officers returns a refusal from the game.

## Operator

The default is off. No key means **No adviser**. Enabling this sends the
player's messages, own roster, stocks, council history and reports to an
external model provider and can incur charges. Do this only with approval.
The server process needs access to the operator's unlocked Secret Service and
the secret-tool executable. Store the key interactively before startup, for
example with `secret-tool store --label='Palace' service aoeworld-council profile evening`.
Set AOE_COUNCIL_PROFILE to evening for that server. The server reads the key
once at startup. Never put it in a command argument, source file or environment.
AOE_COUNCIL_BASE_URL defaults to https://openrouter.ai/api/v1 and must use HTTPS.
AOE_COUNCIL_MODEL defaults to deepseek/deepseek-v3.2. The endpoint must support
OpenAI chat completions and JSON object responses. Redirects are disabled.

Each seat wakes once a game minute, on role alerts and on incoming messages.
One wake can use eight tools, including read calls. A read may require another
completion. The server waits for replies on a worker. The game records only
the resulting ordinary player commands. Playing a recording never calls the
provider. The audience, notes and spending settings live for this match in
memory and reset when loading a save or replacing a councillor.

## Four hours at normal speed

[OpenRouter's DeepSeek V3.2 listing](https://openrouter.ai/deepseek/deepseek-v3.2)
showed $0.259 per million input tokens and $0.80 per million output tokens.
Assume 10,000 input and 1,000 output tokens **total per wake**, counting repeated
context on tool rounds. One wake costs $0.00339. Two seats waking 240 times
each cost about $1.63. Six seats cost about $4.88. Another 100 event or chat
wakes add about $0.34. At double speed the scheduled cost doubles. This is
an estimate, not a budget ceiling. No paid calls were used to measure usage.

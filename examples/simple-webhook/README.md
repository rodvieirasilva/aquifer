# Webhook demo

Aquifer POSTs a signed JSON payload to a tiny Node receiver whenever a
`Webhook` resource matches an event. This demo changes the `demo-greeting`
flag and checks the delivery end to end.

## Scripted test

```bash
cargo build
./examples/simple-webhook/test.sh
```

It starts Aquifer (`:8831`) and `receiver.mjs` (`:8832`), applies
`aquifer/demo.yaml`, changes the flag through `/v1/resources/Flag`, waits for
the delivery, and verifies `x-aquifer-signature` is the HMAC-SHA256 of the raw
body using `AQUIFER_WEBHOOK_SECRET`.

## Manual demo

```bash
mise r examples:simple-webhook
# change the flag in the UI or with the curl command it prints
tail -f examples/simple-webhook/run/received.jsonl
mise r examples:simple-webhook:down
```

## Files

- `aquifer/demo.yaml` - a `Webhook` (event `flag.changed`) and a `Flag`.
- `receiver.mjs` - records each POST as one JSONL line.
- `verify.mjs` - asserts the event, delivery id and HMAC signature.

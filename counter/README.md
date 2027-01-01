# The counter

Adds up the usage numbers of those who switched them on in Falkonda. Nobody has to, and it starts off.

- `POST /` takes the message that the program shows under *Show what is sent*, and adds it to the sums of the day.
- `GET /` gives the sums of the last 90 days to everybody, without what is rare.
- It keeps no single message, no address of a connection and no time of the day, and writes no logs.

It runs on Cloudflare's free plan, at an address that ends in `workers.dev`. **It is not online yet.**

## Trying it

```sh
cargo test                                          # what a message may say
cargo install worker-build && npm install -g wrangler
wrangler d1 migrations apply SUMS --local
wrangler dev --local --port 8799
FALKONDA_COUNT_TO=http://127.0.0.1:8799/ falkonda   # then Settings, Usage numbers
```

## Putting it online

1. The privacy page is public, with a name and an address for questions.
2. `wrangler d1 create falkonda-sums`, its id into `wrangler.toml`, `wrangler d1 migrations apply SUMS --remote`, `wrangler deploy`.
3. The address into `ADDRESS` of `ecad/crates/count/src/lib.rs`. From the next version on the switch shows.

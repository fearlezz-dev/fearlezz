# Durable Object stores from Rust: spike result (2026-12-01)

Question: can the Repo and Space stores be Durable Objects written in Rust with workers-rs, or must the shell be TypeScript?

Answer: Rust. Tested with workers-rs 0.9.0 (what `ee/host` uses), worker-build 0.9.0, wrangler 4.156.0, all under `wrangler dev --local`. The spike branch was deleted after this note.

| Piece | Result |
|---|---|
| DO SQLite | `state.storage().sql().exec(q, bindings)`, typed rows via `.to_array::<T>()`. `transactionSync` is not bound in 0.9.0: a small extern (below). Commit, returned error and constraint failure all behave. `BEGIN` through `exec` is refused. The async `storage().transaction(..)` also rolls back SQL. |
| Alarms | `set_alarm`, `get_alarm`, `async fn alarm`; re arming in the handler works. |
| Queues | `features = ["queue"]`, `send`, `#[event(queue)]` with `attempts`, `retry`, `ack`; dead letter queue reached after `max_retries`. |
| Workflows | Not in 0.9.0. About 15 lines of externs plus a 6 line `entry.js` class extending `WorkflowEntrypoint`, which leans on a worker-build shim internal (fragile). Upstream cloudflare/workers-rs#918 would replace it. Only needed for slice 6 (moving repositories), so it can wait for upstream. |

## Lessons for the design

- A failing alarm handler ran 7 times (backoff doubling from about 2 s, last at about 139 s), then the alarm was cleared, and the rows each failed run wrote were kept. So: the handler re arms first, risky work (GitHub) happens before the one local transaction, every step is safe to run twice, and the cron watchdog re arms a store whose heartbeat is stale. Miniflare only; production unconfirmed.
- Wasm 492 KB raw, 192 KB gzip at `-Oz` for the spike alone. Cold start not measured.

## The transaction binding

```rust
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = Object)]
    type StorageExt;
    #[wasm_bindgen(method, catch, js_name = transactionSync)]
    fn transaction_sync(this: &StorageExt, cb: &js_sys::Function) -> std::result::Result<JsValue, JsValue>;
}

fn sql_tx<F: FnOnce() -> std::result::Result<(), JsValue> + 'static>(state: &State, f: F) -> Result<()> {
    let storage = state.storage();
    let ext: &StorageExt = storage.as_raw().unchecked_ref();
    let cb = Closure::once_into_js(f);
    ext.transaction_sync(cb.unchecked_ref()).map(|_| ()).map_err(Error::from)
}
```

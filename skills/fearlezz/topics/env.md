# Environments

`[env]` makes a fresh checkout usable, gives checks their toolchain, and runs services. With `shell` set (the devenv piece sets `devenv shell --`), every check runs inside it and the `[env] inputs` files are inputs of every check. Fearlezz prepares a checkout once before its first run (and the base checkout before a look), starts services only for checks with `needs = ["services"]`, and passes their ports as env vars. Do not start or stop services yourself; `fearlezz setup down` stops this checkout's services by hand.

```toml
use = ["devenv"]           # checks run inside devenv shell; prepare, up, down and ports from devenv

[env]
clone = ["node_modules"]   # copied copy-on-write from the main checkout
clone_when = ["bun.lock"]  # only while these match the main checkout
reset = "rm -rf .devenv/state/postgres"   # wipes data before the final stage runs the checks that need it

[check.e2e]
run = "bun run e2e"        # sees WEB_HTTP_PORT and the other ports
stage = "look"
needs = ["services"]
```

A preview deploy is a service that lives remotely. `[env] preview` deploys the checkout and prints its URL; a check with `needs = ["preview"]` gets the last URL it printed as `FEARLEZZ_PREVIEW_URL`. It runs at the checkout root in the `[env] shell` with a clean environment, like a check: the base variables, the `[env] env` names, the `[env] secrets` (fetched and masked as a check's are) and `FEARLEZZ_PREVIEW_NAME` (the branch made safe for a URL, `pr-<number>` for a pull request in CI, `commit-<sha>` on a detached HEAD, `base-<tree>` for the base a look compares with). Print a URL tied to this deploy (a version URL), not only an alias another deploy can move; the last URL printed after the deploy starts counts, so a banner the shell prints first never does. A checkout deploys each tree once; a later check or run in it reuses that URL. A preview that fails or prints no URL fails each check that needs it, without running it, with the fix. In CI the job summary and the proof name the URL. Changing `preview` or `secrets` weakens the proof, as any `[env]` part does.

```toml
[env]
preview = "wrangler versions upload --preview-alias $FEARLEZZ_PREVIEW_NAME"
secrets = ["CLOUDFLARE_API_TOKEN"]

[check.site-look]
run = "playwright test"
stage = "look"
needs = ["preview"]
```

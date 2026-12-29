# `devenv shell` gives Rust and the scripts below. `devenv test` runs the full local check.
# Script names avoid `test` and `fmt`, which lose to the shell builtin and coreutils.
{ lib, pkgs, ... }:

let
  # The proof host's secrets come from secretspec.toml, kept in 1Password; adding one there
  # is enough for push-secrets to carry it into the Worker.
  hostSecrets = builtins.attrNames (builtins.fromTOML (builtins.readFile ./secretspec.toml)).profiles.production;
  # secretspec takes its options after the subcommand.
  secretspecOptions = ''--provider "onepassword://Seamlezz Production" --profile production'';
  # The Cloudflare token wrangler deploys with lives in its own profile, so it never becomes
  # one of the Worker's secrets. The deploy workflow (.github/workflows/deploy-host.yml) reads
  # it through a service account of its own.
  deployOptions = ''--provider "onepassword://Seamlezz Production" --profile deploy'';
  # The proof host uses worker 0.9, which needs worker-build 0.9; nixpkgs still has 0.8.7.
  # Drop this once nixpkgs has 0.9.
  worker-build = pkgs.worker-build.overrideAttrs (final: old: {
    version = "0.9.0";
    src = pkgs.fetchFromGitHub {
      owner = "cloudflare";
      repo = "workers-rs";
      tag = "v${final.version}";
      hash = "sha256-zmeQp7db2rwfECp9p5NthKvzsZFnQPFO+eueIhFsIwE=";
      fetchSubmodules = true;
    };
    cargoDeps = pkgs.rustPlatform.fetchCargoVendor {
      inherit (final) src;
      hash = "sha256-EbRwSrxRys2EcDfB88apmH5Rm0NUWLKtmGPS77fAhpI=";
    };
  });
in
{
  languages.rust = {
    enable = true;
    channel = "stable";
    components = [ "rustc" "cargo" "clippy" "rustfmt" "rust-analyzer" ];
    # The proof host in ee/ is a Cloudflare Worker built to wasm.
    targets = [ "wasm32-unknown-unknown" ];
  };

  # bun installs, builds and tests the proof host's page (ee/app); typescript type checks it.
  # secretspec reads 1Password through op (CI pushes the shell to Cachix with a token kept there).
  # oxlint, prettier and stylua are the tools the language pieces' tests run; kustomize through sops the infra pieces'.
  # dart runs the test helper of the flutter-look piece.
  # gh fills a release of Fearlezz and makes it public (the github piece).
  # nodejs runs Playwright, which takes the page's pictures (ee/app/e2e) and drives the page
  # `say ask --show` opens (crates/fearlezz/e2e).
  packages = [ pkgs.git pkgs.gh pkgs.ffmpeg pkgs.ast-grep pkgs.actionlint pkgs.shellcheck pkgs.jq pkgs.yq-go pkgs.gitleaks pkgs.trufflehog pkgs.betterleaks pkgs.osv-scanner pkgs.zizmor pkgs.kustomize pkgs.kubeconform pkgs.kubernetes-helm pkgs.opentofu pkgs.yamllint pkgs.sops pkgs.wrangler worker-build pkgs.secretspec pkgs._1password-cli pkgs.bun pkgs.typescript pkgs.oxlint pkgs.prettier pkgs.stylua pkgs.dart pkgs.nodejs ];

  # Playwright's browsers come from nixpkgs, so no download on any machine. They only fit the
  # same Playwright version: @playwright/test in ee/app/package.json and in
  # crates/fearlezz/e2e/package.json pins the version of pkgs.playwright-driver, and moves with it.
  env.PLAYWRIGHT_BROWSERS_PATH = "${pkgs.playwright-driver.browsers-chromium}";
  env.PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS = "true";

  scripts = {
    format = {
      description = "Format all Rust code";
      exec = ''cd "$DEVENV_ROOT" && cargo fmt --all'';
    };
    check = {
      description = "Prove this commit with every check, fresh, as CI does";
      exec = ''
        set -euo pipefail
        cd "$DEVENV_ROOT"
        cargo build --quiet
        # Proves the commit, not the work: no journal, and never "ready to merge".
        target/debug/fearlezz run --ci "$@"
      '';
    };
    host-push-secrets = {
      description = "Copy the proof host's secrets from 1Password into the Worker";
      exec = ''
        set -euo pipefail
        cd "$DEVENV_ROOT/ee/host"
        for name in ${lib.escapeShellArgs hostSecrets}; do
          # Read first: a secret that cannot be read stops the push before anything is sent,
          # so none is ever pushed empty.
          value="$(secretspec get "$name" ${secretspecOptions} --reason "push the proof host's secrets into its Worker")"
          printf '%s' "$value" | secretspec run ${deployOptions} --reason "push the proof host's secrets into its Worker" -- wrangler secret put "$name"
        done
      '';
    };
    host-deploy = {
      description = "Apply the proof host's D1 migrations and deploy its Worker";
      exec = ''
        set -euo pipefail
        cd "$DEVENV_ROOT/ee/host"
        reason="deploy the proof host"
        secretspec run ${deployOptions} --reason "$reason" -- wrangler d1 migrations apply DB --remote
        # HOST_FEATURES builds in the tests' routes (ee/host/Cargo.toml); a deploy never has them.
        secretspec run ${deployOptions} --reason "$reason" -- env -u HOST_FEATURES wrangler deploy
      '';
    };
  };

  # The page's packages, before every shell, so a fresh checkout's checks find them; with the
  # lockfile met it takes a few milliseconds.
  tasks."app:install" = {
    exec = ''bun install --frozen-lockfile --silent --cwd "$DEVENV_ROOT/ee/app"'';
    before = [ "devenv:enterShell" ];
  };

  # The same for the tests of the page `say ask --show` opens, a package of the core's own, since
  # the core takes nothing from ee/.
  tasks."asks:install" = {
    exec = ''bun install --frozen-lockfile --silent --cwd "$DEVENV_ROOT/crates/fearlezz/e2e"'';
    before = [ "devenv:enterShell" ];
  };

  # The agent hooks `fearlezz setup sync` writes call a bare `fearlezz`, so this checkout's own
  # build answers them, not an older copy elsewhere on PATH.
  enterShell = ''export PATH="$DEVENV_ROOT/target/debug:$PATH"'';

  enterTest = "check";
}

# Releases

`[release.<place>]` names a place a release goes to. Its `dry` run becomes the check `release/<place>` at the last stage, so a release pull request proves the bumped version will publish. `fearlezz run --release` (CI, after the release is tagged) publishes to every place that does not have its version yet and waits until each shows it; places that have it are skipped, so running it again finishes a half done release. `fearlezz run --release --plan` only asks each place what it has: it runs no publish command, and exits non-zero until every place has the release. A place with `files` compares them, so plan it where the released files are, such as the release job; files built again elsewhere may differ. Never run `fearlezz run --release` yourself unless the developer asks for the release. The version is the one in the place's own file (`Cargo.toml`, `package.json`, `pubspec.yaml`), which release-please bumps. An Apple app names its file with `version`: its `Info.plist` (`CFBundleShortVersionString`, bumped by release-please's `xml` updater) or, for an Xcode project, the `.xcconfig` that sets `MARKETING_VERSION` (bumped by its `generic` updater); never `project.pbxproj`, which release-please cannot bump.

```toml
use = ["crates", "github"]     # built in: crates, npm, pub (dry run, publish, landed), github (files on the release)

[release.github]
version = "Cargo.toml"         # the file the version comes from
files = ["dist/*.tar.gz"]      # built before the release; landed when it is public and each is there with the same digest;
                               # a draft ("draft" and "force-tag-creation" in release-please's config) is filled, then made
                               # public, so a failed build never leaves an empty release
# tag = "v{version}"           the default

[release.homebrew]             # a Homebrew tap: publish, landed and keeps = "newest" are built in
version = "Cargo.toml"
tap = "acme/homebrew-tap"      # landed when it holds exactly this formula, as Formula/widget.rb
formula = "packaging/widget.rb"   # kept here; each release fills in {{version}}, {{tag}} and {{sha256 <file>}}
files = ["dist/*.tar.gz"]      # the files whose digests the formula names
after = ["github"]             # pushed with the secret HOMEBREW_TAP_DEPLOY_KEY, a deploy key of the tap that may write

[release.shop]                 # a place of your own
dry = "shop check"
publish = "shop push"          # sees FEARLEZZ_VERSION, FEARLEZZ_TAG, env and secrets; the files are its arguments ("$@")
landed = "shop has \"$FEARLEZZ_VERSION\""   # exits 0 once the place has it
version = "package.json"
env = ["SHOP_REGION"]          # seen by publish and landed, shown as it is; never by the dry run
secrets = ["SHOP_TOKEN"]       # a token CI gives the job, for publish and landed only; shows as *** in what they print;
                               # without it the tool logs in its own way (cargo login, OIDC trusted publishing)
# wait = 600                   seconds it may take to show the version
# after = ["github"]           not tried until these places are done
# keeps = "newest"             it holds one version, as a Homebrew tap does: a prerelease, or a release origin has a newer
                               # tag than, leaves it as it is and counts as done, so an older release never moves it back
```

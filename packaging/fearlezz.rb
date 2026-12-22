class Fearlezz < Formula
  desc "Proof for work done by AI agents"
  homepage "https://github.com/fearlezz-dev/fearlezz"
  version "{{version}}"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fearlezz-dev/fearlezz/releases/download/{{tag}}/fearlezz-aarch64-apple-darwin.tar.gz"
      sha256 "{{sha256 fearlezz-aarch64-apple-darwin.tar.gz}}"
    end
    on_intel do
      url "https://github.com/fearlezz-dev/fearlezz/releases/download/{{tag}}/fearlezz-x86_64-apple-darwin.tar.gz"
      sha256 "{{sha256 fearlezz-x86_64-apple-darwin.tar.gz}}"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fearlezz-dev/fearlezz/releases/download/{{tag}}/fearlezz-aarch64-unknown-linux-musl.tar.gz"
      sha256 "{{sha256 fearlezz-aarch64-unknown-linux-musl.tar.gz}}"
    end
    on_intel do
      url "https://github.com/fearlezz-dev/fearlezz/releases/download/{{tag}}/fearlezz-x86_64-unknown-linux-musl.tar.gz"
      sha256 "{{sha256 fearlezz-x86_64-unknown-linux-musl.tar.gz}}"
    end
  end

  def install
    bin.install "fearlezz"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/fearlezz --version")
  end
end

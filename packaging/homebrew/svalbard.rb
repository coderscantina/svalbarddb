class Svalbard < Formula
  desc "Fills a drive with an offline AI kit: chat, coding, images, speech and Wikipedia"
  homepage "https://github.com/coderscantina/svalbarddb"
  version "@VERSION@"
  license "FSL-1.1-ALv2"

  on_macos do
    on_arm do
      url "https://github.com/coderscantina/svalbarddb/releases/download/v#{version}/svalbard-macos-arm64"
      sha256 "@SHA256_MACOS_ARM64@"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/coderscantina/svalbarddb/releases/download/v#{version}/svalbard-linux-arm64"
      sha256 "@SHA256_LINUX_ARM64@"
    end
    on_intel do
      url "https://github.com/coderscantina/svalbarddb/releases/download/v#{version}/svalbard-linux-x64"
      sha256 "@SHA256_LINUX_X64@"
    end
  end

  def install
    asset = if OS.mac?
      "svalbard-macos-arm64"
    elsif Hardware::CPU.arm?
      "svalbard-linux-arm64"
    else
      "svalbard-linux-x64"
    end
    bin.install asset => "svalbard"
  end

  test do
    system bin/"svalbard", "--version"
  end
end

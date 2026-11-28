#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "Linux 安装包必须在 Linux 上构建（需要 WebKitGTK），不能从 Windows 交叉编译。"
  exit 1
fi

sudo apt-get update
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev \
  build-essential \
  curl \
  wget \
  file \
  libxdo-dev \
  libssl-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  patchelf

npm install
npx tauri build --bundles appimage,deb

mkdir -p release
cp -f src-tauri/target/release/bundle/appimage/*.AppImage release/ 2>/dev/null || true
cp -f src-tauri/target/release/bundle/deb/*.deb release/ 2>/dev/null || true
ls -lh release

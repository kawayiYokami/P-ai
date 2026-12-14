#!/bin/sh
# P-ai macOS 安装脚本
#
# 用法：
#   curl -fsSL https://github.com/kawayiYokami/P-ai/releases/latest/download/install-macos.sh | sh
#
# 做的事：从 GitHub Releases 下载 P-ai 的 .app.tar.gz，校验 SHA-256，解包后
# 放进 /Applications（不可写时退到 ~/Applications），旧版本原位替换。
# 从 /Applications 启动可避开 macOS 的 App Translocation，自动更新才能写入。
#
# 选项：
#   --version <vX.Y.Z>  安装指定版本（默认最新）
#   --mirror <前缀>      给 GitHub 链接加镜像前缀，例如 https://gh-proxy.org/
#   --keep-quarantine   保留系统隔离标记（默认移除，否则首次打开会被拦）
#   -h, --help          显示本说明

set -eu

REPO="kawayiYokami/P-ai"
APP_NAME="P-ai.app"
ASSET="P-ai.app.tar.gz"
VERSION=""
MIRROR=""
KEEP_QUARANTINE=0

usage() {
  cat <<'EOF'
P-ai 安装脚本

  --version <vX.Y.Z>  安装指定版本，默认最新
  --mirror <前缀>      下载链接加镜像前缀，例如 https://gh-proxy.org/
  --keep-quarantine   保留隔离标记（默认移除）
  -h, --help          显示本说明
EOF
}

die() {
  printf '安装失败：%s\n' "$*" >&2
  exit 1
}

while [ $# -gt 0 ]; do
  case "$1" in
    --version)
      [ $# -ge 2 ] || die "--version 需要版本号"
      VERSION="$2"
      shift 2
      ;;
    --version=*) VERSION="${1#*=}"; shift ;;
    --mirror)
      [ $# -ge 2 ] || die "--mirror 需要前缀"
      MIRROR="$2"
      shift 2
      ;;
    --mirror=*) MIRROR="${1#*=}"; shift ;;
    --keep-quarantine) KEEP_QUARANTINE=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) usage >&2; die "未知参数：$1" ;;
  esac
done

[ "$(uname -s)" = "Darwin" ] || die "这个脚本只用于 macOS"
command -v curl >/dev/null 2>&1 || die "找不到 curl"
command -v tar >/dev/null 2>&1 || die "找不到 tar"
command -v shasum >/dev/null 2>&1 || die "找不到 shasum"

if [ -n "$VERSION" ]; then
  case "$VERSION" in
    v*) ;;
    *) VERSION="v$VERSION" ;;
  esac
  BASE="https://github.com/$REPO/releases/download/$VERSION"
else
  BASE="https://github.com/$REPO/releases/latest/download"
fi
if [ -n "$MIRROR" ]; then
  case "$MIRROR" in
    */) ;;
    *) MIRROR="$MIRROR/" ;;
  esac
  BASE="$MIRROR$BASE"
fi

TMP="$(mktemp -d "${TMPDIR:-/tmp}/pai-install.XXXXXX")"
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT INT TERM

printf '下载 %s/%s\n' "$BASE" "$ASSET"
curl -fL --retry 3 --connect-timeout 20 --progress-bar -o "$TMP/$ASSET" "$BASE/$ASSET" \
  || die "下载失败，检查网络后重试（可用 --mirror 指定镜像）"

curl -fsL --retry 3 --connect-timeout 20 -o "$TMP/$ASSET.sha256" "$BASE/$ASSET.sha256" \
  || die "下载校验文件失败"
EXPECTED="$(awk 'NR==1{print $1}' "$TMP/$ASSET.sha256")"
[ -n "$EXPECTED" ] || die "校验文件内容为空"
ACTUAL="$(shasum -a 256 "$TMP/$ASSET" | awk '{print $1}')"
[ "$EXPECTED" = "$ACTUAL" ] || die "SHA-256 不匹配（期望 $EXPECTED，实际 $ACTUAL），已中止安装"
printf '校验通过：%s\n' "$ACTUAL"

mkdir -p "$TMP/x"
tar -xzf "$TMP/$ASSET" -C "$TMP/x" || die "解包失败"
SRC="$TMP/x/$APP_NAME"
if [ ! -d "$SRC" ]; then
  SRC="$(find "$TMP/x" -maxdepth 1 -name '*.app' -type d | head -n 1)"
fi
[ -n "$SRC" ] && [ -d "$SRC" ] || die "包内没有找到 .app"
APP_NAME="$(basename "$SRC")"

APPS="/Applications"
if [ ! -d "$APPS" ] || [ ! -w "$APPS" ]; then
  APPS="$HOME/Applications"
  mkdir -p "$APPS"
fi

if pgrep -x "${APP_NAME%.app}" >/dev/null 2>&1; then
  printf '提示：P-ai 正在运行，安装完成后请从菜单栏退出现有实例再重新打开。\n'
fi

# 先落到同目录的临时名再替换：中途失败时旧版本仍然在
STAGE="$APPS/.$APP_NAME.new"
OLD="$APPS/.$APP_NAME.old"
rm -rf "$STAGE" "$OLD"
ditto "$SRC" "$STAGE" || die "复制到 $APPS 失败"
if [ ! -f "$STAGE/Contents/Info.plist" ]; then
  rm -rf "$STAGE"
  die "复制结果不完整（缺少 Contents/Info.plist）"
fi
if [ -d "$APPS/$APP_NAME" ]; then
  mv "$APPS/$APP_NAME" "$OLD" || { rm -rf "$STAGE"; die "无法移走旧版本"; }
fi
if ! mv "$STAGE" "$APPS/$APP_NAME"; then
  if [ -d "$OLD" ]; then
    mv "$OLD" "$APPS/$APP_NAME" || true
  fi
  die "替换失败，已回滚到旧版本"
fi
rm -rf "$OLD"

if [ "$KEEP_QUARANTINE" -eq 0 ]; then
  xattr -dr com.apple.quarantine "$APPS/$APP_NAME" 2>/dev/null || true
fi

printf '已安装：%s\n' "$APPS/$APP_NAME"
if [ "$KEEP_QUARANTINE" -eq 0 ]; then
  printf '首次打开：右键点图标 → 打开（隔离标记已移除，通常可直接双击）。\n'
else
  printf '首次打开：右键点图标 → 打开，或到「系统设置 → 隐私与安全性」点「仍要打开」。\n'
fi
printf '之后请从「应用程序」启动，不要从下载目录或 DMG 里启动。\n'

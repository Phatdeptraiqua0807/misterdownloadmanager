#!/usr/bin/env bash
# MDM's own ffmpeg for Windows (#2316) and Android (#2349): ffmpeg built with only what MDM uses
# (tools/ffmpeg/components.txt), in place of a general-purpose build ten times its size.
#
#   tools/ffmpeg/build.sh <win64|winarm64|win32> <out dir>
#   tools/ffmpeg/build.sh <android-arm64-v8a|android-armeabi-v7a|android-x86_64> <out dir>
#
# On Linux (x86-64), with curl, make, nasm, meson, ninja, pkg-config, python3, perl and zip; Android
# also needs the NDK android/app/build.gradle.kts names (NDK_REVISION below) in ANDROID_NDK_ROOT.
# Every source and the Windows toolchain (llvm-mingw) is downloaded at a pinned version and checked
# against its SHA-256 below before anything is unpacked; a mismatch stops the build. ffmpeg's
# libraries are shared (ffmpeg and ffprobe share them) and every other library is linked into them,
# so nothing but the system's own libraries is needed (checked at the end). The zip:
#
#   mdm-ffmpeg-<ffmpeg version>-<MDM_BUILD>-<target>.zip
#     Windows: bin/ ffmpeg.exe, ffprobe.exe, their DLLs, README.txt (versions, sources, configure
#              line) and each library's licence (LICENSE-*.txt)
#     Android: lib/<abi>/ libffmpeg.so and libffprobe.so (the programs, under the names Android
#              installs a library by, so that the system puts them in the app's native-library
#              folder, where it lets them run) and libav*.so, libsw*.so (no version in their names
#              or sonames: Android installs only lib*.so); licenses/ README.txt and LICENSE-*.txt;
#              recipe.sha256, this recipe's hash (the Android build checks it is the checkout's)
#
# Windows is LGPL 2.1 or later (no --enable-gpl; TLS by Windows' own Schannel). Android has no TLS
# of its own for a program, and yt-dlp hands a live stream's HLS over HTTPS to ffmpeg: OpenSSL 3
# (Apache-2.0) is linked in, which makes that build LGPL 3 or later (--enable-version3).
# Certificates come from SSL_CERT_FILE, which MDM sets (crates/tools/src/android.rs). Android's
# libraries are 16 KB aligned (Google Play's rule for Android 15's 16 KB pages; checked below).
#
# MDM installs its version as <ffmpeg's major.minor>.<MDM_BUILD> (9.1.20261203): MDM_BUILD is
# this recipe's date, raised whenever the recipe changes (a new MDM_BUILD is a new version MDM
# updates to). Run by .github/workflows/ffmpeg.yml, which tests the Windows zips, and by
# .github/actions/ffmpeg-android (ffmpeg-android.yml tests those on an emulator); both test with
# tools/ffmpeg/test.py.
set -euo pipefail

TARGET=${1:?target: win64, winarm64, win32, android-arm64-v8a, android-armeabi-v7a or android-x86_64}
OUT=$(mkdir -p "${2:?out dir}" && cd "$2" && pwd)
HERE=$(cd "$(dirname "$0")" && pwd)
WORK=${WORK:-$PWD/ffmpeg-build-$TARGET}
JOBS=${JOBS:-$(nproc)}

MDM_BUILD=20261203
FFMPEG_VERSION=9.1
# Android: the NDK android/app/build.gradle.kts builds with, and the app's minSdk.
NDK_REVISION=28.2.13676358
ANDROID_API=26

# name|url|sha256|targets (all, win or android)
SOURCES=(
  "ffmpeg|https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz|1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433|all"
  "llvm-mingw|https://github.com/mstorsjo/llvm-mingw/releases/download/20261117/llvm-mingw-20261117-ucrt-ubuntu-22.04-x86_64.tar.xz|e7a15a49a2ea95e9f3d8a9d0cfabe5052a4b10fb4777cc54de5a8c27b64bb701|win"
  "zlib|https://github.com/madler/zlib/releases/download/v1.4/zlib-1.4.tar.gz|02dd159783677a749c04adbdd02b55b8a2bcc7e054f51b76b549199a916ad584|win"
  "lame|https://downloads.sourceforge.net/project/lame/lame/3.100/lame-3.100.tar.gz|ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e|all"
  "opus|https://downloads.xiph.org/releases/opus/opus-1.6.1.tar.gz|6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1|all"
  "libvpx|https://github.com/webmproject/libvpx/archive/refs/tags/v1.16.0.tar.gz|7a479a3c66b9f5d5542a4c6a1b7d3768a983b1e5c14c60a9396edc9b649e015c|all"
  "openh264|https://github.com/cisco/openh264/archive/refs/tags/v2.7.0.tar.gz|5178775c8b440073e70920e97d195efff721c0e56d0a78cc82c919e95d54924d|all"
  "dav1d|https://downloads.videolan.org/pub/videolan/dav1d/1.5.5/dav1d-1.5.5.tar.xz|ca96b1d0ba3f01f55de7231d775892b64994ba061aaeeaaa4f662a390b3abf9e|all"
  "openssl|https://github.com/openssl/openssl/releases/download/openssl-3.5.10/openssl-3.5.10.tar.gz|809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03|android"
)

OPUS= ; VPX_AS= ; ANDROID= ; NDK= ; PIC=
case "$TARGET" in
  win64) TRIPLE=x86_64-w64-mingw32; ARCH=x86_64; FAMILY=x86_64; VPX=x86_64-win64-gcc; H264=x86_64; VPX_AS=--as=nasm ;;
  # Opus can't ask Windows on ARM what the processor has: its NEON code always, as ARM64 has it.
  winarm64) TRIPLE=aarch64-w64-mingw32; ARCH=aarch64; FAMILY=aarch64; VPX=arm64-win64-gcc; H264=arm64; OPUS=--disable-rtcd ;;
  win32) TRIPLE=i686-w64-mingw32; ARCH=x86; FAMILY=x86; VPX=x86-win32-gcc; H264=i386; VPX_AS=--as=nasm ;;
  # Android: CLANG names the NDK's compilers (<CLANG><api>-clang), HOST is autoconf's name, LIBS
  # the sysroot's library folder, OSSL OpenSSL's target.
  android-arm64-v8a) ABI=arm64-v8a; CLANG=aarch64-linux-android; HOST=aarch64-linux-android; LIBS=aarch64-linux-android
    ARCH=aarch64; FAMILY=aarch64; CPU=aarch64; VPX=arm64-android-gcc; H264=arm64; OSSL=android-arm64 ;;
  # Opus's ARMv7 assembly is in a syntax the NDK's clang doesn't read: its C and NEON intrinsics.
  android-armeabi-v7a) ABI=armeabi-v7a; CLANG=armv7a-linux-androideabi; HOST=arm-linux-androideabi; LIBS=arm-linux-androideabi
    ARCH=arm; FAMILY=arm; CPU=armv7; VPX=armv7-android-gcc; H264=arm; OSSL=android-arm; OPUS=--disable-asm ;;
  android-x86_64) ABI=x86_64; CLANG=x86_64-linux-android; HOST=x86_64-linux-android; LIBS=x86_64-linux-android
    ARCH=x86_64; FAMILY=x86_64; CPU=x86_64; VPX=x86_64-android-gcc; H264=x86_64; OSSL=android-x86_64; VPX_AS=--as=nasm ;;
  *) echo "unknown target $TARGET" >&2; exit 2 ;;
esac
# Android: every static library goes into a shared one, so position-independent code throughout
# (not on Windows, where libtool's PIC flag would mark every object for export from the DLLs).
case "$TARGET" in android-*) ANDROID=1; PIC=--with-pic ;; esac
uses() { [ "$1" = all ] || { [ "$1" = android ] && [ -n "$ANDROID" ]; } || { [ "$1" = win ] && [ -z "$ANDROID" ]; }; }

# This recipe's hash, as the Android build reads it back (android/app/build.gradle.kts): the
# script and the component list, line endings aside.
RECIPE=$(cat "$HERE/build.sh" "$HERE/components.txt" | tr -d '\r' | sha256sum | cut -d' ' -f1)

if [ -n "$ANDROID" ]; then
  NDK=${ANDROID_NDK_ROOT:-${ANDROID_NDK_HOME:-}}
  [ -n "$NDK" ] && [ -f "$NDK/source.properties" ] || { echo "ANDROID_NDK_ROOT: no NDK $NDK_REVISION" >&2; exit 1; }
  NDK=$(cd "$NDK" && pwd)
  rev=$(sed -n 's/^Pkg\.Revision *= *//p' "$NDK/source.properties" | tr -d '\r')
  [ "$rev" = "$NDK_REVISION" ] || { echo "the NDK in $NDK is $rev, not $NDK_REVISION" >&2; exit 1; }
  case "$(uname -s)" in Darwin) TC=$NDK/toolchains/llvm/prebuilt/darwin-x86_64 ;; *) TC=$NDK/toolchains/llvm/prebuilt/linux-x86_64 ;; esac
fi

mkdir -p "$WORK/dl" "$WORK/src"
PREFIX="$WORK/prefix"
mkdir -p "$PREFIX/include" "$PREFIX/lib/pkgconfig"

# Each source, downloaded once, checked, unpacked into src/<name>.
fetch() {
  local name=$1 url=$2 sum=$3 file="$WORK/dl/${2##*/}"
  if [ ! -f "$file" ]; then curl -fsSL --retry 3 -o "$file.tmp" "$url" && mv "$file.tmp" "$file"; fi
  echo "$sum  $file" | sha256sum -c --quiet - || { echo "$name: SHA-256 mismatch" >&2; rm -f "$file"; exit 1; }
  rm -rf "$WORK/src/$name" && mkdir -p "$WORK/src/$name"
  tar -xf "$file" -C "$WORK/src/$name" --strip-components=1
}
for s in "${SOURCES[@]}"; do
  IFS='|' read -r name url sum for <<<"$s"
  if uses "$for"; then fetch "$name" "$url" "$sum"; fi
done

if [ -n "$ANDROID" ]; then
  export PATH="$TC/bin:$PATH"
  export CC=$CLANG$ANDROID_API-clang CXX=$CLANG$ANDROID_API-clang++ AR=llvm-ar RANLIB=llvm-ranlib NM=llvm-nm STRIP=llvm-strip
  export CFLAGS="-O2 -fPIC -I$PREFIX/include" CXXFLAGS="-O2 -fPIC -I$PREFIX/include" LDFLAGS="-L$PREFIX/lib"
  SYSROOT="$TC/sysroot/usr/lib/$LIBS"
  TRIPLE=$HOST
else
  export PATH="$WORK/src/llvm-mingw/bin:$PATH"
  export CC=$TRIPLE-clang CXX=$TRIPLE-clang++ AR=llvm-ar RANLIB=llvm-ranlib NM=llvm-nm STRIP=llvm-strip
  # 32-bit: SSE2, which MDM's own 32-bit build needs already (Rust's i686 targets do); LAME's SSE
  # code needs it.
  SSE=; [ "$TARGET" = win32 ] && SSE="-msse2"
  export CFLAGS="-O2 $SSE -I$PREFIX/include" CXXFLAGS="-O2 $SSE -I$PREFIX/include" LDFLAGS="-L$PREFIX/lib"
  SYSROOT="$WORK/src/llvm-mingw/$TRIPLE/lib"
fi
export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig" PKG_CONFIG_PATH="$PREFIX/lib/pkgconfig"

# zlib (PNG pictures, compressed MKV and MP4 headers): Windows' compiled from its sources as they
# are; Android has its own (libz.so, part of the NDK's stable API).
if [ -z "$ANDROID" ]; then
  ( cd "$WORK/src/zlib"
    for c in adler32 compress crc32 deflate gzclose gzlib gzread gzwrite infback inffast inflate \
             inftrees trees uncompr zutil; do $CC $CFLAGS -c $c.c -o $c.o; done
    $AR rcs "$PREFIX/lib/libz.a" ./*.o
    cp zlib.h zconf.h "$PREFIX/include/" )
fi

# LAME: MP3.
( cd "$WORK/src/lame"
  ./configure --host=$TRIPLE --prefix="$PREFIX" --disable-shared --enable-static --with-pic \
    --disable-frontend --disable-decoder --disable-gtktest
  make -j"$JOBS" >/dev/null && make install >/dev/null )

# Opus.
( cd "$WORK/src/opus"
  ./configure --host=$TRIPLE --prefix="$PREFIX" --disable-shared --enable-static --with-pic \
    --disable-doc --disable-extra-programs --disable-stack-protector $OPUS
  make -j"$JOBS" >/dev/null && make install >/dev/null )

# libvpx: the VP9 encoder only (ffmpeg decodes VP8 and VP9 itself). Android: the NDK's clang for
# the ARM assembly too (the NDK has no GNU assembler).
( cd "$WORK/src/libvpx"
  if [ -n "$ANDROID" ]; then export CROSS= AS=$CC LD=$CC; pic=--enable-pic; else export CROSS=$TRIPLE-; pic=; fi
  ./configure --target=$VPX --prefix="$PREFIX" --disable-shared --enable-static $pic \
    --disable-examples --disable-tools --disable-docs --disable-unit-tests \
    --disable-vp8 --disable-vp9-decoder --enable-vp9-encoder $VPX_AS
  make -j"$JOBS" >/dev/null && make install >/dev/null )

# OpenH264: H.264 for an exact part in an MP4 (its ARM assembly is left out on Windows on ARM).
# Android: its own makefile for the NDK (the compilers, 16 KB pages).
( cd "$WORK/src/openh264"
  if [ -n "$ANDROID" ]; then
    make -j"$JOBS" OS=android NDKROOT="$NDK" TARGET=android-$ANDROID_API NDKLEVEL=$ANDROID_API \
      ARCH=$H264 USE_ASM=Yes PREFIX="$PREFIX" install-static >/dev/null
  else
    asm=Yes; [ "$TARGET" = winarm64 ] && asm=No
    make -j"$JOBS" OS=mingw_nt ARCH=$H264 USE_ASM=$asm CC=$CC CXX=$CXX AR=$AR \
      PREFIX="$PREFIX" install-static >/dev/null
  fi )

# dav1d: AV1, for an exact part of an AV1 video.
cross="$WORK/cross-$TARGET.ini"
if [ -n "$ANDROID" ]; then
  cat >"$cross" <<EOF
[binaries]
c = '$CC'
cpp = '$CXX'
ar = 'llvm-ar'
strip = 'llvm-strip'
nasm = 'nasm'
[host_machine]
system = 'android'
cpu_family = '$FAMILY'
cpu = '$CPU'
endian = 'little'
EOF
else
  cat >"$cross" <<EOF
[binaries]
c = '$TRIPLE-clang'
cpp = '$TRIPLE-clang++'
ar = 'llvm-ar'
strip = 'llvm-strip'
windres = '$TRIPLE-windres'
nasm = 'nasm'
[host_machine]
system = 'windows'
cpu_family = '$FAMILY'
cpu = '$FAMILY'
endian = 'little'
EOF
fi
( cd "$WORK/src/dav1d"
  meson setup build --cross-file "$cross" --prefix="$PREFIX" --libdir=lib --buildtype=release \
    --default-library=static -Denable_tools=false -Denable_tests=false >/dev/null
  ninja -C build install >/dev/null )

# OpenSSL (Android): TLS for HTTPS, static, without its programs, engines or legacy ciphers. Its
# own Android targets find the NDK's clang on the PATH themselves.
if [ -n "$ANDROID" ]; then
  ( cd "$WORK/src/openssl"
    env -u CC -u CXX -u AR -u RANLIB -u NM -u STRIP -u CFLAGS -u CXXFLAGS -u LDFLAGS ANDROID_NDK_ROOT="$NDK" \
      ./Configure $OSSL -D__ANDROID_API__=$ANDROID_API -fPIC --prefix="$PREFIX" --libdir=lib \
        --openssldir=/system/etc/security no-shared no-module no-engine no-dso no-legacy no-tests \
        no-apps no-docs no-ui-console no-comp no-ssl3 no-weak-ssl-ciphers >/dev/null
    env -u CC -u CXX -u AR -u RANLIB -u NM -u STRIP -u CFLAGS -u CXXFLAGS -u LDFLAGS ANDROID_NDK_ROOT="$NDK" \
      make -j"$JOBS" build_libs >/dev/null
    env -u CC -u CXX -u AR -u RANLIB -u NM -u STRIP -u CFLAGS -u CXXFLAGS -u LDFLAGS ANDROID_NDK_ROOT="$NDK"       make install_dev >/dev/null )
fi

# The static libraries' own .pc files may name C++'s and pthreads' import libraries: linked
# from the toolchain's static archives instead (below), so no DLL of theirs is needed (Android
# has no libpthread at all: bionic's libc has it).
sed -i -E 's/ -l(stdc\+\+|c\+\+|pthread)\b//g' "$PREFIX"/lib/pkgconfig/*.pc
# (Android: also where such a name ends its line, which \b doesn't see after a +.)
if [ -n "$ANDROID" ]; then sed -i -E 's/ -l(stdc\+\+|c\+\+|pthread)( |$)/\2/g' "$PREFIX"/lib/pkgconfig/*.pc; fi

# ffmpeg: everything off, then the components MDM uses.
enable=()
while read -r kind name _; do
  case "$kind" in ''|'#'*) continue ;; esac
  enable+=("--enable-$kind=$name")
done <"$HERE/components.txt"

if [ -n "$ANDROID" ]; then
  # 16 KB pages, libc++ linked in (OpenH264 is C++; its .pc names no libm, which it needs), the
  # static libraries' symbols kept inside.
  system=(--target-os=android --arch=$ARCH --cross-prefix= --cc="$CC" --cxx="$CXX"
    --extra-ldflags="-L$PREFIX/lib -Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384 -Wl,--exclude-libs,ALL"
    --extra-libs="$SYSROOT/libc++_static.a $SYSROOT/libc++abi.a -lm"
    --enable-pic --enable-pthreads --enable-version3 --enable-openssl)
  [ "$ARCH" = arm ] && system+=(--cpu=armv7-a --enable-neon)
else
  system=(--target-os=mingw32 --arch=$ARCH --cross-prefix=$TRIPLE- --cc="$CC" --cxx="$CXX"
    --windres=$TRIPLE-windres --extra-ldflags="-L$PREFIX/lib"
    --extra-libs="$SYSROOT/libc++.a $SYSROOT/libunwind.a $SYSROOT/libwinpthread.a"
    --enable-w32threads --enable-schannel)
fi

build="$WORK/src/ffmpeg/build"
mkdir -p "$build"
( cd "$build"
  ../configure --prefix="$WORK/ffmpeg" --enable-cross-compile "${system[@]}" --ar=llvm-ar \
    --ranlib=llvm-ranlib --nm=llvm-nm --strip=llvm-strip --pkg-config=pkg-config \
    --pkg-config-flags=--static --extra-cflags="-I$PREFIX/include" \
    --disable-everything --disable-autodetect --disable-debug --disable-doc --disable-static \
    --enable-shared --disable-avdevice --disable-ffplay --enable-network --enable-zlib \
    --enable-libmp3lame --enable-libopus --enable-libvpx --enable-libopenh264 --enable-libdav1d \
    "${enable[@]}" >"$WORK/configure.txt" || { tail -n 40 ffbuild/config.log >&2; exit 1; }
  make -j"$JOBS" >/dev/null && make install >/dev/null )

# Every component asked for must be in (configure drops one whose library it couldn't find).
python3 - "$HERE/components.txt" "$build/config_components.h" <<'EOF'
import re, sys
wanted = [l.split()[:2] for l in open(sys.argv[1]) if l.strip() and not l.startswith("#")]
have = set(re.findall(r"#define CONFIG_(\w+) 1", open(sys.argv[2]).read()))
missing = [f"{k} {n}" for k, n in wanted if f"{n}_{k}".upper() not in have]
sys.exit("not built: " + ", ".join(missing) if missing else 0)
EOF

name="mdm-ffmpeg-$FFMPEG_VERSION-$MDM_BUILD-$TARGET"
pack="$WORK/pack/$name"
rm -rf "$WORK/pack"
src="$WORK/src"
if [ -n "$ANDROID" ]; then
  # lib/<abi>/: the programs as lib*.so, their libraries; licenses/: the notices.
  bin="$pack/lib/$ABI"
  notes="$pack/licenses"
  mkdir -p "$bin" "$notes"
  cp "$WORK/ffmpeg/bin/ffmpeg" "$bin/libffmpeg.so"
  cp "$WORK/ffmpeg/bin/ffprobe" "$bin/libffprobe.so"
  cp "$WORK/ffmpeg/lib/"*.so "$bin/"
  $STRIP --strip-unneeded "$bin/"*
  cp "$src/ffmpeg/COPYING.LGPLv3" "$notes/LICENSE-ffmpeg.txt"
  cp "$src/ffmpeg/COPYING.GPLv3" "$notes/LICENSE-ffmpeg-GPLv3.txt"
  cp "$src/openssl/LICENSE.txt" "$notes/LICENSE-openssl.txt"
  echo "$RECIPE" >"$pack/recipe.sha256"
else
  bin="$pack/bin"
  notes="$bin"
  mkdir -p "$bin"
  cp "$WORK/ffmpeg/bin/"*.exe "$WORK/ffmpeg/bin/"*.dll "$bin/"
  $STRIP --strip-unneeded "$bin/"*
  cp "$src/ffmpeg/COPYING.LGPLv2.1" "$notes/LICENSE-ffmpeg.txt"
  cp "$src/zlib/LICENSE" "$notes/LICENSE-zlib.txt"
fi
cp "$src/lame/COPYING" "$notes/LICENSE-lame.txt"
cp "$src/opus/COPYING" "$notes/LICENSE-opus.txt"
cat "$src/libvpx/LICENSE" "$src/libvpx/PATENTS" >"$notes/LICENSE-libvpx.txt"
cp "$src/openh264/LICENSE" "$notes/LICENSE-openh264.txt"
cp "$src/dav1d/COPYING" "$notes/LICENSE-dav1d.txt"
{
  echo "ffmpeg $FFMPEG_VERSION for Mister Download Manager ($TARGET, MDM build $MDM_BUILD)"
  echo "https://github.com/anefzaoui/misterdownloadmanager/tree/main/tools/ffmpeg"
  echo
  if [ -n "$ANDROID" ]; then
    echo "FFmpeg is licensed under the GNU Lesser General Public License; this build is LGPL"
    echo "version 3 or later (LICENSE-ffmpeg.txt, with the GPL 3 it adds to in"
    echo "LICENSE-ffmpeg-GPLv3.txt), as it contains OpenSSL 3 (Apache License 2.0). It enables no"
    echo "GPL part. It contains LAME (LGPL), Opus, libvpx, OpenH264, dav1d (BSD) and OpenSSL:"
    echo "LICENSE-*.txt. zlib is Android's own."
  else
    echo "FFmpeg is licensed under the GNU Lesser General Public License 2.1 or later"
    echo "(LICENSE-ffmpeg.txt); this build enables no GPL part. It contains LAME (LGPL),"
    echo "Opus, libvpx, OpenH264, dav1d (BSD) and zlib (zlib licence): LICENSE-*.txt."
  fi
  echo "OpenH264 here is built from its source, not Cisco's binary."
  echo
  echo "Sources (SHA-256):"
  for s in "${SOURCES[@]}"; do
    IFS='|' read -r n u h for <<<"$s"
    if uses "$for"; then echo "  $u"; echo "    $h"; fi
  done
  [ -n "$ANDROID" ] && { echo "  Android NDK $NDK_REVISION"; echo; echo "Recipe (tools/ffmpeg/build.sh and components.txt): $RECIPE"; }
  echo
  echo "Configured with:"
  # (Android's with the build's own folders as <build> and <ndk>.)
  paths="s#$WORK#<build>#g"; [ -n "$ANDROID" ] && paths="$paths; s#$NDK#<ndk>#g"
  grep -o 'FFMPEG_CONFIGURATION "[^"]*"' "$build/config.h" | sed 's/^FFMPEG_CONFIGURATION //; s/"//g' \
    | sed "$paths" | fold -s -w 100 | sed 's/^/  /'
} >"$notes/README.txt"
[ -n "$ANDROID" ] || sed -i 's/$/\r/' "$notes/"*.txt

if [ -n "$ANDROID" ]; then
  # Nothing but Android's own libraries (its stable NDK API) and these; every segment aligned to
  # 16 KB; no text relocations (Android refuses them).
  python3 - "$bin" "$TC/bin/llvm-readelf" <<'EOF'
import pathlib, re, subprocess, sys
folder, readelf = pathlib.Path(sys.argv[1]), sys.argv[2]
own = {p.name for p in folder.glob("*.so")}
system = {"libc.so", "libm.so", "libdl.so", "liblog.so", "libz.so"}
bad = []
for f in sorted(folder.glob("*.so")):
    dyn = subprocess.run([readelf, "-dW", str(f)], capture_output=True, text=True, check=True).stdout
    for lib in re.findall(r"\(NEEDED\)\s+Shared library: \[([^\]]+)\]", dyn):
        if lib not in own and lib not in system:
            bad.append(f"{f.name} needs {lib}")
    if "TEXTREL" in dyn:
        bad.append(f"{f.name} has text relocations")
    seg = subprocess.run([readelf, "-lW", str(f)], capture_output=True, text=True, check=True).stdout
    for line in seg.splitlines():
        parts = line.split()
        if parts and parts[0] == "LOAD" and int(parts[-1], 16) < 0x4000:
            bad.append(f"{f.name}: a LOAD segment aligned to {parts[-1]}, under 16 KB")
sys.exit("\n".join(bad) if bad else 0)
EOF
else
  # Nothing but Windows' own DLLs and its own.
  python3 - "$bin" <<'EOF'
import pathlib, re, subprocess, sys
own = {p.name.lower() for p in pathlib.Path(sys.argv[1]).glob("*.dll")}
system = re.compile(r"(kernel32|user32|advapi32|bcrypt|ncrypt|crypt32|secur32|ws2_32|ole32|shell32|"
                    r"shlwapi|psapi|gdi32|api-ms-win-crt-[a-z0-9-]+|api-ms-win-core-[a-z0-9-]+)\.dll")
bad = []
for f in sorted(pathlib.Path(sys.argv[1]).glob("*.[ed][xl][el]")):
    out = subprocess.run(["llvm-readobj", "--coff-imports", str(f)], capture_output=True, text=True, check=True).stdout
    for dll in sorted({d.lower() for d in re.findall(r"Name: (\S+\.dll)", out, re.I)}):
        if dll not in own and not system.fullmatch(dll):
            bad.append(f"{f.name} needs {dll}")
sys.exit("\n".join(bad) if bad else 0)
EOF
fi

( cd "$WORK/pack" && rm -f "$OUT/$name.zip" && zip -qr -X "$OUT/$name.zip" "$name" )
ls -l "$OUT/$name.zip"
du -b "$bin"/* | sort -n

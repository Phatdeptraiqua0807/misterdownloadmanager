#!/usr/bin/env node
// The Android build's doctor: checks everything a build needs on this machine and says what is
// missing and how to get it, before Gradle fails somewhere in the middle.
//
//   node tools/android/preflight.mjs            # a debug or unsigned build
//   node tools/android/preflight.mjs --release  # a signed release: the key too
//   node tools/android/preflight.mjs --fix      # also installs the NDK and Gradle when missing
//   --abis=arm64-v8a,x86_64                     # the ABIs to check Rust's targets for
//
// It changes nothing unless --fix is given: then Gradle goes into ~/.gradle/mdm, checked by its
// SHA-256, and on Linux and macOS the NDK into the SDK folder with sdkmanager. On Windows
// sdkmanager is a batch file, which this runs through no shell: it says the command to type.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  ABIS,
  CARGO_NDK_MAJOR,
  GRADLE,
  JDK_MAX,
  JDK_MIN,
  buildTools,
  cargoNdkVersion,
  downloadGradle,
  gitVersionCode,
  keystoreProps,
  ndkVersion,
  posixBin,
  resolveGradle,
  resolveJdk,
  resolveSdk,
  run,
  rustTargets,
  sdkCmake,
  sdkmanager,
} from "./toolchain.mjs";

const WIN = process.platform === "win32";

/** Runs the checks; returns { ok, jdk, sdk, gradle } and prints each line. */
/** rust: false when libmdm.so comes prebuilt (build-android.mjs release --native): no Rust checks. */
export async function preflight({ release = false, fix = false, abis = Object.keys(ABIS), rust = true } = {}) {
  const fails = [];
  const ok = (m) => console.log(`  ok    ${m}`);
  const warn = (m) => console.log(`  warn  ${m}`);
  const bad = (m, how) => {
    console.log(`  FAIL  ${m}`);
    fails.push(how);
  };
  console.log(`Android preflight (${release ? "signed release" : "build"}, ${process.platform}, ${abis.join(" ")})`);

  const [major, minor] = process.versions.node.split(".").map(Number);
  if (major > 20 || (major === 20 && minor >= 12)) ok(`Node ${process.versions.node}`);
  else bad(`Node ${process.versions.node}`, "Node 20.12 or later (22 LTS)");

  const jdk = resolveJdk();
  if (jdk) ok(`JDK ${jdk.major} (${jdk.label}: ${jdk.home})`);
  else bad(`no JDK ${JDK_MIN} to ${JDK_MAX}`, `a JDK ${JDK_MIN} to ${JDK_MAX} (21: Temurin, or Android Studio's), or JAVA_HOME pointing at one`);

  const sdk = resolveSdk();
  const ndk = ndkVersion();
  if (!sdk) {
    bad("no Android SDK", "the Android SDK (Android Studio, or its command-line tools), with ANDROID_HOME set to it");
  } else {
    ok(`Android SDK (${sdk.source}): ${sdk.dir}`);
    if (fs.existsSync(path.join(sdk.dir, "platforms", "android-36"))) ok("platform android-36");
    else warn("platform android-36 isn't installed: Gradle downloads it if the SDK's licences are accepted");
    const tools = buildTools(sdk.dir);
    if (tools) ok(`build-tools ${path.basename(tools)} (apksigner)`);
    else warn('no build-tools: sdkmanager "build-tools;36.0.0" (apksigner checks the signed APKs)');
    const sm = sdkmanager(sdk.dir);
    const install = async (pkg) => {
      // Windows' sdkmanager.bat would need cmd.exe: the command is said instead.
      if (!sm || WIN) return false;
      console.log(`  installing ${pkg} with sdkmanager`);
      const r = run(sm, [`--sdk_root=${sdk.dir}`, "--install", pkg], { input: "y\n".repeat(20), maxBuffer: 1 << 26 });
      return r.ok;
    };
    let hasNdk = fs.existsSync(path.join(sdk.dir, "ndk", ndk, "source.properties"));
    if (!hasNdk && fix) hasNdk = (await install(`ndk;${ndk}`)) && fs.existsSync(path.join(sdk.dir, "ndk", ndk, "source.properties"));
    if (hasNdk) ok(`NDK ${ndk}`);
    else bad(`NDK ${ndk} isn't installed`, `sdkmanager "ndk;${ndk}" ${WIN ? "" : " (or run this with --fix)"}${sm ? "" : "; the SDK has no cmdline-tools/latest for sdkmanager"}`);
    if (WIN) {
      const cmake = sdkCmake(sdk.dir);
      if (cmake) ok(`CMake and Ninja (BoringSSL): ${cmake}`);
      else bad("no CMake with Ninja in the SDK", 'sdkmanager "cmake;3.31.6": BoringSSL is built for Android with them');
    }
  }

  if (WIN) {
    const posix = posixBin();
    if (posix) ok(`POSIX shell for 7-Zip's makefile: ${posix}`);
    else bad("no sh.exe (Git's usr\\bin)", "Git for Windows, or MDM_ANDROID_POSIX_BIN set to a folder with sh.exe, rm and mkdir");
  }

  let gradle = resolveGradle();
  if (!gradle && fix) {
    try {
      gradle = await downloadGradle();
    } catch (e) {
      console.log(`  ${e.message}`);
    }
  }
  if (gradle) ok(`Gradle ${GRADLE.version} (${gradle.source})`);
  else bad(`no Gradle ${GRADLE.version}`, `Gradle ${GRADLE.version} on PATH or MDM_GRADLE (or --fix downloads it, checked by its SHA-256)`);

  const targets = rust ? rustTargets() : [];
  if (!rust) {
    ok("Rust: not needed (libmdm.so prebuilt)");
  } else if (!targets) {
    bad("no rustup", "Rust through rustup (https://rustup.rs)");
  } else {
    const missing = abis.map((a) => ABIS[a]).filter((t) => t && !targets.includes(t));
    if (missing.length) bad(`Rust targets missing: ${missing.join(" ")}`, `rustup target add ${missing.join(" ")}`);
    else ok(`Rust targets: ${abis.map((a) => ABIS[a]).join(" ")}`);
  }
  const ndkTool = rust ? cargoNdkVersion() : null;
  if (!rust) {
    // nothing: cargo-ndk builds libmdm.so, which came prebuilt
  } else if (ndkTool?.major === CARGO_NDK_MAJOR) ok(`cargo-ndk ${ndkTool.text}`);
  else bad(ndkTool ? `cargo-ndk ${ndkTool.text}, not ${CARGO_NDK_MAJOR}.x` : "no cargo-ndk", "cargo install cargo-ndk --version 4.1.2 --locked");

  const code = gitVersionCode();
  if (code) ok(`versionCode ${code} (from the commit's time)`);
  else if (release) bad("no git history: no versionCode", "build from a git checkout");
  else warn("no git history: the versionCode is 1");

  if (release) {
    const key = keystoreProps();
    if (key.error) bad(key.error, "MDM_ANDROID_KEYSTORE_PROPS set to the release key's properties file (android/RELEASING.md)");
    else ok(`release key: ${key.store} (alias ${key.alias})`);
  }

  if (fails.length) {
    console.error(`\nAndroid preflight failed. Missing:\n${fails.map((f) => `  - ${f}`).join("\n")}`);
    return { ok: false, jdk, sdk, gradle };
  }
  console.log("Android preflight: ready\n");
  return { ok: true, jdk, sdk, gradle };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const argv = process.argv.slice(2);
  const abisArg = argv.find((a) => a.startsWith("--abis="));
  const r = await preflight({
    release: argv.includes("--release"),
    fix: argv.includes("--fix"),
    abis: abisArg ? abisArg.slice(7).split(",") : undefined,
  });
  process.exit(r.ok ? 0 : 1);
}

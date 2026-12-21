# Build guide — CI only (no local tools needed)

Everything builds on GitHub Actions `ubuntu-latest`. You only need a GitHub account and (optionally) the `gh` CLI.

## 1. Put the repo on GitHub
Create an empty repository, upload the contents of this folder (web upload or `git push`). Commit `kiterunner/gradlew` as executable, or let CI `chmod` it (it does).

## 2. Secrets (only for a stable release signature)
Run `tools/gen-keystore.sh` anywhere with Java (or any machine; Codespaces works) and add these **repository secrets**
(Settings → Secrets and variables → Actions):

| Secret | Value |
|---|---|
| `KITE_KEYSTORE_BASE64` | base64 of the `.jks` file |
| `KITE_KEYSTORE_PASSWORD` | keystore password |
| `KITE_KEY_ALIAS` | key alias |
| `KITE_KEY_PASSWORD` | key password |

Without them CI signs the release APK with a throwaway key (flagged in the run summary).

## 3. Workflows

| Workflow | Produces |
|---|---|
| `ci-kiteos` | `kiteos-<v>.zip` (full ROM), `kiteos-userland-<v>` (`kiteos-<v>-userland.zip`), `kiteos-magisk-<v>.zip`, kernel image/ELF, headless screenshots |
| `ci-kiterunner` | `kiterunner-<v>-debug.apk`, `kiterunner-<v>-release.apk` |
| `ci-qemu` | `boot.log` + framebuffer screenshot from a QEMU boot and scripted selftest |
| `ci-release` | on a `v*` tag: runs the three above and attaches ROM + APKs to a GitHub Release |

Android SDK is installed by `sdkmanager` (licences accepted with `yes |`), cached with the Rust toolchain and Gradle.

## 4. Trigger and download (GitHub CLI)

```bash
gh auth login
gh workflow run ci-kiteos.yml -f version=1.0.0
gh workflow run ci-kiterunner.yml -f version=1.0.0
gh workflow run ci-qemu.yml
gh run list --limit 5
gh run watch <run-id> --exit-status
gh run download <run-id> --dir dist           # all artifacts of that run
gh run download <run-id> -n kiteos-1.0.0      # one artifact
```
or `tools/ci-trigger.sh ci-kiteos 1.0.0` to do trigger + watch + download in one go.

Release: `git tag v1.0.0 && git push origin v1.0.0`.

## 5. First-run expectations
The aarch64 kernel and the Android build were authored without access to those toolchains. If a first run fails, the Actions log
names the file and line; fixes are normally one-liners. `ci-kiteos` runs the host tests first, so a failure there points to a real logic bug.

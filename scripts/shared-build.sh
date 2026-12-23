#!/usr/bin/env bash
# Checks that the server's dependencies have the same features with and without the tests'
# dependencies, so that Cargo builds the server once for the dev server, the seed and the tests.
# Compiles nothing.
# Usage: shared-build.sh
set -euo pipefail

cd "$(dirname "$0")/../apps/server"

# Lists the packages of the server's dependency tree on a platform, as `name@version|features`, without
# what Cargo adds after the version, such as `(proc-macro)` or a path. A package has a line per set of
# features, as macros and build scripts can use it with other ones.
# Usage: list_package_features <platform> <kinds of dependencies>
list_package_features() {
  cargo tree --locked --no-dedupe --target "$1" --edges "$2" --prefix none --format '{p}|{f}' |
    sed -E 's/^([^ ]+) v([^ |]+)[^|]*/\1@\2/' |
    LC_ALL=C sort -u
}

differences=""
# One platform at a time: `--target all` merges their features, which hides differences.
# Macros and build scripts still use this machine's platform, so a difference in them can show up only
# in CI.
for platform in aarch64-apple-darwin x86_64-unknown-linux-gnu; do
  # In variables, so that a failure of cargo tree stops the script
  server_features=$(list_package_features "$platform" normal,build)
  test_features=$(list_package_features "$platform" normal,build,dev)

  # Joins the sets of features of each package, then compares them for the server's packages
  differences+=$(awk -F '|' -v platform="$platform" '
    { features = "\n    " ($2 == "" ? "none" : $2) }
    NR == FNR { server[$1] = server[$1] features; next }
    $1 in server { tests[$1] = tests[$1] features }
    END {
      for (package in server) {
        if (server[package] != tests[package]) {
          printf "\n%s on %s\n  server alone:%s\n  with the tests:%s",
            package, platform, server[package], tests[package]
        }
      }
    }
  ' <(echo "$server_features") <(echo "$test_features"))
done

if [[ -n $differences ]]; then
  cat >&2 <<EOF
Cargo builds the server twice, as the tests' dependencies change the features of these packages:
$differences

Give the server's dependencies the same features in apps/server/Cargo.toml. To see what turns them
on, often one crate for several packages, run this in apps/server:
  cargo tree --edges features,normal,build,dev --target <platform> --invert <package>
EOF
  exit 1
fi

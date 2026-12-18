set -euo pipefail

suite="${1:-}"
if [ "$#" -gt 0 ]; then
  shift
fi

coverage="${1:-}"
if [ "$#" -gt 0 ]; then
  shift
fi

packages="${1:-}"
if [ "$#" -gt 0 ]; then
  shift
fi

if [[ ! "$packages" =~ ^[a-zA-Z0-9_][a-zA-Z0-9_-]*(\ [a-zA-Z0-9_][a-zA-Z0-9_-]*)*$ ]]; then
  printf 'Pass exact Cargo package names from the Rust test planner; refusing an empty or malformed build scope.\n' >&2
  exit 64
fi
read -r -a selected_packages <<<"$packages"
scope=()
for package in "${selected_packages[@]}"; do
  scope+=(-p "$package")
done

build_environment=()
build_config=()
case "$suite" in
  package-*)
    if [ "$suite" != "package-$packages" ]; then
      printf 'A package suite must select exactly its named package so timing history describes the same build scope.\n' >&2
      exit 64
    fi
    if [ "$packages" = veln-sema ]; then
      # Override ci-run's Cargo jobserver limit inside the guard. Nextest's
      # --jobs controls test execution, not LLVM code generation. The
      # shard starts with no reusable incremental build artifacts.
      build_environment=(env CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0)
      # Keep the large semantic test binary inside the cold-build budget
      # without changing optimization for its dependencies or other suites.
      build_config=(--config profile.test.package.veln-sema.opt-level=0)
    fi
    ;;
  toolchain)
    if [ "$packages" != veln-cli ]; then
      printf 'The toolchain suite must select veln-cli so the generated harness is built.\n' >&2
      exit 64
    fi
    scope+=(--test toolchain_harness)
    ;;
  group-*)
    ;;
  repository-*)
    for package in "${selected_packages[@]}"; do
      if [[ "$package" != veln-repo-* ]]; then
        printf 'The repository suite accepts only veln-repo-* packages; use a package suite for toolchain components.\n' >&2
        exit 64
      fi
    done
    ;;
  *)
    printf 'Unknown Rust test suite: %s. Select package-<name>, group-<name>, toolchain, or repository-<identity> so Cargo builds the intended test targets.\n' "$suite" >&2
    exit 64
    ;;
esac

case "$coverage" in
  true)
    command=(cargo llvm-cov --no-report nextest)
    ;;
  false)
    command=(cargo nextest run)
    ;;
  *)
    printf 'Unknown Rust coverage mode: %s. Select true to produce main-branch coverage or false for an uninstrumented test run.\n' "$coverage" >&2
    exit 64
    ;;
esac

# A selected maintenance package can have no tests; its build must still pass.
exec bash scripts/ci-run "${build_environment[@]}" "${command[@]}" "${build_config[@]}" --locked "${scope[@]}" --no-tests pass "$@"

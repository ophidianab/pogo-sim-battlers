#!/bin/sh
# Fast, read-only preflight check for the local development environment.
# Run with: just doctor
set -u

strict=0
for arg in "$@"; do
    case "$arg" in
        --strict)
            strict=1
            ;;
        -h|--help)
            cat <<'EOF'
Usage: just doctor [--strict]

Check the local tools, repository files, and PvPoke fixture prerequisites
needed to work on this project. The check is read-only and does not build,
test, or pull containers.

Options:
  --strict   Treat warnings (including missing optional tools) as failures.
EOF
            exit 0
            ;;
        *)
            printf 'Unknown argument: %s\n' "$arg" >&2
            printf 'Usage: just doctor [--strict]\n' >&2
            exit 2
            ;;
    esac
done

failures=0
warnings=0

section() {
    printf '\n%s\n' "$1"
}

ok() {
    printf '  [ok]   %-20s %s\n' "$1" "$2"
}

info() {
    printf '  [info] %-20s %s\n' "$1" "$2"
}

warn() {
    printf '  [warn] %-20s %s\n' "$1" "$2"
    warnings=$((warnings + 1))
}

fail() {
    printf '  [fail] %-20s %s\n' "$1" "$2"
    failures=$((failures + 1))
}

check_required() {
    label=$1
    shift
    if ! command -v "$1" >/dev/null 2>&1; then
        fail "$label" "missing ($1 not found)"
        return
    fi
    version=$("$@" 2>/dev/null | sed -n '1p')
    if [ -n "$version" ]; then
        ok "$label" "$version"
    else
        fail "$label" "found at $(command -v "$1") but not usable"
    fi
}

check_file() {
    label=$1
    path=$2
    if [ -f "$path" ]; then
        ok "$label" "$path"
    else
        fail "$label" "missing $path"
    fi
}

check_dir() {
    label=$1
    path=$2
    if [ -d "$path" ]; then
        ok "$label" "$path"
    else
        fail "$label" "missing $path"
    fi
}

check_optional() {
    label=$1
    command_name=$2
    note=${3:-}
    if command -v "$command_name" >/dev/null 2>&1; then
        version=$("$command_name" --version 2>/dev/null | sed -n '1p')
        ok "$label" "${version:-$(command -v "$command_name")}"
    elif [ -n "$note" ]; then
        warn "$label" "not installed; $note"
    else
        warn "$label" "not installed"
    fi
}

short_hash() {
    printf '%s' "$1" | cut -c1-12
}

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
repo_root=$(git -C "$script_dir" rev-parse --show-toplevel 2>/dev/null || true)
if [ -z "$repo_root" ]; then
    repo_root=$(CDPATH= cd -- "$script_dir/../.." && pwd)
fi
if [ ! -f "$repo_root/justfile" ] || [ ! -f "$repo_root/engine/Cargo.toml" ]; then
    printf 'doctor: could not locate the repository root from %s\n' "$script_dir" >&2
    exit 1
fi
cd "$repo_root" || exit 1

printf 'Environment check for %s\n' "$repo_root"

section "Required development tools"
check_required "git" git --version
check_required "cargo" cargo --version
check_required "rustc" rustc --version
check_required "clippy" clippy-driver --version
check_required "rustfmt" rustfmt --version
check_required "rust-analyzer" rust-analyzer --version
check_required "just" just --version

toolchain_pin=$(sed -n 's/^[[:space:]]*channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' rust-toolchain.toml 2>/dev/null | sed -n '1p')
rust_version=$(rustc --version 2>/dev/null | awk '{ print $2 }')
if [ -n "$toolchain_pin" ] && [ -n "$rust_version" ]; then
    case "$toolchain_pin" in
        [0-9]*)
            case "$rust_version" in
                "$toolchain_pin"|"$toolchain_pin".*)
                    ok "toolchain pin" "$rust_version matches rust-toolchain.toml ($toolchain_pin)"
                    ;;
                *)
                    warn "toolchain pin" "$rust_version installed; rust-toolchain.toml pins $toolchain_pin"
                    ;;
            esac
            ;;
        *)
            info "toolchain pin" "rust-toolchain.toml requests $toolchain_pin; local rustc is $rust_version"
            ;;
    esac
fi
if command -v rustup >/dev/null 2>&1; then
    if [ -n "$toolchain_pin" ] && rustup toolchain list 2>/dev/null | grep -q "^$toolchain_pin"; then
        ok "rustup pin" "toolchain $toolchain_pin installed"
    elif [ -n "$toolchain_pin" ]; then
        warn "rustup pin" "toolchain $toolchain_pin not installed"
    fi
fi

section "Repository files"
check_file "cargo manifest" "engine/Cargo.toml"
check_file "cargo lockfile" "engine/Cargo.lock"
check_file "justfile" "justfile"
check_file "rust toolchain" "rust-toolchain.toml"
check_file "opencode config" "opencode.jsonc"
check_file "engine skill" ".opencode/skills/engine-dev/SKILL.md"
check_file "ci workflow" ".github/workflows/ci.yml"
check_dir "fixture directory" "engine/tests/fixtures/pvpoke"

fixture_count=$(find engine/tests/fixtures/pvpoke -maxdepth 1 -type f -name '*.json' 2>/dev/null | wc -l | tr -d ' ')
if [ "$fixture_count" -gt 0 ]; then
    ok "committed fixtures" "$fixture_count PvPoke fixture(s)"
else
    fail "committed fixtures" "no .json fixtures found"
fi

reference_path=$(sed -n 's/.*"path"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' opencode.jsonc 2>/dev/null | sed -n '1p')
if [ -n "$reference_path" ]; then
    case "$reference_path" in
        /*) resolved_reference=$reference_path ;;
        *) resolved_reference="$repo_root/$reference_path" ;;
    esac
    if [ -d "$resolved_reference" ]; then
        ok "opencode reference" "$reference_path -> $resolved_reference"
    else
        warn "opencode reference" "$reference_path does not exist"
    fi
else
    warn "opencode reference" "no references.*.path found in opencode.jsonc"
fi

hooks_path=$(git config --get core.hooksPath 2>/dev/null || true)
if [ -n "$hooks_path" ]; then
    info "git hooks" "core.hooksPath=$hooks_path"
else
    info "git hooks" "none configured; checks are manual plus CI"
fi

section "PvPoke fixture prerequisites"
pvpoke_root=${PVPOKE_DIR:-"${HOME:-}/code/pvpoke"}
if [ ! -d "$pvpoke_root/.git" ]; then
    fail "pvpoke checkout" "no Git checkout at $pvpoke_root (set PVPOKE_DIR)"
elif [ ! -f "$pvpoke_root/src/data/gamemaster.json" ]; then
    fail "pvpoke checkout" "$pvpoke_root is missing src/data/gamemaster.json"
else
    ok "pvpoke checkout" "$pvpoke_root"
    pvpoke_dirty=$(git -C "$pvpoke_root" status --porcelain -- src 2>/dev/null || true)
    if [ -n "$pvpoke_dirty" ]; then
        fail "pvpoke src/" "local changes present; fixture generation would refuse"
    else
        ok "pvpoke src/" "clean"
    fi

    pvpoke_commit=$(git -C "$pvpoke_root" rev-parse HEAD 2>/dev/null || true)
    gamemaster_blob=$(git -C "$pvpoke_root" ls-tree HEAD src/data/gamemaster.json 2>/dev/null | awk '{ print $3 }')
    if [ -n "$pvpoke_commit" ] && [ -n "$gamemaster_blob" ]; then
        ok "pvpoke revision" "$(short_hash "$pvpoke_commit") game master $(short_hash "$gamemaster_blob")"

        first_fixture=$(find engine/tests/fixtures/pvpoke -maxdepth 1 -type f -name '*.json' 2>/dev/null | sort | sed -n '1p')
        if [ -n "$first_fixture" ]; then
            fixture_commit=$(sed -n '1,15p' "$first_fixture" | sed -n 's/^[[:space:]]*"commit"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | sed -n '1p')
            fixture_blob=$(sed -n '1,15p' "$first_fixture" | sed -n 's/^[[:space:]]*"gamemasterBlob"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | sed -n '1p')
            if [ -n "$fixture_commit" ] && [ -n "$fixture_blob" ]; then
                if [ "$pvpoke_commit" = "$fixture_commit" ] && [ "$gamemaster_blob" = "$fixture_blob" ]; then
                    ok "fixture provenance" "checkout matches committed fixtures"
                else
                    warn "fixture provenance" "checkout $(short_hash "$pvpoke_commit")/$(short_hash "$gamemaster_blob") differs from fixtures $(short_hash "$fixture_commit")/$(short_hash "$fixture_blob")"
                fi

                inconsistent_fixture=
                for fixture in engine/tests/fixtures/pvpoke/*.json; do
                    [ -f "$fixture" ] || continue
                    current_commit=$(sed -n '1,15p' "$fixture" | sed -n 's/^[[:space:]]*"commit"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | sed -n '1p')
                    current_blob=$(sed -n '1,15p' "$fixture" | sed -n 's/^[[:space:]]*"gamemasterBlob"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | sed -n '1p')
                    if [ "$current_commit" != "$fixture_commit" ] || [ "$current_blob" != "$fixture_blob" ]; then
                        inconsistent_fixture=$fixture
                        break
                    fi
                done
                if [ -n "$inconsistent_fixture" ]; then
                    warn "fixture set" "inconsistent provenance in $inconsistent_fixture"
                else
                    ok "fixture set" "all fixtures share one reference"
                fi
            else
                warn "fixture provenance" "could not read reference fields from $first_fixture"
            fi
        fi
    else
        fail "pvpoke revision" "could not read HEAD or src/data/gamemaster.json"
    fi
fi

check_required "python3" python3 --version

container_engine=${CONTAINER_ENGINE:-}
if [ -n "$container_engine" ]; then
    if ! command -v "$container_engine" >/dev/null 2>&1; then
        fail "container engine" "CONTAINER_ENGINE=$container_engine not found"
    elif [ "$container_engine" = docker ]; then
        if docker info >/dev/null 2>&1; then
            ok "container engine" "docker ($(docker --version 2>/dev/null | sed -n '1p'))"
        else
            fail "container engine" "CONTAINER_ENGINE=docker but the daemon is unreachable"
        fi
    else
        ok "container engine" "$container_engine ($($container_engine --version 2>/dev/null | sed -n '1p'))"
    fi
elif command -v podman >/dev/null 2>&1; then
    ok "container engine" "podman ($(podman --version 2>/dev/null | sed -n '1p'))"
    if command -v docker >/dev/null 2>&1; then
        if docker info >/dev/null 2>&1; then
            info "docker" "also available; podman is preferred"
        else
            warn "docker" "CLI present but daemon unreachable; podman is selected"
        fi
    fi
elif command -v docker >/dev/null 2>&1; then
    if docker info >/dev/null 2>&1; then
        ok "container engine" "docker ($(docker --version 2>/dev/null | sed -n '1p'))"
    else
        fail "container engine" "docker CLI present but daemon unreachable"
    fi
else
    fail "container engine" "neither podman nor docker found"
fi

section "Optional and future tools"
check_optional "gh" gh "CI and PR inspection"
check_optional "jq" jq "fixture inspection"
check_optional "rustup" rustup "distro toolchain works without it"
check_optional "cargo-nextest" cargo-nextest "not needed until the suite grows"
check_optional "cargo-mutants" cargo-mutants "ad hoc rule-quality check"
check_optional "cargo-llvm-cov" cargo-llvm-cov "ad hoc coverage check"
check_optional "node" node "fixtures use the Node container"
check_optional "bd" bd "deferred"
check_optional "codegraph" codegraph "deferred"

printf '\n'
if [ "$failures" -gt 0 ]; then
    printf '%d required check(s) failed and %d warning(s) reported.\n' "$failures" "$warnings"
    printf 'See tool-recos.md for the expected environment, then rerun `just doctor`.\n'
    exit 1
fi

if [ "$strict" -eq 1 ] && [ "$warnings" -gt 0 ]; then
    printf 'All required checks passed, but --strict treats %d warning(s) as failures.\n' "$warnings"
    exit 1
fi

printf 'All required checks passed (%d warning(s)).\n' "$warnings"

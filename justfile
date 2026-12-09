# The crate lives in engine/, not at the repository root.
cargo := "cd engine && cargo"

default:
    @just --list

# Pass --strict to treat warnings (including missing optional tools) as failures.
# Check the local toolchain, repository files, and fixture prerequisites.
doctor *args:
    sh engine/tools/doctor.sh {{args}}

# Run all unit, compatibility, snapshot, and property tests.
# Property cases default to 64 locally; raise PROPTEST_CASES for a longer run.
test:
    export PROPTEST_CASES=${PROPTEST_CASES:-64} && {{cargo}} test --all-targets

# Run only the property tests at the default local case count.
props:
    export PROPTEST_CASES=${PROPTEST_CASES:-64} && {{cargo}} test --test properties

# Long property run for rule changes; CI runs 512 cases on every push.
props-thorough:
    export PROPTEST_CASES=${PROPTEST_CASES:-1024} && {{cargo}} test --test properties

# Run only the PvPoke compatibility fixtures.
compat:
    {{cargo}} test --test pvpoke_compatibility

# Fail on any clippy warning.
lint:
    {{cargo}} clippy --all-targets -- -D warnings

# Byte-compile the Python maintenance tools to catch syntax errors.
lint-python:
    python3 -m py_compile engine/tools/pvpoke/*.py

# Format the crate in place.
fmt:
    {{cargo}} fmt --all

# Check formatting without changing files.
fmt-check:
    {{cargo}} fmt --all -- --check

# The full local feedback loop (Rust-only).
# Python tooling is checked by `just lint-python` and in CI.
check: fmt-check lint test

# Regenerate one committed PvPoke fixture from the pinned local checkout.
fixture file:
    PVPOKE_DIR="${PVPOKE_DIR:-$HOME/code/pvpoke}" \
    CONTAINER_ENGINE="${CONTAINER_ENGINE:-podman}" \
    sh engine/tools/pvpoke/generate-fixture.sh {{quote(file)}}

# Update the pinned PvPoke reference, provenance, embedded data, and fixtures.
# Requires python3. Pass --dry-run to preview, or --ref <git-ref> to move the checkout first.
update-pvpoke *args:
    python3 engine/tools/pvpoke/update-reference.py {{args}}

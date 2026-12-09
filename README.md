# pogo-sim-battlers

A suite of tools for running Pokemon GO battle simulations

## Development

Run the environment preflight before your first build:

```sh
just doctor
```

It checks the required Rust tools, repository files, and PvPoke fixture
prerequisites. Missing optional tools are reported as warnings; pass
`--strict` to treat them as failures.

Fixture regeneration expects a local PvPoke checkout at `~/code/pvpoke`.
Override that with `PVPOKE_DIR=/path/to/pvpoke`.

Run the full local feedback loop with:

```sh
just check
```

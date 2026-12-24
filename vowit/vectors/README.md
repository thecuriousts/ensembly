# vowit golden vectors (test-only)

These files are synthetic Phase 1 fixtures. Keys are ephemeral and exist only for tests. They are not personal keys, host identities, or production material.

- `keys/` holds a test-only signing keypair and KEM keypair from `vowit keygen-ephemeral`.
- `meta.json` is canonical `vowit-meta-v1` with `biomarker_ext` set to JSON `null`.
- `env.json` is the matching `vowit-t2-env-v1` envelope. Standard v1 metadata seals to `bytes == 1040`.
- `keyring.json` is the public signing bundle array used by `vowit verify`.

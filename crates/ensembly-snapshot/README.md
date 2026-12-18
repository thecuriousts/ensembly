# ensembly-snapshot

Seal a directory into an `ensembly-pqsnap-v1` archive and read it back on `127.0.0.1`. The plaintext stays in RAM. The binary does not open outbound connections.

Linux (`laptop-1`) and macOS (`mac-mini`) both use the same GNU tar payload.

## Passphrase

If `ENSEMBLY_UNLOCK` is set, that value is the passphrase. Otherwise the command prompts on the terminal with echo off. There is no passphrase flag, so the value does not appear in `ps`. An empty value is refused.

## Commands

```bash
ensembly-snapshot seal --in ./recovery --out ./recovery.pqsnap
ensembly-snapshot verify ./recovery.pqsnap
ensembly-snapshot ls ./recovery.pqsnap
ensembly-snapshot open ./recovery.pqsnap --idle-timeout-secs 1800
```

`verify` and `ls` decrypt every chunk and check the tar SHA-256. They do not write the archive contents to disk.

`open` prints one URL, `http://127.0.0.1:<port>/?token=<64 hex chars>`, and serves until Lock, the idle timeout, or SIGINT/SIGTERM. The default idle time is 1800 seconds. `0` is refused.

## Container

| Field | Value |
|-------|--------|
| Magic | `EPQSNAP` |
| Version | `1` |
| Chunk size | 4 MiB default, allowed 64 KiB–8 MiB |
| Seed wrap | scrypt (`N = 2^17`, `r = 8`, `p = 1`) + AES-256-GCM, same envelope as the kernel vault |
| Key agreement | X-Wing (`ML-KEM-768` + `X25519`), 1120-byte encapsulation |
| Stream key | HKDF-SHA256, info `ensembly-pqsnap-v1` concatenated with the encapsulation |
| Chunk nonce | 4 random bytes, then the chunk index as a big-endian `u64` |
| Associated data | SHA-256 of the header, the chunk index, and a final-chunk flag |

The plaintext is a GNU tar of the input directory. The last chunk is a trailer: `EPQEND1`, the SHA-256 of the tar bytes, and the tar length. Seal and verify stream one chunk at a time. Reordering, truncation, extension, and splicing fail authentication.

Symlinks and special files are refused. Every tar path is checked with `ensembly-bundle`'s manifest rules, so `..` and absolute paths fail. Entries under `git-bundles/` are hashed and listed. Their bytes are not kept and not extracted.

## Reader

The page, stylesheet, and script are compiled into the binary. Nothing is loaded from the network.

The listener is bound to `127.0.0.1` only. Every request must carry the session token and `Host: 127.0.0.1:<port>`. Responses set `Cache-Control: no-store` and a Content-Security-Policy that allows script and style only from the same origin. Lock, idle, and SIGINT/SIGTERM zeroize the plaintext and stop the process.

The page has Overview (`MANIFEST.json`, `RECOVERY-PLAN.md`, `RESTORE-PROMPT.md`, and a live `SHA256SUMS` summary), Pages, Routines, Memory, Agents & Skills, Docs & Data, Git Bundles (size and SHA-256 only), All Files, and Full-Text Search.

## Tests

```bash
cargo test -p ensembly-snapshot
```

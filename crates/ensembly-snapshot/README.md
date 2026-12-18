# ensembly-snapshot

Seal a directory into an `ensembly-pqsnap-v1` archive. A sensitive archive is read only in the terminal. A standard archive can also be read on `127.0.0.1`. Plaintext for the file you are viewing stays in RAM and is zeroized when you switch files or lock. The binary does not open outbound connections.

Linux (`laptop-1`) and macOS (`mac-mini`) both use the same GNU tar payload. A large archive, such as a multi-gigabyte tree on `laptop-1`, is not loaded whole: `ls`, `tui`, and `open` keep the entry index and decrypt the chunks for the current file.

## Passphrase

If `ENSEMBLY_UNLOCK` is set, that value is the passphrase. Otherwise the command prompts on the terminal with echo off. There is no passphrase flag, so the value does not appear in `ps`. An empty value is refused.

## Commands

```bash
ensembly-snapshot seal --in ./recovery --out ./recovery.pqsnap
ensembly-snapshot seal --in ./pages --out ./pages.pqsnap --sensitivity standard
ensembly-snapshot verify ./recovery.pqsnap
ensembly-snapshot ls ./recovery.pqsnap
ensembly-snapshot tui ./recovery.pqsnap
ensembly-snapshot open ./pages.pqsnap --idle-timeout-secs 1800
```

`--sensitivity` is `sensitive` or `standard`. The default is `sensitive`. Omitting the flag fails closed.

`verify` streams every chunk and checks the tar SHA-256. It does not write the archive contents to disk. `ls` authenticates the header and the encrypted entry index, then prints paths and sizes. It does not decrypt unrelated file chunks.

`tui` is the keyboard reader for both classes, and the only interactive reader for a sensitive archive. It opens no socket, writes no temp file, and keeps no disk cache. `j`/`k` move, Enter previews, Esc closes the preview, `1`–`9` pick a section, `/` searches, `l` locks, and `q` quits. Lock and quit zeroize the key and the file buffer. Text, JSON, Markdown, and `.js` bytes can be previewed. Git bundles are listed by size and SHA-256 only.

`open` serves a standard archive. It prints one URL, `http://127.0.0.1:<port>/?token=<64 hex chars>`, and serves until Lock, the idle timeout, or SIGINT/SIGTERM. The default idle time is 1800 seconds. `0` is refused. A sensitive archive is refused before the listener binds. The error tells you to run `ensembly-snapshot tui` on that file.

## Container

| Field | Value |
|-------|--------|
| Magic | `EPQSNAP` |
| Version | `1` |
| Sensitivity | `0` standard, `1` sensitive. Any other byte is malformed. The byte is inside the authenticated header |
| Chunk size | 4 MiB default, allowed 64 KiB–8 MiB |
| Seed wrap | scrypt (`N = 2^17`, `r = 8`, `p = 1`) + AES-256-GCM, same envelope as the kernel vault |
| Key agreement | X-Wing (`ML-KEM-768` + `X25519`), 1120-byte encapsulation |
| Stream key | HKDF-SHA256, info `ensembly-pqsnap-v1` concatenated with the encapsulation |
| Chunk nonce | 4 random bytes, then the frame index as a big-endian `u64` |
| Associated data | SHA-256 of the header, the frame index, the frame flag, and the sensitivity byte |

The body is a GNU tar of the input directory, streamed one chunk at a time. An encrypted entry index follows the tar and is not part of the tar hash. Each entry records the path, the plaintext offset and length, the size, and the SHA-256. The last frame is a trailer: `EPQEND1`, the SHA-256 of the tar bytes, and the tar length. Reordering, truncation, extension, splicing, and flipping the sensitivity byte fail authentication.

Symlinks and special files are refused. Every tar path is checked with `ensembly-bundle`'s manifest rules, so `..` and absolute paths fail. Entries under `git-bundles/` are hashed and listed. Their bytes are not kept and not extracted.

## Reader

The page, stylesheet, and script are compiled into the binary. Nothing is loaded from the network.

`open` binds to `127.0.0.1` only, and only after the archive authenticates as standard. Every request must carry the session token and `Host: 127.0.0.1:<port>`. Responses set `Cache-Control: no-store` and a Content-Security-Policy that allows script and style only from the same origin. A file request decrypts that entry and zeroizes the buffer after the response is written. Lock, idle, and SIGINT/SIGTERM zeroize the key and stop the process. `tui` never binds.

The page has Overview (`MANIFEST.json`, `RECOVERY-PLAN.md`, `RESTORE-PROMPT.md`, and a live `SHA256SUMS` summary), Pages, Routines, Memory, Agents & Skills, Docs & Data, Git Bundles (size and SHA-256 only), All Files, and Full-Text Search.

## Tests

```bash
cargo test -p ensembly-snapshot
```

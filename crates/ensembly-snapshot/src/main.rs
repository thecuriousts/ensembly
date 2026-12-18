use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};
use ensembly_snapshot::{list, read_snapshot, read_unlock, seal_dir, serve, verify, ServeOpts};

#[derive(Parser)]
#[command(
    name = "ensembly-snapshot",
    version,
    about = "Seal a directory into an ensembly-pqsnap-v1 archive and read it on loopback"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Archive a directory into a `.pqsnap` file.
    Seal {
        /// Directory to archive.
        #[arg(long = "in")]
        input: PathBuf,
        /// Output `.pqsnap` path.
        #[arg(long = "out")]
        output: PathBuf,
    },
    /// Decrypt every chunk and check the tar SHA-256. Writes nothing.
    Verify { file: PathBuf },
    /// List tar entries and sizes. Writes nothing.
    Ls { file: PathBuf },
    /// Serve a RAM-only reader on 127.0.0.1.
    Open {
        file: PathBuf,
        /// Seconds of silence before the reader locks and exits.
        #[arg(long, default_value_t = 1800)]
        idle_timeout_secs: u64,
    },
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("ensembly-snapshot: {err}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<(), ensembly_snapshot::Error> {
    match Cli::parse().cmd {
        Cmd::Seal { input, output } => {
            let unlock = read_unlock()?;
            let report = seal_dir(&input, &output, &unlock)?;
            emit(&format!(
                "sealed {} bytes={} chunks={} sha256={}",
                output.display(),
                report.plaintext_len,
                report.body_chunks,
                report.sha256_hex
            ));
        }
        Cmd::Verify { file } => {
            let unlock = read_unlock()?;
            let report = verify(&file, &unlock)?;
            emit(&format!(
                "verified {} bytes={} chunks={} sha256={}",
                file.display(),
                report.plaintext_len,
                report.body_chunks,
                report.sha256_hex
            ));
        }
        Cmd::Ls { file } => {
            let unlock = read_unlock()?;
            for entry in list(&file, &unlock)? {
                if entry.directory {
                    emit(&format!("{}/\t{}", entry.path, entry.size));
                } else {
                    emit(&format!("{}\t{}", entry.path, entry.size));
                }
            }
        }
        Cmd::Open {
            file,
            idle_timeout_secs,
        } => {
            if idle_timeout_secs == 0 {
                return Err(ensembly_snapshot::Error::Failed(
                    "idle timeout must be at least 1 second".into(),
                ));
            }
            let unlock = read_unlock()?;
            let snapshot = read_snapshot(&file, &unlock)?;
            drop(unlock);
            let server = serve(
                snapshot,
                ServeOpts {
                    idle: Duration::from_secs(idle_timeout_secs),
                },
            )?;
            emit(&server.url);
            #[cfg(unix)]
            let _signals = arm_signals(&server.shutdown_flag())?;
            server.wait()?;
        }
    }
    Ok(())
}

fn emit(line: &str) {
    let mut stdout = io::stdout();
    let _ = writeln!(stdout, "{line}");
    let _ = stdout.flush();
}

#[cfg(unix)]
fn arm_signals(
    flag: &std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<(signal_hook::SigId, signal_hook::SigId), ensembly_snapshot::Error> {
    let sigint =
        signal_hook::flag::register(signal_hook::consts::SIGINT, std::sync::Arc::clone(flag))
            .map_err(ensembly_snapshot::Error::Io)?;
    let sigterm =
        signal_hook::flag::register(signal_hook::consts::SIGTERM, std::sync::Arc::clone(flag))
            .map_err(ensembly_snapshot::Error::Io)?;
    Ok((sigint, sigterm))
}

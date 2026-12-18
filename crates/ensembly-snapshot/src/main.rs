use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use clap::{Parser, Subcommand, ValueEnum};
use ensembly_snapshot::{
    list, read_unlock, seal_dir, serve_archive, verify, Sensitivity, ServeOpts, TerminalReader,
};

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
    /// Archive a directory. The sensitivity class defaults to sensitive.
    Seal {
        /// Directory to archive.
        #[arg(long = "in")]
        input: PathBuf,
        /// Output `.pqsnap` path.
        #[arg(long = "out")]
        output: PathBuf,
        /// `sensitive` refuses the browser reader. `standard` allows `open` and `tui`.
        #[arg(long, value_enum, default_value_t = SensitivityArg::Sensitive)]
        sensitivity: SensitivityArg,
    },
    /// Decrypt every chunk and check the tar SHA-256. Writes nothing.
    Verify { file: PathBuf },
    /// List tar entries and sizes. Writes nothing.
    Ls { file: PathBuf },
    /// Serve a standard archive on 127.0.0.1. Sensitive archives are refused.
    Open {
        file: PathBuf,
        /// Seconds of silence before the reader locks and exits.
        #[arg(long, default_value_t = 1800)]
        idle_timeout_secs: u64,
    },
    /// Read an archive in the terminal. This is the reader for sensitive archives.
    Tui { file: PathBuf },
}

#[derive(Clone, Copy, ValueEnum)]
enum SensitivityArg {
    Sensitive,
    Standard,
}

impl SensitivityArg {
    fn into_sensitivity(self) -> Sensitivity {
        match self {
            Self::Sensitive => Sensitivity::Sensitive,
            Self::Standard => Sensitivity::Standard,
        }
    }
}

impl std::fmt::Display for SensitivityArg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sensitive => write!(f, "sensitive"),
            Self::Standard => write!(f, "standard"),
        }
    }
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
        Cmd::Seal {
            input,
            output,
            sensitivity,
        } => {
            let unlock = read_unlock()?;
            let report = seal_dir(&input, &output, &unlock, sensitivity.into_sensitivity())?;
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
            let server = serve_archive(
                &file,
                &unlock,
                ServeOpts {
                    idle: Duration::from_secs(idle_timeout_secs),
                },
            )?;
            drop(unlock);
            emit(&server.url);
            #[cfg(unix)]
            let _signals = arm_signals(&server.shutdown_flag())?;
            server.wait()?;
        }
        Cmd::Tui { file } => {
            let unlock = read_unlock()?;
            let mut reader = TerminalReader::open(&file, &unlock)?;
            drop(unlock);
            let shutdown = Arc::new(AtomicBool::new(false));
            #[cfg(unix)]
            let _signals = arm_signals(&shutdown)?;
            reader.run(&shutdown)?;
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

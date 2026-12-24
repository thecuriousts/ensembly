use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use vowit::{keygen, sign_commit, unwrap_files, verify_commit, wrap_files, AttachNote, VerifyMode};

#[derive(Parser)]
#[command(
    name = "vowit",
    about = "Commit provenance wrap, hybrid sign, and verify"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    KeygenEphemeral {
        #[arg(long)]
        out: PathBuf,
    },
    Wrap {
        #[arg(long)]
        meta: PathBuf,
        #[arg(long = "kem-pub")]
        kem_pub: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    Unwrap {
        #[arg(long)]
        env: PathBuf,
        #[arg(long = "kem-priv")]
        kem_priv: PathBuf,
        #[arg(long = "receipt-id")]
        receipt_id: Option<String>,
    },
    Sign {
        #[arg(long)]
        commit: String,
        #[arg(long)]
        env: PathBuf,
        #[arg(long = "sign-priv")]
        sign_priv: PathBuf,
        #[arg(long = "attach-note")]
        attach_note: bool,
    },
    Verify {
        #[arg(long)]
        commit: String,
        #[arg(long)]
        keyring: PathBuf,
        #[arg(long, value_enum, default_value_t = ModeArg::Hold)]
        mode: ModeArg,
        #[arg(long)]
        note: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum ModeArg {
    Hold,
    Enforce,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("{err}");
            ExitCode::from(1)
        }
    }
}

fn run(cli: Cli) -> Result<u8, vowit::Error> {
    match cli.cmd {
        Cmd::KeygenEphemeral { out } => {
            let ids = keygen(&out)?;
            println!("sign_key_id={}", ids.sign_key_id);
            println!("kem_key_id={}", ids.kem_key_id);
            Ok(0)
        }
        Cmd::Wrap { meta, kem_pub, out } => {
            let digest = wrap_files(&meta, &kem_pub, &out)?;
            println!("{digest}");
            Ok(0)
        }
        Cmd::Unwrap {
            env,
            kem_priv,
            receipt_id,
        } => {
            let plain = unwrap_files(&env, &kem_priv, receipt_id.as_deref())?;
            use std::io::Write;
            std::io::stdout()
                .write_all(&plain)
                .map_err(|_| vowit::Error::Io("stdout"))?;
            Ok(0)
        }
        Cmd::Sign {
            commit,
            env,
            sign_priv,
            attach_note,
        } => {
            let attach = if attach_note {
                AttachNote::Yes
            } else {
                AttachNote::No
            };
            let repo = std::env::current_dir().map_err(|_| vowit::Error::Io("cwd"))?;
            let note = sign_commit(&repo, &commit, &env, &sign_priv, attach)?;
            use std::io::Write;
            std::io::stdout()
                .write_all(&note)
                .map_err(|_| vowit::Error::Io("stdout"))?;
            println!();
            Ok(0)
        }
        Cmd::Verify {
            commit,
            keyring,
            mode,
            note,
        } => {
            let repo = std::env::current_dir().map_err(|_| vowit::Error::Io("cwd"))?;
            let report = verify_commit(&repo, &commit, &keyring, note.as_deref())?;
            println!(
                "{}",
                String::from_utf8(report.canonical_json())
                    .map_err(|_| vowit::Error::schema("verify json"))?
            );
            let mode = match mode {
                ModeArg::Hold => VerifyMode::Hold,
                ModeArg::Enforce => VerifyMode::Enforce,
            };
            Ok(u8::try_from(report.exit_code(mode)).unwrap_or(1))
        }
    }
}

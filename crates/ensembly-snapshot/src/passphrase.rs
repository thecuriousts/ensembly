use std::env;
use std::io::{self, IsTerminal, Write};

use zeroize::Zeroizing;

use crate::Error;

pub fn read_unlock() -> Result<Zeroizing<Vec<u8>>, Error> {
    match env::var("ENSEMBLY_UNLOCK") {
        Ok(value) => {
            let value = Zeroizing::new(value);
            unlock_from_text(&value)
        }
        Err(env::VarError::NotPresent) => prompt_unlock(),
        Err(env::VarError::NotUnicode(_)) => {
            Err(Error::Failed("ENSEMBLY_UNLOCK is not unicode".into()))
        }
    }
}

fn unlock_from_text(value: &str) -> Result<Zeroizing<Vec<u8>>, Error> {
    if value.is_empty() {
        Err(Error::UnlockDenied)
    } else {
        Ok(Zeroizing::new(value.as_bytes().to_vec()))
    }
}

fn prompt_unlock() -> Result<Zeroizing<Vec<u8>>, Error> {
    if !io::stdin().is_terminal() {
        return Err(Error::Failed(
            "set ENSEMBLY_UNLOCK or run from a terminal".into(),
        ));
    }
    let pw = Zeroizing::new(rpassword::prompt_password("Passphrase: ").map_err(Error::Io)?);
    let _ = io::stdout().flush();
    unlock_from_text(&pw)
}

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use crate::error::Error;

pub fn read(path: &Path) -> Result<Vec<u8>, Error> {
    fs::read(path).map_err(|_| Error::Io("read failed"))
}

pub fn write_public(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    write_mode(path, bytes, 0o644)
}

pub fn write_private(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    write_mode(path, bytes, 0o600)
}

fn write_mode(path: &Path, bytes: &[u8], mode: u32) -> Result<(), Error> {
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(mode);
    }
    let mut file = opts.open(path).map_err(|_| Error::Io("write failed"))?;
    file.write_all(bytes)
        .map_err(|_| Error::Io("write failed"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
            .map_err(|_| Error::Io("chmod failed"))?;
    }
    Ok(())
}

pub fn mkdir(path: &Path) -> Result<(), Error> {
    fs::create_dir_all(path).map_err(|_| Error::Io("mkdir failed"))
}

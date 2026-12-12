/// Why the registry or manifest refused a row. Nothing is partly accepted.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Refusal {
    /// The endpoint is not plain `http(s)://localhost|127.0.0.1|[::1]:port/path`.
    #[error("endpoint is not local: {url:?}")]
    NotLocal {
        /// The refused text.
        url: String,
    },
    /// The endpoint is local but has a bad scheme or no usable port.
    #[error("endpoint {url:?}: {why}")]
    Endpoint {
        /// The refused text.
        url: String,
        /// What is wrong.
        why: &'static str,
    },
    /// Empty, floating (a branch name) or malformed revision.
    #[error("model {model:?}: revision is not a pin")]
    Revision {
        /// The model.
        model: String,
    },
    /// Missing or malformed sha256 for a file.
    #[error("model {model:?}: file {path:?} has no valid sha256")]
    Sha256 {
        /// The model.
        model: String,
        /// The manifest path of the file.
        path: String,
    },
    /// A file path that is absolute or leaves the model directory.
    #[error("model {model:?}: file path {path:?} must be relative and stay inside")]
    FilePath {
        /// The model.
        model: String,
        /// The refused path.
        path: String,
    },
    /// A model with no pinned files.
    #[error("model {model:?} lists no files")]
    NoFiles {
        /// The model.
        model: String,
    },
    /// A format other than safetensors, GGUF or ONNX, with no exception.
    #[error("model {model:?}: format {format:?} is not safetensors, gguf or onnx")]
    Format {
        /// The model.
        model: String,
        /// The refused format.
        format: String,
    },
    /// A format exception without a complete audit.
    #[error("model {model:?}: a format exception needs a complete audit")]
    ExceptionNeedsAudit {
        /// The model.
        model: String,
    },
    /// A service names a model that is not in the manifest, or the cloud tier.
    #[error("service {service:?}: unknown model {model:?} or non-local tier")]
    UnknownModel {
        /// The service.
        service: String,
        /// The model it names.
        model: String,
    },
    /// Two rows share an id.
    #[error("duplicate {kind} {name:?}")]
    Duplicate {
        /// `model` or `service`.
        kind: &'static str,
        /// The repeated id.
        name: String,
    },
    /// The file on disk differs from the manifest.
    #[error("file {path:?} does not match its pinned size or sha256")]
    Changed {
        /// The manifest path of the file.
        path: String,
    },
    /// The file's header is not the declared format.
    #[error("file {path:?} does not look like the declared format")]
    FormatMismatch {
        /// The manifest path of the file.
        path: String,
    },
    /// The file could not be read.
    #[error("file {path:?} could not be read")]
    Unreadable {
        /// The manifest path of the file.
        path: String,
    },
    /// The TOML could not be read into the expected rows.
    #[error("manifest: {0}")]
    Parse(String),
}

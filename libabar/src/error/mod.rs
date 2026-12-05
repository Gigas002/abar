use thiserror::Error;

/// What can stop the bar's domain: the async runtime.
#[derive(Debug, Error)]
pub enum AbarError {
    /// The runtime for the modules' tasks could not start.
    #[error("async runtime error: {0}")]
    AsyncRuntime(String),
}

#[cfg(test)]
mod tests;

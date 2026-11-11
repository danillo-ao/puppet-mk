//! Use cases and ports. Depends only on the domain; adapters in `puppet-infrastructure`
//! implement the ports, and the apps (daemon, desktop) wire them together.

pub mod ports;
pub mod session;
pub mod switcher;
pub mod use_cases;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Domain(#[from] puppet_domain::DomainError),
    #[error("storage: {0}")]
    Storage(String),
    #[error("network: {0}")]
    Network(String),
    /// An OS integration failed: login item, lock-screen agent, permission prompt.
    #[error("system: {0}")]
    System(String),
}

pub type AppResult<T> = Result<T, AppError>;

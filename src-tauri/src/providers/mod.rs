pub mod custom_ovpn;
pub mod vpngate;

use crate::models::VpnServer;
use std::future::Future;
use std::pin::Pin;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ProviderError {
    #[error("Network request failed: {0}")]
    Http(String),
    #[error("Directory parse failed: {0}")]
    Parse(String),
    #[error("Integrity check failed: {0}")]
    Integrity(String),
}

pub trait VpnProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn fetch_servers<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<VpnServer>, ProviderError>> + Send + 'a>>;
}

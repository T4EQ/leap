//! Defines a trait that abstracts over the provisioning operations. Allows testing
//! of the API without invoking actual provisioning operations.

use std::path::Path;

use crate::provision::{BlockDevice, DynProvision};

/// Carries out the provisioning operations requested through the provisioning API.
#[async_trait::async_trait]
pub trait ProvisionBackend {
    async fn list_blockdevs(&self) -> anyhow::Result<Vec<BlockDevice>>;

    async fn configure_network(
        &mut self,
        network_config: &leap_api::types::NetworkConfig,
    ) -> anyhow::Result<()>;

    async fn configure_storage(&mut self, device_path: &Path) -> anyhow::Result<()>;

    async fn configure_leap(
        &mut self,
        leap_config: &leap_api::types::LeapConfig,
    ) -> anyhow::Result<()>;

    async fn finish(&mut self) -> anyhow::Result<()>;

    fn status(&self) -> anyhow::Result<leap_api::types::ProvisionStatus>;
}

#[async_trait::async_trait]
impl ProvisionBackend for DynProvision {
    async fn list_blockdevs(&self) -> anyhow::Result<Vec<BlockDevice>> {
        self.list_blockdevs().await
    }

    async fn configure_network(
        &mut self,
        network_config: &leap_api::types::NetworkConfig,
    ) -> anyhow::Result<()> {
        self.configure_network(network_config).await
    }

    async fn configure_storage(&mut self, device_path: &Path) -> anyhow::Result<()> {
        self.configure_storage(device_path).await
    }

    async fn configure_leap(
        &mut self,
        leap_config: &leap_api::types::LeapConfig,
    ) -> anyhow::Result<()> {
        self.configure_leap(leap_config).await
    }

    async fn finish(&mut self) -> anyhow::Result<()> {
        self.finish().await
    }

    fn status(&self) -> anyhow::Result<leap_api::types::ProvisionStatus> {
        self.status()
    }
}

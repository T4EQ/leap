//! Component for configuring storage settings.
//!
//! This component allows users to:
//! - View available block storage devices on the system.
//! - Select a device to be used for the LEAP installation.
//! - Format the selected device, which will erase all its data.
//!
//! The component lists the devices with a `/provision/operation/storage/query_devices`
//! operation and formats the selected one with a `/provision/operation/storage/configure`
//! operation.

use crate::app::{Route, redirect_to_status, use_provision_redirect};
use crate::operation::{self, OperationError, Options};
use leap_api::types::{BlockDevice, BlockDeviceSpec, OperationType};
use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;
use yew_router::prelude::*;

fn format_size(bytes: u64) -> String {
    const GIB: u64 = 1 << 30;
    const MIB: u64 = 1 << 20;
    const KIB: u64 = 1 << 10;
    if bytes >= GIB {
        format!("{:.1} GiB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{} B", bytes)
    }
}

/// Listing and formatting devices wait until the operation completes.
const STORAGE_OPERATION_OPTIONS: Options = Options { timeout: None };

/// Lists the storage devices, following a listing that an earlier page load started if the
/// device is still executing it.
async fn fetch_devices() -> Result<Vec<BlockDevice>, OperationError> {
    match operation::resume(
        OperationType::StorageDevicesQuery,
        &STORAGE_OPERATION_OPTIONS,
        &|_| {},
    )
    .await
    {
        Some(result) => result,
        None => {
            operation::execute(
                "/storage/query_devices",
                None::<&()>,
                &STORAGE_OPERATION_OPTIONS,
                &|_| {},
            )
            .await
        }
    }
}

/// Reports the result of a storage configuration operation to the user.
async fn handle_format_result(
    result: Result<(), OperationError>,
    formatting: UseStateHandle<bool>,
    toast: UseStateHandle<Option<String>>,
    navigator: Navigator,
) {
    match result {
        Ok(()) => redirect_to_status(&navigator).await,
        Err(OperationError::Failed(reason)) => toast.set(Some(format!("Format failed: {reason}"))),
        Err(err) => toast.set(Some(err.to_string())),
    }
    formatting.set(false);
}

/// The component for configuring storage settings.
#[function_component(StorageConfigPage)]
pub fn storage_config_page() -> Html {
    use_provision_redirect(Route::StorageConfig);

    let devices: UseStateHandle<Option<Vec<BlockDevice>>> = use_state(|| None);
    let selected = use_state(String::new);
    let refresh = use_state(|| 0u32);
    let formatting = use_state(|| false);
    let toast: UseStateHandle<Option<String>> = use_state(|| None);

    let navigator = use_navigator().unwrap();

    {
        let devices = devices.clone();
        let selected = selected.clone();
        let formatting = formatting.clone();
        let toast = toast.clone();
        let navigator = navigator.clone();
        use_effect_with(*refresh, move |refresh| {
            let first_load = *refresh == 0;
            devices.set(None);
            spawn_local(async move {
                // Follow a format that an earlier page load submitted before listing the
                // devices, since the device only runs one operation at a time.
                if first_load
                    && let Some(result) = operation::resume(
                        OperationType::StorageConfiguration,
                        &STORAGE_OPERATION_OPTIONS,
                        &|_| formatting.set(true),
                    )
                    .await
                {
                    let succeeded = result.is_ok();
                    handle_format_result(result, formatting, toast.clone(), navigator).await;
                    if succeeded {
                        return;
                    }
                }

                match fetch_devices().await {
                    Ok(fetched) => {
                        if let Some(first) = fetched.first() {
                            selected.set(first.name.clone());
                        }
                        devices.set(Some(fetched));
                    }
                    Err(err) => {
                        log::error!("Failed to fetch storage devices: {err}");
                        toast.set(Some(format!("Failed to list storage devices: {err}")));
                    }
                }
            });
            || ()
        });
    }

    let on_device_change = {
        let selected = selected.clone();
        Callback::from(move |e: Event| {
            use web_sys::HtmlSelectElement;
            selected.set(e.target_unchecked_into::<HtmlSelectElement>().value());
        })
    };

    let on_refresh = {
        let refresh = refresh.clone();
        Callback::from(move |_| refresh.set(*refresh + 1))
    };

    let on_dismiss_toast = {
        let toast = toast.clone();
        Callback::from(move |_| toast.set(None))
    };

    let on_format = {
        let selected = selected.clone();
        let formatting = formatting.clone();
        let toast = toast.clone();

        Callback::from(move |_| {
            let selected_val = (*selected).clone();
            let formatting = formatting.clone();
            let toast = toast.clone();
            let navigator = navigator.clone();

            let confirmed = web_sys::window()
                .and_then(|w| {
                    w.confirm_with_message(&format!(
                        "This will erase all data on {selected_val}. Are you sure?"
                    ))
                    .ok()
                })
                .unwrap_or(false);

            if !confirmed {
                return;
            }

            formatting.set(true);

            spawn_local(async move {
                let spec = BlockDeviceSpec {
                    path: selected_val.into(),
                };
                let result = operation::execute(
                    "/storage/configure",
                    Some(&spec),
                    &STORAGE_OPERATION_OPTIONS,
                    &|_| {},
                )
                .await;
                handle_format_result(result, formatting, toast, navigator).await;
            });
        })
    };

    html! {
        <div class="page">
            <h1>{ "Storage Configuration" }</h1>
            if let Some(msg) = (*toast).clone() {
                <div class="toast toast-error">
                    <span>{ msg }</span>
                    <button onclick={on_dismiss_toast}>{ "✕" }</button>
                </div>
            }
            <div class="form">
                <div class="form-field">
                    <label for="storage-device">{ "Storage device" }</label>
                    {
                        match &*devices {
                            None => html! {
                                <select id="storage-device" disabled=true>
                                    <option>{ "Loading…" }</option>
                                </select>
                            },
                            Some(devs) => {
                                html! {
                                    <select id="storage-device" onchange={on_device_change}>
                                        { for devs.iter().map(|dev| html! {
                                            <option value={dev.name.clone()}
                                                selected={dev.name == *selected}>
                                                { format!("{} — {} ({})", dev.name.clone(), dev.device_type, format_size(dev.size)) }
                                            </option>
                                        }) }
                                    </select>
                                }
                            }
                        }
                    }
                    <button onclick={on_refresh}>{ "Refresh" }</button>
                </div>
                <div class="form-actions">
                    <button class="btn-primary" onclick={on_format} disabled={*formatting}>
                        if *formatting { { "Please wait…" } } else { { "Format" } }
                    </button>
                </div>
                if *formatting {
                    <p class="reconnect-notice">
                        { "Formatting storage device, please wait…" }
                    </p>
                }
            </div>
        </div>
    }
}

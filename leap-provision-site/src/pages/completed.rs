//! Component for the completion page.
//!
//! This component is displayed when the provisioning process has finished successfully.
//! It provides a way for the user to trigger a reboot of the device.

use crate::app::{Route, use_provision_redirect};
use crate::operation::{self, OperationError, Options};
use leap_api::types::{Operation, OperationType};
use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;

/// Finishing never completes successfully, since the device reboots. The page keeps
/// polling so that it can show the reason if finishing fails instead.
const FINISH_OPERATION_OPTIONS: Options = Options { timeout: None };

/// Reports the result of a finish operation to the user. Only a reported failure means that
/// the device did not reboot: other errors come from the device going away while it reboots.
fn handle_finish_result(
    result: Result<(), OperationError>,
    rebooting: UseStateHandle<bool>,
    toast: UseStateHandle<Option<String>>,
) {
    match result {
        Err(OperationError::Failed(reason)) => {
            log::error!("Failed to finish provisioning: {reason}");
            toast.set(Some(format!("The device could not reboot: {reason}")));
            rebooting.set(false);
        }
        result => log::info!("Stopped following the reboot: {result:?}"),
    }
}

/// The component displayed when provisioning is successfully completed.
#[function_component(CompletedPage)]
pub fn completed_page() -> Html {
    use_provision_redirect(Route::Completed);

    let rebooting = use_state(|| false);
    let toast: UseStateHandle<Option<String>> = use_state(|| None);

    {
        let (rebooting, toast) = (rebooting.clone(), toast.clone());
        use_effect_with((), move |_| {
            spawn_local(async move {
                if let Some(result) = operation::resume(
                    OperationType::FinishConfiguration,
                    &FINISH_OPERATION_OPTIONS,
                    &|_| rebooting.set(true),
                )
                .await
                {
                    handle_finish_result(result, rebooting, toast);
                }
            });
        });
    }

    let on_reboot = {
        let (rebooting, toast) = (rebooting.clone(), toast.clone());
        Callback::from(move |_| {
            let (rebooting, toast) = (rebooting.clone(), toast.clone());
            rebooting.set(true);
            spawn_local(async move {
                let submitted: Result<Operation, _> =
                    operation::submit("/finish", None::<&()>, &FINISH_OPERATION_OPTIONS, &|_| {})
                        .await;
                let result = match submitted {
                    Ok(op) => operation::wait(op.op_id, &FINISH_OPERATION_OPTIONS, &|_| {}).await,
                    Err(err) => {
                        toast.set(Some(err.to_string()));
                        rebooting.set(false);
                        return;
                    }
                };
                handle_finish_result(result, rebooting, toast);
            });
        })
    };

    let on_dismiss_toast = {
        let toast = toast.clone();
        Callback::from(move |_| toast.set(None))
    };

    html! {
        <div class="page completed-page">
            <h1>{ "Provisioning Complete" }</h1>
            if let Some(msg) = (*toast).clone() {
                <div class="toast toast-error">
                    <span>{ msg }</span>
                    <button onclick={on_dismiss_toast}>{ "✕" }</button>
                </div>
            }
            <p>{ "LEAP has been successfully provisioned and is ready to use." }</p>
            if *rebooting {
                <p class="reboot-notice">
                    { "The device is rebooting. Please wait up to 1 minute, then reload " }
                    <a href="http://leap.local">{ "http://leap.local" }</a>
                    { "." }
                </p>
            } else {
                <button class="btn-primary" onclick={on_reboot}>{ "Reboot" }</button>
            }
        </div>
    }
}

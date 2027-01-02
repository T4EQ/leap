use crate::{
    app::Route,
    components::QrPreview,
    qr::{leap_payload, qr_images},
};
use leap_api::types::{DownloaderConfig, LeapConfig, RetryParams, S3Config};
use web_sys::{FormData, HtmlFormElement};
use yew::prelude::*;
use yew_router::prelude::*;

fn config_from_form(form: HtmlFormElement) -> Result<LeapConfig, String> {
    let data =
        FormData::new_with_form(&form).map_err(|_| "Could not read the form.".to_string())?;
    let value = |name| data.get(name).as_string().unwrap_or_default();
    let optional = |name| Some(value(name)).filter(|v| !v.is_empty());
    let duration = |name, label| {
        jiff::fmt::friendly::SpanParser::new()
            .parse_unsigned_duration(value(name))
            .map_err(|_| format!("{label} must be a duration such as 1h, 30m or 5s."))
    };
    Ok(LeapConfig {
        downloader_config: DownloaderConfig {
            concurrent_downloads: value("concurrent-downloads")
                .parse()
                .map_err(|_| "Concurrent downloads must be a positive integer.".to_string())?,
            update_interval: duration("update-interval", "Update interval")?,
            retry_params: RetryParams {
                initial_backoff: duration("initial-backoff", "Initial retry backoff")?,
                backoff_factor: value("backoff-factor")
                    .parse()
                    .map_err(|_| "Backoff factor must be a number at least 1.".to_string())?,
                max_backoff: duration("max-backoff", "Maximum retry backoff")?,
            },
        },
        s3_config: S3Config {
            bucket: value("bucket")
                .parse()
                .map_err(|_| "Bucket must be an S3 URI such as s3://my-bucket.".to_string())?,
            access_key_id: value("access-key-id").into(),
            secret_access_key: value("secret-access-key").into(),
            endpoint_url: optional("endpoint-url"),
            region: optional("region"),
            force_path_style: Some(data.has("force-path-style")),
        },
    })
}

#[function_component(LeapConfigPage)]
pub fn leap_config_page() -> Html {
    let result = use_state(|| None);
    let onsubmit = {
        let result = result.clone();
        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            let generated = config_from_form(event.target_unchecked_into())
                .and_then(|config| leap_payload(&config))
                .and_then(|payload| qr_images(&payload));
            result.set(Some(generated));
        })
    };
    let oninput = {
        let result = result.clone();
        Callback::from(move |_: InputEvent| result.set(None))
    };

    html! {
        <>
            <Link<Route> to={Route::Home} classes="back-link">{"← Back to home"}</Link<Route>>
            <div class="section-heading">
                <h1>{"LEAP configuration"}</h1>
                <p>{"Include all storage and downloader settings in a single provisioning code."}</p>
            </div>
            <div class="generator">
                <form {onsubmit} {oninput} autocomplete="off">
                    <fieldset>
                        <legend>{"S3 storage"}</legend>
                        <label for="bucket">{"Bucket URI"}</label>
                        <input id="bucket" name="bucket" required=true placeholder="s3://my-bucket" />
                        <label for="access-key-id">{"Access key ID"}</label>
                        <input id="access-key-id" name="access-key-id" required=true />
                        <label for="secret-access-key">{"Secret access key"}</label>
                        <input id="secret-access-key" name="secret-access-key" type="password" required=true />
                        <label for="endpoint-url">{"Endpoint URL (optional)"}</label>
                        <input id="endpoint-url" name="endpoint-url" type="url" placeholder="https://storage.example.org" />
                        <label for="region">{"Region (optional)"}</label>
                        <input id="region" name="region" placeholder="us-east-1" />
                        <label class="checkbox-label">
                            <input name="force-path-style" type="checkbox" />
                            {"Force path-style bucket access"}
                        </label>
                    </fieldset>
                    <fieldset>
                        <legend>{"Downloader"}</legend>
                        <label for="concurrent-downloads">{"Concurrent downloads"}</label>
                        <input id="concurrent-downloads" name="concurrent-downloads" type="number" min="1" step="1" required=true ~defaultValue="4" />
                        <label for="update-interval">{"Update interval"}</label>
                        <input id="update-interval" name="update-interval" required=true ~defaultValue="1h" />
                        <label for="initial-backoff">{"Initial retry backoff"}</label>
                        <input id="initial-backoff" name="initial-backoff" required=true ~defaultValue="1s" />
                        <label for="backoff-factor">{"Backoff factor"}</label>
                        <input id="backoff-factor" name="backoff-factor" type="number" min="1" step="any" required=true ~defaultValue="2" />
                        <label for="max-backoff">{"Maximum retry backoff"}</label>
                        <input id="max-backoff" name="max-backoff" required=true ~defaultValue="1h" />
                        <p class="hint">{"Durations accept units such as 1h, 30m or 5s."}</p>
                    </fieldset>
                    <button class="btn-primary" type="submit">{"Generate LEAP QR"}</button>
                </form>
                <QrPreview result={(*result).clone()} filename="leap-config" />
            </div>
        </>
    }
}

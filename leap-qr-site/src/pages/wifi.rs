use crate::{
    app::Route,
    components::QrPreview,
    qr::{qr_images, wifi_payload},
};
use web_sys::{FormData, HtmlFormElement};
use yew::prelude::*;
use yew_router::prelude::*;

#[function_component(WifiPage)]
pub fn wifi_page() -> Html {
    let result = use_state(|| None);
    let onsubmit = {
        let result = result.clone();
        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            let form = event.target_unchecked_into::<HtmlFormElement>();
            let data = FormData::new_with_form(&form).unwrap();
            let ssid = data.get("ssid").as_string().unwrap_or_default();
            let password = data.get("password").as_string().unwrap_or_default();
            result.set(Some(
                wifi_payload(&ssid, &password).and_then(|payload| qr_images(&payload)),
            ));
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
                <h1>{"WiFi network"}</h1>
                <p>{"Create a code for a WPA/WPA2 network, or leave the password empty for an open network."}</p>
            </div>
            <div class="generator">
                <form {onsubmit} {oninput} autocomplete="off">
                    <fieldset>
                        <legend>{"Network settings"}</legend>
                        <label for="ssid">{"Network name (SSID)"}</label>
                        <input id="ssid" name="ssid" required=true placeholder="School WiFi" />
                        <label for="password">{"Password"}</label>
                        <input id="password" name="password" type="password" />
                        <p class="hint">{"An empty password creates an open-network code. Spaces are preserved."}</p>
                    </fieldset>
                    <button class="btn-primary" type="submit">{"Generate WiFi QR"}</button>
                </form>
                <QrPreview result={(*result).clone()} filename="leap-wifi" />
            </div>
        </>
    }
}

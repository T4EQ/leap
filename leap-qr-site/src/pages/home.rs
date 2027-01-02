use crate::app::Route;
use yew::prelude::*;
use yew_router::prelude::*;

#[function_component(HomePage)]
pub fn home_page() -> Html {
    html! {
        <>
            <header class="home-header">
                <p class="eyebrow">{"LEAP · Device setup"}</p>
                <h1>{"QR Generator"}</h1>
                <p>{"Prepare settings here. Scan them during device setup."}</p>
            </header>
            <section class="section-heading" aria-labelledby="purpose-heading">
                <h2 id="purpose-heading">{"Prepare a LEAP device"}</h2>
                <p>{"LEAP stores educational videos locally so they can be watched without a reliable internet connection. This site creates QR codes with the settings a device needs during its initial setup."}</p>
                <p>{"Choose which settings to prepare. You can generate both codes separately and use each one at the corresponding step in the LEAP setup page."}</p>
            </section>
            <div class="qr-choices">
                <section class="qr-choice" aria-labelledby="wifi-heading">
                    <h3 id="wifi-heading">{"WiFi network"}</h3>
                    <p>{"Enter the network name and password to connect the device to the internet. You can also prepare a code for an open network."}</p>
                    <Link<Route> to={Route::Wifi} classes="btn-primary">{"Generate WiFi QR"}</Link<Route>>
                </section>
                <section class="qr-choice" aria-labelledby="leap-heading">
                    <h3 id="leap-heading">{"LEAP configuration"}</h3>
                    <p>{"Enter S3 storage credentials and downloader settings so the device knows where to get videos and how often to check for new content."}</p>
                    <Link<Route> to={Route::Leap} classes="btn-primary">{"Generate LEAP configuration QR"}</Link<Route>>
                </section>
            </div>
            <section class="usage" aria-labelledby="usage-heading">
                <h2 id="usage-heading">{"Use your codes during setup"}</h2>
                <p>{"Download each code as a PNG, then choose that image on the LEAP setup page. You can also photograph the code on another screen, or download an SVG for printing. This site only prepares the codes; apply the settings on the device's setup page."}</p>
            </section>
        </>
    }
}

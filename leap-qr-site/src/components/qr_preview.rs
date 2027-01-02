use crate::qr::QrImages;
use percent_encoding::{NON_ALPHANUMERIC, percent_encode, utf8_percent_encode};
use yew::prelude::*;

#[derive(Properties, PartialEq)]
pub struct QrPreviewProps {
    pub result: Option<Result<QrImages, String>>,
    pub filename: AttrValue,
}

#[function_component(QrPreview)]
pub fn qr_preview(props: &QrPreviewProps) -> Html {
    html! {
        <section class="preview" aria-label="Generated QR code" aria-live="polite">
            {match &props.result {
                None => html! {
                    <div class="empty-preview">
                        <span class="qr-placeholder" aria-hidden="true">{"▦"}</span>
                        <h2>{"Your QR code appears here"}</h2>
                        <p>{"Enter your settings, then generate a code to scan or download."}</p>
                    </div>
                },
                Some(Err(message)) => html! { <p class="error" role="alert">{message}</p> },
                Some(Ok(images)) => {
                    let svg_uri = format!("data:image/svg+xml;charset=utf-8,{}", utf8_percent_encode(&images.svg, NON_ALPHANUMERIC));
                    let png_uri = format!("data:image/png,{}", percent_encode(&images.png, NON_ALPHANUMERIC));
                    html! {
                        <>
                            <p class="ready" role="status">{"Ready to scan"}</p>
                            <img class="qr-image" src={svg_uri.clone()} alt="Generated settings QR code" />
                            <div class="downloads">
                                <a class="btn-primary" href={png_uri} download={format!("{}.png", props.filename)}>{"Download PNG"}</a>
                                <a class="btn-primary" href={svg_uri} download={format!("{}.svg", props.filename)}>{"Download SVG"}</a>
                            </div>
                            <p>{"On the LEAP setup page, choose the PNG image or photograph the code. Use SVG for printing."}</p>
                        </>
                    }
                },
            }}
        </section>
    }
}
